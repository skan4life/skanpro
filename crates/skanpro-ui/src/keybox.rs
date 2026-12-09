//! Saved passwords in the shell (D-110): the list of accounts that hangs
//! under a sign-in field of a page, and the bubble that asks, after a
//! sign-in, whether to save the password. Both are the browser's own
//! drawing in a window over the page, not part of the page: the page
//! learns nothing of the saved accounts until the person picks one, and
//! cannot press anything here for them.
//!
//! A press is felt: the pressed part sinks a little and springs back.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{Rgba, Theme};
use skanpro_core::spring::Spring;

/// An account in the list, worded by the app.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyRow {
    pub id: u64,
    /// The username, or the app's words for a sign-in without one.
    pub user: String,
    /// Dots for the password, or the site when it is another host's.
    pub detail: String,
    /// The letter on the round tile, and its colour's key.
    pub letter: String,
    pub tint: String,
}

/// What the box shows.
#[derive(Clone, Debug, PartialEq)]
pub enum KeyView {
    /// The accounts for the field the person is in, under that field.
    Pick { rows: Vec<KeyRow>, manage: String },
    /// After a sign-in: keep the password? (`Icon::Key`.) The same bubble
    /// offers to bring things in from another browser (D-113,
    /// `Icon::Download`).
    Save { icon: Icon, title: String, user: String, dots: String, save: String, later: String, never: String },
}

/// The parts that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPart {
    Row(u64),
    Manage,
    Save,
    Later,
    Never,
}

/// Rows shown at most; the rest are on the passwords page.
pub const MAX_ROWS: usize = 4;
pub const MARGIN: f32 = 16.0;
const ROW_H: f32 = 46.0;
const FOOT_H: f32 = 38.0;
const PAD: f32 = 6.0;
pub const SAVE_W: f32 = 330.0;
const SAVE_H: f32 = 158.0;

pub struct KeyBox {
    pub view: Option<KeyView>,
    /// The list's width (the field's, within limits).
    width: f32,
    pub hover: Option<KeyPart>,
    pub pressed: Option<KeyPart>,
    pop: Spring,
    /// How far the pressed part has sunk (0 to 1).
    sink: Spring,
    /// The part that sank last, so that it springs back where it was.
    sunk: Option<KeyPart>,
}

impl Default for KeyBox {
    fn default() -> Self {
        Self { view: None, width: 280.0, hover: None, pressed: None, pop: Spring::bouncy(0.0), sink: Spring::bouncy(0.0), sunk: None }
    }
}

impl KeyBox {
    pub fn open(&self) -> bool {
        self.view.is_some()
    }

    /// Show `view`; a list is `field_w` wide (kept between 240 and 380).
    pub fn show(&mut self, view: KeyView, field_w: f32, reduce_motion: bool) {
        let fresh = self.view.as_ref().map(std::mem::discriminant) != Some(std::mem::discriminant(&view));
        self.width = field_w.clamp(240.0, 380.0);
        self.view = Some(view);
        self.hover = None;
        self.pressed = None;
        if reduce_motion {
            self.pop.jump(1.0);
        } else if fresh {
            self.pop = Spring { target: 1.0, ..Spring::bouncy(0.84) };
        }
    }

    pub fn close(&mut self) {
        self.view = None;
        self.pop.jump(0.0);
        self.sink.jump(0.0);
        self.sunk = None;
    }

    fn rows(&self) -> usize {
        match &self.view {
            Some(KeyView::Pick { rows, .. }) => rows.len().min(MAX_ROWS),
            _ => 0,
        }
    }

    fn body(&self) -> (f32, f32) {
        match &self.view {
            Some(KeyView::Save { .. }) => (SAVE_W, SAVE_H),
            _ => (self.width, PAD + self.rows() as f32 * ROW_H + 1.0 + FOOT_H + PAD),
        }
    }

    /// The whole picture's size, shadow included.
    pub fn size(&self) -> (f32, f32) {
        let (w, h) = self.body();
        (w + 2.0 * MARGIN, h + 2.0 * MARGIN)
    }

    pub fn panel(&self) -> RectF {
        let (w, h) = self.body();
        RectF::new(MARGIN, MARGIN, w, h)
    }

