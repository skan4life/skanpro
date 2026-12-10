//! The feedback corner (D-190): what a person writes, and the pictures they
//! add, go to SKANPro's relay (`tools/feedback/worker.js`, on the owner's
//! Cloudflare), which makes each an issue of a private GitHub repository.
//!
//! Nothing secret is in here, nor can be: the program and its source are
//! public. The relay holds the GitHub token; this only posts a form to it.
//! What is sent is what the page shows: the words, the pictures the person
//! added (made again here, so a photo's hidden details such as where it was
//! taken never leave), and, if the box is ticked, one line naming SKANPro's
//! version, the system and the engine.

use base64::Engine as _;
use image::{DynamicImage, GenericImageView, ImageFormat};
use std::io::Cursor;
use std::time::Duration;

/// Where feedback goes.
pub const RELAY: &str = "https://feedback.skanmine.com/v1/feedback";
/// Characters of the message, and of the way to reach the person. The
/// relay takes no more.
pub const MOST_TEXT: usize = 5000;
pub const MOST_CONTACT: usize = 200;
pub const MOST_PICTURES: usize = 4;
/// One picture as sent, at most (the relay's limit).
pub const MOST_PICTURE: usize = 2 * 1024 * 1024;
/// A file the person picks, at most, before it is made smaller.
pub const MOST_SOURCE: usize = 16 * 1024 * 1024;
/// The longest side a picture keeps: a full-HD or 1440p screen's capture
/// stays pixel for pixel.
const SIDE: u32 = 2560;
/// The small picture the page shows of each.
const THUMB: u32 = 240;
/// Why sending failed, as the page says it (`feedback.failed.<why>`): the
/// page test checks each has words.
#[cfg(test)]
pub const FAILURES: [&str; 5] = ["busy", "too_big", "refused", "server", "offline"];
/// Why a picture was not taken (`feedback.refused.<why>`).
#[cfg(test)]
pub const REFUSALS: [&str; 3] = ["unreadable", "too_big", "full"];

/// A picture ready to go: PNG or JPEG, at most `MOST_PICTURE` bytes.
#[derive(Clone, Debug)]
pub struct Picture {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// A small JPEG of it, as a data: address, for the page.
    pub thumb: String,
}

/// Why a picture could not be taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureError {
    /// Not a picture this can read (PNG, JPEG, WebP, GIF, BMP).
    Unreadable,
    /// Bigger than `MOST_SOURCE`.
    TooBig,
}

impl PictureError {
    pub fn key(self) -> &'static str {
        match self {
            PictureError::Unreadable => "unreadable",
            PictureError::TooBig => "too_big",
        }
    }
}

/// Makes a picture ready to send: read whatever it is, no side longer than
/// `SIDE`, written again as PNG when that is small enough (screenshots stay
/// sharp) and as JPEG otherwise (photos). Slow for big pictures: call it
/// away from the main thread.
pub fn fit(source: &[u8]) -> Result<Picture, PictureError> {
    if source.len() > MOST_SOURCE {
        return Err(PictureError::TooBig);
    }
    let format = image::guess_format(source).map_err(|_| PictureError::Unreadable)?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif | ImageFormat::Bmp) {
        return Err(PictureError::Unreadable);
    }
    let picture = image::load_from_memory_with_format(source, format).map_err(|_| PictureError::Unreadable)?;
    let mut picture = shrink(picture, SIDE);
    // A photo stays a photo; anything else tries PNG first.
    let photo = format == ImageFormat::Jpeg;
    loop {
        if !photo {
            if let Some(png) = encode(&picture, ImageFormat::Png) {
                if png.len() <= MOST_PICTURE {
                    return Ok(ready(&picture, "image/png", png));
                }
            }
        }
        if let Some(jpeg) = encode(&picture, ImageFormat::Jpeg) {
            if jpeg.len() <= MOST_PICTURE {
                return Ok(ready(&picture, "image/jpeg", jpeg));
            }
        }
        // Still too big (a huge, noisy photo): a little smaller each time.
        let (w, h) = picture.dimensions();
        if w.max(h) <= 320 {
            return Err(PictureError::TooBig);
        }
        picture = shrink(picture, w.max(h) * 4 / 5);
    }
}

fn shrink(picture: DynamicImage, side: u32) -> DynamicImage {
    let (w, h) = picture.dimensions();
    if w.max(h) <= side {
        return picture;
    }
    picture.resize(side, side, image::imageops::FilterType::CatmullRom)
}

