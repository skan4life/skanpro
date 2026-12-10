//! The history panel (D-170): the latest pages in a small panel under the
//! main menu's button instead of a tab of their own, as Edge does. A search
//! box at its top has the keyboard from the start, so typing narrows the
//! list at once; the pages come grouped by day, each with its site's icon.
//! A press opens a page in the tab in front, the middle button (or Ctrl) in
//! a new tab behind it. It pops open like the downloads panel, into the
//! same window over the page, and goes with a press anywhere else, Escape,
//! a change of tab or the window losing the keyboard: there is no X.

use crate::canvas::{Canvas, RectF};
use crate::field::{FieldEvent, TextField};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{Rgba, Theme};
use crate::{Clipboard, EditKey, Mods};
use skanpro_core::spring::Spring;
use std::rc::Rc;
use tiny_skia::Pixmap;

/// One page, worded by the app.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryRow {
    pub title: String,
    /// The site as people read it ("youtube.com").
    pub site: String,
    /// When, by the clock ("14:05").
    pub time: String,
    /// The site's icon, when SKANPro has seen one; else its first letter.
    pub icon: Option<Rc<Pixmap>>,
    pub letter: String,
}

/// The pages of one day, newest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryDay {
    /// "Hôm nay", "Hôm qua", "Thứ Hai", "7/12/2026".
    pub label: String,
    pub rows: Vec<HistoryRow>,
}

/// What the panel says, worded by the app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HistoryInfo {
    pub title: String,
    /// In the empty search box.
    pub placeholder: String,
    /// Said when there is nothing, or nothing matches.
    pub empty: String,
    /// The way to the history page.
    pub show_all: String,
    /// The days, newest first.
    pub days: Vec<HistoryDay>,
}

