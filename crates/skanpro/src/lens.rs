//! "Search image with Google Lens" from a page's right-click menu (D-089).
//!
//! Google asks browsers to send Lens the picture itself, not its address
//! (it had Firefox drop the address way in 2026, Mozilla bug 2056669). So
//! the picture is got here: fetched again from its address, taken from a
//! `data:` address, or cut out of what the page shows when neither works
//! (a video's frame, a picture drawn on a canvas). It is made no bigger
//! than Lens looks at, as Chrome does, and held for one page of ours at an
//! address nobody else is told (`skanpro://localhost/lens/<token>`). That
//! page carries the picture and posts it to Lens as a form while it is
//! still being read, the way a person uploading a picture there would; a
//! form sent before the page has finished loading takes the page's place in
//! the tab's history, so Back never comes to it.

use image::{DynamicImage, ImageFormat};
use std::io::Cursor;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How far a search has come (`UserEvent::Lens`): the steps that take a
/// while happen on other threads, or in the engine.
pub enum Step {
    /// The picture fetched again from its address, as Lens takes it (or
    /// nothing), and where the menu was opened, in the view's pixels.
    Fetched(Option<(&'static str, Vec<u8>)>, (f32, f32)),
    /// The page's answer to where the picture is (`rect_question`).
    Placed(String),
    /// The picture as Lens takes it, or nothing to send.
    Ready(Option<(&'static str, Vec<u8>)>),
}

impl std::fmt::Debug for Step {
    // (The bytes are only counted.)
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let size = |ready: &Option<(&'static str, Vec<u8>)>| ready.as_ref().map(|(mime, bytes)| (*mime, bytes.len()));
        match self {
            Self::Fetched(ready, at) => write!(f, "Fetched({:?}, {at:?})", size(ready)),
            Self::Placed(answer) => write!(f, "Placed({answer})"),
            Self::Ready(ready) => write!(f, "Ready({:?})", size(ready)),
        }
    }
}

/// The most of a picture that is fetched or read.
pub const MOST: usize = 20 * 1024 * 1024;

/// The longest side of a picture sent to Lens: Chrome sends at most 1000
/// pixels; a little more keeps small print in a screenshot readable.
pub const SIDE: u32 = 1600;

/// Where Lens takes a picture's bytes.
pub const UPLOAD: &str = "https://lens.google.com/v3/upload";

struct Held {
    token: String,
    mime: &'static str,
    bytes: Vec<u8>,
    /// The language Lens answers in.
    lang: String,
    /// When the search began, in milliseconds since 1970 (Lens asks).
    at: u128,
}

/// The one picture held for Lens: the last one asked for.
static HELD: Mutex<Option<Held>> = Mutex::new(None);

/// Hold a picture for Lens; the address of the page that sends it. `lang`:
/// the language Lens answers in ("vi").
pub fn hold(mime: &'static str, bytes: Vec<u8>, lang: &str) -> String {
    let token = crate::wallpaper::token();
    let page = format!("skanpro://localhost/lens/{token}");
    let lang: String = lang.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(16).collect();
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    *HELD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Held { token, mime, bytes, lang, at });
    page
}

/// The page at this address (`/lens/<token>`): the one that sends the held
/// picture, once. Asked again (reloaded, or come back to some other way),
/// it is the page that sends nothing and makes way for a new tab page.
pub fn page(path: &str) -> String {
    let token = path.strip_prefix("/lens/").unwrap_or("");
    let held = {
        let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
        if held.as_ref().is_some_and(|h| !token.is_empty() && h.token == token) {
            held.take()
        } else {
            None
        }
    };
    match held {
        Some(held) => {
            crate::trace::note(&format!("lens\tsent\t{}\t{}", held.mime, held.bytes.len()));
            sending(&held)
        }
        None => {
            crate::trace::note("lens\tnothing-held");
            shell("")
        }
    }
}

fn sending(held: &Held) -> String {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(&held.bytes);
    let action = format!("{UPLOAD}?ep=ccm&amp;re=df&amp;s=4&amp;hl={}&amp;st={}", held.lang, held.at);
    let name = match held.mime {
        "image/png" => "image.png",
        "image/webp" => "image.webp",
        _ => "image.jpg",
    };
    shell(&format!(
        r#"<form id="send" method="post" enctype="multipart/form-data" action="{action}"><input type="file" name="encoded_image" hidden></form><script type="text/plain" id="picture" data-type="{}" data-name="{name}">{data}</script>"#,
        held.mime
    ))
}

/// The page around what it holds; its script (`lens.js`) does the rest.
fn shell(inside: &str) -> String {
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="color-scheme" content="light dark"><title>Google Lens</title><style>html,body{{margin:0;height:100%;background:transparent}}body{{display:grid;place-items:center}}.ring{{width:28px;height:28px;border-radius:50%;border:3px solid rgba(128,128,128,.25);border-top-color:rgba(128,128,128,.8);animation:turn .8s linear infinite}}@keyframes turn{{to{{transform:rotate(1turn)}}}}@media (prefers-reduced-motion:reduce){{.ring{{animation:none}}}}</style></head><body><div class="ring"></div>{inside}<script src="/lens.js"></script></body></html>"#
    )
}

/// The kinds of picture Lens takes as they are.
fn sendable(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes).ok()? {
        ImageFormat::Jpeg => Some("image/jpeg"),
        ImageFormat::Png => Some("image/png"),
        ImageFormat::WebP => Some("image/webp"),
        _ => None,
    }
}

/// A picture as Lens takes it: as it is when Lens knows its kind and it is
/// no bigger than `SIDE`; else made smaller and a JPEG (a PNG where it has
/// see-through parts); None when it cannot be read.
pub fn prepare(bytes: Vec<u8>) -> Option<(&'static str, Vec<u8>)> {
    if bytes.is_empty() || bytes.len() > MOST {
        return None;
    }
    let (w, h) = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format().ok()?.into_dimensions().ok()?;
    if w.max(h) <= SIDE {
        if let Some(mime) = sendable(&bytes) {
            return Some((mime, bytes));
        }
    }
    fit(image::load_from_memory(&bytes).ok()?)
}

/// A picture made no bigger than `SIDE` and written as Lens takes it.
fn fit(picture: DynamicImage) -> Option<(&'static str, Vec<u8>)> {
    let picture = if picture.width().max(picture.height()) > SIDE { picture.resize(SIDE, SIDE, image::imageops::FilterType::Triangle) } else { picture };
    let mut out = Cursor::new(Vec::new());
    if picture.color().has_alpha() {
        picture.write_to(&mut out, ImageFormat::Png).ok()?;
        Some(("image/png", out.into_inner()))
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&picture.to_rgb8()).ok()?;
        Some(("image/jpeg", out.into_inner()))
    }
}

