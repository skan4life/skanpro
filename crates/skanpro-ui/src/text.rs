//! Text shaping and drawing (cosmic-text for layout, swash for glyphs).
//!
//! Fonts come from a short, fixed list of system files instead of a scan of
//! every installed font: the scan alone would cost more than the rest of
//! startup put together (DECISIONS.md, D-010).

use crate::canvas::{Canvas, Clip};
use crate::theme::Rgba;
use cosmic_text::{
    fontdb, Attrs, Buffer, CacheKey, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, Metrics, Shaping, SwashCache, SwashContent, Weight,
    Wrap,
};
use std::collections::HashMap;
use std::rc::Rc;

pub const REGULAR: u16 = 400;
pub const SEMIBOLD: u16 = 600;

/// One shaped line, in physical pixels.
pub struct Line {
    pub width: f32,
    pub height: f32,
    glyphs: Vec<Placed>,
    /// Where each cluster of the source text sits, for carets and hit tests.
    pub clusters: Vec<Cluster>,
}

struct Placed {
    key: CacheKey,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Cluster {
    pub start: usize,
    pub end: usize,
    pub x: f32,
    pub w: f32,
}

impl Line {
    /// The x position (physical pixels from the line start) of the caret
    /// placed before byte `index`.
    pub fn caret_x(&self, index: usize) -> f32 {
        for c in &self.clusters {
            if index <= c.start {
                return c.x;
            }
            if index < c.end {
                // Inside a cluster (a base letter plus combining marks):
                // interpolate so every byte offset has a sensible place.
                let t = (index - c.start) as f32 / (c.end - c.start) as f32;
                return c.x + c.w * t;
            }
        }
        self.width
    }

    /// The byte index whose caret position is closest to `x`.
    pub fn index_at(&self, x: f32, text_len: usize) -> usize {
        for c in &self.clusters {
            if x < c.x + c.w / 2.0 {
                return c.start;
            }
        }
        text_len
    }
}

#[derive(Hash, PartialEq, Eq)]
struct LineKey {
    text: String,
    size_bits: u32,
    weight: u16,
    max_bits: u32,
}

pub struct TextEngine {
    fonts: FontSystem,
    swash: SwashCache,
    family: String,
    cache: HashMap<LineKey, Rc<Line>>,
}

/// The fonts that text falls back to for what the UI font cannot draw:
/// emoji, symbols, Chinese, Japanese, Korean, Thai, Indic. The shell does
/// not need them for its first picture, and finding them means opening a
/// dozen large files, a third of a second when the system has not read
/// them since it started. So they are looked up on a thread of their own
/// (`MoreFonts::find`) and handed to the shell when they are there
/// (`Shell::add_fonts`).
pub struct MoreFonts(Vec<fontdb::FaceInfo>);

impl MoreFonts {
    /// Look them up on disk. Slow when the files are cold.
    pub fn find() -> Self {
        let mut db = fontdb::Database::new();
        for file in more_font_files() {
            let _ = db.load_font_file(file);
        }
        Self(db.faces().cloned().collect())
    }
}

#[cfg(windows)]
fn windows_fonts(files: &[&str]) -> Vec<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    files.iter().map(|file| dir.join(file)).collect()
}

/// The files `MoreFonts` are in, by the names cosmic-text asks for them.
fn more_font_files() -> Vec<std::path::PathBuf> {
    #[cfg(windows)]
    return windows_fonts(&[
        "seguiemj.ttf", "seguisym.ttf", "msyh.ttc", "msjh.ttc", "YuGothR.ttc", "YuGothM.ttc", "malgun.ttf", "LeelawUI.ttf", "Nirmala.ttc",
        "Nirmala.ttf", "tahoma.ttf", "arial.ttf",
    ]);
    // Elsewhere everything is loaded at the start, until it is measured.
    #[cfg(not(windows))]
    Vec::new()
}

