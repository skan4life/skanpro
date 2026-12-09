//! The video download panel (D-120): under the top bar's video button, the
//! qualities the page's video really comes in, largest first, each with
//! what it is (4K, 60 frames, AV1, about how big). One press downloads it.
//! While the page is looked at it says so; when nothing can be downloaded
//! it says why (protected, live, nothing found, YouTube). It pops open like
//! the other panels, into the same window over the page, and its rows come
//! in one after another.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{Rgba, Theme};
use skanpro_core::spring::Spring;

/// One quality, worded by the app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoRow {
    /// "2160p", "1080p60", "Chỉ tiếng"...
    pub label: String,
    /// "4K", "Full HD", "HD"; empty for the rest.
    pub badge: String,
    /// "60 hình/giây · AV1 · khoảng 1,2 GB".
    pub detail: String,
    /// The video as the site keeps it: its best picture.
    pub best: bool,
    /// Sound only.
    pub sound: bool,
}

/// Why nothing can be downloaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoWhy {
    /// Under DRM or encrypted.
    Protected,
    Live,
    Nothing,
    YouTube,
}

#[derive(Clone, Debug, PartialEq)]
pub enum VideoState {
    /// The page is being looked at.
    Looking,
    Offers(Vec<VideoRow>),
    Message { why: VideoWhy, headline: String, detail: String },
}

/// What the panel says, worded by the app.
#[derive(Clone, Debug, PartialEq)]
pub struct VideoInfo {
    /// "Tải video".
    pub title: String,
    /// The page's title.
    pub subtitle: String,
    pub state: VideoState,
    /// "Đang tìm video trên trang…".
    pub looking: String,
    /// The mark on the best row: "Gốc".
    pub best_mark: String,
}

impl Default for VideoInfo {
    fn default() -> Self {
        Self { title: String::new(), subtitle: String::new(), state: VideoState::Looking, looking: String::new(), best_mark: String::new() }
    }
}

/// The parts of the panel that can be pressed: a quality, by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoPart {
    Pick(usize),
}

pub const WIDTH: f32 = 368.0;
/// Room around the panel for its shadow.
pub const MARGIN: f32 = 16.0;
/// Rows the panel shows at most (the app sends no more: eight pictures and
/// the sound).
pub const MAX_ROWS: usize = 9;
const HEAD_H: f32 = 58.0;
const ROW_H: f32 = 52.0;
const LOOK_H: f32 = 72.0;
const MESSAGE_H: f32 = 96.0;
/// How far a pressed row shrinks.
const PRESSED: f32 = 0.965;

pub struct VideoPanel {
    pub info: VideoInfo,
    pub open: bool,
    pub hover: Option<VideoPart>,
    pub pressed: Option<VideoPart>,
    pop: Spring,
    /// The rows coming in, 0 to 1 (each a little after the one above).
    reveal: Spring,
    /// The pressed row's size.
    press: Spring,
    /// The spinner's turn while looking, in turns.
    turn: f32,
}

impl Default for VideoPanel {
    fn default() -> Self {
        Self {
            info: VideoInfo::default(),
            open: false,
            hover: None,
            pressed: None,
            pop: Spring::bouncy(0.0),
            reveal: Spring::snappy(0.0),
            press: Spring::bouncy(1.0),
            turn: 0.0,
        }
    }
}

impl VideoPanel {
    fn rows(&self) -> &[VideoRow] {
        match &self.info.state {
            VideoState::Offers(rows) => &rows[..rows.len().min(MAX_ROWS)],
            _ => &[],
        }
    }

    fn body_h(&self) -> f32 {
        let middle = match &self.info.state {
            VideoState::Looking => LOOK_H,
            VideoState::Offers(_) => self.rows().len().max(1) as f32 * ROW_H + 8.0,
            VideoState::Message { .. } => MESSAGE_H,
        };
        HEAD_H + middle + 8.0
    }

    /// The whole picture's size, shadow included.
    pub fn size(&self) -> (f32, f32) {
        (WIDTH + 2.0 * MARGIN, self.body_h() + 2.0 * MARGIN)
    }

    pub fn panel(&self) -> RectF {
        RectF::new(MARGIN, MARGIN, WIDTH, self.body_h())
    }