fn encode(picture: &DynamicImage, format: ImageFormat) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    match format {
        ImageFormat::Jpeg => image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90).encode_image(&picture.to_rgb8()).ok()?,
        _ => {
            // No alpha where there is none: a smaller file.
            let picture = if picture.color().has_alpha() { picture.clone() } else { DynamicImage::ImageRgb8(picture.to_rgb8()) };
            picture.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).ok()?
        }
    }
    Some(out)
}

fn ready(picture: &DynamicImage, mime: &'static str, bytes: Vec<u8>) -> Picture {
    let (width, height) = picture.dimensions();
    let small = picture.thumbnail(THUMB, THUMB);
    let thumb = encode(&small, ImageFormat::Jpeg).map(|jpeg| format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(jpeg))).unwrap_or_default();
    Picture { mime, bytes, width, height, thumb }
}

/// The line about this computer that may go with the feedback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct System {
    pub app: String,
    pub os: String,
    pub engine: String,
    pub lang: String,
}

impl System {
    pub fn here(engine: Option<String>, lang: &str) -> Self {
        Self { app: env!("CARGO_PKG_VERSION").to_string(), os: os_name(), engine: engine.map(|v| format!("WebView {v}")).unwrap_or_default(), lang: lang.to_string() }
    }

    /// As the page shows it, and as the issue will say it.
    pub fn line(&self) -> String {
        [format!("SKANPro {}", self.app), self.os.clone(), self.engine.clone(), self.lang.clone()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}

/// The system's name and version, in a few words.
#[cfg(windows)]
pub fn os_name() -> String {
    use windows::core::w;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
    let key = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let text = |name: windows::core::PCWSTR| -> Option<String> {
        let mut buffer = [0u16; 64];
        let mut size = (buffer.len() * 2) as u32;
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size)).ok().ok()? };
        let len = (size as usize / 2).saturating_sub(1).min(buffer.len());
        Some(String::from_utf16_lossy(&buffer[..len]))
    };
    let number = |name: windows::core::PCWSTR| -> Option<u32> {
        let mut value = 0u32;
        let mut size = 4u32;
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_DWORD, None, Some((&mut value as *mut u32).cast()), Some(&mut size)).ok().ok()? };
        Some(value)
    };
    let build: u32 = text(w!("CurrentBuild")).and_then(|b| b.trim().parse().ok()).unwrap_or(0);
    // Windows 11 still says "Windows 10" in ProductName; its builds say it.
    // A server's ProductName is right ("Windows Server 2025 Datacenter").
    let product = text(w!("ProductName")).unwrap_or_default();
    let name = if product.contains("Server") {
        product.as_str()
    } else if build >= 22000 {
        "Windows 11"
    } else {
        "Windows 10"
    };
    let release = text(w!("DisplayVersion")).unwrap_or_default();
    let patch = number(w!("UBR")).map(|n| format!(".{n}")).unwrap_or_default();
    format!("{name} {release} ({build}{patch})").replace("  ", " ")
}

#[cfg(not(windows))]
pub fn os_name() -> String {
    match std::env::consts::OS {
        "macos" => "macOS".to_string(),
        "linux" => "Linux".to_string(),
        other => other.to_string(),
    }
}

/// What the person sends.
pub struct Feedback<'a> {
    pub message: &'a str,
    pub contact: &'a str,
    pub system: Option<&'a System>,
    pub pictures: &'a [&'a Picture],
}

