//! SKANFkinAD's panel: what the ad blocker did on the page in front, a big
//! switch for this site, and behind two rows its settings and its log,
//! inside the panel itself (D-102): no trip to the settings page. It hangs
//! under the shield button like an extension's popup and pops open with a
//! little bounce. Painted into a pixmap of its own, which the app shows in
//! a window over the page.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{Rgba, Theme};
use skanpro_core::spring::Spring;

/// One of SKANFkinAD's settings, worded by the app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShieldSwitch {
    /// What the app knows it by: `enabled`, `youtube_guard`,
    /// `diagnostics`, `group:ads`...
    pub id: String,
    pub name: String,
    pub on: bool,
    /// Behind its info dot: what it is (may be empty), what it does when
    /// on, and when off.
    pub hint: String,
    pub on_words: String,
    pub off_words: String,
}

/// The row that fetches newer filter lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShieldRefresh {
    pub name: String,
    /// When the lists were last looked at, or that they are being looked at.
    pub state: String,
    pub button: String,
    /// Looking now: the button waits.
    pub busy: bool,
    /// Behind its info dot.
    pub hint: String,
}

/// A line of the log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShieldLogLine {
    pub what: String,
    pub when: String,
}

/// What the panel says, worded by the app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShieldInfo {
    /// "SKANFkinAD".
    pub title: String,
    /// The site in front, where the switch applies; none on the browser's
    /// own pages (no switch then).
    pub site: Option<String>,
    /// "Blocked: 4" (or why nothing is counted).
    pub blocked: String,
    /// "Blocked in all: 87,644".
    pub total: String,
    /// The blocker is at work on this site.
    pub on: bool,
    /// Under the switch: what it does now.
    pub state: String,
    /// The two rows further in, and the titles of what they open.
    pub settings: String,
    pub log: String,
    /// The settings, first the ones on top, then the groups of filter
    /// lists under `lists_title` (none while the blocker is off).
    pub switches: Vec<ShieldSwitch>,
    pub lists_title: String,
    pub lists: Vec<ShieldSwitch>,
    pub refresh: Option<ShieldRefresh>,
    /// The way to the settings page, for what the panel leaves out.
    pub more: String,
    /// The two words of an info dot: "On", "Off".
    pub on_word: String,
    pub off_word: String,
    /// On top of the log: whether to keep one.
    pub log_switch: ShieldSwitch,
    pub log_empty: String,
    pub log_clear: String,
}

impl ShieldInfo {
    /// The switches in one row: those on top, the lists, the log's. The
    /// panel's parts count them so.
    fn all_switches(&self) -> impl Iterator<Item = &ShieldSwitch> {
        self.switches.iter().chain(self.lists.iter()).chain(std::iter::once(&self.log_switch))
    }

    /// The switch a `PanelPart::Switch(i)` or `Info(i)` is about.
    pub fn switch_at(&self, i: usize) -> Option<&ShieldSwitch> {
        self.all_switches().nth(i)
    }

    fn log_index(&self) -> usize {
        self.switches.len() + self.lists.len()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPart {
    /// The big switch for this site.
    Toggle,
    /// The rows that open the settings and the log, inside the panel.
    Settings,
    Log,
    /// Back to the first face.
    Back,
    /// A setting's row (it turns the setting), by its place among all
    /// switches (`ShieldInfo::switch_at`).
    Switch(usize),
    /// Its info dot: what on and off do.
    Info(usize),
    Refresh,
    RefreshInfo,
    /// The settings page, for what is not in the panel.
    More,
    ClearLog,
}

/// Which face the panel shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelView {
    #[default]
    Main,
    Settings,
    Log,
}

pub const WIDTH: f32 = 280.0;
/// The settings and the log are wider: their sentences are long.
pub const WIDE: f32 = 320.0;
/// Room around the panel for its shadow.
pub const MARGIN: f32 = 16.0;
const ROW_H: f32 = 40.0;
const HEAD_H: f32 = 48.0;
const FOOT_H: f32 = 48.0;
const SWITCH_H: f32 = 40.0;
const SUBHEAD_H: f32 = 30.0;
const REFRESH_H: f32 = 50.0;
const LINE_H: f32 = 17.0;
const SMALL: f32 = 12.0;
/// The panel never gets shorter than this, however little room there is.
const MIN_BODY: f32 = 220.0;
const PANEL_LOG_LINES: usize = 3;

/// A thing in the middle of the settings or the log.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Item {
    Switch(usize),
    Subhead,
    Refresh,
    Entry(usize),
    Empty,
}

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

/// What an info dot opened: its cases, each with its word ("On") when it
/// has one, whether that is how it is now, and its lines.
type Cases = Vec<(Option<String>, bool, Vec<String>)>;

/// The words, measured and broken into lines as they are drawn.
#[derive(Clone, Debug, Default, PartialEq)]
struct Laid {
    /// How wide each switch's name is (all switches, in their row).
    names: Vec<f32>,
    refresh_name: f32,
    refresh_button: f32,
    tag: f32,
    explain: Cases,
    log: Vec<Vec<String>>,
    empty: Vec<String>,
}

