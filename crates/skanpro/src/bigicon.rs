//! Fetches a site's own big icon for the new tab page's tile (D-131).
//!
//! The engine hands over the favicon a tab strip wants, 16 or 32 pixels,
//! which a tile at 26 points blurs on any screen above 100 %. The page
//! names bigger ones (its touch icon, large icons, a manifest's); page.js
//! reports them and `skanpro_core::site_icons::pick` chooses. One thread,
//! started the first time it is needed, fetches them one site after the
//! other, so the main thread never waits for the network. What comes back
//! is a picture made here, never the site's bytes: decoded, scaled to
//! `BIG` pixels with a good filter, centred on a square, written as PNG.
//!
//! The requests carry no cookies and nothing from the page but the
//! address: the same as the page's own `<img>` would fetch, with less.
//! And they reach no further than the page could itself: an icon on
//! another host is fetched only from an address on the internet, never
//! from this machine or the local network (a router's pages, say), which
//! the engine guards for pages (Local Network Access) and a fetch of ours
//! would otherwise go around. On its own host a page may name anything.

use crate::UserEvent;
use skanpro_core::site_icons::{self, Candidate, BIG, BIG_AT_LEAST};
use std::io::Read;
use std::net::IpAddr;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Duration;
use winit::event_loop::EventLoopProxy;

/// An icon file bigger than this is not read (a 512 px PNG is 20 to
/// 150 KB; a favicon.ico with every size in it a little more).
const MAX_ICON: u64 = 512 * 1024;
/// A manifest is a short JSON file.
const MAX_MANIFEST: u64 = 64 * 1024;
/// At most this many requests for one site.
const MAX_REQUESTS: usize = 5;

/// What to look at for one site.
pub struct Job {
    /// The site (`history::site_of`), which the icon is kept under.
    pub site: String,
    /// The page that named the icons: for the conventional touch icon.
    pub page: String,
    /// The page's own candidates, best first (`site_icons::pick`).
    pub urls: Vec<String>,
    /// Its web app manifest, if it names one.
    pub manifest: Option<String>,
}

pub struct Fetcher {
    to_thread: Option<Sender<Job>>,
    proxy: EventLoopProxy<UserEvent>,
}

impl Fetcher {
    pub fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        Self { to_thread: None, proxy }
    }

    /// Look for the site's big icon. The answer comes back as
    /// `UserEvent::SiteIcon(site, png)`, `None` when nothing usable was found.
    pub fn fetch(&mut self, job: Job) {
        if self.to_thread.is_none() {
            let (tx, rx) = channel();
            let proxy = self.proxy.clone();
            if std::thread::Builder::new().name("site-icons".into()).spawn(move || run(rx, proxy)).is_err() {
                return;
            }
            self.to_thread = Some(tx);
        }
        if let Some(tx) = &self.to_thread {
            let _ = tx.send(job);
        }
    }
}

fn run(rx: Receiver<Job>, proxy: EventLoopProxy<UserEvent>) {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(Duration::from_secs(8)))
        .tls_config(tls)
        .user_agent(concat!("SKANPro/", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(true)
        .build();
    while let Ok(job) = rx.recv() {
        let home = host_of(&job.page);
        let agent = ureq::Agent::with_parts(config.clone(), ureq::unversioned::transport::DefaultConnector::default(), Outside { home: home.clone() });
        let png = find(&job, |url, limit| (!reaches_inside(url, home.as_deref())).then(|| get(&agent, url, limit)).flatten());
        if proxy.send_event(UserEvent::SiteIcon(job.site, png)).is_err() {
            return;
        }
    }
}

/// The host of an address, in lower case, without brackets.
fn host_of(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    Some(url.host_str()?.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase())
}

/// Whether an address is of this machine or of a local network: loopback,
/// private (10/8, 172.16/12, 192.168/16, fc00::/7), link-local, shared
/// (100.64/10), unspecified, broadcast and multicast.
fn local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let [first, second, ..] = a.octets();
            a.is_loopback() || a.is_private() || a.is_link_local() || a.is_unspecified() || a.is_broadcast() || a.is_multicast() || first == 0 || (first == 100 && second & 0xC0 == 64)
        }
        IpAddr::V6(a) => {
            let first = a.segments()[0];
            a.is_loopback() || a.is_unspecified() || a.is_multicast() || first & 0xFE00 == 0xFC00 || first & 0xFFC0 == 0xFE80 || a.to_ipv4_mapped().is_some_and(|v4| local(IpAddr::V4(v4)))
        }
    }
}