/// The bytes of a `data:` address holding a picture.
pub fn from_data_address(address: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    let rest = address.strip_prefix("data:image/")?;
    let (head, data) = rest.split_once(',')?;
    if !head.ends_with(";base64") || data.len() > MOST / 3 * 4 + 4 {
        return None;
    }
    base64::engine::general_purpose::STANDARD.decode(data.trim()).ok()
}

/// Fetch a picture from its address again, on a thread of its own, and
/// hand what came (or nothing) to `then`. Without the person's cookies:
/// a picture that needs them is cut out of the page instead.
pub fn fetch(address: String, then: impl FnOnce(Option<Vec<u8>>) + Send + 'static) {
    let spawned = std::thread::Builder::new().name("lens".into()).spawn(move || {
        if !(address.starts_with("https://") || address.starts_with("http://")) {
            return then(None);
        }
        let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).tls_config(tls).http_status_as_error(true).build();
        let agent = ureq::Agent::new_with_config(config);
        let bytes = agent
            .get(&address)
            .header("Accept", "image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8")
            .call()
            .ok()
            .and_then(|mut answer| answer.body_mut().with_config().limit(MOST as u64).read_to_vec().ok());
        then(bytes);
    });
    if let Err(e) = spawned {
        crate::trace::note(&format!("lens-failed\tno thread: {e}"));
    }
}

