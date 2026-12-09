//! SKANPro's own menus (D-089): the right-click menu of a page, the main
//! menu, a dock tile's menu, SKANFkinAD's. They are drawn by the shell like
//! its panels, in the window over the page, instead of by Windows: a menu
//! springs out of the place it was opened from, its highlight slides from
//! row to row, dips under a press and springs back when let go, and the
//! chosen row blinks once before the menu goes.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR};
use crate::theme::{Rgba, Theme};
use skanpro_core::spring::Spring;
use tiny_skia::Pixmap;

/// One row of a menu, as the app words it.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuRow {
    /// Something to do. `keys`: its shortcut ("Ctrl+R"), or nothing.
    /// `more`: it opens more rows (a submenu) in place of these.
    /// `checked`: a tick before it.
    Item { icon: Option<Icon>, label: String, keys: String, enabled: bool, more: bool, checked: bool },
    /// Words that cannot be picked.
    Words(String),
    Rule,
}

impl MenuRow {
    /// A plain row: words, nothing more.
    pub fn item(label: &str) -> Self {
        Self::Item { icon: None, label: label.to_string(), keys: String::new(), enabled: true, more: false, checked: false }
    }

    fn pickable(&self) -> bool {
        matches!(self, Self::Item { enabled: true, .. })
    }

    fn height(&self) -> f32 {
        match self {
            Self::Item { .. } => ROW_H,
            Self::Words(_) => WORDS_H,
            Self::Rule => RULE_H,
        }
    }
}

/// Where a menu opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuAnchor {
    /// Where a page was right-clicked: the menu's corner there, the corner
    /// that keeps it inside the window.
    Point { x: f32, y: f32 },
    /// Under a button, right edges in line.
    Below { right: f32, top: f32 },
    /// Above a tile of the dock, left edges in line.
    Above { left: f32, bottom: f32 },
}

/// Room around the menu for its shadow (as the panels leave).
pub const MARGIN: f32 = 16.0;
const PAD: f32 = 6.0;
const ROW_H: f32 = 32.0;
const RULE_H: f32 = 9.0;
const WORDS_H: f32 = 28.0;
const RADIUS: f32 = 12.0;
const MIN_W: f32 = 196.0;
const MAX_W: f32 = 360.0;
const TEXT: f32 = 13.0;
const KEYS: f32 = 12.0;
/// The window's edge is kept this far away.
const EDGE: f32 = 6.0;
/// How long the chosen row blinks before the menu goes, in seconds.
pub const BLINK: f32 = 0.09;
/// How deep a pressed row dips.
const DIP: f32 = 0.95;

pub struct PopMenu {
    pub rows: Vec<MenuRow>,
    pub open: bool,
    /// The body (without its shadow), in window coordinates.
    body: RectF,
    /// Where it grows from, relative to the body's top left corner.
    origin: (f32, f32),
    /// The row under the pointer or chosen with the keys.
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
    /// 0 closed, 1 open; bouncy.
    pop: Spring,
    /// Where the highlight is: the top of its row, from the body's top.
    glide: Spring,
    /// How lit the highlight is.
    lit: Spring,
    /// How big it is: dips under a press, springs back.
    squash: Spring,
    /// The row chosen, and how much longer it blinks.
    chosen: Option<(usize, f32)>,
    /// A tick before some rows, or an icon: their column is there.
    marks: bool,
}

impl Default for PopMenu {
    fn default() -> Self {
        Self {
            rows: Vec::new(),
            open: false,
            body: RectF::new(0.0, 0.0, MIN_W, 0.0),
            origin: (0.0, 0.0),
            hover: None,
            pressed: None,
            pop: Spring::bouncy(0.0),
            glide: Spring::with(0.0, 700.0, 38.0),
            lit: Spring::snappy(0.0),
            squash: Spring::bouncy(1.0),
            chosen: None,
            marks: false,
        }
    }
}

/// What a key did to an open menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    /// Nothing more to do: the highlight moved, or the key was not for it.
    Moved,
    /// Escape: the menu is to close with nothing chosen.
    Dismiss,
}