pub struct ShieldPanel {
    pub info: ShieldInfo,
    pub open: bool,
    pub hover: Option<PanelPart>,
    pub pressed: Option<PanelPart>,
    view: PanelView,
    /// The info dot that is open (`Info(i)` or `RefreshInfo`).
    explain: Option<PanelPart>,
    log_lines: Vec<ShieldLogLine>,
    /// How far the middle of the settings or the log is scrolled.
    scroll: f32,
    /// The most the panel may be tall (the window's room under the top bar).
    room: f32,
    /// 0 closed, 1 open; bouncy.
    pop: Spring,
    /// Where the big switch's knob is: 0 off, 1 on.
    knob: Spring,
    /// The settings' knobs, in the order of `all_switches`.
    knobs: Vec<Spring>,
    /// 0 to 1 as a face comes in, from the right (`dir` 1) or the left.
    slide: Spring,
    dir: f32,
    laid: Laid,
}

impl Default for ShieldPanel {
    fn default() -> Self {
        Self {
            info: ShieldInfo::default(),
            open: false,
            hover: None,
            pressed: None,
            view: PanelView::Main,
            explain: None,
            log_lines: Vec::new(),
            scroll: 0.0,
            room: f32::MAX,
            pop: Spring::bouncy(0.0),
            knob: Spring::bouncy(0.0),
            knobs: Vec::new(),
            slide: Spring::bouncy(1.0),
            dir: 1.0,
            laid: Laid::default(),
        }
    }
}

impl ShieldPanel {
    pub fn view(&self) -> PanelView {
        self.view
    }

    pub fn explained(&self) -> Option<PanelPart> {
        self.explain
    }

    fn width(&self) -> f32 {
        if self.view == PanelView::Main {
            WIDTH
        } else {
            WIDE
        }
    }

    fn main_h(&self) -> f32 {
        let switch = if self.info.site.is_some() { 96.0 } else { 0.0 };
        16.0 + 26.0 + 22.0 + 34.0 + 22.0 + switch + 10.0 + 2.0 * ROW_H + 8.0
    }

    fn has_foot(&self) -> bool {
        match self.view {
            PanelView::Main => false,
            PanelView::Settings => true,
            PanelView::Log => !self.log_lines.is_empty(),
        }
    }

    fn foot_h(&self) -> f32 {
        if self.has_foot() {
            FOOT_H
        } else {
            8.0
        }
    }

    /// What the middle holds, in order.
    fn items(&self) -> Vec<Item> {
        match self.view {
            PanelView::Main => Vec::new(),
            PanelView::Settings => {
                let top = self.info.switches.len();
                let mut out: Vec<Item> = (0..top).map(Item::Switch).collect();
                if !self.info.lists.is_empty() {
                    out.push(Item::Subhead);
                    out.extend((0..self.info.lists.len()).map(|i| Item::Switch(top + i)));
                }
                if self.info.refresh.is_some() {
                    out.push(Item::Refresh);
                }
                out
            }
            PanelView::Log => {
                let mut out = vec![Item::Switch(self.info.log_index())];
                if self.log_lines.is_empty() {
                    out.push(Item::Empty);
                } else {
                    out.extend((0..self.log_lines.len()).map(Item::Entry));
                }
                out
            }
        }
    }

    fn item_h(&self, item: Item) -> f32 {
        match item {
            Item::Switch(_) => SWITCH_H,
            Item::Subhead => SUBHEAD_H,
            Item::Refresh => REFRESH_H,
            Item::Entry(i) => 10.0 + self.laid.log.get(i).map_or(1, Vec::len) as f32 * LINE_H + 16.0 + 8.0,
            Item::Empty => self.laid.empty.len().max(1) as f32 * LINE_H + 32.0,
        }
    }

    /// The part whose info dot an item has.
    fn dot_of(item: Item) -> Option<PanelPart> {
        match item {
            Item::Switch(i) => Some(PanelPart::Info(i)),
            Item::Refresh => Some(PanelPart::RefreshInfo),
            _ => None,
        }
    }

    fn explain_h(&self) -> f32 {
        let lines: usize = self.laid.explain.iter().map(|(_, _, l)| l.len()).sum();
        let gaps = self.laid.explain.len().saturating_sub(1) as f32 * 6.0;
        10.0 + lines as f32 * LINE_H + gaps + 10.0 + 6.0
    }

    /// Each item with its row and, under the open dot's item, the box
    /// that says what on and off do; in the middle's own coordinates
    /// (0 at its top, before scrolling).
    fn placed(&self) -> Vec<(Item, f32, f32, Option<f32>)> {
        let mut y = 4.0;
        let mut out = Vec::new();
        for item in self.items() {
            let h = self.item_h(item);
            let open = Self::dot_of(item).is_some_and(|dot| self.explain == Some(dot));
            let explain = open.then(|| self.explain_h());
            out.push((item, y, h, explain));
            y += h + explain.unwrap_or(0.0);
        }
        out
    }

    fn content_h(&self) -> f32 {
        self.placed().last().map_or(4.0, |(_, y, h, e)| y + h + e.unwrap_or(0.0)) + 6.0
    }