impl HistoryInfo {
    /// How many pages, over all days.
    pub fn len(&self) -> usize {
        self.days.iter().map(|d| d.rows.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The parts of the panel that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryPart {
    /// The search box.
    Field,
    /// The small x that empties it.
    Clear,
    /// A page, by its place in the whole list (days counted through).
    Row(usize),
    /// Taking that page off the history.
    Remove(usize),
    /// The history page.
    ShowAll,
}

/// What a key or a press in the panel asks of its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryAsk {
    /// The search box's text changed: the pages that match, please.
    Query(String),
    /// Open this page (Enter on it).
    Open(usize),
    /// Put the panel away (Escape with an empty box).
    Close,
}

pub const WIDTH: f32 = 372.0;
/// Room around the panel for its shadow (the same as the others').
pub const MARGIN: f32 = 16.0;
const HEAD_H: f32 = 48.0;
const FIELD_H: f32 = 36.0;
const FIELD_GAP: f32 = 8.0;
const DAY_H: f32 = 30.0;
const ROW_H: f32 = 48.0;
const FOOT_H: f32 = 52.0;
/// The tallest the panel gets, however tall the window.
const MAX_H: f32 = 620.0;
/// The list is never shorter than this many rows.
const MIN_ROWS: f32 = 3.0;
const SMALL: f32 = 28.0;
pub const TEXT_SIZE: f32 = 13.5;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Item {
    Day(usize),
    Row(usize),
}

pub struct HistoryPanel {
    pub info: HistoryInfo,
    pub open: bool,
    pub hover: Option<HistoryPart>,
    pub pressed: Option<HistoryPart>,
    /// The search box.
    pub field: TextField,
    /// The search box has the keyboard.
    pub focused: bool,
    /// The row the arrow keys are on.
    pub selected: Option<usize>,
    pop: Spring,
    /// The pressed part gives a little under the finger and springs back.
    squeeze: Spring,
    squeezed: Option<HistoryPart>,
    scroll: f32,
    /// How tall the panel may be (from under the top bar to above the dock).
    room: f32,
    /// The panel's height while it is open: it does not jump as the list
    /// narrows under typing.
    height: f32,
    placed: Vec<(Item, f32, f32)>,
    content_h: f32,
}

impl Default for HistoryPanel {
    fn default() -> Self {
        Self {
            info: HistoryInfo::default(),
            open: false,
            hover: None,
            pressed: None,
            field: TextField::default(),
            focused: false,
            selected: None,
            pop: Spring::bouncy(0.0),
            squeeze: Spring::bouncy(1.0),
            squeezed: None,
            scroll: 0.0,
            room: MAX_H,
            height: 0.0,
            placed: Vec::new(),
            content_h: 0.0,
        }
    }
}

impl HistoryPanel {
    /// How tall the panel may be.
    pub fn set_room(&mut self, room: f32) {
        self.room = room.max(HEAD_H + FIELD_H + FIELD_GAP + FOOT_H + ROW_H);
        if self.open {
            self.height = self.height.min(self.max_h());
            self.scroll = self.scroll.min(self.max_scroll());
        }
    }

    fn max_h(&self) -> f32 {
        self.room.min(MAX_H)
    }

    /// The whole picture's size, shadow included.
    pub fn size(&self) -> (f32, f32) {
        (WIDTH + 2.0 * MARGIN, self.height + 2.0 * MARGIN)
    }

    pub fn panel(&self) -> RectF {
        RectF::new(MARGIN, MARGIN, WIDTH, self.height)
    }

    fn field_rect(&self) -> RectF {
        let p = self.panel();
        RectF::new(p.x + 12.0, p.y + HEAD_H, p.w - 24.0, FIELD_H)
    }

    /// Where the typed text goes, inside the box.
    pub fn text_area(&self) -> RectF {
        let f = self.field_rect();
        RectF::new(f.x + 36.0, f.y, f.w - 36.0 - 34.0, f.h)
    }

    fn clear_rect(&self) -> RectF {
        let f = self.field_rect();
        RectF::new(f.right() - 32.0, f.cy() - 13.0, 26.0, 26.0)
    }

    /// The band the pages scroll in.
    fn list(&self) -> RectF {
        let p = self.panel();
        let top = p.y + HEAD_H + FIELD_H + FIELD_GAP;
        RectF::new(p.x, top, p.w, (p.bottom() - FOOT_H - top).max(0.0))
    }

    fn foot_rect(&self) -> RectF {
        let p = self.panel();
        RectF::new(p.x + 8.0, p.bottom() - FOOT_H + 8.0, p.w - 16.0, FOOT_H - 16.0)
    }

    fn lay_out(&mut self) {
        self.placed.clear();
        let mut y = 0.0;
        let mut n = 0;
        for (d, day) in self.info.days.iter().enumerate() {
            if day.rows.is_empty() {
                continue;
            }
            self.placed.push((Item::Day(d), y, DAY_H));
            y += DAY_H;
            for _ in &day.rows {
                self.placed.push((Item::Row(n), y, ROW_H));
                y += ROW_H;
                n += 1;
            }
        }
        self.content_h = y + 6.0;
    }

    fn max_scroll(&self) -> f32 {
        (self.content_h - self.list().h).max(0.0)
    }

    pub fn open_with(&mut self, info: HistoryInfo, reduce_motion: bool) {
        self.field.set_text("");
        self.focused = true;
        self.selected = None;
        self.scroll = 0.0;
        self.info = info;
        self.lay_out();
        let fixed = HEAD_H + FIELD_H + FIELD_GAP + FOOT_H;
        let list = self.content_h.max(MIN_ROWS * ROW_H + DAY_H);
        self.height = (fixed + list).min(self.max_h());
        self.open = true;
        self.hover = None;
        self.pressed = None;
        self.squeezed = None;
        self.squeeze.jump(1.0);
        if reduce_motion {
            self.pop.jump(1.0);
        } else {
            self.pop = Spring { target: 1.0, ..Spring::bouncy(0.82) };
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.focused = false;
        self.pop.jump(0.0);
    }

    /// The pages that match the box's text now. The list starts at its top
    /// again unless only words changed (a page taken off).
    pub fn update(&mut self, info: HistoryInfo) {
        let same_pages = info.len() == self.info.len();
        self.info = info;
        self.lay_out();
        if !same_pages {
            self.selected = None;
        }
        let n = self.info.len();
        self.selected = self.selected.filter(|i| *i < n);
        self.scroll = self.scroll.min(self.max_scroll());
    }

    /// A page was taken off: what was under it moves up, the scroll stays.
    pub fn removed(&mut self, info: HistoryInfo) {
        let selected = self.selected;
        self.update(info);
        self.selected = selected.filter(|i| *i < self.info.len());
    }

    #[cfg(test)]
    fn row(&self, index: usize) -> Option<&HistoryRow> {
        self.info.days.iter().flat_map(|d| d.rows.iter()).nth(index)
    }

    /// Where a placed item is now, in the picture (scrolled).
    fn item_rect(&self, y: f32, h: f32) -> RectF {
        let l = self.list();
        RectF::new(l.x + 8.0, l.y + y - self.scroll, l.w - 16.0, h)
    }

    #[cfg(test)]
    fn row_rect(&self, index: usize) -> Option<RectF> {
        self.placed.iter().find(|(item, ..)| *item == Item::Row(index)).map(|(_, y, h)| self.item_rect(*y, *h))
    }

    fn remove_rect(row: RectF) -> RectF {
        RectF::new(row.right() - 8.0 - SMALL, row.cy() - SMALL / 2.0, SMALL, SMALL)
    }

    /// Where each part is, in the picture: the rows in sight only.
    pub fn parts(&self) -> Vec<(HistoryPart, RectF)> {
        let mut out = vec![(HistoryPart::Field, self.field_rect())];
        if !self.field.text().is_empty() {
            out.insert(0, (HistoryPart::Clear, self.clear_rect()));
        }
        let l = self.list();
        for (item, y, h) in &self.placed {
            if let Item::Row(i) = *item {
                let r = self.item_rect(*y, *h);
                // Half a row in sight is enough to be pressed; the rest of it
                // is under the box or the foot, which take the press there.
                if r.bottom() <= l.y + 8.0 || r.y >= l.bottom() - 8.0 {
                    continue;
                }
                out.push((HistoryPart::Remove(i), Self::remove_rect(r)));
                out.push((HistoryPart::Row(i), r));
            }
        }
        out.push((HistoryPart::ShowAll, self.foot_rect()));
        out
    }

    /// The small buttons come first in `parts`, so a press on one is not
    /// taken for a press on its row; a row's x only counts while the
    /// pointer is on that row (it shows only then).
    pub fn part_at(&self, x: f32, y: f32) -> Option<HistoryPart> {
        let l = self.list();
        let in_list = l.contains(x, y);
        self.parts()
            .into_iter()
            .filter(|(p, _)| !matches!(p, HistoryPart::Row(_) | HistoryPart::Remove(_)) || in_list)
            .find(|(_, r)| r.contains(x, y))
            .map(|(p, _)| p)
    }

    /// The wheel over the panel: true when the list scrolled.
    pub fn wheel(&mut self, dy: f32) -> bool {
        let before = self.scroll;
        self.scroll = (self.scroll - dy).clamp(0.0, self.max_scroll());
        self.scroll != before
    }

    /// Bring a row into sight (the arrow keys walked onto it).
    fn reveal(&mut self, index: usize) {
        let Some((_, y, h)) = self.placed.iter().find(|(item, ..)| *item == Item::Row(index)).copied() else { return };
        // The day's name above its first page comes along.
        let top = if self.placed.iter().any(|(item, iy, _)| matches!(item, Item::Day(_)) && (*iy + DAY_H - y).abs() < 0.5) { y - DAY_H } else { y };
        let seen = self.list().h;
        if top < self.scroll {
            self.scroll = top;
        } else if y + h > self.scroll + seen {
            self.scroll = (y + h - seen).min(self.max_scroll());
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    /// A press went down on a part (the shell found which).
    pub fn press(&mut self, part: Option<HistoryPart>, reduce_motion: bool) {
        self.pressed = part;
        if matches!(part, Some(HistoryPart::Row(_) | HistoryPart::ShowAll)) && !reduce_motion {
            self.squeezed = part;
            self.squeeze.set(0.965);
        }
    }

    /// The press came up: the part springs back.
    pub fn release(&mut self) -> Option<HistoryPart> {
        self.squeeze.set(1.0);
        self.pressed.take()
    }

    /// A key, while the box has the keyboard.
    pub fn key(&mut self, key: EditKey, mods: Mods, clipboard: &mut dyn Clipboard) -> Option<HistoryAsk> {
        let n = self.info.len();
        match key {
            EditKey::Down | EditKey::Up => {
                if n == 0 {
                    return None;
                }
                self.selected = Some(match (key, self.selected) {
                    (EditKey::Down, None) => 0,
                    (EditKey::Down, Some(i)) => (i + 1).min(n - 1),
                    (_, None) | (_, Some(0)) => 0,
                    (_, Some(i)) => i - 1,
                });
                if let Some(i) = self.selected {
                    self.reveal(i);
                }
                None
            }
            // Enter opens the page the keys are on, or, after typing, the
            // first that matches.
            EditKey::Enter => match self.selected {
                Some(i) => Some(HistoryAsk::Open(i)),
                None if n > 0 && !self.field.text().is_empty() => Some(HistoryAsk::Open(0)),
                None => None,
            },
            EditKey::Escape if !self.field.text().is_empty() => {
                self.field.set_text("");
                Some(HistoryAsk::Query(String::new()))
            }
            EditKey::Escape => Some(HistoryAsk::Close),
            other => match self.field.key(other, mods, clipboard) {
                FieldEvent::Edited => Some(HistoryAsk::Query(self.field.text().to_string())),
                _ => None,
            },
        }
    }

    /// Typed text, while the box has the keyboard.
    pub fn text(&mut self, s: &str) -> Option<HistoryAsk> {
        let before = self.field.text().to_string();
        self.field.insert(s);
        (self.field.text() != before).then(|| HistoryAsk::Query(self.field.text().to_string()))
    }

    /// The x in the box: empty it.
    pub fn clear(&mut self) -> HistoryAsk {
        self.field.set_text("");
        HistoryAsk::Query(String::new())
    }

    /// Advance the springs and the caret; true while something moves.
    pub fn tick(&mut self, dt: f32, reduce_motion: bool) -> bool {
        let mut moving = false;
        for s in [&mut self.pop, &mut self.squeeze] {
            if reduce_motion {
                s.jump(s.target);
            } else {
                moving |= s.step(dt);
            }
        }
        if self.squeeze.settled() && self.pressed.is_none() {
            self.squeezed = None;
        }
        moving
    }

    /// The caret blinked: the picture needs painting again.
    pub fn blink(&mut self, dt: f32) -> bool {
        self.focused && self.field.tick(dt)
    }

    /// Where the caret is, in the picture (for the input method's window).
    pub fn caret_rect(&self, engine: &mut TextEngine, scale: f32) -> RectF {
        let a = self.text_area();
        let x = a.x + self.field.caret_offset(engine, TEXT_SIZE, scale);
        RectF::new(x, a.y + 6.0, 1.0, a.h - 12.0)
    }

    fn scale_of(&self, part: HistoryPart) -> f32 {
        if self.squeezed == Some(part) {
            self.squeeze.value
        } else {
            1.0
        }
    }

    pub fn paint(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        canvas.clear(Rgba(0, 0, 0, 0));
        if !self.open {
            return;
        }
        let full = self.panel();
        // Pops open from under the menu button (the top right corner).
        let k = self.pop.value.clamp(0.0, 1.15);
        let fade = (self.pop.value * 2.0).clamp(0.0, 1.0);
        let p = RectF::new(full.right() - full.w * k, full.y, full.w * k, full.h * k);
        let radius = 16.0;
        canvas.shadow(p, radius, 14.0, 5.0, Rgba(0, 0, 0, if theme.dark { 130 } else { 70 }).alpha(fade));
        canvas.rrect(p, radius, theme.bg_top.alpha(fade));
        canvas.rrect(p, radius, theme.surface_focus.alpha(0.35 * fade));
        if k < 0.97 {
            canvas.rrect_stroke(p, radius, 1.0, theme.hairline.alpha(fade));
            return;
        }
        let ink = |c: Rgba| c.alpha(fade);
        let p = full;
        let l = self.list();

        // The pages, and the days' names, those in sight.
        let rows: Vec<&HistoryRow> = self.info.days.iter().flat_map(|d| d.rows.iter()).collect();
        for &(item, y, h) in &self.placed {
            let r = self.item_rect(y, h);
            if r.bottom() < l.y || r.y > l.bottom() {
                continue;
            }
            match item {
                Item::Day(d) => {
                    let label = &self.info.days[d].label;
                    engine.draw(canvas, label, r.x + 10.0, r.y + 18.0, 12.0, SEMIBOLD, ink(theme.ink2), Some(r.w - 20.0));
                }
                Item::Row(i) => {
                    if let Some(row) = rows.get(i) {
                        self.paint_row(canvas, engine, theme, i, row, r, fade);
                    }
                }
            }
        }
        if self.info.is_empty() {
            let w = engine.width(&self.info.empty, 13.0, REGULAR, canvas.scale).min(l.w - 40.0);
            engine.draw(canvas, &self.info.empty, l.cx() - w / 2.0, l.y + 40.0, 13.0, REGULAR, ink(theme.ink3), Some(w + 1.0));
        }

        // What scrolled under the head and the foot goes under them.
        cover(canvas, theme, RectF::new(p.x, p.y, p.w, l.y - p.y), radius, true, fade);
        cover(canvas, theme, RectF::new(p.x, l.bottom(), p.w, p.bottom() - l.bottom()), radius, false, fade);
        canvas.rrect_stroke(p, radius, 1.0, theme.hairline.alpha(fade));
        if self.scroll > 0.5 {
            canvas.rect(RectF::new(p.x + 12.0, l.y - 0.5, p.w - 24.0, 1.0), ink(theme.hairline));
        }
        // A thin bar says how far down the list is.
        let max = self.max_scroll();
        if max > 0.0 {
            let track = l.inset(6.0);
            let h = (track.h * l.h / self.content_h).clamp(24.0, track.h);
            let y = track.y + (track.h - h) * (self.scroll / max);
            canvas.rrect(RectF::new(p.right() - 6.0, y, 3.0, h), 1.5, ink(theme.ink3.alpha(0.45)));
        }

        // Head: the clock and the title.
        icons::draw(canvas, Icon::Clock, RectF::new(p.x + 14.0, p.y + 11.0, 24.0, 26.0), 17.0, ink(theme.ink));
        engine.draw(canvas, &self.info.title, p.x + 44.0, p.y + 24.0, 15.0, SEMIBOLD, ink(theme.ink), Some(p.w - 60.0));

        // The search box.
        let f = self.field_rect();
        let over = self.hover == Some(HistoryPart::Field);
        canvas.rrect(f, f.h / 2.0, ink(if self.focused || over { theme.surface_focus } else { theme.surface }));
        if self.focused {
            canvas.rrect_stroke(f, f.h / 2.0, 1.5, ink(theme.accent.alpha(0.75)));
        } else {
            canvas.rrect_stroke(f, f.h / 2.0, 1.0, ink(theme.hairline));
        }
        icons::draw(canvas, Icon::Search, RectF::new(f.x + 10.0, f.y, 20.0, f.h), 14.0, ink(theme.ink3));
        let area = self.text_area();
        if self.field.is_blank() {
            engine.draw(canvas, &self.info.placeholder, area.x, area.cy(), TEXT_SIZE, REGULAR, ink(theme.ink3), Some(area.w));
        }
        if self.focused {
            // With nothing typed this draws the caret alone, so it is plain
            // that typing goes here.
            self.field.paint(canvas, engine, theme, area, TEXT_SIZE);
        } else {
            engine.draw(canvas, self.field.text(), area.x, area.cy(), TEXT_SIZE, REGULAR, ink(theme.ink), Some(area.w));
        }
        if !self.field.text().is_empty() {
            let c = self.clear_rect();
            let pressed = self.pressed == Some(HistoryPart::Clear);
            if pressed {
                canvas.circle(c.cx(), c.cy(), c.w / 2.0, ink(theme.pressed));
            } else if self.hover == Some(HistoryPart::Clear) {
                canvas.circle(c.cx(), c.cy(), c.w / 2.0, ink(theme.hover));
            }
            icons::draw(canvas, Icon::Close, c, if pressed { 10.5 } else { 12.0 }, ink(theme.ink2));
        }

        // Foot: the history page.
        let rule_y = p.bottom() - FOOT_H + 2.0;
        canvas.rect(RectF::new(p.x + 16.0, rule_y, p.w - 32.0, 1.0), ink(theme.hairline));
        let r = self.foot_rect().scaled(self.scale_of(HistoryPart::ShowAll));
        let pressed = self.pressed == Some(HistoryPart::ShowAll);
        if pressed {
            canvas.rrect(r, 10.0, ink(theme.pressed));
        } else if self.hover == Some(HistoryPart::ShowAll) {
            canvas.rrect(r, 10.0, ink(theme.hover));
        }
        icons::draw(canvas, Icon::List, RectF::new(r.x + 8.0, r.y, 22.0, r.h), if pressed { 13.5 } else { 15.0 }, ink(theme.ink2));
        engine.draw(canvas, &self.info.show_all, r.x + 38.0, r.cy(), 13.0, REGULAR, ink(theme.ink), Some(r.w - 60.0));
        let nudge = if self.hover == Some(HistoryPart::ShowAll) { 2.0 } else { 0.0 };
        icons::draw(canvas, Icon::Forward, RectF::new(r.right() - 28.0 + nudge, r.y, 20.0, r.h), 12.0, ink(theme.ink3));
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_row(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, i: usize, row: &HistoryRow, r: RectF, fade: f32) {
        let ink = |c: Rgba| c.alpha(fade);
        let part = HistoryPart::Row(i);
        let r = r.scaled(self.scale_of(part));
        let on = self.hover == Some(part) || self.hover == Some(HistoryPart::Remove(i));
        if self.pressed == Some(part) {
            canvas.rrect(r, 12.0, ink(theme.pressed));
        } else if on || self.selected == Some(i) {
            canvas.rrect(r, 12.0, ink(theme.hover));
        }
        if self.selected == Some(i) {
            canvas.rrect_stroke(r, 12.0, 1.5, ink(theme.accent.alpha(0.6)));
        }
        // The site's icon on a small tile, or its first letter on its tint.
        let tile = RectF::new(r.x + 8.0, r.cy() - 15.0, 30.0, 30.0);
        match &row.icon {
            Some(icon) => {
                canvas.rrect(tile, 9.0, ink(theme.surface_focus));
                canvas.rrect_stroke(tile, 9.0, 1.0, ink(theme.hairline));
                canvas.image(icon, tile.scaled(18.0 / 30.0), fade);
            }
            None => {
                let tint = theme.tint_for(&row.site);
                canvas.rrect(tile, 9.0, ink(tint.alpha(if theme.dark { 0.34 } else { 0.18 })));
                let w = engine.width(&row.letter, 13.0, SEMIBOLD, canvas.scale);
                engine.draw(canvas, &row.letter, tile.cx() - w / 2.0, tile.cy(), 13.0, SEMIBOLD, ink(tint.mix(theme.ink, 0.35)), Some(tile.w));
            }
        }
        // The time at the right end, where the x comes on hover.
        let x = tile.right() + 12.0;
        let time_w = engine.width(&row.time, 11.5, REGULAR, canvas.scale);
        let right = r.right() - 12.0;
        let text_w = (right - time_w - 10.0 - x).max(40.0);
        let title = if row.title.trim().is_empty() { &row.site } else { &row.title };
        engine.draw(canvas, title, x, r.y + 17.0, 13.0, REGULAR, ink(theme.ink), Some(if on { right - SMALL - 6.0 - x } else { text_w }));
        engine.draw(canvas, &row.site, x, r.y + 33.0, 11.5, REGULAR, ink(theme.ink3), Some(text_w));
        if on {
            let b = Self::remove_rect(r);
            let part = HistoryPart::Remove(i);
            let pressed = self.pressed == Some(part);
            if pressed {
                canvas.circle(b.cx(), b.cy(), SMALL / 2.0, ink(theme.pressed));
            } else if self.hover == Some(part) {
                canvas.circle(b.cx(), b.cy(), SMALL / 2.0, ink(theme.hover.mix(theme.ink, 0.06)));
            }
            icons::draw(canvas, Icon::Close, b, if pressed { 10.5 } else { 12.0 }, ink(if self.hover == Some(part) { theme.ink } else { theme.ink2 }));
        } else {
            engine.draw(canvas, &row.time, right - time_w, r.y + 33.0, 11.5, REGULAR, ink(theme.ink3), Some(time_w + 1.0));
        }
    }
}

/// The panel's own ground over a band of it, to hide what has scrolled
/// under its head (`top`) or its foot.
fn cover(canvas: &mut Canvas, theme: &Theme, band: RectF, radius: f32, top: bool, fade: f32) {
    for color in [theme.bg_top.alpha(fade), theme.surface_focus.alpha(0.35 * fade)] {
        canvas.rrect(band, radius, color);
        // Square corners where the band meets the list.
        let inner = if top { RectF::new(band.x, band.y + radius, band.w, (band.h - radius).max(0.0)) } else { RectF::new(band.x, band.y, band.w, (band.h - radius).max(0.0)) };
        canvas.rect(inner, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemoryClipboard;

    pub(crate) fn info(days: &[(&str, usize)]) -> HistoryInfo {
        let mut n = 0;
        HistoryInfo {
            title: "Lịch sử".into(),
            placeholder: "Tìm trong lịch sử".into(),
            empty: "Các trang bạn vào sẽ hiện ở đây.".into(),
            show_all: "Mở trang Lịch sử".into(),
            days: days
                .iter()
                .map(|(label, rows)| HistoryDay {
                    label: label.to_string(),
                    rows: (0..*rows)
                        .map(|_| {
                            n += 1;
                            HistoryRow { title: format!("Trang {n}"), site: format!("site{n}.vn"), time: "14:05".into(), icon: None, letter: "S".into() }
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn rows_are_counted_through_the_days_and_the_x_wins_over_its_row() {
        let mut panel = HistoryPanel::default();
        panel.set_room(800.0);
        panel.open_with(info(&[("Hôm nay", 2), ("Hôm qua", 2)]), true);
        let parts: Vec<HistoryPart> = panel.parts().into_iter().map(|(p, _)| p).collect();
        for want in [HistoryPart::Field, HistoryPart::Row(0), HistoryPart::Row(3), HistoryPart::Remove(2), HistoryPart::ShowAll] {
            assert!(parts.contains(&want), "{want:?} in {parts:?}");
        }
        assert!(!parts.contains(&HistoryPart::Clear), "no x in an empty box");
        let (_, x) = panel.parts().into_iter().find(|(p, _)| *p == HistoryPart::Remove(2)).unwrap();
        assert_eq!(panel.part_at(x.cx(), x.cy()), Some(HistoryPart::Remove(2)));
        let (_, row) = panel.parts().into_iter().find(|(p, _)| *p == HistoryPart::Row(2)).unwrap();
        assert_eq!(panel.part_at(row.x + 30.0, row.cy()), Some(HistoryPart::Row(2)));
    }

    #[test]
    fn typing_asks_for_matches_and_the_keys_walk_and_open() {
        let mut panel = HistoryPanel::default();
        let mut clip = MemoryClipboard::default();
        panel.open_with(info(&[("Hôm nay", 3)]), true);
        assert!(panel.focused, "the box has the keyboard from the start");
        assert_eq!(panel.text("you"), Some(HistoryAsk::Query("you".into())));
        assert_eq!(panel.key(EditKey::Backspace, Mods::default(), &mut clip), Some(HistoryAsk::Query("yo".into())));
        // Enter after typing opens the first match.
        assert_eq!(panel.key(EditKey::Enter, Mods::default(), &mut clip), Some(HistoryAsk::Open(0)));
        assert_eq!(panel.key(EditKey::Down, Mods::default(), &mut clip), None);
        assert_eq!(panel.key(EditKey::Down, Mods::default(), &mut clip), None);
        assert_eq!(panel.key(EditKey::Enter, Mods::default(), &mut clip), Some(HistoryAsk::Open(1)));
        assert_eq!(panel.key(EditKey::Up, Mods::default(), &mut clip), None);
        assert_eq!(panel.selected, Some(0));
        // Escape empties the box first, then puts the panel away.
        assert_eq!(panel.key(EditKey::Escape, Mods::default(), &mut clip), Some(HistoryAsk::Query(String::new())));
        assert_eq!(panel.key(EditKey::Escape, Mods::default(), &mut clip), Some(HistoryAsk::Close));
    }

    #[test]
    fn a_long_list_scrolls_and_the_keys_keep_their_row_in_sight() {
        let mut panel = HistoryPanel::default();
        let mut clip = MemoryClipboard::default();
        panel.set_room(420.0);
        panel.open_with(info(&[("Hôm nay", 20), ("Hôm qua", 20)]), true);
        assert!(panel.size().1 <= 420.0 + 2.0 * MARGIN, "no taller than the room");
        assert!(panel.max_scroll() > 0.0);
        assert!(panel.wheel(-120.0));
        assert!(!panel.wheel(10_000.0) || panel.scroll == 0.0);
        for _ in 0..30 {
            panel.key(EditKey::Down, Mods::default(), &mut clip);
        }
        let row = panel.row_rect(29).unwrap();
        let l = panel.list();
        assert!(row.y >= l.y - 0.5 && row.bottom() <= l.bottom() + 0.5, "row 29 in sight: {row:?} in {l:?}");
        // The panel does not jump while the list narrows.
        let h = panel.size().1;
        panel.update(info(&[("Hôm nay", 1)]));
        assert_eq!(panel.size().1, h);
        assert_eq!(panel.selected, None);
        assert_eq!(panel.scroll, 0.0);
        assert!(panel.row(0).is_some() && panel.row(1).is_none());
    }
}