impl PopMenu {
    /// Open with `rows` at `anchor`, inside a window `window` big (logical
    /// pixels).
    pub fn open(&mut self, rows: Vec<MenuRow>, anchor: MenuAnchor, window: (f32, f32), engine: &mut TextEngine, scale: f32, reduce_motion: bool) {
        self.marks = rows.iter().any(|row| matches!(row, MenuRow::Item { icon: Some(_), .. } | MenuRow::Item { checked: true, .. }));
        let w = self.measure(&rows, engine, scale);
        let h = PAD * 2.0 + rows.iter().map(MenuRow::height).sum::<f32>();
        self.rows = rows;
        let (ww, wh) = window;
        let fit_x = |x: f32| x.min(ww - EDGE - w).max(EDGE);
        let fit_y = |y: f32| y.min(wh - EDGE - h).max(EDGE);
        // The body's place, and the point of it nearest to where it opens
        // from: the menu grows out of that point.
        let (x, y, ox, oy) = match anchor {
            MenuAnchor::Point { x: px, y: py } => {
                let left = if px + w > ww - EDGE && px - w >= EDGE { px - w } else { fit_x(px) };
                let top = if py + h > wh - EDGE && py - h >= EDGE { py - h } else { fit_y(py) };
                (left, top, (px - left).clamp(0.0, w), (py - top).clamp(0.0, h))
            }
            MenuAnchor::Below { right, top } => {
                let left = fit_x(right - w);
                (left, fit_y(top), (right - left).clamp(0.0, w), 0.0)
            }
            MenuAnchor::Above { left, bottom } => {
                let left = fit_x(left);
                let top = fit_y(bottom - h);
                (left, top, 0.0, h)
            }
        };
        self.body = RectF::new(x, y, w, h);
        self.origin = (ox, oy);
        self.open = true;
        self.hover = None;
        self.pressed = None;
        self.chosen = None;
        self.lit.jump(0.0);
        self.squash.jump(1.0);
        if reduce_motion {
            self.pop.jump(1.0);
        } else {
            self.pop = Spring { target: 1.0, ..Spring::bouncy(0.0) };
        }
    }

    fn measure(&self, rows: &[MenuRow], engine: &mut TextEngine, scale: f32) -> f32 {
        let lead = if self.marks { 40.0 } else { 14.0 };
        let widest = rows
            .iter()
            .map(|row| match row {
                MenuRow::Item { label, keys, more, .. } => {
                    let keys = if keys.is_empty() { 0.0 } else { 28.0 + engine.width(keys, KEYS, REGULAR, scale) };
                    let more = if *more { 22.0 } else { 0.0 };
                    lead + engine.width(label, TEXT, REGULAR, scale) + keys + more + 16.0
                }
                MenuRow::Words(text) => 28.0 + engine.width(text, KEYS, REGULAR, scale),
                MenuRow::Rule => 0.0,
            })
            .fold(0.0, f32::max);
        (widest + PAD * 2.0).clamp(MIN_W, MAX_W).ceil()
    }

    pub fn close(&mut self) {
        self.open = false;
        self.hover = None;
        self.pressed = None;
        self.chosen = None;
        self.pop.jump(0.0);
    }

    /// The whole picture's size, its shadow included.
    pub fn size(&self) -> (f32, f32) {
        (self.body.w + 2.0 * MARGIN, self.body.h + 2.0 * MARGIN)
    }

    /// Where the picture goes, in window coordinates.
    pub fn rect(&self) -> RectF {
        RectF::new(self.body.x - MARGIN, self.body.y - MARGIN, self.body.w + 2.0 * MARGIN, self.body.h + 2.0 * MARGIN)
    }

    /// The body, in the picture's coordinates.
    pub fn panel(&self) -> RectF {
        RectF::new(MARGIN, MARGIN, self.body.w, self.body.h)
    }

    /// Each row's place in the picture.
    fn row_rects(&self) -> Vec<RectF> {
        let p = self.panel();
        let mut y = p.y + PAD;
        self.rows
            .iter()
            .map(|row| {
                let r = RectF::new(p.x + PAD, y, p.w - 2.0 * PAD, row.height());
                y += row.height();
                r
            })
            .collect()
    }

    /// The rows that can be picked, by number, with their places.
    pub fn parts(&self) -> Vec<(usize, RectF)> {
        self.row_rects().into_iter().enumerate().filter(|(i, _)| self.rows[*i].pickable()).collect()
    }

    /// The row that can be picked at this point of the picture.
    pub fn row_at(&self, x: f32, y: f32) -> Option<usize> {
        self.parts().into_iter().find(|(_, r)| r.contains(x, y)).map(|(i, _)| i)
    }

    /// The pointer is over `row` (or over none).
    pub fn hover_row(&mut self, row: Option<usize>) {
        if self.chosen.is_some() || row == self.hover {
            return;
        }
        self.hover = row;
        self.light(row);
    }

