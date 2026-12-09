//! A theme from the Chrome Web Store (D-082): a package whose manifest has
//! `theme` and nothing to run. SKANPro takes what it draws: colours for the
//! top bar, the dock and the new tab page, and the new tab page's picture,
//! placed as Chrome's new tab page places it (at its own size, against the
//! side the theme names, repeated if it says so). The engine never sees a
//! theme.
//!
//! Colours a theme leaves out come from its pictures where it has them
//! (the average colour of its frame or toolbar picture, as Chrome works
//! them out), then from its tint for the frame, then from Chrome's light
//! theme.

use super::manifest::{inside, lenient_json};
use serde_json::{Map, Value};
use skanpro_core::settings::{Placement, StoreTheme};
use std::path::Path;

/// Chrome's light colours, for a theme that says nothing of these.
const DEFAULT_FRAME: [u8; 3] = [0xDE, 0xE1, 0xE6];
const DEFAULT_TOOLBAR: [u8; 3] = [0xFF, 0xFF, 0xFF];
/// The new tab page's picture is drawn by the page itself (a web view
/// decodes it, as Chrome's page does): any picture a page can show, up to
/// this size.
pub const MOST_PICTURE: u64 = 16 * 1024 * 1024;
/// Pictures looked at for a colour: no bigger than this many pixels a side.
const MOST_SIDE: u32 = 8192;
/// Of the frame's picture, the top band shows behind Chrome's tabs.
const FRAME_BAND: u32 = 120;

/// What a theme package gives.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeFound {
    /// Colours and the picture's placement; the caller fills in the id,
    /// name and version.
    pub theme: StoreTheme,
    /// The new tab page's picture, a path inside the package's folder.
    pub picture: Option<String>,
    /// A small square PNG to show when the person is asked: the middle of
    /// the picture, or the theme's two colours.
    pub preview: Vec<u8>,
}

/// The preview's side, in pixels.
const PREVIEW: u32 = 64;

/// Reads the theme of the package unpacked in `dir`; None if it is not a
/// theme.
pub fn read(dir: &Path) -> Result<Option<ThemeFound>, String> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).map_err(|_| "the extension has no manifest.json".to_string())?;
    let manifest = lenient_json(&text)?;
    let Some(Value::Object(theme)) = manifest.get("theme") else { return Ok(None) };
    Ok(Some(from_json(dir, theme)))
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// A colour as a theme gives it: `[r, g, b]` or `[r, g, b, alpha]` (alpha
/// 0 or 1, or 0.0 to 1.0); one that is see-through is laid on white, and
/// one that is not there at all is none.
fn colour(value: Option<&Value>) -> Option<[u8; 3]> {
    let list = value?.as_array()?;
    if !(3..=4).contains(&list.len()) {
        return None;
    }
    let mut rgb = [0u8; 3];
    for (slot, v) in rgb.iter_mut().zip(list) {
        *slot = u8::try_from(v.as_i64()?).ok()?;
    }
    let alpha = match list.get(3) {
        None => 1.0,
        Some(v) => v.as_f64().filter(|a| (0.0..=1.0).contains(a))?,
    };
    if alpha == 0.0 {
        return None;
    }
    Some(rgb.map(|c| (f64::from(c) * alpha + 255.0 * (1.0 - alpha)).round() as u8))
}

/// A picture as a theme names it: a path, or paths by scale
/// (`{"100_percent": ..., "200_percent": ...}`); the one for screens at
/// 100 % first. With it, how much bigger than its drawn size it is.
fn picture_path(value: Option<&Value>) -> Option<(String, u8)> {
    match value? {
        Value::String(path) => Some((inside(path)?, 1)),
        Value::Object(scales) => {
            let at = |key: &str| scales.get(key).and_then(Value::as_str).and_then(inside);
            at("100_percent").map(|p| (p, 1)).or_else(|| at("200_percent").map(|p| (p, 2)))
        }
        _ => None,
    }
}

