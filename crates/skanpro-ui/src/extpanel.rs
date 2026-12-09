//! The extensions panel (D-079), under the top bar's puzzle button: what
//! is installed, each row opening the extension's own window; before an
//! extension is added, what it may do and the person's yes or no; and why
//! one could not be added. It pops open like SKANFkinAD's panel, into the
//! same window over the page.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{Rgba, Theme};
use skanpro_core::spring::Spring;
use std::rc::Rc;
use tiny_skia::Pixmap;

/// One installed extension, worded by the app.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtRow {
    pub id: String,
    pub name: String,
    /// Under the name: that it is off, or that it has no window. Empty
    /// otherwise.
    pub note: String,
    pub icon: Option<Rc<Pixmap>>,
    /// It is on (an extension that is off is drawn faded).
    pub on: bool,
}

/// What the panel shows, worded by the app.
#[derive(Clone, Debug, PartialEq)]
pub enum ExtInfo {
    /// What is installed, and the ways to the extensions page and the
    /// store.
    List { title: String, rows: Vec<ExtRow>, empty: String, manage: String, store: String },
    /// Add this extension? `lines`: what it may do, one sentence each.
    /// `note`: that some of it may not work here (or nothing).
    Ask { icon: Option<Rc<Pixmap>>, title: String, intro: String, lines: Vec<String>, note: String, cancel: String, confirm: String },
    /// An extension could not be added, and why.
    Failed { title: String, why: String, close: String },
}

impl Default for ExtInfo {
    fn default() -> Self {
        ExtInfo::List { title: String::new(), rows: Vec::new(), empty: String::new(), manage: String::new(), store: String::new() }
    }
}

/// The parts of the panel that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtPart {
    /// An extension's row, by its place in the list.
    Row(usize),
    Manage,
    Store,
    Cancel,
    Confirm,
    Close,
}

pub const WIDTH: f32 = 320.0;
/// The question is wider: its sentences are long.
pub const ASK_WIDTH: f32 = 360.0;
/// Room around the panel for its shadow.
pub const MARGIN: f32 = 16.0;
pub const MAX_ROWS: usize = 8;
const HEAD_H: f32 = 44.0;
const ROW_H: f32 = 44.0;
const FOOT_ROW_H: f32 = 38.0;
const PAD: f32 = 18.0;
const LINE_H: f32 = 19.0;
const TEXT: f32 = 13.0;
const BUTTON_H: f32 = 34.0;
const ICON: f32 = 40.0;