    fn light(&mut self, row: Option<usize>) {
        match row {
            Some(i) => {
                let top = self.row_rects()[i].y - self.panel().y;
                if self.lit.value < 0.05 {
                    // From nothing: the highlight appears on its row.
                    self.glide.jump(top);
                } else {
                    self.glide.set(top);
                }
                self.lit.set(1.0);
            }
            None => self.lit.set(0.0),
        }
    }

    pub fn press(&mut self, row: Option<usize>) {
        if self.chosen.is_some() {
            return;
        }
        self.pressed = row;
        if row.is_some() {
            self.hover_row(row);
            self.squash.set(DIP);
        }
    }

    /// The press ends over `row`. The row is chosen when it is the one
    /// pressed: it blinks, and `tick` hands it over once it has.
    pub fn release(&mut self, row: Option<usize>) {
        let pressed = self.pressed.take();
        self.squash.set(1.0);
        if let (Some(p), Some(r)) = (pressed, row) {
            if p == r && self.rows[r].pickable() {
                self.choose(r);
            }
        }
    }

    fn choose(&mut self, row: usize) {
        self.hover = Some(row);
        self.light(Some(row));
        self.chosen = Some((row, BLINK));
    }

    /// Up and Down walk the rows that can be picked, Enter chooses,
    /// Escape dismisses.
    pub fn key(&mut self, key: crate::EditKey) -> MenuKey {
        if self.chosen.is_some() {
            return MenuKey::Moved;
        }
        let pickable: Vec<usize> = (0..self.rows.len()).filter(|i| self.rows[*i].pickable()).collect();
        match key {
            crate::EditKey::Escape => return MenuKey::Dismiss,
            crate::EditKey::Down | crate::EditKey::Up if !pickable.is_empty() => {
                let down = key == crate::EditKey::Down;
                let next = match self.hover.and_then(|h| pickable.iter().position(|i| *i == h)) {
                    None if down => pickable[0],
                    None => pickable[pickable.len() - 1],
                    Some(at) if down => pickable[(at + 1) % pickable.len()],
                    Some(at) => pickable[(at + pickable.len() - 1) % pickable.len()],
                };
                self.hover = Some(next);
                self.light(Some(next));
            }
            crate::EditKey::Enter => {
                if let Some(row) = self.hover.filter(|h| pickable.contains(h)) {
                    // A key gives no press to feel: the row dips and comes
                    // back as it blinks.
                    self.squash.velocity = -2.5;
                    self.choose(row);
                }
            }
            _ => {}
        }
        MenuKey::Moved
    }

    /// Advance the springs and the blink. Returns whether something moves,
    /// and the row chosen once its blink is over.
    pub fn tick(&mut self, dt: f32, reduce_motion: bool) -> (bool, Option<usize>) {
        let mut moving = false;
        for s in [&mut self.pop, &mut self.glide, &mut self.lit, &mut self.squash] {
            if reduce_motion {
                s.jump(s.target);
            } else {
                moving |= s.step(dt);
            }
        }
        let mut picked = None;
        if let Some((row, left)) = self.chosen {
            let left = if reduce_motion { 0.0 } else { left - dt };
            if left <= 0.0 {
                picked = Some(row);
                self.close();
            } else {
                self.chosen = Some((row, left));
                moving = true;
            }
        }
        (moving, picked)
    }

    pub fn paint(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        canvas.clear(Rgba(0, 0, 0, 0));
        if !self.open {
            return;
        }
        let full = self.panel();
        let k = self.pop.value.clamp(0.0, 1.12);
        let fade = (k * 2.2).clamp(0.0, 1.0);
        // Grows from 86 % of its size, out of the point it opened from,
        // a little past its size and back.
        let grow = 0.86 + 0.14 * k;
        let (ox, oy) = (full.x + self.origin.0, full.y + self.origin.1);
        let r = RectF::new(ox + (full.x - ox) * grow, oy + (full.y - oy) * grow, full.w * grow, full.h * grow);
        canvas.shadow(r, RADIUS * grow, 14.0, 5.0, Rgba(0, 0, 0, if theme.dark { 130 } else { 64 }).alpha(fade));
        if (grow - 1.0).abs() < 0.002 && fade >= 1.0 {
            self.paint_body(canvas, engine, theme, full);
            return;
        }
        // On the move: the body is painted at its size on a picture of its
        // own, which is laid where it is now, at the size it has now.
        let s = canvas.scale;
        let Some(mut body) = Pixmap::new(((full.w * s).ceil() as u32).max(1), ((full.h * s).ceil() as u32).max(1)) else { return };
        {
            let mut inner = Canvas::new(&mut body, s);
            self.paint_body(&mut inner, engine, theme, RectF::new(0.0, 0.0, full.w, full.h));
        }
        canvas.image(&body, RectF::new(r.x, r.y, body.width() as f32 / s * grow, body.height() as f32 / s * grow), fade);
    }

