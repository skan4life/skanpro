//! "Search image with Google Lens" from a page's right-click menu (D-089).
//!
//! Google asks browsers to send Lens the picture itself, not its address
//! (it had Firefox drop the address way in 2026, Mozilla bug 2056669). So
//! the picture is got here: fetched again from its address, taken from a
//! `data:` address, or cut out of what the page shows when neither works
//! (a video's frame, a picture drawn on a canvas). It is made no bigger
//! than Lens looks at, as Chrome does, and the browser itself posts it to
//! Lens as a form, in a new tab, the way Chrome's own menu sends it (D-091):
//! no page of anybody's sends it, so Lens hears from no page's origin, the
//! picture is held nowhere, and the tab's history starts at Lens's answer.

use image::{DynamicImage, ImageFormat};
use std::io::Cursor;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How far a search has come (`UserEvent::Lens`): the steps that take a
/// while happen on other threads, or in the engine.
pub enum Step {
    /// The picture fetched again from its address, as Lens takes it (or
    /// nothing), and where the menu was opened, in the view's pixels.
    Fetched(Option<(&'static str, Vec<u8>)>, (f32, f32)),
    /// The page's answer to where the picture is (`rect_question`), and
    /// whether the picture may still be fetched from the address the page
    /// names in it (not when the engine's address failed already).
    Placed(String, bool),
    /// The picture fetched from the address the page named, or nothing,
    /// and the page's answer, to cut it out of the page instead.
    FetchedNamed(Option<(&'static str, Vec<u8>)>, String),
    /// The picture as Lens takes it, or nothing to send.
    Ready(Option<(&'static str, Vec<u8>)>),
}

impl std::fmt::Debug for Step {
    // (The bytes are only counted.)
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let size = |ready: &Option<(&'static str, Vec<u8>)>| ready.as_ref().map(|(mime, bytes)| (*mime, bytes.len()));
        match self {
            Self::Fetched(ready, at) => write!(f, "Fetched({:?}, {at:?})", size(ready)),
            Self::Placed(answer, fetch) => write!(f, "Placed({answer}, {fetch})"),
            Self::FetchedNamed(ready, _) => write!(f, "FetchedNamed({:?})", size(ready)),
            Self::Ready(ready) => write!(f, "Ready({:?})", size(ready)),
        }
    }
}

/// The most of a picture that is fetched or read.
pub const MOST: usize = 20 * 1024 * 1024;
/// The longest address of a picture that a page's answer may name.
const MOST_ADDRESS: usize = 8 * 1024;

/// The longest side of a picture sent to Lens: Chrome sends at most 1000
/// pixels; a little more keeps small print in a screenshot readable.
pub const SIDE: u32 = 1600;

/// Where Lens takes a picture's bytes.
pub const UPLOAD: &str = "https://lens.google.com/v3/upload";

/// The request that sends a picture to Lens: posted by the browser
/// itself, in a new tab.
pub struct Upload {
    pub url: String,
    pub post: crate::web::Post,
}

/// The request that sends a picture (as `prepare` made it) to Lens: the
/// picture as the one part of a form, as Lens's own upload form sends it,
/// and in the address the language the answer is wanted in, when the
/// search began, and how big the answer will be shown (`view`, the page's
/// size in pixels), as Chrome tells Lens. Nothing names Chrome or any other
/// browser's menu: SKANPro has no word with Google about that.
pub fn upload(mime: &'static str, bytes: &[u8], lang: &str, view: (u32, u32)) -> Upload {
    let lang: String = lang.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(16).collect();
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let url = format!("{UPLOAD}?hl={lang}&st={at}&vpw={}&vph={}", view.0, view.1);
    let name = match mime {
        "image/png" => "image.png",
        "image/webp" => "image.webp",
        _ => "image.jpg",
    };
    // 128 bits no picture is likely to hold.
    let boundary = format!("----SKANProLens{}", crate::wallpaper::token());
    let mut body = Vec::with_capacity(bytes.len() + 256);
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"encoded_image\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n").as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Upload { url, post: crate::web::Post { content_type: format!("multipart/form-data; boundary={boundary}"), body } }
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
/// with a picture's address after them, or null. A picture, video or canvas
/// under the point wins; else a frame of another page there (a video player
/// from another site). `x`, `y`: the place of the click in the view's
/// pixels. (The engine does not always say a picture's address with its
/// menu: runtime 158 said none for a plain `<img>` in a link, run 43.)
pub fn rect_question(x: f32, y: f32) -> String {
    format!(
        "(function(x,y){{var d=window.devicePixelRatio||1,l=document.elementsFromPoint(x/d,y/d),f=null;\
for(var i=0;i<l.length;i++){{var e=l[i],t=e.tagName;\
if(t==='IMG'||t==='VIDEO'||t==='CANVAS'||t==='svg'||t==='PICTURE'){{var r=e.getBoundingClientRect(),a=[r.left,r.top,r.width,r.height,d];if(t==='IMG')a.push(String(e.currentSrc||e.src||''));return a;}}\
if(t==='IFRAME'&&!f)f=e;}}\
if(f){{var q=f.getBoundingClientRect();return [q.left,q.top,q.width,q.height,d];}}\
return null;}})({x},{y})"
    )
}

/// The address of the picture the page's answer (`rect_question`) names:
/// a web address, not too long; nothing for any other.
pub fn named_address(answer: &str) -> Option<String> {
    let serde_json::Value::Array(items) = serde_json::from_str(answer).ok()? else { return None };
    let address = items.get(5)?.as_str()?;
    (address.len() <= MOST_ADDRESS && (address.starts_with("https://") || address.starts_with("http://"))).then(|| address.to_string())
}

/// The part of a picture of the page (`png`, in the view's pixels) that
/// `answer` (the page's answer to `rect_question`) names, as Lens takes it;
/// the whole picture when the page named nothing; None when there is
/// nothing worth a search.
pub fn cut(png: &[u8], answer: &str) -> Option<(&'static str, Vec<u8>)> {
    let page = image::load_from_memory(png).ok()?;
    let Some(serde_json::Value::Array(items)) = serde_json::from_str(answer).ok() else { return fit(DynamicImage::ImageRgb8(page.to_rgb8())) };
    // (A picture's address may follow the five numbers.)
    let rect: Vec<f64> = items.iter().take(5).map(serde_json::Value::as_f64).collect::<Option<_>>()?;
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

    /// The form as Lens's own upload form sends it: the picture as its one
    /// part, named and typed, between boundaries no picture holds; the
    /// language made safe for an address.
    #[test]
    fn the_picture_goes_as_the_one_part_of_a_form() {
        let picture = png(64, 48);
        let sent = upload("image/png", &picture, "vi\"&x=<script>", (1000, 700));
        let query = sent.url.strip_prefix("https://lens.google.com/v3/upload?").unwrap();
        let pairs: Vec<(&str, &str)> = query.split('&').map(|pair| pair.split_once('=').unwrap()).collect();
        assert_eq!(pairs.iter().map(|(k, _)| *k).collect::<Vec<_>>(), ["hl", "st", "vpw", "vph"]);
        assert_eq!(pairs[0].1, "vixscript");
        assert!(pairs[1].1.len() >= 12 && pairs[1].1.bytes().all(|b| b.is_ascii_digit()));
        assert_eq!((pairs[2].1, pairs[3].1), ("1000", "700"));
        // Nothing that names another browser's menu.
        assert!(!sent.url.contains("ep=") && !sent.url.contains("re=") && !sent.url.contains("s=4"));
        let boundary = sent.post.content_type.strip_prefix("multipart/form-data; boundary=").unwrap();
        assert!(boundary.len() > 40 && boundary.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        let body = &sent.post.body;
        let head = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"encoded_image\"; filename=\"image.png\"\r\nContent-Type: image/png\r\n\r\n");
        let tail = format!("\r\n--{boundary}--\r\n");
        assert!(body.starts_with(head.as_bytes()) && body.ends_with(tail.as_bytes()));
        assert_eq!(&body[head.len()..body.len() - tail.len()], &picture[..]);
        // A new boundary every time.
        assert_ne!(upload("image/jpeg", &[1, 2, 3], "vi", (1, 1)).post.content_type, sent.post.content_type);
        let jpeg = upload("image/jpeg", &[1, 2, 3], "en", (1, 1)).post.body;
        let named = b"filename=\"image.jpg\"\r\nContent-Type: image/jpeg";
        assert!(jpeg.windows(named.len()).any(|w| w == named));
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
        // A picture's address after the numbers changes nothing of the cut.
        let (_, jpeg) = cut(&page, r#"[10,20,100,50,1.5,"https://site.example/a.jpg"]"#).unwrap();
        assert_eq!(size(&jpeg), (150, 75));
        assert_eq!(cut(&page, r#"[10,20,"x",50,1.5]"#), None);
    }

    #[test]
    fn a_picture_named_by_the_page_is_fetched_only_from_a_web_address() {
        assert_eq!(named_address(r#"[1,2,3,4,1,"https://site.example/a.jpg"]"#).as_deref(), Some("https://site.example/a.jpg"));
        assert_eq!(named_address(r#"[1,2,3,4,1,"http://site.example/a.jpg"]"#).as_deref(), Some("http://site.example/a.jpg"));
        // Not a web address, none, nothing named, or far too long.
        assert_eq!(named_address(r#"[1,2,3,4,1,"blob:https://site.example/1"]"#), None);
        assert_eq!(named_address(r#"[1,2,3,4,1,"file:///C:/a.jpg"]"#), None);
        assert_eq!(named_address(r#"[1,2,3,4,1,""]"#), None);
        assert_eq!(named_address("[1,2,3,4,1]"), None);
        assert_eq!(named_address("null"), None);
        assert_eq!(named_address(&format!(r#"[1,2,3,4,1,"https://site.example/{}"]"#, "a".repeat(9000))), None);
    }
}