/// An address on another host than the page's that names this machine or
/// the local network outright (`localhost`, a local IP). Names that only
/// resolve there are stopped by `Outside`.
fn reaches_inside(url: &str, home: Option<&str>) -> bool {
    let Some(host) = host_of(url) else { return true };
    if home == Some(host.as_str()) {
        return false;
    }
    host == "localhost" || host.ends_with(".localhost") || host.parse::<IpAddr>().is_ok_and(local)
}

/// Resolves names as usual, but keeps only addresses on the internet,
/// except for the page's own host (`home`) and a proxy the system names.
#[derive(Debug)]
struct Outside {
    home: Option<String>,
}

impl ureq::unversioned::resolver::Resolver for Outside {
    fn resolve(&self, uri: &ureq::http::Uri, config: &ureq::config::Config, timeout: ureq::unversioned::transport::NextTimeout) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let found = ureq::unversioned::resolver::DefaultResolver::default().resolve(uri, config, timeout)?;
        let host = uri.host().unwrap_or("").trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
        let proxy = config.proxy().is_some_and(|p| p.host().trim_start_matches('[').trim_end_matches(']').eq_ignore_ascii_case(&host));
        if proxy || self.home.as_deref() == Some(host.as_str()) {
            return Ok(found);
        }
        let mut out = self.empty();
        for addr in found.iter().filter(|a| !local(a.ip())) {
            out.push(*addr);
        }
        if out.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(out)
    }
}

fn get(agent: &ureq::Agent, url: &str, limit: u64) -> Option<Vec<u8>> {
    let answer = agent.get(url).call().ok()?;
    let mut bytes = Vec::new();
    // One byte more than allowed tells a file that is too big from one
    // that is exactly as big.
    answer.into_body().into_reader().take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= limit).then_some(bytes)
}

/// Try the page's icons, then its manifest's, then the conventional touch
/// icon, until one makes a usable picture. `fetch` gets an address and a
/// size limit (a parameter so that the tests need no network).
fn find(job: &Job, mut fetch: impl FnMut(&str, u64) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut asked: Vec<String> = Vec::new();
    // One request for `url` unless it was asked for already or the site
    // has had its share.
    let mut ask = |url: &str, limit: u64, asked: &mut Vec<String>| -> Option<Vec<u8>> {
        if asked.len() >= MAX_REQUESTS || asked.iter().any(|a| a == url) {
            return None;
        }
        asked.push(url.to_string());
        fetch(url, limit)
    };
    for url in &job.urls {
        if let Some(png) = ask(url, MAX_ICON, &mut asked).as_deref().and_then(make_icon) {
            return Some(png);
        }
    }
    // The manifest only when the page itself named nothing usable: one
    // request more for the manifest, then its best icons.
    let web = |u: &str| u.starts_with("https://") || u.starts_with("http://");
    if let Some(manifest) = job.manifest.as_deref().filter(|m| web(m)) {
        let icons = ask(manifest, MAX_MANIFEST, &mut asked)
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .map(|text| site_icons::manifest_icons(&text, manifest))
            .unwrap_or_default();
        let icons: Vec<Candidate> = icons.into_iter().filter(|c| web(&c.href)).collect();
        for url in site_icons::pick(&icons) {
            if let Some(png) = ask(&url, MAX_ICON, &mut asked).as_deref().and_then(make_icon) {
                return Some(png);
            }
        }
    }
    let conventional = site_icons::conventional(&job.page)?;
    ask(&conventional, MAX_ICON, &mut asked).as_deref().and_then(make_icon)
}