    /// The body itself, its top left corner at `at`'s.
    fn paint_body(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, at: RectF) {
        canvas.rrect(at, RADIUS, theme.bg_top);
        canvas.rrect(at, RADIUS, theme.surface_focus.alpha(0.35));
        canvas.rrect_stroke(at, RADIUS, 1.0, theme.hairline);
        let dx = at.x - self.panel().x;
        let dy = at.y - self.panel().y;
        let rows = self.row_rects();
        // The highlight: on the row of the pointer, sliding between rows,
        // dipping under a press; it blinks out and back when a row is chosen.
        let blink = match self.chosen {
            Some((_, left)) => {
                let t = 1.0 - left / BLINK;
                if (0.3..0.65).contains(&t) {
                    0.25
                } else {
                    1.0
                }
            }
            None => 1.0,
        };
        let lit = self.lit.value.clamp(0.0, 1.0) * blink;
        if lit > 0.01 {
            let y = at.y + self.glide.value;
            let base = RectF::new(at.x + PAD, y, at.w - 2.0 * PAD, ROW_H);
            let fill = if self.pressed.is_some() || self.chosen.is_some() { theme.pressed } else { theme.hover };
            canvas.rrect(base.scaled(self.squash.value), 8.0, fill.alpha(lit));
        }
        let lead = if self.marks { 40.0 } else { 14.0 };
        for (i, row) in self.rows.iter().enumerate() {
            let r = rows[i].offset(dx, dy);
            match row {
                MenuRow::Item { icon, label, keys, enabled, more, checked } => {
                    // The row under a press dips with its highlight.
                    let pressed = self.pressed == Some(i) || self.chosen.is_some_and(|(c, _)| c == i);
                    let r = if pressed { r.scaled(self.squash.value) } else { r };
                    let ink = if *enabled { theme.ink } else { theme.ink3 };
                    let mark = if *checked { Some(Icon::Check) } else { *icon };
                    if let Some(mark) = mark {
                        icons::draw(canvas, mark, RectF::new(r.x + 6.0, r.y, 24.0, r.h), 15.0, if *enabled { theme.ink2 } else { theme.ink3 });
                    }
                    let keys_w = if keys.is_empty() { 0.0 } else { engine.width(keys, KEYS, REGULAR, canvas.scale) };
                    let right = r.right() - 10.0 - if *more { 16.0 } else { 0.0 };
                    let room = (right - keys_w - if keys_w > 0.0 { 20.0 } else { 0.0 }) - (r.x + lead - PAD);
                    engine.draw(canvas, label, r.x + lead - PAD, r.cy(), TEXT, REGULAR, ink, Some(room.max(20.0)));
                    if keys_w > 0.0 {
                        engine.draw(canvas, keys, right - keys_w, r.cy(), KEYS, REGULAR, theme.ink3, Some(keys_w + 1.0));
                    }
                    if *more {
                        icons::draw(canvas, Icon::Forward, RectF::new(r.right() - 24.0, r.y, 16.0, r.h), 12.0, theme.ink3);
                    }
                }
                MenuRow::Words(text) => {
                    engine.draw(canvas, text, r.x + 8.0, r.cy(), KEYS, REGULAR, theme.ink3, Some(r.w - 16.0));
                }
                MenuRow::Rule => {
                    canvas.rect(RectF::new(r.x + 6.0, r.cy().floor(), r.w - 12.0, 1.0), theme.hairline);
                }
            }
        }
    }