/// `text` in lines that fit `max` logical pixels, at most `most` of them
/// (the last one then holds the rest, and is cut when drawn).
fn wrap(engine: &mut TextEngine, text: &str, size: f32, weight: u16, max: f32, most: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if line.is_empty() || engine.width(&longer, size, weight, 1.0) <= max {
            line = longer;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.len() > most.max(1) {
        let rest = lines.split_off(most.max(1) - 1).join(" ");
        lines.push(rest);
    }
    lines
}

/// The question, laid out: lines as they are drawn.
#[derive(Clone, Debug, Default, PartialEq)]
struct Laid {
    title: Vec<String>,
    /// Each sentence of what the extension may do, in lines.
    lines: Vec<Vec<String>>,
    note: Vec<String>,
    /// The words of the empty list, or why it could not be added.
    words: Vec<String>,
    /// How wide the words of each button are, right to left.
    buttons: Vec<f32>,
}

pub struct ExtPanel {
    pub info: ExtInfo,
    pub open: bool,
    pub hover: Option<ExtPart>,
    pub pressed: Option<ExtPart>,
    pop: Spring,
    laid: Laid,
}

impl Default for ExtPanel {
    fn default() -> Self {
        Self { info: ExtInfo::default(), open: false, hover: None, pressed: None, pop: Spring::bouncy(0.0), laid: Laid::default() }
    }
}

impl ExtPanel {
    fn width(&self) -> f32 {
        match self.info {
            ExtInfo::List { .. } => WIDTH,
            _ => ASK_WIDTH,
        }
    }

    fn rows(&self) -> usize {
        match &self.info {
            ExtInfo::List { rows, .. } => rows.len().min(MAX_ROWS),
            _ => 0,
        }
    }

    /// The text column of the question, beside the icon.
    fn text_w(&self) -> f32 {
        self.width() - 2.0 * PAD
    }

    fn lay_out(&mut self, engine: &mut TextEngine) {
        let w = self.text_w();
        let mut measure = |label: &str| engine.width(label, TEXT, SEMIBOLD, 1.0);
        let buttons = match &self.info {
            ExtInfo::List { .. } => Vec::new(),
            ExtInfo::Ask { cancel, confirm, .. } => vec![measure(confirm), measure(cancel)],
            ExtInfo::Failed { close, .. } => vec![measure(close)],
        };
        self.laid = match &self.info {
            ExtInfo::List { empty, rows, .. } => Laid { words: if rows.is_empty() { wrap(engine, empty, TEXT, REGULAR, w - 16.0, 3) } else { Vec::new() }, ..Laid::default() },
            ExtInfo::Ask { title, lines, note, .. } => Laid {
                title: wrap(engine, title, 15.0, SEMIBOLD, w - ICON - 12.0, 2),
                lines: lines.iter().map(|line| wrap(engine, line, TEXT, REGULAR, w - 16.0, 3)).collect(),
                note: wrap(engine, note, 12.0, REGULAR, w, 3),
                ..Laid::default()
            },
            ExtInfo::Failed { title, why, .. } => Laid { title: wrap(engine, title, 15.0, SEMIBOLD, w - 30.0, 2), words: wrap(engine, why, TEXT, REGULAR, w, 4), ..Laid::default() },
        };
        self.laid.buttons = buttons;
    }

    fn body_h(&self) -> f32 {
        match &self.info {
            ExtInfo::List { .. } => {
                let middle = if self.rows() == 0 { (self.laid.words.len().max(1) as f32 * LINE_H + 24.0).max(ROW_H) } else { self.rows() as f32 * ROW_H };
                HEAD_H + middle + 10.0 + 2.0 * FOOT_ROW_H + 8.0
            }
            ExtInfo::Ask { .. } => {
                let head = ICON.max(self.laid.title.len() as f32 * 21.0);
                let lines: usize = self.laid.lines.iter().map(Vec::len).sum();
                let gaps = self.laid.lines.len().saturating_sub(1) as f32 * 6.0;
                let note = if self.laid.note.is_empty() { 0.0 } else { 10.0 + self.laid.note.len() as f32 * 17.0 };
                PAD + head + 14.0 + LINE_H + 6.0 + lines as f32 * LINE_H + gaps + note + 18.0 + BUTTON_H + PAD
            }
            ExtInfo::Failed { .. } => PAD + self.laid.title.len().max(1) as f32 * 21.0 + 8.0 + self.laid.words.len() as f32 * LINE_H + 18.0 + BUTTON_H + PAD,
        }
    }

    /// The whole picture's size, shadow included.
    pub fn size(&self) -> (f32, f32) {
        (self.width() + 2.0 * MARGIN, self.body_h() + 2.0 * MARGIN)
    }

    pub fn panel(&self) -> RectF {
        RectF::new(MARGIN, MARGIN, self.width(), self.body_h())
    }

    pub fn open_with(&mut self, info: ExtInfo, engine: &mut TextEngine, reduce_motion: bool) {
        self.info = info;
        self.lay_out(engine);
        self.open = true;
        self.hover = None;
        self.pressed = None;
        if reduce_motion {
            self.pop.jump(1.0);
        } else {
            self.pop = Spring { target: 1.0, ..Spring::bouncy(0.82) };
        }
    }

    /// New words while open. True when the panel's size changes with them.
    pub fn update(&mut self, info: ExtInfo, engine: &mut TextEngine) -> bool {
        let before = self.size();
        self.info = info;
        self.lay_out(engine);
        self.size() != before
    }

    pub fn close(&mut self) {
        self.open = false;
        self.pop.jump(0.0);
    }

    fn row_rect(&self, i: usize) -> RectF {
        let p = self.panel();
        RectF::new(p.x + 8.0, p.y + HEAD_H + i as f32 * ROW_H, p.w - 16.0, ROW_H)
    }

    fn foot_rect(&self, i: usize) -> RectF {
        let p = self.panel();
        let y = p.bottom() - 8.0 - (2 - i) as f32 * FOOT_ROW_H;
        RectF::new(p.x + 8.0, y, p.w - 16.0, FOOT_ROW_H)
    }

    /// The question's two buttons (or the one that closes the failure),
    /// right to left.
    fn button_rects(&self) -> Vec<RectF> {
        let p = self.panel();
        let y = p.bottom() - PAD - BUTTON_H;
        let mut right = p.right() - PAD;
        self.laid
            .buttons
            .iter()
            .map(|text_w| {
                let w = (text_w + 32.0).max(84.0);
                right -= w;
                let r = RectF::new(right, y, w, BUTTON_H);
                right -= 8.0;
                r
            })
            .collect()
    }

    /// Where each part is, in the picture.
    pub fn parts(&self) -> Vec<(ExtPart, RectF)> {
        match &self.info {
            ExtInfo::List { .. } => {
                let mut out: Vec<(ExtPart, RectF)> = (0..self.rows()).map(|i| (ExtPart::Row(i), self.row_rect(i))).collect();
                out.push((ExtPart::Manage, self.foot_rect(0)));
                out.push((ExtPart::Store, self.foot_rect(1)));
                out
            }
            ExtInfo::Ask { .. } => {
                let r = self.button_rects();
                vec![(ExtPart::Confirm, r[0]), (ExtPart::Cancel, r[1])]
            }
            ExtInfo::Failed { .. } => vec![(ExtPart::Close, self.button_rects()[0])],
        }
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<ExtPart> {
        self.parts().into_iter().find(|(_, r)| r.contains(x, y)).map(|(p, _)| p)
    }

    /// Advance the spring; true while it moves.
    pub fn tick(&mut self, dt: f32, reduce_motion: bool) -> bool {
        if reduce_motion {
            self.pop.jump(self.pop.target);
            false
        } else {
            self.pop.step(dt)
        }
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
        match &self.info {
            ExtInfo::List { title, rows, manage, store, .. } => self.paint_list(canvas, engine, theme, title, rows, manage, store, fade),
            ExtInfo::Ask { icon, intro, cancel, confirm, .. } => self.paint_ask(canvas, engine, theme, icon.as_deref(), intro, cancel, confirm, fade),
            ExtInfo::Failed { close, .. } => self.paint_failed(canvas, engine, theme, close, fade),
        }
    }

    /// An extension's icon, or the first letter of its name on a tile.
    fn paint_icon(canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, icon: Option<&Pixmap>, name: &str, r: RectF, alpha: f32) {
        match icon {
            Some(icon) => canvas.image(icon, r, alpha),
            None => {
                let tint = theme.tint_for(name);
                canvas.rrect(r, r.w * 0.24, tint.alpha(if theme.dark { 0.32 } else { 0.18 } * alpha));
                let letter: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
                let size = r.w * 0.46;
                let w = engine.width(&letter, size, SEMIBOLD, canvas.scale);
                engine.draw(canvas, &letter, r.cx() - w / 2.0, r.cy(), size, SEMIBOLD, tint.mix(theme.ink, 0.35).alpha(alpha), Some(r.w));
            }
        }
    }

    fn row_fill(&self, canvas: &mut Canvas, theme: &Theme, part: ExtPart, r: RectF, radius: f32, fade: f32) {
        if self.pressed == Some(part) {
            canvas.rrect(r, radius, theme.pressed.alpha(fade));
        } else if self.hover == Some(part) {
            canvas.rrect(r, radius, theme.hover.alpha(fade));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_list(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, title: &str, rows: &[ExtRow], manage: &str, store: &str, fade: f32) {
        let ink = |c: Rgba| c.alpha(fade);
        let p = self.panel();
        icons::draw(canvas, Icon::Puzzle, RectF::new(p.x + 14.0, p.y + 10.0, 24.0, 26.0), 17.0, ink(theme.ink));
        engine.draw(canvas, title, p.x + 44.0, p.y + 23.0, 15.0, SEMIBOLD, ink(theme.ink), Some(p.w - 60.0));
        if rows.is_empty() {
            let top = p.y + HEAD_H + 12.0;
            for (i, line) in self.laid.words.iter().enumerate() {
                let w = engine.width(line, TEXT, REGULAR, canvas.scale).min(p.w - 32.0);
                engine.draw(canvas, line, p.cx() - w / 2.0, top + (i as f32 + 0.5) * LINE_H, TEXT, REGULAR, ink(theme.ink3), Some(w + 1.0));
            }
        }
        for (i, row) in rows.iter().take(MAX_ROWS).enumerate() {
            let r = self.row_rect(i);
            self.row_fill(canvas, theme, ExtPart::Row(i), r, 12.0, fade);
            let squash = if self.pressed == Some(ExtPart::Row(i)) { 0.92 } else { 1.0 };
            let size = 24.0 * squash;
            let icon = RectF::new(r.x + 10.0 + (24.0 - size) / 2.0, r.cy() - size / 2.0, size, size);
            let alpha = if row.on { fade } else { 0.45 * fade };
            Self::paint_icon(canvas, engine, theme, row.icon.as_deref(), &row.name, icon, alpha);
            let x = r.x + 46.0;
            let color = if row.on { theme.ink } else { theme.ink3 };
            if row.note.is_empty() {
                engine.draw(canvas, &row.name, x, r.cy(), TEXT, REGULAR, ink(color), Some(r.right() - 12.0 - x));
            } else {
                engine.draw(canvas, &row.name, x, r.cy() - 8.0, TEXT, REGULAR, ink(color), Some(r.right() - 12.0 - x));
                engine.draw(canvas, &row.note, x, r.cy() + 9.0, 11.5, REGULAR, ink(theme.ink3), Some(r.right() - 12.0 - x));
            }
        }
        let rule_y = self.foot_rect(0).y - 5.0;
        canvas.rect(RectF::new(p.x + 16.0, rule_y, p.w - 32.0, 1.0), ink(theme.hairline));
        for (i, (part, icon, label)) in [(ExtPart::Manage, Icon::Gear, manage), (ExtPart::Store, Icon::Plus, store)].into_iter().enumerate() {
            let r = self.foot_rect(i);
            self.row_fill(canvas, theme, part, r, 10.0, fade);
            let pressed = self.pressed == Some(part);
            icons::draw(canvas, icon, RectF::new(r.x + 8.0, r.y, 22.0, r.h), if pressed { 13.5 } else { 15.0 }, ink(theme.ink2));
            engine.draw(canvas, label, r.x + 38.0, r.cy(), TEXT, REGULAR, ink(theme.ink), Some(r.w - 46.0));
        }
    }

    /// A button of the question: the accent one says yes; the quiet one
    /// is words on a light ground.
    #[allow(clippy::too_many_arguments)]
    fn paint_button(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, part: ExtPart, label: &str, r: RectF, accent: bool, fade: f32) {
        let pressed = self.pressed == Some(part);
        let hover = self.hover == Some(part);
        let r = if pressed { r.scaled(0.95) } else { r };
        let (fill, ink) = if accent {
            let on = if theme.accent.0 as f32 * 0.2126 + theme.accent.1 as f32 * 0.7152 + theme.accent.2 as f32 * 0.0722 > 150.0 { Rgba::hex(0x101014) } else { Rgba::WHITE };
            (theme.accent.mix(on, if pressed { 0.18 } else if hover { 0.1 } else { 0.0 }), on)
        } else {
            (if pressed { theme.pressed } else if hover { theme.hover } else { theme.chip }, theme.ink)
        };
        canvas.rrect(r, r.h / 2.0, fill.alpha(fade));
        let size = if pressed { TEXT * 0.96 } else { TEXT };
        let w = engine.width(label, size, SEMIBOLD, canvas.scale);
        engine.draw(canvas, label, r.cx() - w / 2.0, r.cy(), size, SEMIBOLD, ink.alpha(fade), Some(r.w - 8.0));
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_ask(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, icon: Option<&Pixmap>, intro: &str, cancel: &str, confirm: &str, fade: f32) {
        let ink = |c: Rgba| c.alpha(fade);
        let p = self.panel();
        let name = self.laid.title.join(" ");
        Self::paint_icon(canvas, engine, theme, icon, &name, RectF::new(p.x + PAD, p.y + PAD, ICON, ICON), fade);
        let head = ICON.max(self.laid.title.len() as f32 * 21.0);
        let title_top = p.y + PAD + (head - self.laid.title.len() as f32 * 21.0) / 2.0;
        for (i, line) in self.laid.title.iter().enumerate() {
            engine.draw(canvas, line, p.x + PAD + ICON + 12.0, title_top + 10.5 + i as f32 * 21.0, 15.0, SEMIBOLD, ink(theme.ink), Some(p.w - 2.0 * PAD - ICON - 12.0));
        }
        let mut y = p.y + PAD + head + 14.0;
        engine.draw(canvas, intro, p.x + PAD, y + LINE_H / 2.0, TEXT, REGULAR, ink(theme.ink2), Some(self.text_w()));
        y += LINE_H + 6.0;
        for sentence in &self.laid.lines {
            canvas.circle(p.x + PAD + 4.0, y + LINE_H / 2.0, 2.2, ink(theme.ink3));
            for line in sentence {
                engine.draw(canvas, line, p.x + PAD + 16.0, y + LINE_H / 2.0, TEXT, REGULAR, ink(theme.ink), Some(self.text_w() - 16.0));
                y += LINE_H;
            }
            y += 6.0;
        }
        if !self.laid.note.is_empty() {
            y += 4.0;
            for line in &self.laid.note {
                engine.draw(canvas, line, p.x + PAD, y + 8.5, 12.0, REGULAR, ink(theme.ink3), Some(self.text_w()));
                y += 17.0;
            }
        }
        let rects = self.button_rects();
        self.paint_button(canvas, engine, theme, ExtPart::Confirm, confirm, rects[0], true, fade);
        self.paint_button(canvas, engine, theme, ExtPart::Cancel, cancel, rects[1], false, fade);
    }

    fn paint_failed(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, close: &str, fade: f32) {
        let ink = |c: Rgba| c.alpha(fade);
        let p = self.panel();
        icons::draw(canvas, Icon::Warning, RectF::new(p.x + PAD - 2.0, p.y + PAD, 22.0, 21.0), 17.0, ink(theme.danger));
        for (i, line) in self.laid.title.iter().enumerate() {
            engine.draw(canvas, line, p.x + PAD + 28.0, p.y + PAD + 10.5 + i as f32 * 21.0, 15.0, SEMIBOLD, ink(theme.ink), Some(self.text_w() - 28.0));
        }
        let mut y = p.y + PAD + self.laid.title.len().max(1) as f32 * 21.0 + 8.0;
        for line in &self.laid.words {
            engine.draw(canvas, line, p.x + PAD, y + LINE_H / 2.0, TEXT, REGULAR, ink(theme.ink2), Some(self.text_w()));
            y += LINE_H;
        }
        let rect = self.button_rects()[0];
        self.paint_button(canvas, engine, theme, ExtPart::Close, close, rect, false, fade);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str) -> ExtRow {
        ExtRow { id: name.to_lowercase(), name: name.into(), note: String::new(), icon: None, on: true }
    }

    fn list(rows: Vec<ExtRow>) -> ExtInfo {
        ExtInfo::List { title: "Extensions".into(), rows, empty: "None yet. Open the Chrome Web Store, pick one and press Add to SKANPro.".into(), manage: "Manage".into(), store: "Find more".into() }
    }

    #[test]
    fn the_list_has_a_row_per_extension_and_two_ways_out() {
        let mut engine = TextEngine::new();
        let mut panel = ExtPanel::default();
        panel.open_with(list(vec![row("Dark Reader"), row("Grammarly")]), &mut engine, true);
        let parts: Vec<ExtPart> = panel.parts().into_iter().map(|(p, _)| p).collect();
        assert_eq!(parts, [ExtPart::Row(0), ExtPart::Row(1), ExtPart::Manage, ExtPart::Store]);
        let (_, second) = panel.parts()[1];
        assert_eq!(panel.part_at(second.cx(), second.cy()), Some(ExtPart::Row(1)));
        // It grows with its rows, up to its most.
        let two = panel.size().1;
        assert!(panel.update(list((0..12).map(|i| row(&format!("E{i}"))).collect()), &mut engine));
        assert_eq!(panel.size().1, two + (MAX_ROWS - 2) as f32 * ROW_H);
    }

    #[test]
    fn the_question_is_as_tall_as_what_it_says() {
        let mut engine = TextEngine::new();
        let ask = |lines: Vec<String>| ExtInfo::Ask {
            icon: None,
            title: "Add “Dark Reader”?".into(),
            intro: "It can:".into(),
            lines,
            note: String::new(),
            cancel: "Cancel".into(),
            confirm: "Add extension".into(),
        };
        let mut panel = ExtPanel::default();
        panel.open_with(ask(vec!["Read and change all your data on all websites".into()]), &mut engine, true);
        let one = panel.size().1;
        panel.update(ask(vec!["Read and change all your data on all websites".into(), "Read your browsing history".into()]), &mut engine);
        assert!(panel.size().1 >= one + LINE_H, "a second sentence takes room");
        let parts: Vec<ExtPart> = panel.parts().into_iter().map(|(p, _)| p).collect();
        assert_eq!(parts, [ExtPart::Confirm, ExtPart::Cancel]);
        let (_, confirm) = panel.parts()[0];
        let (_, cancel) = panel.parts()[1];
        assert!(cancel.right() < confirm.x, "no on the left, yes on the right");
        assert!(confirm.right() <= panel.panel().right() - PAD + 0.5);
    }

    #[test]
    fn long_words_wrap_and_stop_at_the_most_lines() {
        let mut engine = TextEngine::new();
        let text = "Read and change all your data on all websites that you visit with this browser, every single one of them";
        let lines = wrap(&mut engine, text, TEXT, REGULAR, 150.0, 2);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines.join(" "), text, "nothing is lost, the last line holds the rest");
        assert!(engine.width(&lines[0], TEXT, REGULAR, 1.0) <= 150.0);
        assert_eq!(wrap(&mut engine, "", TEXT, REGULAR, 150.0, 2), Vec::<String>::new());
        // A word longer than the line stays whole.
        assert_eq!(wrap(&mut engine, "Supercalifragilisticexpialidocious", TEXT, REGULAR, 40.0, 2).len(), 1);
    }
}