/// The UI font family and the font files the first picture needs, per
/// platform.
fn system_fonts() -> (String, fontdb::Database) {
    let mut db = fontdb::Database::new();
    #[cfg(windows)]
    let family = {
        // The two weights the shell draws with.
        for file in windows_fonts(&["segoeui.ttf", "seguisb.ttf"]) {
            let _ = db.load_font_file(file);
        }
        "Segoe UI"
    };
    #[cfg(target_os = "macos")]
    let family = {
        // The system font directory is small; its subfolders are not needed.
        if let Ok(entries) = std::fs::read_dir("/System/Library/Fonts") {
            for e in entries.flatten() {
                if e.path().is_file() {
                    let _ = db.load_font_file(e.path());
                }
            }
        }
        for extra in [
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
            "/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Reserved/PingFangUI.ttc",
        ] {
            let _ = db.load_font_file(extra);
        }
        ".SF NS"
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let family = {
        db.load_fonts_dir("/usr/share/fonts");
        if db.faces().any(|f| f.families.iter().any(|(n, _)| n == "Inter")) {
            "Inter"
        } else {
            "Noto Sans"
        }
    };
    db.set_sans_serif_family(family);
    (family.to_string(), db)
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    pub fn new() -> Self {
        let (family, db) = system_fonts();
        Self::with_fonts(&family, db)
    }

    fn with_fonts(family: &str, db: fontdb::Database) -> Self {
        Self {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), db),
            swash: SwashCache::new(),
            family: family.to_string(),
            cache: HashMap::new(),
        }
    }

    /// Fonts to fall back on have been found. Lines shaped without them
    /// are forgotten.
    pub fn add_fonts(&mut self, more: MoreFonts) {
        let db = self.fonts.db_mut();
        for face in more.0 {
            db.push_face_info(face);
        }
        self.cache.clear();
    }

    /// Shape one line at `size` physical pixels. With `max_width` the line is
    /// cut with an ellipsis when it does not fit.
    pub fn line(&mut self, text: &str, size: f32, weight: u16, max_width: Option<f32>) -> Rc<Line> {
        let key = LineKey { text: text.to_string(), size_bits: size.to_bits(), weight, max_bits: max_width.map_or(0, |w| w.max(1.0).to_bits()) };
        if let Some(line) = self.cache.get(&key) {
            return line.clone();
        }
        let height = (size * 1.3).ceil();
        let mut buffer = Buffer::new(&mut self.fonts, Metrics::new(size, height));
        buffer.set_wrap(Wrap::None);
        if max_width.is_some() {
            buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        }
        buffer.set_size(max_width, None);
        let attrs = Attrs::new().family(Family::Name(&self.family)).weight(Weight(weight));
        buffer.set_text(text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.fonts, false);

        let mut line = Line { width: 0.0, height, glyphs: Vec::new(), clusters: Vec::new() };
        if let Some(run) = buffer.layout_runs().next() {
            line.width = run.line_w;
            for g in run.glyphs {
                let p = g.physical((0.0, 0.0), 1.0);
                line.glyphs.push(Placed { key: p.cache_key, x: p.x, y: run.line_y.round() as i32 + p.y });
                line.clusters.push(Cluster { start: g.start, end: g.end, x: g.x, w: g.w });
            }
            line.clusters.sort_by_key(|c| c.start);
            line.clusters.dedup_by_key(|c| c.start);
        }
        if self.cache.len() > 400 {
            self.cache.clear();
        }
        let line = Rc::new(line);
        self.cache.insert(key, line.clone());
        line
    }

    /// Width of `text` in logical pixels.
    pub fn width(&mut self, text: &str, size: f32, weight: u16, scale: f32) -> f32 {
        self.line(text, size * scale, weight, None).width / scale
    }

    /// Draw text with its left edge at `x` and its line centred on `cy`
    /// (logical pixels). Returns the drawn width in logical pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, canvas: &mut Canvas, text: &str, x: f32, cy: f32, size: f32, weight: u16, color: Rgba, max_width: Option<f32>) -> f32 {
        let s = canvas.scale;
        let line = self.line(text, size * s, weight, max_width.map(|w| w * s));
        let top = (cy * s - line.height / 2.0).round() as i32;
        let clip = canvas.full_clip();
        self.draw_line(canvas, &line, (x * s).round() as i32, top, color, clip);
        line.width / s
    }

    /// Draw an already shaped line at a physical pixel position.
    pub fn draw_line(&mut self, canvas: &mut Canvas, line: &Line, x: i32, top: i32, color: Rgba, clip: Clip) {
        let (pw, ph) = (canvas.pixmap.width() as i32, canvas.pixmap.height() as i32);
        let (cx0, cy0, cx1, cy1) = (clip.x0.max(0), clip.y0.max(0), clip.x1.min(pw), clip.y1.min(ph));
        for g in &line.glyphs {
            let Some(image) = self.swash.get_image(&mut self.fonts, g.key) else { continue };
            let (w, h) = (image.placement.width as i32, image.placement.height as i32);
            let gx = x + g.x + image.placement.left;
            let gy = top + g.y - image.placement.top;
            let colored = matches!(image.content, SwashContent::Color);
            let step = if colored { 4 } else { 1 };
            let dst = canvas.pixmap.data_mut();
            for row in 0..h {
                let py = gy + row;
                if py < cy0 || py >= cy1 {
                    continue;
                }
                for col in 0..w {
                    let px = gx + col;
                    if px < cx0 || px >= cx1 {
                        continue;
                    }
                    let si = ((row * w + col) * step) as usize;
                    // Source colour and coverage: a mask takes the text
                    // colour, a colour glyph (emoji) brings its own.
                    let (r, gg, b, a) = if colored {
                        let a = image.data[si + 3] as u32 * color.3 as u32 / 255;
                        (image.data[si] as u32, image.data[si + 1] as u32, image.data[si + 2] as u32, a)
                    } else {
                        (color.0 as u32, color.1 as u32, color.2 as u32, image.data[si] as u32 * color.3 as u32 / 255)
                    };
                    if a == 0 {
                        continue;
                    }
                    let inv = 255 - a;
                    let di = ((py * pw + px) * 4) as usize;
                    dst[di] = ((r * a + dst[di] as u32 * inv + 127) / 255) as u8;
                    dst[di + 1] = ((gg * a + dst[di + 1] as u32 * inv + 127) / 255) as u8;
                    dst[di + 2] = ((b * a + dst[di + 2] as u32 * inv + 127) / 255) as u8;
                    dst[di + 3] = ((a * 255 + dst[di + 3] as u32 * inv + 127) / 255) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font database with only the faces of one family.
    fn only(all: &fontdb::Database, family: &str) -> fontdb::Database {
        let mut db = fontdb::Database::new();
        for face in all.faces().filter(|f| f.families.iter().any(|(name, _)| name == family)) {
            db.push_face_info(face.clone());
        }
        db
    }

    #[test]
    fn fonts_found_later_are_drawn_with() {
        let mut all = fontdb::Database::new();
        all.load_fonts_dir("/usr/share/fonts");
        let (latin, kana) = (only(&all, "Inter"), only(&all, "IPAGothic"));
        if latin.is_empty() || kana.is_empty() {
            // Not a machine with these two fonts: nothing to compare.
            return;
        }
        let mut engine = TextEngine::with_fonts("Inter", latin);
        let drawn = |engine: &mut TextEngine| engine.line("かな", 14.0, 400, None).glyphs.iter().filter(|g| g.key.glyph_id != 0).count();
        assert_eq!(drawn(&mut engine), 0, "a font without kana draws none of it");
        engine.add_fonts(MoreFonts(kana.faces().cloned().collect()));
        assert_eq!(drawn(&mut engine), 2, "the font found later draws both");
    }
}