    #[cfg(test)]
    pub fn body(&self) -> RectF {
        self.body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EditKey;

    fn rows() -> Vec<MenuRow> {
        let off = MenuRow::Item { icon: None, label: "Tiến tới".into(), keys: String::new(), enabled: false, more: false, checked: false };
        vec![MenuRow::item("Quay lại"), MenuRow::Rule, off, MenuRow::item("Tải lại")]
    }

    /// Two seconds of frames at 60 Hz.
    fn settle(menu: &mut PopMenu) -> Option<usize> {
        (0..120).find_map(|_| menu.tick(1.0 / 60.0, false).1)
    }

    fn opened(anchor: MenuAnchor) -> PopMenu {
        let mut menu = PopMenu::default();
        menu.open(rows(), anchor, (800.0, 600.0), &mut TextEngine::new(), 1.0, false);
        menu
    }

    #[test]
    fn a_menu_opens_where_it_was_asked_for_and_stays_in_the_window() {
        let menu = opened(MenuAnchor::Point { x: 100.0, y: 120.0 });
        assert_eq!((menu.body().x, menu.body().y), (100.0, 120.0));
        // Near the right and bottom edges it opens to the left and upwards,
        // its corner still at the click.
        let menu = opened(MenuAnchor::Point { x: 790.0, y: 590.0 });
        assert_eq!(menu.body().right(), 790.0);
        assert_eq!(menu.body().bottom(), 590.0);
        assert_eq!(menu.origin, (menu.body().w, menu.body().h));
        // Under a button: right edges in line.
        let menu = opened(MenuAnchor::Below { right: 780.0, top: 44.0 });
        assert_eq!((menu.body().right(), menu.body().y), (780.0, 44.0));
        // Above a tile: left edges in line, the bottom on the tile.
        let menu = opened(MenuAnchor::Above { left: 300.0, bottom: 540.0 });
        assert_eq!((menu.body().x, menu.body().bottom()), (300.0, 540.0));
    }

    #[test]
    fn a_row_is_chosen_by_a_press_and_a_release_on_it_after_its_blink() {
        let mut menu = opened(MenuAnchor::Point { x: 100.0, y: 100.0 });
        let parts = menu.parts();
        // The rule and the row that cannot be done are no parts.
        assert_eq!(parts.iter().map(|(i, _)| *i).collect::<Vec<_>>(), vec![0, 3]);
        let (_, r) = parts[1];
        assert_eq!(menu.row_at(r.cx(), r.cy()), Some(3));
        menu.press(Some(3));
        assert_eq!(menu.squash.target, DIP);
        // Let go somewhere else: nothing.
        menu.release(Some(0));
        assert_eq!(settle(&mut menu), None);
        assert!(menu.open);
        menu.press(Some(3));
        menu.release(Some(3));
        // The blink first, then the row.
        assert_eq!(menu.tick(BLINK / 2.0, false).1, None);
        assert!(menu.open);
        assert_eq!(menu.tick(BLINK, false).1, Some(3));
        assert!(!menu.open);
    }

    #[test]
    fn the_keys_walk_the_rows_that_can_be_picked() {
        let mut menu = opened(MenuAnchor::Point { x: 100.0, y: 100.0 });
        assert_eq!(menu.key(EditKey::Down), MenuKey::Moved);
        assert_eq!(menu.hover, Some(0));
        menu.key(EditKey::Down);
        assert_eq!(menu.hover, Some(3), "the row that cannot be done is passed over");
        menu.key(EditKey::Down);
        assert_eq!(menu.hover, Some(0), "and round again");
        menu.key(EditKey::Up);
        assert_eq!(menu.hover, Some(3));
        menu.key(EditKey::Enter);
        assert_eq!(settle(&mut menu), Some(3));
        let mut menu = opened(MenuAnchor::Point { x: 100.0, y: 100.0 });
        assert_eq!(menu.key(EditKey::Escape), MenuKey::Dismiss);
    }

    #[test]
    fn the_highlight_slides_to_the_row_under_the_pointer() {
        let mut menu = opened(MenuAnchor::Point { x: 100.0, y: 100.0 });
        menu.hover_row(Some(0));
        let first = menu.glide.value;
        settle(&mut menu);
        menu.hover_row(Some(3));
        let target = menu.glide.target;
        assert!(target > first);
        // It moves there, not jumps.
        menu.tick(0.004, false);
        assert!(menu.glide.value > first && menu.glide.value < target);
        settle(&mut menu);
        assert!((menu.glide.value - target).abs() < 0.05);
    }

    #[test]
    fn it_paints_while_opening_and_at_rest() {
        let mut menu = opened(MenuAnchor::Point { x: 100.0, y: 100.0 });
        let theme = Theme::light();
        let mut engine = TextEngine::new();
        let (w, h) = menu.size();
        let mut px = Pixmap::new(w as u32, h as u32).unwrap();
        menu.tick(0.03, false);
        menu.paint(&mut Canvas::new(&mut px, 1.0), &mut engine, &theme);
        assert!(px.pixels().iter().any(|p| p.alpha() > 0));
        settle(&mut menu);
        menu.paint(&mut Canvas::new(&mut px, 1.0), &mut engine, &theme);
        let body = menu.panel();
        let mid = px.pixel(body.cx() as u32, body.cy() as u32).unwrap();
        assert_eq!(mid.alpha(), 255, "the body is solid at rest");
    }
}