/// The picture in `bytes` (PNG, ICO, JPEG, WebP, GIF or BMP; an ICO gives
/// its biggest), as a square PNG of `BIG` pixels, or of its own size when
/// it is between `BIG_AT_LEAST` and `BIG` (made no bigger than it is).
/// `None` when it is not a picture, or too small to be better than the
/// favicon.
pub fn make_icon(bytes: &[u8]) -> Option<Vec<u8>> {
    use image::{imageops, GenericImageView, ImageReader, RgbaImage};
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    // A picture that says it is huge is not decoded at all.
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let picture = reader.decode().ok()?;
    let (w, h) = picture.dimensions();
    if w.min(h) < BIG_AT_LEAST {
        return None;
    }
    let side = w.max(h).min(BIG);
    let scaled = if w.max(h) > side { picture.resize(side, side, imageops::FilterType::Lanczos3) } else { picture };
    let scaled = scaled.to_rgba8();
    // Not square: in the middle of a clear square.
    let mut square = RgbaImage::new(side, side);
    imageops::overlay(&mut square, &scaled, i64::from((side - scaled.width()) / 2), i64::from((side - scaled.height()) / 2));
    // A picture that is all one colour, or all clear, is a placeholder.
    let first = square.get_pixel(0, 0).0;
    if square.pixels().all(|p| p.0 == first) {
        return None;
    }
    let mut png = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new_with_quality(&mut png, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive);
    square.write_with_encoder(encoder).ok()?;
    Some(png)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::collections::HashMap;

    #[test]
    fn the_machine_and_the_local_network_are_inside() {
        for inside in ["127.0.0.1", "10.1.2.3", "172.20.0.1", "192.168.1.1", "169.254.1.1", "100.64.0.1", "0.0.0.0", "255.255.255.255", "::1", "fd00::1", "fe80::1", "::ffff:192.168.1.1"] {
            assert!(local(inside.parse().unwrap()), "{inside}");
        }
        for outside in ["8.8.8.8", "104.16.1.1", "100.128.0.1", "172.32.0.1", "2001:4860:4860::8888"] {
            assert!(!local(outside.parse().unwrap()), "{outside}");
        }
    }

    #[test]
    fn a_page_on_the_internet_names_nothing_inside() {
        let home = Some("vnexpress.net");
        assert!(reaches_inside("http://192.168.1.1/logo.png", home));
        assert!(reaches_inside("http://[::1]:8080/a.png", home));
        assert!(reaches_inside("http://localhost:3000/a.png", home));
        assert!(reaches_inside("http://router.localhost/a.png", home));
        assert!(!reaches_inside("https://s1.vnecdn.net/a.png", home));
        // A page on the machine may name its own host.
        assert!(!reaches_inside("http://localhost:8017/icons/a.png", Some("localhost")));
        assert!(!reaches_inside("http://127.0.0.1:8017/a.png", Some("127.0.0.1")));
        assert!(reaches_inside("http://127.0.0.1:8017/a.png", Some("localhost")));
        assert!(reaches_inside("not an address", home));
    }

    /// A one-request server on this machine that answers `body`.
    fn serve_once(body: &'static [u8]) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                use std::io::Write;
                let mut head = [0u8; 1024];
                let _ = stream.read(&mut head);
                let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(body);
            }
        });
        port
    }

    #[test]
    fn names_that_resolve_inside_are_not_reached_from_outside() {
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(5))).proxy(None).build();
        let port = serve_once(b"icon");
        let url = format!("http://localhost:{port}/a.png");
        // From a page elsewhere: "localhost" resolves to nothing usable.
        let outside = ureq::Agent::with_parts(config.clone(), ureq::unversioned::transport::DefaultConnector::default(), Outside { home: Some("example.com".into()) });
        assert!(matches!(outside.get(&url).call(), Err(ureq::Error::HostNotFound)));
        // From a page on that host itself: fetched.
        let home = ureq::Agent::with_parts(config, ureq::unversioned::transport::DefaultConnector::default(), Outside { home: Some("localhost".into()) });
        assert_eq!(get(&home, &url, 100).as_deref(), Some(&b"icon"[..]));
    }

    fn picture(w: u32, h: u32, format: ImageFormat) -> Vec<u8> {
        let mut p = RgbaImage::from_pixel(w, h, Rgba([20, 120, 240, 255]));
        for x in 0..w {
            p.put_pixel(x, h / 2, Rgba([255, 255, 255, 255]));
        }
        let mut out = Vec::new();
        let cursor = &mut std::io::Cursor::new(&mut out);
        if format == ImageFormat::Jpeg {
            image::DynamicImage::ImageRgba8(p).to_rgb8().write_to(cursor, format).unwrap();
        } else {
            p.write_to(cursor, format).unwrap();
        }
        out
    }

    fn size_of(png: &[u8]) -> (u32, u32) {
        let p = image::load_from_memory(png).unwrap();
        (p.width(), p.height())
    }

    #[test]
    fn big_pictures_become_a_sharp_square_of_64() {
        let png = make_icon(&picture(180, 180, ImageFormat::Png)).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(size_of(&png), (BIG, BIG));
        // A wide one sits in the middle of a clear square.
        let wide = image::load_from_memory(&make_icon(&picture(256, 128, ImageFormat::Png)).unwrap()).unwrap().to_rgba8();
        assert_eq!((wide.width(), wide.height()), (64, 64));
        assert_eq!(wide.get_pixel(32, 2).0[3], 0, "above the picture is clear");
        assert_eq!(wide.get_pixel(32, 20).0[3], 255);
        // ICO, JPEG and WebP are read too.
        for format in [ImageFormat::Ico, ImageFormat::Jpeg, ImageFormat::WebP] {
            assert_eq!(size_of(&make_icon(&picture(128, 128, format)).unwrap()), (64, 64), "{format:?}");
        }
    }

    #[test]
    fn small_ones_keep_their_size_and_tiny_ones_are_no_better_than_the_favicon() {
        assert_eq!(size_of(&make_icon(&picture(48, 48, ImageFormat::Png)).unwrap()), (48, 48));
        assert!(make_icon(&picture(32, 32, ImageFormat::Png)).is_none());
        assert!(make_icon(&picture(300, 20, ImageFormat::Png)).is_none());
        assert!(make_icon(b"<html>not found</html>").is_none());
        assert!(make_icon(&[]).is_none());
        // One colour all over (a blank placeholder) is no icon.
        let mut blank = Vec::new();
        RgbaImage::from_pixel(128, 128, Rgba([0, 0, 0, 0])).write_to(&mut std::io::Cursor::new(&mut blank), ImageFormat::Png).unwrap();
        assert!(make_icon(&blank).is_none());
    }

    fn job(urls: &[&str], manifest: Option<&str>) -> Job {
        Job { site: "a.vn".into(), page: "https://a.vn/x".into(), urls: urls.iter().map(|u| u.to_string()).collect(), manifest: manifest.map(str::to_string) }
    }

    /// `find` against a fake web: address -> body; every request is noted.
    fn web(pages: &[(&str, Vec<u8>)]) -> (HashMap<String, Vec<u8>>, Vec<String>) {
        (pages.iter().map(|(u, b)| (u.to_string(), b.clone())).collect(), Vec::new())
    }

    #[test]
    fn the_first_usable_icon_wins_and_nothing_is_asked_twice() {
        let (pages, mut asked) = web(&[("https://a.vn/small.png", picture(16, 16, ImageFormat::Png)), ("https://a.vn/t.png", picture(180, 180, ImageFormat::Png))]);
        let found = find(&job(&["https://a.vn/missing.png", "https://a.vn/small.png", "https://a.vn/small.png", "https://a.vn/t.png", "https://a.vn/never.png"], None), |url, _| {
            asked.push(url.to_string());
            pages.get(url).cloned()
        });
        assert_eq!(size_of(&found.unwrap()), (64, 64));
        assert_eq!(asked, ["https://a.vn/missing.png", "https://a.vn/small.png", "https://a.vn/t.png"]);
    }

    #[test]
    fn then_the_manifest_then_the_conventional_touch_icon() {
        let manifest = br#"{"icons":[{"src":"/i/192.png","sizes":"192x192","type":"image/png"}]}"#.to_vec();
        let (pages, mut asked) = web(&[("https://a.vn/m.json", manifest), ("https://a.vn/i/192.png", picture(192, 192, ImageFormat::Png))]);
        let found = find(&job(&[], Some("https://a.vn/m.json")), |url, limit| {
            asked.push(format!("{url} {limit}"));
            pages.get(url).cloned()
        });
        assert!(found.is_some());
        assert_eq!(asked, [format!("https://a.vn/m.json {MAX_MANIFEST}"), format!("https://a.vn/i/192.png {MAX_ICON}")]);

        let (pages, mut asked) = web(&[("https://a.vn/apple-touch-icon.png", picture(180, 180, ImageFormat::Png))]);
        let found = find(&job(&[], Some("javascript:alert(1)")), |url, _| {
            asked.push(url.to_string());
            pages.get(url).cloned()
        });
        assert!(found.is_some());
        assert_eq!(asked, ["https://a.vn/apple-touch-icon.png"]);
    }

    #[test]
    fn never_more_than_five_requests_for_a_site() {
        let mut asked = 0;
        let urls: Vec<String> = (0..9).map(|i| format!("https://a.vn/{i}.png")).collect();
        let urls: Vec<&str> = urls.iter().map(String::as_str).collect();
        assert!(find(&job(&urls, Some("https://a.vn/m.json")), |_, _| {
            asked += 1;
            None
        })
        .is_none());
        assert_eq!(asked, MAX_REQUESTS);
    }
}