    fn row_rect(&self, i: usize) -> RectF {
        let p = self.panel();
        RectF::new(p.x + PAD, p.y + PAD + i as f32 * ROW_H, p.w - 2.0 * PAD, ROW_H)
    }

    fn foot_rect(&self) -> RectF {
        let p = self.panel();
        RectF::new(p.x + PAD, p.bottom() - PAD - FOOT_H, p.w - 2.0 * PAD, FOOT_H)
    }

    fn save_buttons(&self) -> (RectF, RectF, RectF) {
        let p = self.panel();
        let y = p.bottom() - 14.0 - 34.0;
        let save = RectF::new(p.right() - 16.0 - 92.0, y, 92.0, 34.0);
        let later = RectF::new(save.x - 8.0 - 92.0, y, 92.0, 34.0);
        let never = RectF::new(p.x + 10.0, y, (later.x - 8.0 - p.x - 10.0).max(40.0), 34.0);
        (save, later, never)
    }

    /// Where each part is, in the picture.
    pub fn parts(&self) -> Vec<(KeyPart, RectF)> {
        match &self.view {
            Some(KeyView::Pick { rows, .. }) => {
                let mut out: Vec<(KeyPart, RectF)> = rows.iter().take(MAX_ROWS).enumerate().map(|(i, r)| (KeyPart::Row(r.id), self.row_rect(i))).collect();
                out.push((KeyPart::Manage, self.foot_rect()));
                out
            }
            Some(KeyView::Save { .. }) => {
                let (save, later, never) = self.save_buttons();
                vec![(KeyPart::Save, save), (KeyPart::Later, later), (KeyPart::Never, never)]
            }
            None => Vec::new(),
        }
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<KeyPart> {
        self.parts().into_iter().find(|(_, r)| r.contains(x, y)).map(|(p, _)| p)
    }

    /// The pointer went down on `part` (or nothing).
    pub fn press(&mut self, part: Option<KeyPart>, reduce_motion: bool) {
        self.pressed = part;
        if part.is_some() {
            self.sunk = part;
            if reduce_motion {
                self.sink.jump(0.0);
            } else {
                self.sink.set(1.0);
            }
        }
    }

    /// The pointer came up: the part springs back.
    pub fn release(&mut self) -> Option<KeyPart> {
        self.sink.set(0.0);
        self.pressed.take()
    }

    /// Still opening, or a part still sinking or coming back up.
    pub fn moving(&self) -> bool {
        self.open() && !(self.pop.settled() && self.sink.settled())
    }

    pub fn tick(&mut self, dt: f32, reduce_motion: bool) -> bool {
        if reduce_motion {
            self.pop.jump(self.pop.target);
            self.sink.jump(0.0);
            return false;
        }
        let a = self.pop.step(dt);
        let b = self.sink.step(dt);
        a || b
    }

    /// A part's rectangle as drawn: sunk a little while pressed.
    fn felt(&self, part: KeyPart, r: RectF) -> RectF {
        if self.sunk != Some(part) {
            return r;
        }
        let k = 0.045 * self.sink.value.clamp(0.0, 1.2);
        RectF::new(r.x + r.w * k / 2.0, r.y + r.h * k / 2.0, r.w * (1.0 - k), r.h * (1.0 - k))
    }

    pub fn paint(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        canvas.clear(Rgba(0, 0, 0, 0));
        let Some(view) = &self.view else { return };
        let full = self.panel();
        let k = self.pop.value.clamp(0.0, 1.15);
        let fade = (self.pop.value * 2.0).clamp(0.0, 1.0);
        // The list drops from the field; the bubble pops from its corner.
        let p = match view {
            KeyView::Pick { .. } => RectF::new(full.x, full.y, full.w, full.h * k),
            KeyView::Save { .. } => RectF::new(full.right() - full.w * k, full.y, full.w * k, full.h * k),
        };
        let radius = 16.0;
        canvas.shadow(p, radius, 14.0, 5.0, Rgba(0, 0, 0, if theme.dark { 130 } else { 70 }).alpha(fade));
        canvas.rrect(p, radius, theme.bg_top.alpha(fade));
        canvas.rrect(p, radius, theme.surface_focus.alpha(0.35 * fade));
        canvas.rrect_stroke(p, radius, 1.0, theme.hairline.alpha(fade));
        if k < 0.97 {
            return;
        }
        match view {
            KeyView::Pick { rows, manage } => self.paint_pick(canvas, engine, theme, rows, manage),
            KeyView::Save { icon, title, user, dots, save, later, never } => self.paint_save(canvas, engine, theme, *icon, [title, user, dots, save, later, never]),
        }
    }

    fn back(&self, canvas: &mut Canvas, theme: &Theme, part: KeyPart, r: RectF, radius: f32) {
        let r = self.felt(part, r);
        if self.pressed == Some(part) {
            canvas.rrect(r, radius, theme.pressed);
        } else if self.hover == Some(part) {
            canvas.rrect(r, radius, theme.hover);
        }
    }

    fn paint_pick(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, rows: &[KeyRow], manage: &str) {
        for (i, row) in rows.iter().take(MAX_ROWS).enumerate() {
            let part = KeyPart::Row(row.id);
            let base = self.row_rect(i);
            self.back(canvas, theme, part, base, 12.0);
            let r = self.felt(part, base);
            let tint = theme.tint_for(&row.tint);
            let (cx, cy) = (r.x + 22.0, r.cy());
            canvas.circle(cx, cy, 15.0, tint.alpha(if theme.dark { 0.34 } else { 0.2 }));
            let w = engine.width(&row.letter, 13.0, SEMIBOLD, canvas.scale);
            engine.draw(canvas, &row.letter, cx - w / 2.0, cy, 13.0, SEMIBOLD, tint.mix(theme.ink, 0.35), Some(24.0));
            let x = r.x + 46.0;
            let room = r.right() - 10.0 - x;
            engine.draw(canvas, &row.user, x, r.y + 16.0, 13.5, SEMIBOLD, theme.ink, Some(room));
            engine.draw(canvas, &row.detail, x, r.y + 32.0, 12.0, REGULAR, theme.ink3, Some(room));
        }
        let p = self.panel();
        let rule_y = self.foot_rect().y - 1.0;
        canvas.rect(RectF::new(p.x + 14.0, rule_y, p.w - 28.0, 1.0), theme.hairline);
        let base = self.foot_rect();
        self.back(canvas, theme, KeyPart::Manage, base, 10.0);
        let r = self.felt(KeyPart::Manage, base);
        icons::draw(canvas, Icon::Key, RectF::new(r.x + 10.0, r.y, 24.0, r.h), 15.0, theme.ink2);
        engine.draw(canvas, manage, r.x + 42.0, r.cy(), 13.0, REGULAR, theme.ink2, Some(r.w - 50.0));
    }

    fn paint_save(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, icon: Icon, words: [&String; 6]) {
        let [title, user, dots, save, later, never] = words;
        let p = self.panel();
        // The key (or the arrow) on a round tile of the accent, then the
        // question.
        canvas.circle(p.x + 30.0, p.y + 30.0, 16.0, theme.accent.alpha(if theme.dark { 0.3 } else { 0.16 }));
        icons::draw(canvas, icon, RectF::new(p.x + 14.0, p.y + 14.0, 32.0, 32.0), 17.0, theme.accent.mix(theme.ink, 0.25));
        engine.draw(canvas, title, p.x + 56.0, p.y + 30.0, 14.5, SEMIBOLD, theme.ink, Some(p.w - 70.0));
        // What would be kept: the name and the password's dots.
        let card = RectF::new(p.x + 14.0, p.y + 56.0, p.w - 28.0, 42.0);
        canvas.rrect(card, 11.0, theme.hover);
        // The right-hand words take what they need (at most a third and a
        // bit); the left-hand ones get the rest.
        let dw = if dots.is_empty() { 0.0 } else { engine.width(dots, 13.0, SEMIBOLD, canvas.scale).min(card.w * 0.36) };
        let gap = if dw > 0.0 { 10.0 } else { 0.0 };
        engine.draw(canvas, user, card.x + 12.0, card.cy(), 13.0, REGULAR, theme.ink, Some(card.w - 24.0 - dw - gap));
        if dw > 0.0 {
            engine.draw(canvas, dots, card.right() - 12.0 - dw, card.cy(), 13.0, SEMIBOLD, theme.ink2, Some(dw + 1.0));
        }
        let (save_r, later_r, never_r) = self.save_buttons();
        // "Never for this site", quiet, on the left.
        self.back(canvas, theme, KeyPart::Never, never_r, 10.0);
        let r = self.felt(KeyPart::Never, never_r);
        engine.draw(canvas, never, r.x + 8.0, r.cy(), 12.0, REGULAR, theme.ink3, Some(r.w - 12.0));
        // "Later": a plain button.
        let r = self.felt(KeyPart::Later, later_r);
        canvas.rrect(r, 11.0, if self.pressed == Some(KeyPart::Later) { theme.pressed } else if self.hover == Some(KeyPart::Later) { theme.hover.mix(theme.pressed, 0.5) } else { theme.hover });
        let w = engine.width(later, 13.0, SEMIBOLD, canvas.scale).min(r.w - 12.0);
        engine.draw(canvas, later, r.cx() - w / 2.0, r.cy(), 13.0, SEMIBOLD, theme.ink, Some(w + 1.0));
        // "Save": the one with the accent.
        let r = self.felt(KeyPart::Save, save_r);
        let fill = if self.pressed == Some(KeyPart::Save) { theme.accent.mix(theme.ink, 0.18) } else if self.hover == Some(KeyPart::Save) { theme.accent.mix(theme.ink, 0.08) } else { theme.accent };
        canvas.rrect(r, 11.0, fill);
        let a = theme.accent;
        let luma = 0.2126 * f32::from(a.0) + 0.7152 * f32::from(a.1) + 0.0722 * f32::from(a.2);
        let on_accent = if luma > 150.0 { Rgba(16, 16, 20, 255) } else { Rgba(255, 255, 255, 255) };
        let w = engine.width(save, 13.0, SEMIBOLD, canvas.scale).min(r.w - 12.0);
        engine.draw(canvas, save, r.cx() - w / 2.0, r.cy(), 13.0, SEMIBOLD, on_accent, Some(w + 1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: u64) -> Vec<KeyRow> {
        (1..=n).map(|id| KeyRow { id, user: format!("user{id}"), detail: "••••••••".into(), letter: "U".into(), tint: "a.example".into() }).collect()
    }

    #[test]
    fn the_list_shows_four_accounts_and_the_way_to_the_rest() {
        let mut b = KeyBox::default();
        b.show(KeyView::Pick { rows: rows(6), manage: "Manage".into() }, 300.0, true);
        let parts: Vec<KeyPart> = b.parts().into_iter().map(|(p, _)| p).collect();
        assert_eq!(parts, vec![KeyPart::Row(1), KeyPart::Row(2), KeyPart::Row(3), KeyPart::Row(4), KeyPart::Manage]);
        let (_, second) = b.parts()[1];
        assert_eq!(b.part_at(second.cx(), second.cy()), Some(KeyPart::Row(2)));
        assert_eq!(b.size().0, 300.0 + 2.0 * MARGIN);
        b.show(KeyView::Pick { rows: rows(1), manage: "Manage".into() }, 90.0, true);
        assert_eq!(b.size().0, 240.0 + 2.0 * MARGIN, "never narrower than its words need");
    }

    #[test]
    fn the_bubble_has_its_three_answers_and_a_press_sinks_and_comes_back() {
        let mut b = KeyBox::default();
        let words = |s: &str| s.to_string();
        b.show(KeyView::Save { icon: Icon::Key, title: words("Save?"), user: words("ann"), dots: words("••••"), save: words("Save"), later: words("Later"), never: words("Never") }, 0.0, false);
        let parts: Vec<KeyPart> = b.parts().into_iter().map(|(p, _)| p).collect();
        assert_eq!(parts, vec![KeyPart::Save, KeyPart::Later, KeyPart::Never]);
        let (_, save) = b.parts()[0];
        b.press(b.part_at(save.cx(), save.cy()), false);
        for _ in 0..6 {
            b.tick(1.0 / 60.0, false);
        }
        assert!(b.felt(KeyPart::Save, save).w < save.w, "pressed, it sinks");
        assert_eq!(b.release(), Some(KeyPart::Save));
        for _ in 0..120 {
            b.tick(1.0 / 60.0, false);
        }
        assert!((b.felt(KeyPart::Save, save).w - save.w).abs() < 0.5, "and springs back");
        b.close();
        assert!(!b.open());
        assert!(b.parts().is_empty());
    }
}