/// Where the picture under the pointer is in the page, asked of the page:
/// `[left, top, width, height, devicePixelRatio]` in the page's own pixels,
/// or null. A picture, video or canvas under the point wins; else a frame
/// of another page there (a video player from another site). `x`, `y`:
/// the place of the click in the view's pixels.
pub fn rect_question(x: f32, y: f32) -> String {
    format!(
        "(function(x,y){{var d=window.devicePixelRatio||1,l=document.elementsFromPoint(x/d,y/d),f=null;\
for(var i=0;i<l.length;i++){{var e=l[i],t=e.tagName;\
if(t==='IMG'||t==='VIDEO'||t==='CANVAS'||t==='svg'||t==='PICTURE'){{var r=e.getBoundingClientRect();return [r.left,r.top,r.width,r.height,d];}}\
if(t==='IFRAME'&&!f)f=e;}}\
if(f){{var q=f.getBoundingClientRect();return [q.left,q.top,q.width,q.height,d];}}\
return null;}})({x},{y})"
    )
}

/// The part of a picture of the page (`png`, in the view's pixels) that
/// `answer` (the page's answer to `rect_question`) names, as Lens takes it;
/// the whole picture when the page named nothing; None when there is
/// nothing worth a search.
pub fn cut(png: &[u8], answer: &str) -> Option<(&'static str, Vec<u8>)> {
    let page = image::load_from_memory(png).ok()?;
    let rect: Option<Vec<f64>> = serde_json::from_str(answer).ok();
    let Some(rect) = rect else { return fit(DynamicImage::ImageRgb8(page.to_rgb8())) };
    let [left, top, width, height, ratio] = rect[..] else { return None };
    if [left, top, width, height, ratio].iter().any(|v| !v.is_finite()) || ratio <= 0.0 {
        return None;
    }
    let (pw, ph) = (f64::from(page.width()), f64::from(page.height()));
    // Only what shows: the part inside the view.
    let x0 = (left * ratio).max(0.0).min(pw);
    let y0 = (top * ratio).max(0.0).min(ph);
    let x1 = ((left + width) * ratio).max(0.0).min(pw);
    let y1 = ((top + height) * ratio).max(0.0).min(ph);
    let (w, h) = ((x1 - x0).floor() as u32, (y1 - y0).floor() as u32);
    // Too small to be worth a search.
    if w < 16 || h < 16 {
        return None;
    }
    fit(DynamicImage::ImageRgb8(page.crop_imm(x0 as u32, y0 as u32, w, h).to_rgb8()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]));
        let mut out = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(picture).write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn size(bytes: &[u8]) -> (u32, u32) {
        let picture = image::load_from_memory(bytes).unwrap();
        (picture.width(), picture.height())
    }

    /// One test at a time holds a picture: there is one place for it.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

    #[test]
    fn a_held_picture_is_sent_by_its_own_page_once() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let page = hold("image/png", vec![1, 2, 3], "vi\"><script>");
        let token = page.strip_prefix("skanpro://localhost/lens/").unwrap();
        assert_eq!(token.len(), 32);
        // Someone else's address gets the page that sends nothing.
        let other = super::page("/lens/someone-elses");
        assert!(!other.contains("encoded_image") && other.contains("/lens.js"));
        let sending = super::page(&format!("/lens/{token}"));
        assert!(sending.contains(r#"action="https://lens.google.com/v3/upload?ep=ccm&amp;re=df&amp;s=4&amp;hl=viscript&amp;st="#), "{sending}");
        assert!(sending.contains(r#"name="encoded_image""#));
        assert!(sending.contains(r#"data-type="image/png" data-name="image.png">AQID</script>"#), "{sending}");
        // Once only.
        assert!(!super::page(&format!("/lens/{token}")).contains("encoded_image"));
        assert!(!super::page("/lens/").contains("encoded_image"));
    }

    /// The page as the app serves it, with its policy, and the picture it
    /// sends: written to target/lens/ for tools/dev/pages-e2e to try in a
    /// real engine.
    #[test]
    fn the_sending_page_is_written_out_for_the_pages_test() {
        let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let picture = png(64, 48);
        let address = hold("image/png", picture.clone(), "vi");
        let request = wry::http::Request::builder().uri(address).body(Vec::new()).unwrap();
        let response = crate::pages::respond(&request);
        assert_eq!(response.status(), wry::http::StatusCode::OK);
        assert!(std::str::from_utf8(response.body()).unwrap().contains("encoded_image"));
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/lens");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sending.html"), response.body()).unwrap();
        std::fs::write(dir.join("policy.txt"), response.headers()["Content-Security-Policy"].as_bytes()).unwrap();
        std::fs::write(dir.join("picture.png"), &picture).unwrap();
        // And what the same address is asked again: the page that sends nothing.
        std::fs::write(dir.join("nothing.html"), super::page(&format!("/lens/{}", "0".repeat(32)))).unwrap();
    }

    #[test]
    fn pictures_go_as_they_are_or_smaller() {
        let p = png(40, 30);
        assert_eq!(prepare(p.clone()), Some(("image/png", p)));
        // A BMP is written as Lens takes it.
        let mut bmp = Cursor::new(Vec::new());
        DynamicImage::ImageRgb8(image::RgbImage::new(3, 3)).write_to(&mut bmp, ImageFormat::Bmp).unwrap();
        assert_eq!(prepare(bmp.into_inner()).map(|(mime, _)| mime), Some("image/jpeg"));
        // See-through parts stay so.
        let mut ico = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(image::RgbaImage::new(16, 16)).write_to(&mut ico, ImageFormat::Ico).unwrap();
        assert_eq!(prepare(ico.into_inner()).map(|(mime, _)| mime), Some("image/png"));
        // A big one is made smaller, its shape kept.
        let (mime, bytes) = prepare(png(3200, 1000)).unwrap();
        assert_eq!((mime, size(&bytes)), ("image/jpeg", (SIDE, 500)));
        // Not a picture, or nothing.
        assert_eq!(prepare(b"<svg/>".to_vec()), None);
        assert_eq!(prepare(Vec::new()), None);
    }

    #[test]
    fn data_addresses_give_their_bytes() {
        assert_eq!(from_data_address("data:image/png;base64,AQID"), Some(vec![1, 2, 3]));
        assert_eq!(from_data_address("data:text/plain;base64,AQID"), None);
        assert_eq!(from_data_address("data:image/svg+xml,<svg/>"), None);
    }

    #[test]
    fn the_part_under_the_pointer_is_cut_out_of_the_page() {
        let page = png(400, 300);
        // A video at 10,20 of 100x50 page pixels, on a screen at 150 %.
        let (mime, jpeg) = cut(&page, "[10,20,100,50,1.5]").unwrap();
        assert_eq!((mime, size(&jpeg)), ("image/jpeg", (150, 75)));
        // Partly out of the view: only what shows.
        let (_, jpeg) = cut(&page, "[300,250,200,200,1]").unwrap();
        assert_eq!(size(&jpeg), (100, 50));
        // Nothing named: the whole view.
        let (_, jpeg) = cut(&page, "null").unwrap();
        assert_eq!(size(&jpeg), (400, 300));
        // Too small, nonsense, or no picture of the page.
        assert_eq!(cut(&page, "[0,0,5,5,1]"), None);
        assert_eq!(cut(&page, "[0,0,100,100,0]"), None);
        assert_eq!(cut(&[], "null"), None);
        assert!(rect_question(150.0, 75.5).ends_with("(150,75.5)"));
    }
}