/// A picture in the package, decoded, if it is one and not too big.
fn decode(dir: &Path, path: &str) -> Option<image::DynamicImage> {
    let bytes = std::fs::read(dir.join(path)).ok().filter(|b| b.len() as u64 <= MOST_PICTURE)?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MOST_SIDE);
    limits.max_image_height = Some(MOST_SIDE);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

/// The preview: the middle of the picture, else the toolbar's colour over
/// the frame's.
fn preview(dir: &Path, picture: Option<&str>, toolbar: [u8; 3], frame: [u8; 3]) -> Vec<u8> {
    let square = picture.and_then(|path| decode(dir, path)).map(|p| p.resize_to_fill(PREVIEW, PREVIEW, image::imageops::FilterType::Triangle).to_rgba8()).unwrap_or_else(|| {
        image::RgbaImage::from_fn(PREVIEW, PREVIEW, |_, y| {
            let [r, g, b] = if y < PREVIEW * 3 / 5 { toolbar } else { frame };
            image::Rgba([r, g, b, 255])
        })
    });
    let mut out = std::io::Cursor::new(Vec::new());
    let _ = square.write_to(&mut out, image::ImageFormat::Png);
    out.into_inner()
}

/// The average colour of a picture in the package (of its top `band`
/// rows, at the picture's scale, if given); None if it cannot be read or
/// is all see-through.
fn average(dir: &Path, path: &str, scale: u8, band: Option<u32>) -> Option<[u8; 3]> {
    let mut picture = decode(dir, path)?;
    if let Some(band) = band {
        let rows = (band * u32::from(scale)).min(picture.height());
        picture = picture.crop_imm(0, 0, picture.width(), rows);
    }
    let small = picture.thumbnail(64, 64).to_rgba8();
    let (mut sum, mut weight) = ([0f64; 3], 0f64);
    for p in small.pixels() {
        let a = f64::from(p[3]) / 255.0;
        for (s, c) in sum.iter_mut().zip(&p.0[..3]) {
            *s += f64::from(*c) * a;
        }
        weight += a;
    }
    if weight < 1.0 {
        return None;
    }
    Some(sum.map(|s| (s / weight).round().clamp(0.0, 255.0) as u8))
}

/// A tint as a theme gives it: hue, saturation and lightness shifts, each
/// 0.0 to 1.0 or -1 for none.
fn tint(value: Option<&Value>) -> Option<[f64; 3]> {
    let list = value?.as_array()?;
    if list.len() != 3 {
        return None;
    }
    let mut hsl = [0f64; 3];
    for (slot, v) in hsl.iter_mut().zip(list) {
        let v = v.as_f64()?;
        *slot = if v < 0.0 { -1.0 } else { v.min(1.0) };
    }
    Some(hsl)
}

/// Chrome's tint of a colour (`color_utils::HSLShift`): the hue replaced,
/// the saturation and the lightness pushed down (under 0.5) or up (over).
fn shift(rgb: [u8; 3], [h, s, l]: [f64; 3]) -> [u8; 3] {
    let mut rgb = rgb;
    if h >= 0.0 || s >= 0.0 {
        let (mut hue, mut sat, light) = to_hsl(rgb);
        if h >= 0.0 {
            hue = h;
        }
        if s >= 0.0 {
            sat = if s <= 0.5 { sat * s * 2.0 } else { sat + (1.0 - sat) * (s - 0.5) * 2.0 };
        }
        rgb = from_hsl(hue, sat, light);
    }
    if l < 0.0 {
        return rgb;
    }
    rgb.map(|c| {
        let c = f64::from(c);
        let out = if l <= 0.5 { c * l * 2.0 } else { c + (255.0 - c) * (l - 0.5) * 2.0 };
        out.round().clamp(0.0, 255.0) as u8
    })
}