    fn body_h(&self) -> f32 {
        if self.view == PanelView::Main {
            return self.main_h();
        }
        let full = HEAD_H + self.content_h() + self.foot_h();
        full.min(self.room.max(MIN_BODY))
    }

    fn max_scroll(&self) -> f32 {
        if self.view == PanelView::Main {
            return 0.0;
        }
        (HEAD_H + self.content_h() + self.foot_h() - self.body_h()).max(0.0)
    }

    /// The whole picture's size, shadow included.
    pub fn size(&self) -> (f32, f32) {
        (self.width() + 2.0 * MARGIN, self.body_h() + 2.0 * MARGIN)
    }

    pub fn panel(&self) -> RectF {
        RectF::new(MARGIN, MARGIN, self.width(), self.body_h())
    }

    /// Where the middle of the settings or the log shows, in the picture.
    fn middle(&self) -> RectF {
        let p = self.panel();
        RectF::new(p.x, p.y + HEAD_H, p.w, p.h - HEAD_H - self.foot_h())
    }

    /// How tall the panel may be: the room between the top bar and the
    /// dock.
    pub fn set_room(&mut self, room: f32) {
        self.room = room;
        self.scroll = self.scroll.min(self.max_scroll());
    }

    pub fn open_with(&mut self, info: ShieldInfo, engine: &mut TextEngine, reduce_motion: bool) {
        self.knob.jump(if info.on { 1.0 } else { 0.0 });
        self.info = info;
        self.view = PanelView::Main;
        self.explain = None;
        self.log_lines.clear();
        self.scroll = 0.0;
        self.slide.jump(1.0);
        self.sync_knobs(true);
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

    #[cfg(test)]
    pub fn pop_value(&self) -> f32 {
        self.pop.value
    }

    pub fn close(&mut self) {
        self.open = false;
        self.pop.jump(0.0);
    }

    /// New words while open. True when the panel's size changes with them.
    pub fn update(&mut self, info: ShieldInfo, engine: &mut TextEngine) -> bool {
        let before = self.size();
        self.knob.set(if info.on { 1.0 } else { 0.0 });
        let count = info.all_switches().count();
        self.info = info;
        // A dot whose setting has gone (the lists, once the blocker is off)
        // closes.
        if matches!(self.explain, Some(PanelPart::Info(i)) if i >= count) || (self.explain == Some(PanelPart::RefreshInfo) && self.info.refresh.is_none()) {
            self.explain = None;
        }
        self.sync_knobs(false);
        self.lay_out(engine);
        self.scroll = self.scroll.min(self.max_scroll());
        self.size() != before
    }

    /// The lines of the log, shown under its switch. True when the
    /// panel's size changes with them.
    pub fn set_log(&mut self, lines: Vec<ShieldLogLine>, engine: &mut TextEngine) -> bool {
        let before = self.size();
        self.log_lines = lines;
        self.lay_out(engine);
        self.scroll = self.scroll.min(self.max_scroll());
        self.size() != before
    }

    fn sync_knobs(&mut self, jump: bool) {
        let states: Vec<f32> = self.info.all_switches().map(|s| if s.on { 1.0 } else { 0.0 }).collect();
        if self.knobs.len() != states.len() {
            self.knobs = states.iter().map(|&v| Spring::bouncy(v)).collect();
            return;
        }
        for (knob, v) in self.knobs.iter_mut().zip(states) {
            if jump {
                knob.jump(v);
            } else {
                knob.set(v);
            }
        }
    }

    fn lay_out(&mut self, engine: &mut TextEngine) {
        let w = WIDE;
        let names: Vec<f32> = self.info.all_switches().map(|s| s.name.clone()).collect::<Vec<_>>().iter().map(|n| engine.width(n, 13.0, REGULAR, 1.0)).collect();
        let (refresh_name, refresh_button) = self.info.refresh.as_ref().map_or((0.0, 0.0), |r| (engine.width(&r.name, 13.0, REGULAR, 1.0), engine.width(&r.button, 12.5, SEMIBOLD, 1.0)));
        let tag = engine.width(&self.info.on_word, 11.0, SEMIBOLD, 1.0).max(engine.width(&self.info.off_word, 11.0, SEMIBOLD, 1.0)) + 14.0;
        // The box under an open dot: its text beside the words "On", "Off".
        let text_w = w - 24.0 - 20.0;
        let explain: Cases = match self.explain {
            Some(PanelPart::Info(i)) => match self.info.switch_at(i).cloned() {
                Some(s) => {
                    let mut cases: Cases = Vec::new();
                    if !s.hint.is_empty() {
                        cases.push((None, false, wrap(engine, &s.hint, SMALL, REGULAR, text_w, 8)));
                    }
                    // A case with no words (a setting described in its hint alone) is left out.
                    for (word, now, words) in [(&self.info.on_word, s.on, &s.on_words), (&self.info.off_word, !s.on, &s.off_words)] {
                        if !words.is_empty() {
                            cases.push((Some(word.clone()), now, wrap(engine, words, SMALL, REGULAR, text_w - tag - 8.0, 6)));
                        }
                    }
                    cases
                }
                None => Vec::new(),
            },
            Some(PanelPart::RefreshInfo) => self.info.refresh.clone().map_or_else(Vec::new, |r| vec![(None, false, wrap(engine, &r.hint, SMALL, REGULAR, text_w, 8))]),
            _ => Vec::new(),
        };
        let log = self.log_lines.iter().map(|l| wrap(engine, &l.what, 13.0, REGULAR, w - 40.0, PANEL_LOG_LINES)).collect();
        let empty = wrap(engine, &self.info.log_empty, 13.0, REGULAR, w - 48.0, 3);
        self.laid = Laid { names, refresh_name, refresh_button, tag, explain, log, empty };
    }

    /// The panel acts on a press of its own (another face, a dot). True
    /// when its size changes.
    pub fn go(&mut self, part: PanelPart, engine: &mut TextEngine, reduce_motion: bool) -> bool {
        let before = self.size();
        let face = |panel: &mut Self, view: PanelView, dir: f32| {
            panel.view = view;
            panel.dir = dir;
            panel.explain = None;
            panel.scroll = 0.0;
            panel.hover = None;
            if reduce_motion {
                panel.slide.jump(1.0);
            } else {
                panel.slide = Spring { target: 1.0, ..Spring::bouncy(0.0) };
            }
        };
        match part {
            PanelPart::Settings => face(self, PanelView::Settings, 1.0),
            PanelPart::Log => face(self, PanelView::Log, 1.0),
            PanelPart::Back => face(self, PanelView::Main, -1.0),
            PanelPart::Info(_) | PanelPart::RefreshInfo => {
                self.explain = if self.explain == Some(part) { None } else { Some(part) };
            }
            _ => return false,
        }
        self.lay_out(engine);
        self.scroll = self.scroll.min(self.max_scroll());
        // The open box is brought into view.
        if let Some(dot) = self.explain {
            if let Some((_, y, h, Some(e))) = self.placed().into_iter().find(|(item, ..)| Self::dot_of(*item) == Some(dot)) {
                let seen = self.middle().h;
                if y + h + e - self.scroll > seen {
                    self.scroll = (y + h + e - seen).min(self.max_scroll());
                }
            }
        }
        self.size() != before
    }

    /// The wheel over the panel: true when the middle scrolled.
    pub fn wheel(&mut self, dy: f32) -> bool {
        let before = self.scroll;
        self.scroll = (self.scroll - dy).clamp(0.0, self.max_scroll());
        self.scroll != before
    }

    fn switch_rect(&self) -> Option<RectF> {
        let p = self.panel();
        self.info.site.as_ref().map(|_| RectF::new(p.cx() - 34.0, p.y + 16.0 + 26.0 + 22.0 + 34.0 + 22.0 + 14.0, 68.0, 38.0))
    }

    fn row_rect(&self, i: usize) -> RectF {
        let p = self.panel();
        let y = p.bottom() - 8.0 - (2 - i) as f32 * ROW_H;
        RectF::new(p.x + 8.0, y, p.w - 16.0, ROW_H)
    }

    fn back_rect(&self) -> RectF {
        let p = self.panel();
        RectF::new(p.x + 8.0, p.y + 8.0, 32.0, 32.0)
    }

    fn foot_rect(&self) -> RectF {
        let p = self.panel();
        RectF::new(p.x + 8.0, p.bottom() - FOOT_H + 6.0, p.w - 16.0, FOOT_H - 12.0)
    }

    /// A middle row in the picture.
    fn row_at(&self, y: f32, h: f32) -> RectF {
        let m = self.middle();
        RectF::new(m.x + 8.0, m.y + y - self.scroll, m.w - 16.0, h)
    }

    /// The info dot after a name `name_w` wide, on a line centred at `cy`.
    fn dot_rect(row: RectF, name_w: f32, cy: f32) -> RectF {
        let room = row.w - 12.0 - 60.0;
        RectF::new(row.x + 12.0 + name_w.min(room) + 3.0, cy - 11.0, 22.0, 22.0)
    }

    fn refresh_button_rect(&self, row: RectF) -> RectF {
        let w = self.laid.refresh_button + 24.0;
        RectF::new(row.right() - 8.0 - w, row.cy() - 14.0, w, 28.0)
    }

    /// Where each part is, in the picture.
    pub fn parts(&self) -> Vec<(PanelPart, RectF)> {
        let mut out = Vec::new();
        if self.view == PanelView::Main {
            if let Some(r) = self.switch_rect() {
                out.push((PanelPart::Toggle, r));
            }
            out.push((PanelPart::Settings, self.row_rect(0)));
            out.push((PanelPart::Log, self.row_rect(1)));
            return out;
        }
        out.push((PanelPart::Back, self.back_rect()));
        let m = self.middle();
        // Only what shows can be pressed.
        let seen = |r: RectF| r.cy() > m.y && r.cy() < m.bottom();
        for (item, y, h, _) in self.placed() {
            let row = self.row_at(y, h);
            match item {
                Item::Switch(i) => {
                    let dot = Self::dot_rect(row, self.laid.names.get(i).copied().unwrap_or(0.0), row.cy());
                    if seen(dot) {
                        out.push((PanelPart::Info(i), dot));
                    }
                    if seen(row) {
                        out.push((PanelPart::Switch(i), row));
                    }
                }
                Item::Refresh => {
                    let dot = Self::dot_rect(row, self.laid.refresh_name, row.cy() - 8.0);
                    if seen(dot) {
                        out.push((PanelPart::RefreshInfo, dot));
                    }
                    let button = self.refresh_button_rect(row);
                    if seen(button) && !self.info.refresh.as_ref().is_some_and(|r| r.busy) {
                        out.push((PanelPart::Refresh, button));
                    }
                }
                _ => {}
            }
        }
        if self.has_foot() {
            out.push((if self.view == PanelView::Settings { PanelPart::More } else { PanelPart::ClearLog }, self.foot_rect()));
        }
        out
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<PanelPart> {
        let grow = if self.view == PanelView::Main { 4.0 } else { 0.0 };
        self.parts().into_iter().find(|(_, r)| r.inset(-grow).contains(x, y)).map(|(p, _)| p)
    }

    /// Advance the springs; true while something moves.
    pub fn tick(&mut self, dt: f32, reduce_motion: bool) -> bool {
        let mut moving = false;
        for s in [&mut self.pop, &mut self.knob, &mut self.slide].into_iter().chain(self.knobs.iter_mut()) {
            if reduce_motion {
                s.jump(s.target);
            } else {
                moving |= s.step(dt);
            }
        }
        moving
    }

    pub fn paint(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        canvas.clear(Rgba(0, 0, 0, 0));
        if !self.open {
            return;
        }
        let full = self.panel();
        // Pops open from under the shield button (the top right corner).
        let k = self.pop.value.clamp(0.0, 1.15);
        let fade = (self.pop.value * 2.0).clamp(0.0, 1.0);
        let p = RectF::new(full.right() - full.w * k, full.y, full.w * k, full.h * k);
        let radius = 16.0;
        canvas.shadow(p, radius, 14.0, 5.0, Rgba(0, 0, 0, if theme.dark { 130 } else { 70 }).alpha(fade));
        canvas.rrect(p, radius, theme.bg_top.alpha(fade));
        canvas.rrect(p, radius, theme.surface_focus.alpha(0.35 * fade));
        canvas.rrect_stroke(p, radius, 1.0, theme.hairline.alpha(fade));
        if k < 0.97 {
            // The contents appear once the panel has nearly its size.
            return;
        }
        match self.view {
            PanelView::Main => self.paint_main(canvas, engine, theme, fade),
            _ => self.paint_inner(canvas, engine, theme, fade),
        }
    }

    /// A face coming in slides the last stretch and fades in.
    fn slid(&self, fade: f32) -> (f32, f32) {
        let v = self.slide.value;
        ((1.0 - v) * 28.0 * self.dir, fade * (v * 1.6).clamp(0.0, 1.0))
    }

    fn paint_main(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, fade: f32) {
        let s = canvas.scale;
        let (ox, fade) = self.slid(fade);
        let ink = |c: Rgba| c.alpha(fade);
        let p = self.panel().offset(ox, 0.0);
        // Header: the shield and the name.
        let mut y = p.y + 16.0;
        let on = self.info.on;
        let mark = if on { theme.ok } else { theme.ink3 };
        icons::draw(canvas, if on { Icon::Shield } else { Icon::ShieldOff }, RectF::new(p.x + 16.0, y, 22.0, 26.0), 18.0, ink(mark));
        engine.draw(canvas, &self.info.title, p.x + 44.0, y + 13.0, 15.0, SEMIBOLD, ink(theme.ink), Some(p.w - 60.0));
        y += 26.0;
        // The site, the count for it, the count in all.
        let centred = |canvas: &mut Canvas, engine: &mut TextEngine, text: &str, cy: f32, size: f32, weight, color: Rgba| {
            let w = engine.width(text, size, weight, s).min(p.w - 32.0);
            engine.draw(canvas, text, p.cx() - w / 2.0, cy, size, weight, color, Some(w + 1.0));
        };
        if let Some(site) = &self.info.site {
            centred(canvas, engine, site, y + 11.0, 13.0, REGULAR, ink(theme.ink2));
        }
        y += 22.0;
        centred(canvas, engine, &self.info.blocked, y + 17.0, 22.0, SEMIBOLD, ink(theme.ink));
        y += 34.0;
        centred(canvas, engine, &self.info.total, y + 11.0, 12.0, REGULAR, ink(theme.ink3));
        // The big switch for this site.
        if let Some(r) = self.switch_rect() {
            let r = r.offset(ox, 0.0);
            let t = self.knob.value.clamp(-0.1, 1.1);
            let track = theme.ink3.alpha(0.35).mix(theme.ok, t.clamp(0.0, 1.0));
            let hover = if self.hover == Some(PanelPart::Toggle) { 1.04 } else { 1.0 };
            let press = if self.pressed == Some(PanelPart::Toggle) { 0.95 } else { 1.0 };
            let r = r.scaled(hover * press);
            canvas.rrect(r, r.h / 2.0, ink(track));
            let d = r.h - 6.0;
            let kx = r.x + 3.0 + (r.w - 6.0 - d) * t;
            let knob = RectF::new(kx, r.y + 3.0, d, d);
            canvas.shadow(knob, d / 2.0, 4.0, 1.0, Rgba(0, 0, 0, 60).alpha(fade));
            canvas.circle(knob.cx(), knob.cy(), d / 2.0, ink(Rgba::WHITE));
            // A tick when on, a bar when off, inside the knob.
            let mut path = tiny_skia::PathBuilder::new();
            let (cx, cy, u) = (knob.cx(), knob.cy(), d * 0.18);
            if t > 0.5 {
                path.move_to(cx - u * 1.1, cy);
                path.line_to(cx - u * 0.2, cy + u * 0.9);
                path.line_to(cx + u * 1.3, cy - u * 0.9);
            } else {
                path.move_to(cx - u, cy);
                path.line_to(cx + u, cy);
            }
            if let Some(path) = path.finish() {
                let color = if t > 0.5 { theme.ok } else { theme.ink3 };
                canvas.stroke(&path, tiny_skia::Transform::identity(), 2.2, ink(color));
            }
            centred(canvas, engine, &self.info.state, r.bottom() + 16.0, 12.0, REGULAR, ink(theme.ink2));
        }
        // The two ways further in, both inside the panel: a chevron says so.
        let rule_y = self.row_rect(0).y - 5.0;
        canvas.rect(RectF::new(p.x + 16.0, rule_y, p.w - 32.0, 1.0), ink(theme.hairline));
        for (i, (part, icon, label)) in [(PanelPart::Settings, Icon::Gear, &self.info.settings), (PanelPart::Log, Icon::Clock, &self.info.log)].into_iter().enumerate() {
            let r = self.row_rect(i).offset(ox, 0.0);
            let r = if self.pressed == Some(part) { r.scaled(0.98) } else { r };
            if self.pressed == Some(part) {
                canvas.rrect(r, 10.0, ink(theme.pressed));
            } else if self.hover == Some(part) {
                canvas.rrect(r, 10.0, ink(theme.hover));
            }
            icons::draw(canvas, icon, RectF::new(r.x + 8.0, r.y, 22.0, r.h), 15.0, ink(theme.ink2));
            engine.draw(canvas, label, r.x + 38.0, r.cy(), 13.0, REGULAR, ink(theme.ink), Some(r.w - 70.0));
            let nudge = if self.hover == Some(part) { 2.0 } else { 0.0 };
            icons::draw(canvas, Icon::Forward, RectF::new(r.right() - 28.0 + nudge, r.y, 20.0, r.h), 12.0, ink(theme.ink3));
        }
    }

    /// The panel's own background over a band of it, to hide what has
    /// scrolled under its header or its foot.
    fn cover(canvas: &mut Canvas, theme: &Theme, band: RectF, radius: f32, fade: f32) {
        for color in [theme.bg_top.alpha(fade), theme.surface_focus.alpha(0.35 * fade)] {
            canvas.rrect(band, radius, color);
            // Square corners where the band meets the middle.
            let inner = if band.y <= MARGIN + 0.5 { RectF::new(band.x, band.y + radius, band.w, band.h - radius) } else { RectF::new(band.x, band.y, band.w, band.h - radius) };
            canvas.rect(inner, color);
        }
    }

    /// The settings or the log: a header with the way back, the middle
    /// (scrolled when it does not fit), and a foot.
    fn paint_inner(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, fade: f32) {
        let p = self.panel();
        let (ox, alpha) = self.slid(fade);
        let ink = |c: Rgba| c.alpha(alpha);
        let m = self.middle();
        for (item, y, h, explain) in self.placed() {
            let row = self.row_at(y, h);
            if row.bottom() + explain.unwrap_or(0.0) < m.y || row.y > m.bottom() {
                continue;
            }
            let row = row.offset(ox, 0.0);
            match item {
                Item::Switch(i) => self.paint_switch(canvas, engine, theme, i, row, alpha),
                Item::Subhead => {
                    engine.draw(canvas, &self.info.lists_title, row.x + 12.0, row.cy() + 4.0, SMALL, SEMIBOLD, ink(theme.ink2), Some(row.w - 24.0));
                }
                Item::Refresh => self.paint_refresh(canvas, engine, theme, row, alpha),
                Item::Entry(i) => {
                    let lines = self.laid.log.get(i).cloned().unwrap_or_default();
                    let mut ly = row.y + 10.0 + LINE_H / 2.0;
                    for line in &lines {
                        engine.draw(canvas, line, row.x + 12.0, ly, 13.0, REGULAR, ink(theme.ink), Some(row.w - 24.0));
                        ly += LINE_H;
                    }
                    if let Some(l) = self.log_lines.get(i) {
                        engine.draw(canvas, &l.when, row.x + 12.0, ly + 1.0, 11.5, REGULAR, ink(theme.ink3), Some(row.w - 24.0));
                    }
                    if i + 1 < self.log_lines.len() {
                        canvas.rect(RectF::new(row.x + 12.0, row.bottom() - 0.5, row.w - 24.0, 1.0), ink(theme.hairline));
                    }
                }
                Item::Empty => {
                    let mut ly = row.y + 16.0 + LINE_H / 2.0;
                    for line in &self.laid.empty {
                        let w = engine.width(line, 13.0, REGULAR, canvas.scale).min(row.w - 24.0);
                        engine.draw(canvas, line, row.cx() - w / 2.0, ly, 13.0, REGULAR, ink(theme.ink3), Some(w + 1.0));
                        ly += LINE_H;
                    }
                }
            }
            if let Some(e) = explain {
                self.paint_explain(canvas, engine, theme, RectF::new(row.x + 4.0, row.bottom(), row.w - 8.0, e - 6.0), alpha);
            }
        }
        // What scrolled under the header and the foot goes under them.
        let radius = 16.0;
        if self.max_scroll() > 0.0 {
            Self::cover(canvas, theme, RectF::new(p.x, p.y, p.w, HEAD_H), radius, fade);
            Self::cover(canvas, theme, RectF::new(p.x, m.bottom(), p.w, p.bottom() - m.bottom()), radius, fade);
            canvas.rrect_stroke(p, radius, 1.0, theme.hairline.alpha(fade));
            if self.scroll > 0.5 {
                canvas.rect(RectF::new(p.x, m.y - 0.5, p.w, 1.0), theme.hairline.alpha(fade));
            }
        }
        // Header: back, and the title of this face.
        let back = self.back_rect().offset(ox, 0.0);
        let back = if self.pressed == Some(PanelPart::Back) { back.scaled(0.9) } else { back };
        if self.pressed == Some(PanelPart::Back) {
            canvas.circle(back.cx(), back.cy(), back.w / 2.0, ink(theme.pressed));
        } else if self.hover == Some(PanelPart::Back) {
            canvas.circle(back.cx(), back.cy(), back.w / 2.0, ink(theme.hover));
        }
        icons::draw(canvas, Icon::Back, back, 16.0, ink(theme.ink));
        let title = if self.view == PanelView::Settings { &self.info.settings } else { &self.info.log };
        engine.draw(canvas, title, p.x + 46.0 + ox, p.y + 24.0, 15.0, SEMIBOLD, ink(theme.ink), Some(p.w - 62.0));
        // Foot: the settings page, or clearing the log.
        if self.has_foot() {
            let part = if self.view == PanelView::Settings { PanelPart::More } else { PanelPart::ClearLog };
            canvas.rect(RectF::new(p.x + 16.0, m.bottom(), p.w - 32.0, 1.0), ink(theme.hairline));
            let r = self.foot_rect().offset(ox, 0.0);
            let r = if self.pressed == Some(part) { r.scaled(0.98) } else { r };
            if self.pressed == Some(part) {
                canvas.rrect(r, 10.0, ink(theme.pressed));
            } else if self.hover == Some(part) {
                canvas.rrect(r, 10.0, ink(theme.hover));
            }
            let (icon, label, color) = if part == PanelPart::More { (Icon::Gear, &self.info.more, theme.ink) } else { (Icon::Close, &self.info.log_clear, theme.danger) };
            icons::draw(canvas, icon, RectF::new(r.x + 8.0, r.y, 22.0, r.h), if part == PanelPart::More { 15.0 } else { 12.0 }, ink(if part == PanelPart::More { theme.ink2 } else { theme.danger }));
            engine.draw(canvas, label, r.x + 38.0, r.cy(), 13.0, REGULAR, ink(color), Some(r.w - 70.0));
            if part == PanelPart::More {
                icons::draw(canvas, Icon::Forward, RectF::new(r.right() - 28.0, r.y, 20.0, r.h), 12.0, ink(theme.ink3));
            }
        }
    }

    /// The small "i" after a name: open, it is filled.
    fn paint_dot(&self, canvas: &mut Canvas, theme: &Theme, part: PanelPart, r: RectF, alpha: f32) {
        let open = self.explain == Some(part);
        let press = if self.pressed == Some(part) { 0.85 } else { 1.0 };
        let radius = 7.5 * press;
        let fill = if open {
            theme.ink
        } else if self.hover == Some(part) {
            theme.ink3.alpha(0.5)
        } else {
            theme.ink3.alpha(0.24)
        };
        canvas.circle(r.cx(), r.cy(), radius, fill.alpha(alpha * f32::from(fill.3) / 255.0));
        let glyph = if open { theme.bg_top } else { theme.ink2 };
        canvas.circle(r.cx(), r.cy() - 3.1 * press, 1.05 * press, glyph.alpha(alpha));
        let mut path = tiny_skia::PathBuilder::new();
        path.move_to(r.cx(), r.cy() - 0.6 * press);
        path.line_to(r.cx(), r.cy() + 3.4 * press);
        if let Some(path) = path.finish() {
            canvas.stroke(&path, tiny_skia::Transform::identity(), 1.6, glyph.alpha(alpha));
        }
    }

    fn paint_switch(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, i: usize, row: RectF, alpha: f32) {
        let ink = |c: Rgba| c.alpha(alpha);
        let Some(s) = self.info.switch_at(i) else { return };
        let part = PanelPart::Switch(i);
        if self.pressed == Some(part) {
            canvas.rrect(row, 10.0, ink(theme.pressed));
        } else if self.hover == Some(part) {
            canvas.rrect(row, 10.0, ink(theme.hover));
        }
        let name_w = self.laid.names.get(i).copied().unwrap_or(0.0);
        let room = row.w - 12.0 - 60.0;
        engine.draw(canvas, &s.name, row.x + 12.0, row.cy(), 13.0, REGULAR, ink(theme.ink), Some(room));
        self.paint_dot(canvas, theme, PanelPart::Info(i), Self::dot_rect(row, name_w, row.cy()), alpha);
        // The switch, in the settings page's colours.
        let t = self.knobs.get(i).map_or(if s.on { 1.0 } else { 0.0 }, |k| k.value).clamp(-0.1, 1.1);
        let press = if self.pressed == Some(part) { 0.9 } else { 1.0 };
        let track = RectF::new(row.right() - 12.0 - 36.0, row.cy() - 10.0, 36.0, 20.0).scaled(press);
        canvas.rrect(track, 10.0, ink(theme.ink3.alpha(0.45).mix(theme.accent, t.clamp(0.0, 1.0))));
        let d = track.h - 4.0;
        let knob = RectF::new(track.x + 2.0 + (track.w - 4.0 - d) * t, track.y + 2.0, d, d);
        canvas.shadow(knob, d / 2.0, 3.0, 1.0, Rgba(0, 0, 0, 50).alpha(alpha));
        canvas.circle(knob.cx(), knob.cy(), d / 2.0, ink(Rgba::WHITE));
    }

    fn paint_refresh(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, row: RectF, alpha: f32) {
        let ink = |c: Rgba| c.alpha(alpha);
        let Some(r) = &self.info.refresh else { return };
        let button = self.refresh_button_rect(row);
        let text_room = button.x - row.x - 20.0;
        engine.draw(canvas, &r.name, row.x + 12.0, row.cy() - 8.0, 13.0, REGULAR, ink(theme.ink), Some(text_room - 30.0));
        self.paint_dot(canvas, theme, PanelPart::RefreshInfo, Self::dot_rect(row, self.laid.refresh_name.min(text_room - 30.0), row.cy() - 8.0), alpha);
        engine.draw(canvas, &r.state, row.x + 12.0, row.cy() + 10.0, 11.5, REGULAR, ink(theme.ink3), Some(text_room));
        let b = if self.pressed == Some(PanelPart::Refresh) { button.scaled(0.94) } else { button };
        let fill = if r.busy {
            theme.hover
        } else if self.pressed == Some(PanelPart::Refresh) {
            theme.pressed
        } else if self.hover == Some(PanelPart::Refresh) {
            theme.hover.mix(theme.pressed, 0.5)
        } else {
            theme.hover
        };
        canvas.rrect(b, b.h / 2.0, ink(fill));
        canvas.rrect_stroke(b, b.h / 2.0, 1.0, ink(theme.hairline));
        let w = self.laid.refresh_button;
        engine.draw(canvas, &r.button, b.cx() - w / 2.0, b.cy(), 12.5, SEMIBOLD, ink(if r.busy { theme.ink3 } else { theme.ink }), Some(w + 1.0));
    }

    /// The box under an open dot: what on does and what off does, the way
    /// it is now marked.
    fn paint_explain(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, r: RectF, alpha: f32) {
        let ink = |c: Rgba| c.alpha(alpha);
        canvas.rrect(r, 10.0, ink(theme.ink3.alpha(if theme.dark { 0.16 } else { 0.1 })));
        let mut y = r.y + 10.0;
        for (word, now, lines) in &self.laid.explain {
            let mut x = r.x + 10.0;
            if let Some(word) = word {
                let tag = RectF::new(x, y, self.laid.tag, LINE_H);
                if *now {
                    canvas.rrect(tag, LINE_H / 2.0, ink(theme.accent.alpha(0.16)));
                    canvas.rrect_stroke(tag, LINE_H / 2.0, 1.0, ink(theme.accent));
                } else {
                    canvas.rrect(tag, LINE_H / 2.0, ink(theme.ink3.alpha(0.18)));
                }
                let w = engine.width(word, 11.0, SEMIBOLD, canvas.scale);
                engine.draw(canvas, word, tag.cx() - w / 2.0, tag.cy(), 11.0, SEMIBOLD, ink(if *now { theme.accent } else { theme.ink2 }), Some(w + 1.0));
                x += self.laid.tag + 8.0;
            }
            for line in lines {
                engine.draw(canvas, line, x, y + LINE_H / 2.0, SMALL, REGULAR, ink(if *now || word.is_none() { theme.ink } else { theme.ink2 }), Some(r.right() - x - 8.0));
                y += LINE_H;
            }
            y += 6.0;
        }
    }
}