    pub fn open_with(&mut self, info: VideoInfo, reduce_motion: bool) {
        self.info = info;
        self.open = true;
        self.hover = None;
        self.pressed = None;
        self.press.jump(1.0);
        self.reveal.jump(if matches!(self.info.state, VideoState::Looking) { 0.0 } else { 1.0 });
        if reduce_motion {
            self.pop.jump(1.0);
        } else {
            self.pop = Spring { target: 1.0, ..Spring::bouncy(0.82) };
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.pop.jump(0.0);
    }

    /// What was found came. True when the panel's size changes with it.
    pub fn update(&mut self, info: VideoInfo) -> bool {
        let before = self.body_h();
        let found = matches!(self.info.state, VideoState::Looking) && !matches!(info.state, VideoState::Looking);
        self.info = info;
        if found {
            self.reveal.jump(0.0);
            self.reveal.set(1.0);
        }
        self.hover = None;
        self.pressed = None;
        self.body_h() != before
    }

    pub fn looking(&self) -> bool {
        self.open && matches!(self.info.state, VideoState::Looking)
    }

    fn row_rect(&self, i: usize) -> RectF {
        let p = self.panel();
        RectF::new(p.x + 8.0, p.y + HEAD_H + 4.0 + i as f32 * ROW_H, p.w - 16.0, ROW_H)
    }

    /// Where each part is, in the picture.
    pub fn parts(&self) -> Vec<(VideoPart, RectF)> {
        (0..self.rows().len()).map(|i| (VideoPart::Pick(i), self.row_rect(i))).collect()
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<VideoPart> {
        self.parts().into_iter().find(|(_, r)| r.contains(x, y)).map(|(p, _)| p)
    }

    /// Advance the springs and the spinner; true while something moves.
    pub fn tick(&mut self, dt: f32, reduce_motion: bool) -> bool {
        self.press.set(if self.pressed.is_some() { PRESSED } else { 1.0 });
        let mut moving = false;
        for s in [&mut self.pop, &mut self.reveal, &mut self.press] {
            if reduce_motion {
                s.jump(s.target);
            } else {
                moving |= s.step(dt);
            }
        }
        if self.looking() && !reduce_motion {
            self.turn = (self.turn + dt * 1.1).fract();
            moving = true;
        }
        moving
    }

    pub fn paint(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        canvas.clear(Rgba(0, 0, 0, 0));
        if !self.open {
            return;
        }
        let full = self.panel();
        // Pops open from under its button (the top right corner).
        let k = self.pop.value.clamp(0.0, 1.15);
        let fade = (self.pop.value * 2.0).clamp(0.0, 1.0);
        let p = RectF::new(full.right() - full.w * k, full.y, full.w * k, full.h * k);
        let radius = 16.0;
        canvas.shadow(p, radius, 14.0, 5.0, Rgba(0, 0, 0, if theme.dark { 130 } else { 70 }).alpha(fade));
        canvas.rrect(p, radius, theme.bg_top.alpha(fade));
        canvas.rrect(p, radius, theme.surface_focus.alpha(0.35 * fade));
        canvas.rrect_stroke(p, radius, 1.0, theme.hairline.alpha(fade));
        if k < 0.97 {
            return;
        }
        let ink = |c: Rgba| c.alpha(fade);
        let p = full;
        icons::draw(canvas, Icon::Video, RectF::new(p.x + 14.0, p.y + 10.0, 24.0, 26.0), 18.0, ink(theme.ink));
        engine.draw(canvas, &self.info.title, p.x + 44.0, p.y + 23.0, 15.0, SEMIBOLD, ink(theme.ink), Some(p.w - 60.0));
        engine.draw(canvas, &self.info.subtitle, p.x + 44.0, p.y + 42.0, 12.0, REGULAR, ink(theme.ink3), Some(p.w - 60.0));
        canvas.rect(RectF::new(p.x + 16.0, p.y + HEAD_H - 1.0, p.w - 32.0, 1.0), ink(theme.hairline));

        match &self.info.state {
            VideoState::Looking => {
                let cy = p.y + HEAD_H + LOOK_H / 2.0;
                self.paint_spinner(canvas, p.x + 34.0, cy, ink(theme.accent), ink(theme.hairline));
                engine.draw(canvas, &self.info.looking, p.x + 56.0, cy, 13.0, REGULAR, ink(theme.ink2), Some(p.w - 72.0));
            }
            VideoState::Message { why, headline, detail } => {
                let icon = match why {
                    VideoWhy::Protected => Icon::Lock,
                    VideoWhy::Live => Icon::Play,
                    VideoWhy::Nothing => Icon::Search,
                    VideoWhy::YouTube => Icon::Warning,
                };
                let top = p.y + HEAD_H + 14.0;
                let tile = RectF::new(p.x + 16.0, top, 36.0, 36.0);
                canvas.rrect(tile, 10.0, ink(theme.chip));
                icons::draw(canvas, icon, tile, 16.0, ink(theme.ink2));
                let x = tile.right() + 12.0;
                let w = p.right() - 16.0 - x;
                engine.draw(canvas, headline, x, top + 9.0, 13.5, SEMIBOLD, ink(theme.ink), Some(w));
                // Up to three short lines; the app keeps the words few.
                for (n, line) in wrap(engine, detail, 12.0, w, canvas.scale).into_iter().take(3).enumerate() {
                    engine.draw(canvas, &line, x, top + 29.0 + n as f32 * 16.0, 12.0, REGULAR, ink(theme.ink3), Some(w + 1.0));
                }
            }
            VideoState::Offers(_) => {
                for (i, row) in self.rows().iter().enumerate() {
                    // Each row comes a little after the one above it.
                    let lag = i as f32 * 0.09;
                    let t = ((self.reveal.value - lag) / (1.0 - lag).max(0.2)).clamp(0.0, 1.0);
                    if t <= 0.0 {
                        continue;
                    }
                    let r = self.row_rect(i).offset(0.0, (1.0 - t) * 10.0);
                    self.paint_row(canvas, engine, theme, row, i, r, fade * t);
                }
            }
        }
    }

    fn paint_spinner(&self, canvas: &mut Canvas, cx: f32, cy: f32, color: Rgba, track: Rgba) {
        if let Some(ring) = tiny_skia::PathBuilder::from_circle(cx, cy, 7.8) {
            canvas.stroke(&ring, tiny_skia::Transform::identity(), 2.2, track);
        }
        // A short arc going round: dots along it, brightest at its head.
        for n in 0..8 {
            let a = (self.turn - n as f32 * 0.035) * std::f32::consts::TAU;
            let (x, y) = (cx + 7.8 * a.cos(), cy + 7.8 * a.sin());
            canvas.circle(x, y, 1.9 - n as f32 * 0.12, color.alpha(1.0 - n as f32 * 0.1));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_row(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, row: &VideoRow, i: usize, r: RectF, fade: f32) {
        let ink = |c: Rgba| c.alpha(fade);
        let part = VideoPart::Pick(i);
        let pressed = self.pressed == Some(part);
        let hovered = self.hover == Some(part);
        // A pressed row gives a little under the finger.
        let r = if pressed { r.scaled(self.press.value) } else { r };
        if pressed {
            canvas.rrect(r, 12.0, ink(theme.pressed));
        } else if hovered {
            canvas.rrect(r, 12.0, ink(theme.hover));
        }
        let tile = RectF::new(r.x + 8.0, r.cy() - 18.0, 44.0, 36.0);
        let tint = if row.sound { theme.tint_for("M4A") } else { theme.accent };
        canvas.rrect(tile, 9.0, ink(tint.alpha(if theme.dark { 0.30 } else { 0.16 })));
        if row.sound || row.badge.is_empty() {
            icons::draw(canvas, if row.sound { Icon::Speaker } else { Icon::Play }, tile, 15.0, ink(tint.mix(theme.ink, 0.25)));
        } else {
            let size = if row.badge.chars().count() > 3 { 10.0 } else { 12.0 };
            let w = engine.width(&row.badge, size, SEMIBOLD, canvas.scale);
            engine.draw(canvas, &row.badge, tile.cx() - w / 2.0, tile.cy(), size, SEMIBOLD, ink(tint.mix(theme.ink, 0.35)), Some(tile.w));
        }
        let x = tile.right() + 12.0;
        let arrow = RectF::new(r.right() - 36.0, r.cy() - 14.0, 28.0, 28.0);
        let w = arrow.x - 8.0 - x;
        let label_w = engine.width(&row.label, 13.5, SEMIBOLD, canvas.scale).min(w);
        engine.draw(canvas, &row.label, x, r.y + 18.0, 13.5, SEMIBOLD, ink(theme.ink), Some(w));
        if row.best && !self.info.best_mark.is_empty() {
            let mark_w = engine.width(&self.info.best_mark, 10.5, SEMIBOLD, canvas.scale) + 12.0;
            let chip = RectF::new(x + label_w + 8.0, r.y + 10.0, mark_w, 17.0);
            if chip.right() <= arrow.x - 4.0 {
                canvas.rrect(chip, 8.5, ink(theme.ok.alpha(if theme.dark { 0.26 } else { 0.16 })));
                engine.draw(canvas, &self.info.best_mark, chip.x + 6.0, chip.cy(), 10.5, SEMIBOLD, ink(theme.ok.mix(theme.ink, 0.3)), Some(mark_w));
            }
        }
        engine.draw(canvas, &row.detail, x, r.y + 36.0, 11.5, REGULAR, ink(theme.ink3), Some(w));
        // The arrow says what a press does; it stands out under the pointer.
        if hovered || pressed {
            canvas.circle(arrow.cx(), arrow.cy(), 14.0, ink(theme.accent.alpha(if pressed { 0.32 } else { 0.2 })));
        }
        let color = if hovered || pressed { theme.accent.mix(theme.ink, 0.15) } else { theme.ink3 };
        icons::draw(canvas, Icon::Download, arrow, if pressed { 13.0 } else { 14.5 }, ink(color));
    }
}

/// `text` broken into lines no wider than `width`, at spaces.
fn wrap(engine: &mut TextEngine, text: &str, size: f32, width: f32, scale: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let tried = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && engine.width(&tried, size, REGULAR, scale) > width {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        } else {
            line = tried;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize) -> Vec<VideoRow> {
        (0..n).map(|i| VideoRow { label: format!("{}p", 2160 >> i), badge: "4K".into(), detail: "60 · AV1".into(), best: i == 0, sound: false }).collect()
    }

    #[test]
    fn looking_then_found_grows_the_panel_and_each_row_can_be_picked() {
        let mut panel = VideoPanel::default();
        panel.open_with(VideoInfo::default(), true);
        assert!(panel.looking());
        assert!(panel.parts().is_empty(), "nothing to press while looking");
        let looking = panel.size().1;
        assert!(panel.update(VideoInfo { state: VideoState::Offers(rows(4)), ..VideoInfo::default() }));
        assert!(!panel.looking());
        assert_eq!(panel.size().1, looking - LOOK_H + 4.0 * ROW_H + 8.0);
        let (_, third) = panel.parts()[2];
        assert_eq!(panel.part_at(third.cx(), third.cy()), Some(VideoPart::Pick(2)));
        assert_eq!(panel.part_at(1.0, 1.0), None);
    }

    #[test]
    fn no_more_rows_than_room_and_a_message_has_none() {
        let mut panel = VideoPanel::default();
        panel.open_with(VideoInfo { state: VideoState::Offers(rows(14)), ..VideoInfo::default() }, true);
        assert_eq!(panel.parts().len(), MAX_ROWS);
        panel.update(VideoInfo { state: VideoState::Message { why: VideoWhy::Protected, headline: "x".into(), detail: "y".into() }, ..VideoInfo::default() });
        assert!(panel.parts().is_empty());
    }

    #[test]
    fn a_pressed_row_gives_and_comes_back() {
        let mut panel = VideoPanel::default();
        panel.open_with(VideoInfo { state: VideoState::Offers(rows(2)), ..VideoInfo::default() }, false);
        panel.pressed = Some(VideoPart::Pick(0));
        for _ in 0..60 {
            panel.tick(1.0 / 60.0, false);
        }
        assert!((panel.press.value - PRESSED).abs() < 0.01);
        panel.pressed = None;
        for _ in 0..90 {
            panel.tick(1.0 / 60.0, false);
        }
        assert!((panel.press.value - 1.0).abs() < 0.01);
    }
}