fn to_hsl([r, g, b]: [u8; 3]) -> (f64, f64, f64) {
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let light = (max + min) / 2.0;
    let delta = max - min;
    if delta == 0.0 {
        return (0.0, 0.0, light);
    }
    let sat = if light < 0.5 { delta / (max + min) } else { delta / (2.0 - max - min) };
    let hue = if max == r {
        ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    } / 6.0;
    (hue, sat, light)
}

fn from_hsl(hue: f64, sat: f64, light: f64) -> [u8; 3] {
    let c = (1.0 - (2.0 * light - 1.0).abs()) * sat;
    let h = hue.rem_euclid(1.0) * 6.0;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = light - c / 2.0;
    [r, g, b].map(|v| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8)
}

/// Where Chrome puts the new tab page's picture: the words of
/// `ntp_background_alignment` (`"bottom right"`, any order and case) and
/// `ntp_background_repeat`.
fn placement(properties: Option<&Map<String, Value>>, scale: u8) -> Placement {
    let word = |key: &str| properties.and_then(|p| p.get(key)).and_then(Value::as_str).unwrap_or("").to_ascii_lowercase();
    let align = word("ntp_background_alignment");
    let has = |w: &str| align.split_whitespace().any(|part| part == w);
    let x = if has("left") {
        "left"
    } else if has("right") {
        "right"
    } else {
        "center"
    };
    let y = if has("top") {
        "top"
    } else if has("bottom") {
        "bottom"
    } else {
        "center"
    };
    let repeat = match word("ntp_background_repeat").trim() {
        r @ ("repeat-x" | "repeat-y" | "repeat") => r.to_string(),
        _ => "no-repeat".to_string(),
    };
    Placement { x: x.into(), y: y.into(), repeat, scale }
}

/// Is this a picture a page can show (PNG, JPEG, GIF, WebP or BMP)?
pub fn is_picture(bytes: &[u8]) -> bool {
    use image::ImageFormat::*;
    matches!(image::guess_format(bytes), Ok(Png | Jpeg | Gif | WebP | Bmp))
}