/// The form the relay reads: `meta` (JSON) and an `image` part for each
/// picture, as a data: address. Returns its content type and its bytes.
pub fn form(feedback: &Feedback, boundary_seed: u64) -> (String, Vec<u8>) {
    let message: String = feedback.message.chars().take(MOST_TEXT).collect();
    let contact: String = feedback.contact.chars().filter(|c| *c != '\n' && *c != '\r').take(MOST_CONTACT).collect();
    let system = feedback.system.map(|s| serde_json::json!({ "app": s.app, "os": s.os, "engine": s.engine, "lang": s.lang }));
    let meta = serde_json::json!({ "v": 1, "message": message.trim(), "contact": contact.trim(), "system": system }).to_string();
    let images: Vec<String> = feedback.pictures.iter().map(|p| format!("data:{};base64,{}", p.mime, base64::engine::general_purpose::STANDARD.encode(&p.bytes))).collect();
    // A boundary that none of the parts holds. The meta part is JSON, the
    // pictures base64, so a few hex digits after dashes never come up, but
    // look anyway.
    let mut seed = boundary_seed;
    let boundary = loop {
        let boundary = format!("----skanpro-feedback-{seed:016x}");
        if !meta.contains(&boundary) {
            break boundary;
        }
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    };
    let mut body = Vec::with_capacity(meta.len() + images.iter().map(String::len).sum::<usize>() + 512);
    let mut part = |name: &str, content_type: &str, value: &str| {
        body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\nContent-Type: {content_type}\r\n\r\n").as_bytes());
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    };
    part("meta", "application/json; charset=utf-8", &meta);
    for image in &images {
        part("image", "text/plain; charset=us-ascii", image);
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// What the threads of the corner hand back to the window.
#[derive(Debug)]
pub enum News {
    /// A picture of the page that was in front when the corner was opened,
    /// made ready, and that page's site; None when the engine gave none.
    Shot(Option<Picture>, String),
    /// A picture the person added, made ready, or why it could not be.
    Added(Result<Picture, PictureError>),
    /// The form went, or did not.
    Sent(Sent),
}

/// How sending went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    /// It reached the relay. `queued`: the relay keeps it until GitHub
    /// takes it.
    Done { queued: bool },
    /// It did not; the words the page shows say why (`feedback.failed.*`).
    Failed(&'static str),
}

/// Posts the form to the relay and says how it went. Blocks: call it on a
/// thread of its own.
pub fn send(to: &str, content_type: &str, body: Vec<u8>) -> Sent {
    let answer = crate::update::agent(Duration::from_secs(90)).post(to).header("Content-Type", content_type).header("X-SKANPro", "feedback").send(&body[..]);
    match answer {
        Ok(mut answer) => {
            let text = answer.body_mut().with_config().limit(16 * 1024).read_to_string().unwrap_or_default();
            let said: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
            if said.get("ok").and_then(serde_json::Value::as_bool) == Some(true) {
                Sent::Done { queued: said.get("queued").and_then(serde_json::Value::as_bool).unwrap_or(false) }
            } else {
                Sent::Failed("server")
            }
        }
        Err(ureq::Error::StatusCode(429)) => Sent::Failed("busy"),
        Err(ureq::Error::StatusCode(413)) => Sent::Failed("too_big"),
        Err(ureq::Error::StatusCode(400 | 415)) => Sent::Failed("refused"),
        Err(ureq::Error::StatusCode(_)) => Sent::Failed("server"),
        Err(_) => Sent::Failed("offline"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage, Rgba, RgbaImage};

    fn png(w: u32, h: u32) -> Vec<u8> {
        let picture = RgbImage::from_fn(w, h, |x, y| Rgb([(x % 7 * 30) as u8, (y % 5 * 40) as u8, 120]));
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(picture).write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
        out
    }

    /// Noise, which PNG cannot squeeze: a photo-like picture.
    fn noisy_jpeg(w: u32, h: u32) -> Vec<u8> {
        let mut seed = 7u32;
        let picture = RgbImage::from_fn(w, h, |_, _| {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            Rgb([(seed >> 16) as u8, (seed >> 8) as u8, seed as u8])
        });
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95).encode_image(&picture).unwrap();
        out
    }

    #[test]
    fn a_screenshot_stays_a_sharp_png() {
        let fitted = fit(&png(1920, 1080)).unwrap();
        assert_eq!((fitted.mime, fitted.width, fitted.height), ("image/png", 1920, 1080));
        assert!(fitted.bytes.starts_with(b"\x89PNG"));
        assert!(fitted.thumb.starts_with("data:image/jpeg;base64,"));
    }

    #[test]
    fn a_big_picture_is_made_smaller() {
        let fitted = fit(&png(5120, 2880)).unwrap();
        assert_eq!((fitted.width, fitted.height), (2560, 1440));
    }

    #[test]
    fn a_photo_stays_a_jpeg_under_the_limit_and_loses_its_hidden_details() {
        let plain = noisy_jpeg(3000, 2000);
        // An EXIF block after the start, as a camera writes it, holding
        // where the photo was taken.
        let said = b"GPS 48.1374 N 11.5755 E";
        let mut tiff = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\0\0\0\0\0".to_vec();
        tiff.extend_from_slice(said);
        let mut source = plain[..2].to_vec();
        source.extend_from_slice(&[0xFF, 0xE1]);
        source.extend_from_slice(&((tiff.len() + 2) as u16).to_be_bytes());
        source.extend_from_slice(&tiff);
        source.extend_from_slice(&plain[2..]);
        let fitted = fit(&source).unwrap();
        assert_eq!(fitted.mime, "image/jpeg");
        assert!(fitted.bytes.len() <= MOST_PICTURE, "{}", fitted.bytes.len());
        assert!(fitted.width <= SIDE && fitted.height <= SIDE);
        let holds = |bytes: &[u8], what: &[u8]| bytes.windows(what.len()).any(|w| w == what);
        assert!(holds(&source, said));
        assert!(!holds(&fitted.bytes, said) && !holds(&fitted.bytes, b"Exif"), "the photo's hidden details went along");
    }

    #[test]
    fn a_transparent_picture_keeps_its_alpha() {
        let picture = RgbaImage::from_fn(64, 64, |x, _| Rgba([255, 0, 0, (x * 4) as u8]));
        let mut source = Vec::new();
        DynamicImage::ImageRgba8(picture).write_to(&mut Cursor::new(&mut source), ImageFormat::Png).unwrap();
        let fitted = fit(&source).unwrap();
        assert_eq!(fitted.mime, "image/png");
        assert!(image::load_from_memory(&fitted.bytes).unwrap().color().has_alpha());
    }

    #[test]
    fn what_is_not_a_picture_is_refused() {
        assert_eq!(fit(b"hello, not a picture").unwrap_err(), PictureError::Unreadable);
        assert_eq!(fit(&vec![0u8; MOST_SOURCE + 1]).unwrap_err(), PictureError::TooBig);
        // A PNG's start and then nothing.
        assert_eq!(fit(&png(10, 10)[..20]).unwrap_err(), PictureError::Unreadable);
    }

    #[test]
    fn the_system_line_leaves_out_what_is_not_known() {
        let system = System { app: "0.4.8".into(), os: "Windows 11 24H2 (26100.2605)".into(), engine: String::new(), lang: "vi".into() };
        assert_eq!(system.line(), "SKANPro 0.4.8 · Windows 11 24H2 (26100.2605) · vi");
        assert!(!System::here(None, "vi").os.is_empty());
    }

    fn sample() -> (String, Vec<u8>) {
        let a = fit(&png(40, 30)).unwrap();
        let b = fit(&noisy_jpeg(40, 30)).unwrap();
        let system = System { app: "0.4.8".into(), os: "Windows 11 24H2 (26100.2605)".into(), engine: "WebView 143.0.3650.80".into(), lang: "vi".into() };
        let feedback = Feedback { message: "  Sample: the dock stops bouncing ✓ \"quoted\"\n", contact: "someone@example.com\r\n", system: Some(&system), pictures: &[&a, &b] };
        form(&feedback, 0x5eed)
    }

    #[test]
    fn the_form_is_what_the_relay_reads() {
        let (content_type, body) = sample();
        let boundary = content_type.strip_prefix("multipart/form-data; boundary=").unwrap();
        let text = String::from_utf8(body.clone()).unwrap();
        assert!(text.starts_with(&format!("--{boundary}\r\n")));
        assert!(text.ends_with(&format!("--{boundary}--\r\n")));
        assert_eq!(text.matches(&format!("--{boundary}\r\n")).count(), 3);
        assert_eq!(text.matches("name=\"image\"").count(), 2);
        let meta_start = text.find("\r\n\r\n").unwrap() + 4;
        let meta: serde_json::Value = serde_json::from_str(&text[meta_start..text[meta_start..].find("\r\n").unwrap() + meta_start]).unwrap();
        assert_eq!(meta["v"], 1);
        assert_eq!(meta["message"], "Sample: the dock stops bouncing ✓ \"quoted\"");
        assert_eq!(meta["contact"], "someone@example.com");
        assert_eq!(meta["system"]["lang"], "vi");
        assert!(text.contains("data:image/png;base64,iVBOR"));
        assert!(text.contains("data:image/jpeg;base64,/9j/"));
        // The relay's own tests read this very form (tools/feedback/test.mjs).
        let sample = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/feedback/sample.form");
        if std::fs::read(&sample).ok().as_deref() != Some(&body[..]) {
            std::fs::write(&sample, &body).unwrap();
        }
    }

    #[test]
    fn without_the_box_ticked_nothing_about_the_computer_goes() {
        let feedback = Feedback { message: "hi", contact: "", system: None, pictures: &[] };
        let (_, body) = form(&feedback, 1);
        let text = String::from_utf8(body).unwrap();
        assert!(text.contains("\"system\":null"));
        assert!(!text.contains("SKANPro 0"));
        assert!(!text.contains("name=\"image\""));
    }

    #[test]
    fn too_much_is_cut_before_it_goes() {
        let long = "x".repeat(MOST_TEXT + 50);
        let feedback = Feedback { message: &long, contact: &"y".repeat(500), system: None, pictures: &[] };
        let (_, body) = form(&feedback, 2);
        let text = String::from_utf8(body).unwrap();
        assert!(text.contains(&"x".repeat(MOST_TEXT)));
        assert!(!text.contains(&"x".repeat(MOST_TEXT + 1)));
        assert!(!text.contains(&"y".repeat(MOST_CONTACT + 1)));
    }
}