fn from_json(dir: &Path, theme: &Map<String, Value>) -> ThemeFound {
    let empty = Map::new();
    let colors = theme.get("colors").and_then(Value::as_object).unwrap_or(&empty);
    let images = theme.get("images").and_then(Value::as_object).unwrap_or(&empty);
    let tints = theme.get("tints").and_then(Value::as_object);
    let properties = theme.get("properties").and_then(Value::as_object);
    let named = |key: &str| colour(colors.get(key));
    let from_picture = |key: &str, band: Option<u32>| picture_path(images.get(key)).and_then(|(path, scale)| average(dir, &path, scale, band));

    let frame = named("frame")
        .or_else(|| from_picture("theme_frame", Some(FRAME_BAND)))
        .or_else(|| tint(tints.and_then(|t| t.get("frame"))).map(|hsl| shift(DEFAULT_FRAME, hsl)))
        .unwrap_or(DEFAULT_FRAME);
    let toolbar = named("toolbar").or_else(|| from_picture("theme_toolbar", None)).unwrap_or(DEFAULT_TOOLBAR);
    let text = |keys: &[&str]| keys.iter().find_map(|k| named(k)).map(hex).unwrap_or_default();

    // The new tab page's picture: only a file that is there, not too big,
    // and a picture.
    let picture = picture_path(images.get("theme_ntp_background")).filter(|(path, _)| {
        let file = dir.join(path);
        let size_ok = std::fs::metadata(&file).is_ok_and(|m| m.is_file() && m.len() <= MOST_PICTURE && m.len() > 0);
        size_ok && std::fs::read(&file).is_ok_and(|bytes| is_picture(&bytes))
    });
    let store = StoreTheme {
        frame: hex(frame),
        frame_text: text(&["tab_background_text"]),
        toolbar: hex(toolbar),
        toolbar_text: text(&["toolbar_text", "bookmark_text", "tab_text"]),
        omnibox: text(&["omnibox_background"]),
        omnibox_text: text(&["omnibox_text"]),
        ntp: text(&["ntp_background"]),
        ntp_text: text(&["ntp_text"]),
        picture: picture.as_ref().map(|(_, scale)| placement(properties, *scale)),
        ..StoreTheme::default()
    };
    let picture = picture.map(|(path, _)| path);
    let preview = preview(dir, picture.as_deref(), toolbar, frame);
    ThemeFound { theme: store, picture, preview }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-theme-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("images")).unwrap();
        dir
    }

    fn png(width: u32, height: u32, top: [u8; 4], bottom: [u8; 4]) -> Vec<u8> {
        let picture = image::RgbaImage::from_fn(width, height, |_, y| image::Rgba(if y < height / 2 { top } else { bottom }));
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn manifest(dir: &Path, theme: Value) {
        let m = json!({ "manifest_version": 3, "name": "Theme", "version": "1.0", "theme": theme });
        fs::write(dir.join("manifest.json"), serde_json::to_string(&m).unwrap()).unwrap();
    }

    #[test]
    fn a_package_without_a_theme_is_not_one() {
        let dir = folder("none");
        fs::write(dir.join("manifest.json"), r#"{"name":"x","version":"1","action":{}}"#).unwrap();
        assert_eq!(read(&dir).unwrap(), None);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn colours_are_read_as_chrome_reads_them() {
        let dir = folder("colours");
        manifest(
            &dir,
            json!({ "colors": {
                "frame": [10, 20, 30], "toolbar": [250, 240, 230, 1], "tab_background_text": [255, 255, 255],
                "bookmark_text": [1, 2, 3], "ntp_background": [0, 0, 0, 0.5], "ntp_text": [300, 0, 0],
                "omnibox_background": [0, 0, 0, 0], "omnibox_text": "red"
            }}),
        );
        let t = read(&dir).unwrap().unwrap();
        assert_eq!((t.theme.frame.as_str(), t.theme.toolbar.as_str(), t.theme.frame_text.as_str()), ("#0A141E", "#FAF0E6", "#FFFFFF"));
        let shown = image::load_from_memory(&t.preview).unwrap().to_rgba8();
        assert_eq!((shown.get_pixel(5, 5).0, shown.get_pixel(5, 60).0), ([250, 240, 230, 255], [10, 20, 30, 255]), "no picture: the toolbar over the frame");
        assert_eq!(t.theme.toolbar_text, "#010203", "bookmark text stands in for the toolbar's");
        assert_eq!(t.theme.ntp, "#808080", "half see-through black, laid on white");
        assert_eq!((t.theme.ntp_text.as_str(), t.theme.omnibox.as_str(), t.theme.omnibox_text.as_str()), ("", "", ""), "out of range, see-through, not a list");
        assert_eq!((t.picture, t.theme.picture), (None, None));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn colours_a_theme_leaves_out_come_from_its_pictures_then_its_tint() {
        let dir = folder("pictures");
        // The frame's top band is red, what is below it does not show.
        fs::write(dir.join("images/frame.png"), png(300, 400, [200, 0, 0, 255], [0, 0, 200, 255])).unwrap();
        fs::write(dir.join("images/toolbar.png"), png(100, 40, [0, 200, 0, 255], [0, 100, 0, 255])).unwrap();
        manifest(&dir, json!({ "images": { "theme_frame": "images/frame.png", "theme_toolbar": { "100_percent": "images/toolbar.png" } } }));
        let t = read(&dir).unwrap().unwrap();
        assert_eq!(t.theme.frame, "#C80000");
        assert_eq!(t.theme.toolbar, "#009600", "the toolbar's picture, all of it");
        // No pictures, a tint for the frame: Chrome's frame, tinted.
        manifest(&dir, json!({ "tints": { "frame": [0.0, 1.0, -1] } }));
        let t = read(&dir).unwrap().unwrap();
        assert_eq!(t.theme.frame, "#FFC5C5", "hue red, saturation full, lightness kept");
        assert_eq!(t.theme.toolbar, "#FFFFFF");
        // A picture that is not one, or leaves the folder: Chrome's colours.
        fs::write(dir.join("images/frame.png"), b"not a picture").unwrap();
        manifest(&dir, json!({ "images": { "theme_frame": "images/frame.png", "theme_toolbar": "../outside.png" } }));
        let t = read(&dir).unwrap().unwrap();
        assert_eq!((t.theme.frame.as_str(), t.theme.toolbar.as_str()), ("#DEE1E6", "#FFFFFF"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_new_tab_picture_is_placed_as_chrome_places_it() {
        let dir = folder("ntp");
        fs::write(dir.join("images/ntp.png"), png(64, 32, [1, 2, 3, 255], [4, 5, 6, 255])).unwrap();
        manifest(
            &dir,
            json!({
                "images": { "theme_ntp_background": "images/ntp.png" },
                "properties": { "ntp_background_alignment": "Bottom  RIGHT", "ntp_background_repeat": "repeat-x" }
            }),
        );
        let t = read(&dir).unwrap().unwrap();
        assert_eq!(t.picture.as_deref(), Some("images/ntp.png"));
        let shown = image::load_from_memory(&t.preview).unwrap().to_rgba8();
        assert_eq!((shown.width(), shown.height()), (64, 64), "a square of the picture's middle");
        assert_eq!(t.theme.picture, Some(Placement { x: "right".into(), y: "bottom".into(), repeat: "repeat-x".into(), scale: 1 }));
        // Nothing said: in the middle, once. Only a picture for 200 %:
        // drawn at half its size.
        manifest(&dir, json!({ "images": { "theme_ntp_background": { "200_percent": "images/ntp.png" } }, "properties": { "ntp_background_repeat": "sideways" } }));
        let t = read(&dir).unwrap().unwrap();
        assert_eq!(t.theme.picture, Some(Placement { x: "center".into(), y: "center".into(), repeat: "no-repeat".into(), scale: 2 }));
        // A file that is not a picture, or is missing: no picture.
        fs::write(dir.join("images/fake.png"), b"<script>alert(1)</script>").unwrap();
        for path in ["images/fake.png", "images/missing.png", "/etc/passwd"] {
            manifest(&dir, json!({ "images": { "theme_ntp_background": path } }));
            let t = read(&dir).unwrap().unwrap();
            assert_eq!((t.picture, t.theme.picture), (None, None), "{path}");
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn chromes_tint_matches_its_own_arithmetic() {
        // Lightness only: 0.5 keeps, 0 is black, 1 is white.
        assert_eq!(shift([100, 150, 200], [-1.0, -1.0, 0.5]), [100, 150, 200]);
        assert_eq!(shift([100, 150, 200], [-1.0, -1.0, 0.0]), [0, 0, 0]);
        assert_eq!(shift([100, 150, 200], [-1.0, -1.0, 1.0]), [255, 255, 255]);
        // Saturation 0: grey of the same lightness.
        assert_eq!(shift([255, 0, 0], [-1.0, 0.0, -1.0]), [128, 128, 128]);
        // Hue only.
        assert_eq!(shift([255, 0, 0], [1.0 / 3.0, -1.0, -1.0]), [0, 255, 0]);
        assert_eq!(from_hsl(0.0, 0.0, 0.5), [128, 128, 128]);
        let (h, s, l) = to_hsl([0, 0, 255]);
        assert!((h - 2.0 / 3.0).abs() < 1e-9 && (s - 1.0).abs() < 1e-9 && (l - 0.5).abs() < 1e-9, "{h} {s} {l}");
        // There and back.
        for rgb in [[222, 225, 230], [10, 200, 90], [255, 255, 0], [7, 7, 7]] {
            let (h, s, l) = to_hsl(rgb);
            assert_eq!(from_hsl(h, s, l), rgb);
        }
    }
}
