//! The tab dock: a glass pill at the bottom of the window with one tile per
//! tab. Inactive tabs are icon tiles, the active tab is a wider chip with
//! its title. Tiles swell under the pointer like the macOS Dock.
//!
//! `skanpro_core::dock` decides where things should be; this module springs
//! them there and paints them.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{Rgba, Theme};
use crate::{Button, DockDrag, UiAction};
use skanpro_core::dock::{self, DockLayout, DockMetrics};
use skanpro_core::spring::Spring;
use skanpro_core::{omnibox, TabId};
use std::rc::Rc;
use tiny_skia::Pixmap;

const TITLE_SIZE: f32 = 12.0;
const CLOSE: f32 = 18.0;
const DRAG_THRESHOLD: f32 = 5.0;

/// What the dock needs to know about one tab.
#[derive(Clone, Debug, PartialEq)]
pub struct TabView {
    pub id: TabId,
    pub label: String,
    pub url: String,
    pub loading: bool,
    pub asleep: bool,
    pub audible: bool,
}

struct Tile {
    view: TabView,
    icon: Option<Rc<Pixmap>>,
    x: Spring,
    w: Spring,
    /// 0 when absent, 1 when present; overshoots on the way in.
    pop: Spring,
    /// How much the pointer is "on" this tile, 0 to 1.
    lift: Spring,
    press: Spring,
    /// How much of a titled chip this tile currently is, 0 to 1.
    chip: Spring,
    closing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Tile(TabId),
    Close(TabId),
    Plus,
    /// The handle left in the dock's place while it is tucked away.
    Handle,
}

/// The handle while the dock is tucked away (D-070): its size, and how far
/// its middle is from the window's bottom edge.
const HANDLE_W: f32 = 64.0;
const HANDLE_H: f32 = 5.0;
const HANDLE_UP: f32 = 9.0;
/// The part around the handle that answers the pointer.
const HANDLE_HIT_W: f32 = 160.0;
const HANDLE_HIT_H: f32 = 22.0;

struct Press {
    target: Target,
    button: Button,
    x0: f32,
    /// Where the pointer is now, for dragging: the tile is put under it
    /// again on every frame, so that it stays under the finger while the
    /// pill itself moves (it re-centres as the chip folds).
    at: f32,
    /// Pointer offset from the tile's left edge, for dragging.
    grab: f32,
    dragging: bool,
}

pub struct Dock {
    pub metrics: DockMetrics,
    pub reduce_motion: bool,
    /// The dock floats over the page in a window of its own: no strip, only
    /// the pill, on a transparent background.
    pub floating: bool,
    width: f32,
    tiles: Vec<Tile>,
    active: Option<TabId>,
    layout: DockLayout,
    pill_x: Spring,
    pill_w: Spring,
    scroll: Spring,
    plus_glow: Spring,
    plus_press: Spring,
    /// 0 while the dock is shown, 1 while it is tucked away below the
    /// window's edge, leaving a handle (D-070).
    tuck: Spring,
    handle_glow: Spring,
    /// The pointer is over the handle (so it asks for the dock once).
    on_handle: bool,
    /// The tab whose tile the pointer was last said to be over (D-086).
    hover_said: Option<TabId>,
    pointer: Option<(f32, f32)>,
    press: Option<Press>,
    spin: f32,
    fresh: bool,
    /// The layout must be made again (a chip folded or unfolded).
    relayout_wanted: bool,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Dock {
    pub fn new(metrics: DockMetrics) -> Self {
        Self {
            metrics,
            reduce_motion: false,
            floating: false,
            width: 0.0,
            tiles: Vec::new(),
            active: None,
            layout: dock::layout(&metrics, 0.0, 0, None, 0.0),
            pill_x: Spring::snappy(0.0),
            pill_w: Spring::snappy(0.0),
            scroll: Spring::snappy(0.0),
            plus_glow: Spring::snappy(0.0),
            plus_press: Spring::bouncy(0.0),
            tuck: Spring::snappy(0.0),
            handle_glow: Spring::snappy(0.0),
            on_handle: false,
            hover_said: None,
            pointer: None,
            press: None,
            spin: 0.0,
            fresh: true,
            relayout_wanted: false,
        }
    }

    pub fn height(&self) -> f32 {
        self.metrics.strip_h
    }

    /// Tuck the dock away below the window's edge, or bring it back. Only a
    /// floating dock tucks: a dock in its own strip covers nothing. It goes
    /// down without overshoot and comes back with a little bounce. Never
    /// out from under a press (D-162): a tab being dragged would be left
    /// where it was, and the release would find nothing to drop.
    pub fn set_tucked(&mut self, on: bool) {
        let on = on && self.floating;
        if on && self.press.is_some() {
            return;
        }
        let target = if on { 1.0 } else { 0.0 };
        if self.tuck.target == target {
            return;
        }
        let shape = if on { Spring::snappy(0.0) } else { Spring::with(0.0, 420.0, 24.0) };
        self.tuck.target = target;
        self.tuck.stiffness = shape.stiffness;
        self.tuck.damping = shape.damping;
        if on {
            self.press = None;
        }
        self.on_handle = false;
    }

    pub fn tucked(&self) -> bool {
        self.tuck.target > 0.5
    }

    /// The button held down on the dock, if any: its release is still to
    /// come.
    pub fn held(&self) -> Option<Button> {
        self.press.as_ref().map(|p| p.button)
    }

    /// The tab being dragged, if any.
    pub fn dragged(&self) -> Option<TabId> {
        self.press.as_ref().filter(|p| p.dragging).and_then(|p| match p.target {
            Target::Tile(id) => Some(id),
            _ => None,
        })
    }

    /// Put the dragged tile under the pointer again (it is where the
    /// pointer is, less where it was taken), kept inside the pill. Returns
    /// the tab and where its centre would be if it were not kept in, in the
    /// content's coordinates: past the last tile's centre is past the last
    /// tile (kept in, it could never get there, and a tab could not be
    /// dragged to the end).
    fn hold_dragged(&mut self) -> Option<(TabId, f32)> {
        let press = self.press.as_ref().filter(|p| p.dragging)?;
        let Target::Tile(id) = press.target else { return None };
        let (at, grab) = (press.at, press.grab);
        let origin = self.origin();
        let content = self.layout.content_w;
        let t = self.tiles.iter_mut().find(|t| t.view.id == id && !t.closing)?;
        // Its width as it will be, not as it is on the way there (a chip
        // folding into a tile), so that the places it trades with the
        // others do not shift while it folds.
        let w = t.w.target;
        let x = at - origin - grab;
        t.x.jump(x.clamp(0.0, (content - w).max(0.0)));
        // Its place is judged where the pill is going, not where it is on
        // the way: picked up, the tab in front folds and the pill closes
        // up, and judged against the pill on its way the tab jumped a
        // place it was not over (Windows run 83).
        let settled = self.pill_x.target + self.metrics.pad - self.scroll.target;
        Some((id, at - settled - grab + w / 2.0))
    }

    /// How far the pill has gone down: all the way below the strip, shadow
    /// and all, when tucked.
    fn dy(&self) -> f32 {
        self.tuck.value * (self.metrics.strip_h + 8.0)
    }

    fn handle_rect(&self) -> RectF {
        RectF::new((self.width - HANDLE_W) / 2.0, self.metrics.strip_h - HANDLE_UP - HANDLE_H / 2.0, HANDLE_W, HANDLE_H)
    }

    fn handle_hit(&self) -> RectF {
        RectF::new((self.width - HANDLE_HIT_W) / 2.0, self.metrics.strip_h - HANDLE_HIT_H, HANDLE_HIT_W, HANDLE_HIT_H)
    }

    pub fn set_metrics(&mut self, metrics: DockMetrics, engine: &mut TextEngine, scale: f32) {
        self.metrics = metrics;
        self.relayout(engine, scale, false);
    }

    pub fn resize(&mut self, width: f32, engine: &mut TextEngine, scale: f32) {
        self.width = width;
        // Follow a window resize exactly; springing here would look like lag.
        self.relayout(engine, scale, false);
    }

    /// Lay out again if a drag asked for it. Returns true if it did.
    pub fn relayout_if_wanted(&mut self, engine: &mut TextEngine, scale: f32) -> bool {
        if !std::mem::take(&mut self.relayout_wanted) {
            return false;
        }
        self.relayout(engine, scale, true);
        true
    }

    pub fn set_icon(&mut self, id: TabId, icon: Option<Rc<Pixmap>>) {
        if let Some(t) = self.tiles.iter_mut().find(|t| t.view.id == id) {
            t.icon = icon;
        }
    }

    /// Bring the tiles in line with the tab strip. New tabs pop in, closed
    /// tabs collapse, everything else springs to its new place.
    pub fn sync(&mut self, tabs: &[TabView], active: Option<TabId>, engine: &mut TextEngine, scale: f32) {
        for t in &mut self.tiles {
            if !t.closing && !tabs.iter().any(|v| v.id == t.view.id) {
                t.closing = true;
                t.pop.set(0.0);
                t.w.set(0.0);
            }
        }
        // Rebuild the visual order: live tabs in strip order, each closing
        // tile kept after the live tile it used to follow.
        let mut old = std::mem::take(&mut self.tiles);
        let mut out: Vec<Tile> = Vec::with_capacity(tabs.len() + 2);
        let mut closing_after: Vec<(Option<TabId>, Tile)> = Vec::new();
        let mut prev_live = None;
        for t in old.drain(..) {
            if t.closing {
                closing_after.push((prev_live, t));
            } else {
                prev_live = Some(t.view.id);
                out.push(t);
            }
        }
        let mut live: Vec<Tile> = Vec::with_capacity(tabs.len());
        for v in tabs {
            let tile = match out.iter().position(|t| t.view.id == v.id) {
                Some(i) => {
                    let mut t = out.swap_remove(i);
                    t.view = v.clone();
                    t
                }
                None => Tile {
                    view: v.clone(),
                    icon: None,
                    x: Spring::snappy(f32::NAN),
                    w: Spring::snappy(0.0),
                    pop: if self.fresh || self.reduce_motion { Spring::bouncy(1.0) } else { Spring { target: 1.0, ..Spring::bouncy(0.4) } },
                    lift: Spring::bouncy(0.0),
                    press: Spring::bouncy(0.0),
                    chip: Spring::snappy(0.0),
                    closing: false,
                },
            };
            live.push(tile);
        }
        for (after, tile) in closing_after {
            let at = after.and_then(|id| live.iter().position(|t| t.view.id == id)).map_or(0, |i| i + 1);
            live.insert(at, tile);
        }
        self.tiles = live;

        let changed_active = self.active != active;
        self.active = active;
        if changed_active && !self.fresh && !self.reduce_motion {
            // A small kick so switching tabs has a heartbeat.
            if let Some(t) = self.tiles.iter_mut().find(|t| Some(t.view.id) == active) {
                t.pop.velocity += 3.5;
            }
        }
        let animate = !self.fresh;
        self.relayout(engine, scale, animate);
        if changed_active {
            self.reveal_active();
        }
        self.fresh = false;
    }

    fn live(&self) -> impl Iterator<Item = &Tile> {
        self.tiles.iter().filter(|t| !t.closing)
    }

    fn relayout(&mut self, engine: &mut TextEngine, scale: f32, animate: bool) {
        let animate = animate && !self.reduce_motion;
        let count = self.live().count();
        let active_index = self.live().position(|t| Some(t.view.id) == self.active);
        // A tab being dragged is a plain tile, even the active one: what
        // moves under the finger is the tab itself, not its title.
        let dragged_id = self.dragged();
        let titled = self.metrics.titles && dragged_id.is_none_or(|id| Some(id) != self.active);
        let chip_want = match active_index.and_then(|i| self.live().nth(i)) {
            Some(t) if titled => {
                self.metrics.tile + engine.width(&t.view.label, TITLE_SIZE, REGULAR, scale).ceil() + 4.0 + CLOSE + 8.0
            }
            _ => self.metrics.tile,
        };
        self.layout = dock::layout(&self.metrics, self.width, count, active_index, chip_want);
        let dragged = dragged_id;
        let (tile, chip_min) = (self.layout.tile, self.metrics.chip_min);
        let mut slot = 0;
        for t in self.tiles.iter_mut() {
            if t.closing {
                continue;
            }
            let s = self.layout.slots[slot];
            let is_chip = Some(slot) == active_index && titled && s.w >= chip_min.min(tile + 40.0);
            slot += 1;
            let born = t.x.value.is_nan();
            if born || !animate {
                // A new tile appears in place (its pop spring does the show).
                t.x.jump(s.x);
                t.w.jump(if born && animate { tile.min(s.w) } else { s.w });
                t.w.set(s.w);
                t.chip.jump(if is_chip { 1.0 } else { 0.0 });
            } else {
                if dragged != Some(t.view.id) {
                    t.x.set(s.x);
                }
                t.w.set(s.w);
                t.chip.set(if is_chip { 1.0 } else { 0.0 });
            }
        }
        if animate {
            self.pill_x.set(self.layout.pill_x);
            self.pill_w.set(self.layout.pill_w);
        } else {
            self.pill_x.jump(self.layout.pill_x);
            self.pill_w.jump(self.layout.pill_w);
        }
        let max = self.layout.max_scroll();
        if self.scroll.target > max {
            self.scroll.set(max);
        }
    }

    fn reveal_active(&mut self) {
        let index = self.live().position(|t| Some(t.view.id) == self.active);
        if let Some(i) = index {
            let to = self.layout.reveal(i, self.scroll.target);
            if self.reduce_motion || self.fresh {
                self.scroll.jump(to);
            } else {
                self.scroll.set(to);
            }
        }
    }

    fn origin(&self) -> f32 {
        self.pill_x.value + self.metrics.pad - self.scroll.value
    }

    fn pill_rect(&self) -> RectF {
        RectF::new(self.pill_x.value, (self.metrics.strip_h - self.metrics.pill_h) / 2.0 + self.dy(), self.pill_w.value, self.metrics.pill_h)
    }

    fn plus_rect(&self) -> RectF {
        let s = self.metrics.tile;
        RectF::new(self.pill_x.value + self.pill_w.value - self.metrics.pad - s, (self.metrics.strip_h - s) / 2.0 + self.dy(), s, s)
    }

    /// The clipped window that tab tiles live in.
    fn view_rect(&self) -> RectF {
        let pill = self.pill_rect();
        let x0 = pill.x + self.metrics.pad;
        let x1 = (self.plus_rect().x - self.metrics.gap).max(x0);
        RectF::new(x0, self.dy(), x1 - x0, self.metrics.strip_h)
    }

    fn tile_rect(&self, t: &Tile) -> RectF {
        let th = self.layout.tile;
        RectF::new(self.origin() + t.x.value, (self.metrics.strip_h - th) / 2.0 + self.dy(), t.w.value.max(0.0), th)
    }

    /// Where a tab's tile is, in strip coordinates (for anchoring menus).
    pub fn rect_of(&self, id: TabId) -> Option<RectF> {
        self.tiles.iter().find(|t| t.view.id == id && !t.closing).map(|t| self.tile_rect(t))
    }

    /// True when every tile is where it will stay: none is dragged, slides,
    /// grows, shrinks or is on its way out. (Tiles lifting under the pointer do not
    /// count: that moves none of them.)
    pub fn at_rest(&self) -> bool {
        self.dragged().is_none() && self.still_but(None)
    }

    /// A tab is held in a drag and everything else has come to rest: the
    /// other tiles stand in their places (D-162).
    pub fn held_at_rest(&self) -> bool {
        self.dragged().is_some_and(|id| self.still_but(Some(id)))
    }

    fn still_but(&self, held: Option<TabId>) -> bool {
        self.tiles.iter().all(|t| !t.closing && (Some(t.view.id) == held || t.x.settled()) && t.w.settled())
            && [&self.pill_x, &self.pill_w, &self.scroll].iter().all(|s| s.settled())
    }

    fn close_rect(&self, tile: RectF) -> RectF {
        RectF::new(tile.right() - 7.0 - CLOSE, tile.cy() - CLOSE / 2.0, CLOSE, CLOSE)
    }

    fn target_at(&self, x: f32, y: f32) -> Option<Target> {
        if self.tucked() {
            return self.handle_hit().contains(x, y).then_some(Target::Handle);
        }
        if self.plus_rect().inset(-2.0).contains(x, y) {
            return Some(Target::Plus);
        }
        if !self.view_rect().contains(x, y) {
            return None;
        }
        for t in self.tiles.iter().filter(|t| !t.closing) {
            // Half the gap on each side belongs to the tile, so there are no
            // dead pixels between tiles.
            let r = self.tile_rect(t);
            let hit = RectF::new(r.x - self.metrics.gap / 2.0, self.dy(), r.w + self.metrics.gap, self.metrics.strip_h);
            if hit.contains(x, y) {
                if t.chip.value > 0.5 && self.close_rect(r).contains(x, y) {
                    return Some(Target::Close(t.view.id));
                }
                return Some(Target::Tile(t.view.id));
            }
        }
        None
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) -> Vec<UiAction> {
        self.pointer = Some((x, y));
        let mut out = Vec::new();
        if self.tucked() {
            // Coming onto the handle asks for the dock, once.
            let on = self.handle_hit().contains(x, y);
            if on && !self.on_handle {
                out.push(UiAction::DockPeek);
            }
            self.on_handle = on;
            return out;
        }
        // On a tile of a tab out of sight: said once, so that the app can
        // wake its page before the click (D-086). Not while dragging.
        let over = match self.target_at(x, y) {
            Some(Target::Tile(id)) if self.press.is_none() && self.active != Some(id) => Some(id),
            _ => None,
        };
        if over != self.hover_said {
            self.hover_said = over;
            if let Some(id) = over {
                out.push(UiAction::HoverTab(id));
            }
        }
        let Some(press) = self.press.as_mut() else { return out };
        let Target::Tile(id) = press.target else { return out };
        if press.button != Button::Left {
            return out;
        }
        press.at = x;
        if !press.dragging && (x - press.x0).abs() > DRAG_THRESHOLD {
            press.dragging = true;
            out.push(UiAction::DockDrag(DockDrag::Start(id)));
            if self.active == Some(id) {
                // The chip folds into a tile; the shell lays out again.
                self.relayout_wanted = true;
                // Keep the grab inside the tile it becomes.
                press.grab = press.grab.min(self.layout.tile / 2.0);
            }
            if !self.reduce_motion {
                // Picked up: it lets go of the press and jumps up a little.
                if let Some(t) = self.tiles.iter_mut().find(|t| t.view.id == id) {
                    t.lift.velocity += 6.0;
                }
            }
        }
        let centers: Vec<(TabId, f32)> = self.live().map(|t| (t.view.id, t.x.target + t.w.target / 2.0)).collect();
        if let Some((id, mine)) = self.hold_dragged() {
            let from = centers.iter().position(|(i, _)| *i == id).unwrap_or(0);
            let to = centers.iter().filter(|(i, c)| *i != id && *c < mine).count();
            if to != from {
                out.push(UiAction::MoveTab(id, to));
            }
        }
        out
    }

    pub fn pointer_leave(&mut self) {
        self.pointer = None;
        self.on_handle = false;
        self.hover_said = None;
    }

    pub fn pointer_down(&mut self, button: Button, x: f32, y: f32) -> Vec<UiAction> {
        let mut out = Vec::new();
        let Some(target) = self.target_at(x, y) else { return out };
        if target == Target::Handle {
            out.push(UiAction::DockPeek);
            return out;
        }
        let mut grab = 0.0;
        if let (Button::Left, Target::Tile(id)) = (button, target) {
            // Switch on press, like every desktop browser: it feels instant.
            if self.active != Some(id) {
                out.push(UiAction::ActivateTab(id));
            }
            if let Some(t) = self.tiles.iter().find(|t| t.view.id == id) {
                grab = x - self.tile_rect(t).x;
            }
        }
        // (The other buttons act when they come up: the middle one closes
        // the tab, the right one asks for its menu.)
        self.press = Some(Press { target, button, x0: x, at: x, grab, dragging: false });
        out
    }

    pub fn pointer_up(&mut self, button: Button, x: f32, y: f32) -> Vec<UiAction> {
        let mut out = Vec::new();
        let Some(press) = self.press.take() else { return out };
        if press.button != button {
            self.press = Some(press);
            return out;
        }
        let over = self.target_at(x, y);
        match (button, press.target) {
            (Button::Left, Target::Close(id)) if over == Some(Target::Close(id)) => out.push(UiAction::CloseTab(id)),
            (Button::Left, Target::Plus) if over == Some(Target::Plus) => out.push(UiAction::NewTab),
            (Button::Middle | Button::Right, Target::Tile(id)) | (Button::Middle | Button::Right, Target::Close(id)) => {
                // The middle button closes the tab, the right one asks for
                // its menu: both when they come up where they went down.
                if matches!(over, Some(Target::Tile(i)) | Some(Target::Close(i)) if i == id) {
                    out.push(if button == Button::Middle { UiAction::CloseTab(id) } else { UiAction::TabMenu(id) });
                }
            }
            (Button::Left, Target::Tile(id)) if press.dragging => {
                out.push(UiAction::DockDrag(DockDrag::Drop(id)));
                if self.active == Some(id) {
                    self.relayout_wanted = true;
                }
                // Let the dragged tile settle into its slot, and land there
                // with a little bounce.
                let slot = self.live().position(|t| t.view.id == id).and_then(|i| self.layout.slots.get(i).copied());
                let reduce = self.reduce_motion;
                if let (Some(s), Some(t)) = (slot, self.tiles.iter_mut().find(|t| t.view.id == id)) {
                    t.x.set(s.x);
                    if !reduce {
                        t.pop.velocity -= 3.0;
                    }
                }
            }
            _ => {}
        }
        out
    }

    pub fn wheel(&mut self, dx: f32, dy: f32) {
        let max = self.layout.max_scroll();
        if max > 0.0 {
            let d = if dx.abs() > dy.abs() { dx } else { dy };
            self.scroll.set((self.scroll.target + d).clamp(0.0, max));
        }
    }

    /// True when the pointer is over something clickable.
    pub fn is_hot(&self, x: f32, y: f32) -> bool {
        self.target_at(x, y).is_some()
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        let mut moving = false;
        // The tile being dragged stays under the pointer while the pill
        // moves under it.
        self.hold_dragged();
        let dragged = self.dragged();
        let pointer = self.pointer.filter(|&(x, y)| self.pill_rect().inset(-6.0).contains(x, y) || self.press.is_some());
        let hover = pointer.and_then(|(x, y)| self.target_at(x, y));
        let pressed = self.press.as_ref().map(|p| p.target);
        let reach = self.layout.tile * 1.7;
        let origin = self.origin();
        for t in &mut self.tiles {
            let center = origin + t.x.value + t.w.value / 2.0;
            // Dock-style swell: strongest under the pointer, fading over
            // about one and a half tiles to each side. A tile being dragged
            // is held up all the way.
            let lift = match pointer {
                _ if dragged == Some(t.view.id) => 1.0,
                Some((x, _)) if !t.closing => smooth(1.0 - (x - center).abs() / reach).powi(2),
                _ => 0.0,
            };
            t.lift.set(lift);
            // Pressed, it gives; picked up, it lets go of the press.
            let down = matches!(pressed, Some(Target::Tile(id)) if id == t.view.id) && dragged != Some(t.view.id);
            t.press.set(if down { 1.0 } else { 0.0 });
            for s in [&mut t.x, &mut t.w, &mut t.pop, &mut t.lift, &mut t.press, &mut t.chip] {
                if self.reduce_motion {
                    s.jump(s.target);
                } else {
                    moving |= s.step(dt);
                }
            }
            if t.view.loading && !t.closing {
                moving = true;
            }
        }
        self.tiles.retain(|t| !(t.closing && (t.pop.value < 0.05 || t.w.value < 1.0)));
        self.plus_glow.set(if hover == Some(Target::Plus) { 1.0 } else { 0.0 });
        self.plus_press.set(if pressed == Some(Target::Plus) { 1.0 } else { 0.0 });
        self.handle_glow.set(if self.on_handle { 1.0 } else { 0.0 });
        for s in [&mut self.pill_x, &mut self.pill_w, &mut self.scroll, &mut self.plus_glow, &mut self.plus_press, &mut self.tuck, &mut self.handle_glow] {
            if self.reduce_motion {
                s.jump(s.target);
            } else {
                moving |= s.step(dt);
            }
        }
        self.spin = (self.spin + dt * 300.0) % 360.0;
        moving
    }

    pub fn paint(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        let pill = self.pill_rect();
        let radius = (pill.h * 0.36).min(pill.h / 2.0);
        if self.floating {
            // Nothing but the pill: the page shows all around it.
            canvas.clear(Rgba(0, 0, 0, 0));
            let away = self.tuck.value.clamp(0.0, 1.0);
            if away > 0.01 {
                // Tucked away: a slim handle where the dock was. Around it a
                // touch of colour no one sees, so that the dock's window
                // answers the pointer there and not the page.
                let glow = self.handle_glow.value.clamp(0.0, 1.0);
                canvas.rrect(self.handle_hit(), HANDLE_HIT_H / 2.0, Rgba(0, 0, 0, 2));
                let h = self.handle_rect().scaled(1.0 + 0.18 * glow);
                canvas.shadow(h, h.h / 2.0, 4.0, 1.0, Rgba(0, 0, 0, (if theme.dark { 120.0 } else { 60.0 } * away) as u8));
                canvas.rrect(h, h.h / 2.0, theme.ink2.alpha(away * (0.55 + 0.35 * glow)));
                if pill.y >= self.metrics.strip_h {
                    return;
                }
            }
            canvas.shadow(pill, radius, 12.0, 4.0, Rgba(0, 0, 0, if theme.dark { 130 } else { 70 }));
            canvas.rrect(pill, radius, theme.bg_top.alpha(0.94));
        } else {
            canvas.clear_gradient(theme.bg_top, theme.bg_bottom);
            canvas.rect(RectF::new(0.0, 0.0, self.width, 1.0), theme.hairline);
            canvas.shadow(pill, radius, 10.0, 3.0, theme.shadow);
        }
        // The glass pill: soft shadow, translucent body, a bright upper lip
        // and a hairline rim.
        canvas.rrect(pill, radius, theme.pill);
        canvas.rrect_gradient(pill, radius, theme.pill_shine.alpha(0.55), theme.pill_shine.alpha(0.0));
        canvas.rrect_stroke(pill, radius, 1.0, theme.pill_edge);
        canvas.rrect_stroke(RectF::new(pill.x + radius * 0.6, pill.y + 1.0, pill.w - radius * 1.2, 1.0), 0.5, 1.0, theme.pill_shine.alpha(0.5));

        // Tiles, back to front: resting ones first, the lifted ones on top.
        let view = self.view_rect();
        let overflow = self.layout.max_scroll() > 0.5;
        let mut order: Vec<usize> = (0..self.tiles.len()).collect();
        order.sort_by(|&a, &b| self.tiles[a].lift.value.total_cmp(&self.tiles[b].lift.value));
        for i in order {
            let r = self.tile_rect(&self.tiles[i]);
            if overflow && (r.right() < view.x || r.x > view.right()) {
                continue;
            }
            self.paint_tile(canvas, engine, theme, i, if overflow { Some(view) } else { None });
        }

        let plus = self.plus_rect();
        let glow = self.plus_glow.value.clamp(0.0, 1.0);
        let pr = plus.scaled(1.0 + 0.06 * glow - 0.1 * self.plus_press.value);
        canvas.rrect(pr, pr.h * 0.3, theme.hover.alpha(glow));
        icons::draw(canvas, Icon::Plus, pr, (plus.h * 0.44).max(11.0), theme.ink2.mix(theme.ink, glow));
    }

    fn paint_tile(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, index: usize, clip_to: Option<RectF>) {
        let base = self.tile_rect(&self.tiles[index]);
        let t = &self.tiles[index];
        if base.w < 1.0 {
            return;
        }
        let th = self.layout.tile;
        let chip = t.chip.value.clamp(0.0, 1.0);
        let active = Some(t.view.id) == self.active;
        let lift = t.lift.value.clamp(0.0, 1.3);
        let pop = t.pop.value.max(0.0);
        let fade = (pop * 1.6).clamp(0.0, 1.0) * if t.closing { (t.w.value / th).clamp(0.0, 1.0) } else { 1.0 };
        // A titled chip barely swells (its text must stay crisp); icon tiles
        // swell like dock icons.
        let swell = 0.16 - 0.13 * chip;
        let scale = (1.0 + swell * lift - 0.07 * t.press.value.clamp(-0.5, 1.5)) * pop.min(1.3);
        let rise = (4.0 - 2.0 * chip) * lift;
        let mut r = base.scaled(scale).offset(0.0, -rise);
        if let Some(view) = clip_to {
            // Scrolling dock: keep tiles inside the view rather than drawing
            // over the pill's edge. Partly hidden tiles are simply squeezed.
            let x0 = r.x.max(view.x);
            let x1 = r.right().min(view.right());
            if x1 - x0 < 4.0 {
                return;
            }
            r = RectF::new(x0, r.y, x1 - x0, r.h);
        }
        let radius = r.h * 0.3;

        if self.dragged() == Some(t.view.id) {
            // Held up off the pill: a deeper shadow under it.
            canvas.shadow(r, radius, 9.0, 4.0, theme.shadow.alpha(0.7 * fade));
        }
        if active {
            canvas.shadow(r, radius, 5.0, 1.5, theme.shadow.alpha(0.55 * fade));
            canvas.rrect(r, radius, theme.chip.alpha(fade));
            canvas.rrect_stroke(r, radius, 1.0, theme.chip_edge.alpha(fade));
        } else {
            canvas.rrect(r, radius, theme.tile.mix(theme.pressed, lift.min(1.0) * 0.6).alpha(fade));
        }

        // The icon sits in a square at the left end of the tile.
        let boxr = RectF::new(r.x, r.y, r.h.min(r.w), r.h);
        let icon_size = (th * 0.5).round() * scale.min(1.25);
        let icon_rect = RectF::new(boxr.cx() - icon_size / 2.0, boxr.cy() - icon_size / 2.0, icon_size, icon_size);
        let dim = if t.view.asleep { 0.45 } else { 1.0 };
        let internal = omnibox::internal_page(&t.view.url).map(|page| match page {
            "settings" => Icon::Gear,
            "shield" => Icon::Shield,
            "history" => Icon::Clock,
            "downloads" => Icon::Download,
            "passwords" => Icon::Key,
            "feedback" => Icon::Speech,
            _ => Icon::Search,
        });
        if let Some(icon) = internal {
            icons::draw(canvas, icon, boxr, icon_size.max(12.0), theme.ink2.alpha(fade * dim));
        } else if let Some(img) = &t.icon {
            canvas.image(img, icon_rect, fade * dim);
        } else {
            // No icon yet: the site's initial on a tint that is always the
            // same for that site.
            let host = omnibox::host(&t.view.url).unwrap_or_default();
            let letter = host.chars().find(|c| c.is_alphanumeric()).or_else(|| t.view.label.chars().find(|c| c.is_alphanumeric()));
            let badge = icon_rect.scaled(1.18);
            canvas.rrect(badge, badge.h * 0.3, theme.tint_for(&host).alpha(fade * dim));
            if let Some(c) = letter {
                let s = c.to_uppercase().to_string();
                let size = badge.h * 0.6;
                let w = engine.width(&s, size, SEMIBOLD, canvas.scale);
                engine.draw(canvas, &s, badge.cx() - w / 2.0, badge.cy(), size, SEMIBOLD, Rgba::WHITE.alpha(fade), None);
            }
        }
        if t.view.loading && fade > 0.5 {
            // A turning arc around the icon while the page loads.
            let mut p = tiny_skia::PathBuilder::new();
            let rad = icon_size / 2.0 + 4.0;
            for i in 0..=18 {
                let a = (self.spin + i as f32 * 14.0).to_radians();
                let (x, y) = (boxr.cx() + rad * a.cos(), boxr.cy() + rad * a.sin());
                if i == 0 {
                    p.move_to(x, y);
                } else {
                    p.line_to(x, y);
                }
            }
            if let Some(path) = p.finish() {
                canvas.stroke(&path, tiny_skia::Transform::identity(), 1.5, theme.accent.alpha(fade));
            }
        }

        if chip > 0.05 && r.w > r.h + 24.0 {
            let x = r.x + r.h - 2.0;
            let close = self.close_rect(r);
            let room = close.x - 4.0 - x;
            if room > 12.0 {
                engine.draw(canvas, &t.view.label, x, r.cy(), TITLE_SIZE, REGULAR, theme.ink.alpha(chip * fade), Some(room));
            }
            let over_close = self.pointer.is_some_and(|(px, py)| self.close_rect(base).contains(px, py));
            if over_close {
                canvas.rrect(close, CLOSE / 2.0, theme.hover.alpha(chip));
            }
            icons::draw(canvas, Icon::Close, close, 11.0, if over_close { theme.ink } else { theme.ink3 }.alpha(chip * fade));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skanpro_core::settings::DockSize;

    fn tab(id: u64) -> TabView {
        TabView { id: TabId(id), label: format!("Tab {id}"), url: "https://example.com/".into(), loading: false, asleep: false, audible: false }
    }

    fn settled_dock() -> Dock {
        let mut engine = TextEngine::new();
        let mut dock = Dock::new(DockMetrics::new(DockSize::Medium, false));
        dock.resize(1200.0, &mut engine, 1.0);
        dock.sync(&[tab(1), tab(2), tab(3)], Some(TabId(1)), &mut engine, 1.0);
        for _ in 0..240 {
            dock.tick(1.0 / 60.0);
        }
        dock
    }

    fn centre(dock: &Dock, id: u64) -> (f32, f32) {
        let r = dock.rect_of(TabId(id)).unwrap();
        (r.x + r.w / 2.0, r.y + r.h / 2.0)
    }

    /// The dock as the app drives it: it switches and moves tabs when the
    /// dock asks.
    struct Driven {
        dock: Dock,
        engine: TextEngine,
        tabs: Vec<TabView>,
        active: Option<TabId>,
        said: Vec<UiAction>,
    }

    impl Driven {
        fn new(n: u64) -> Self {
            let mut engine = TextEngine::new();
            let mut dock = Dock::new(DockMetrics::new(DockSize::Medium, false));
            dock.floating = true;
            dock.resize(1200.0, &mut engine, 1.0);
            let tabs: Vec<TabView> = (1..=n).map(tab).collect();
            dock.sync(&tabs, Some(TabId(1)), &mut engine, 1.0);
            let mut d = Self { dock, engine, tabs, active: Some(TabId(1)), said: Vec::new() };
            d.settle();
            d
        }

        fn apply(&mut self, actions: Vec<UiAction>) {
            for a in actions {
                match a {
                    UiAction::ActivateTab(id) => self.active = Some(id),
                    UiAction::MoveTab(id, to) => {
                        let from = self.tabs.iter().position(|t| t.id == id).unwrap();
                        let t = self.tabs.remove(from);
                        self.tabs.insert(to.min(self.tabs.len()), t);
                    }
                    _ => {}
                }
                self.said.push(a);
            }
            let tabs = self.tabs.clone();
            self.dock.sync(&tabs, self.active, &mut self.engine, 1.0);
            self.dock.relayout_if_wanted(&mut self.engine, 1.0);
        }

        fn frames(&mut self, n: usize) {
            for _ in 0..n {
                self.dock.tick(1.0 / 60.0);
            }
        }

        fn settle(&mut self) {
            self.frames(240);
        }

        fn centre(&self, id: u64) -> (f32, f32) {
            centre(&self.dock, id)
        }

        /// Press on a tab, drag it sideways in small steps with frames in
        /// between, and let go.
        fn drag(&mut self, id: u64, to_x: f32) {
            let (x0, y) = self.centre(id);
            let a = self.dock.pointer_move(x0, y);
            self.apply(a);
            let a = self.dock.pointer_down(Button::Left, x0, y);
            self.apply(a);
            self.frames(3);
            for i in 1..=12 {
                let x = x0 + (to_x - x0) * i as f32 / 12.0;
                let a = self.dock.pointer_move(x, y);
                self.apply(a);
                self.frames(2);
            }
            let a = self.dock.pointer_up(Button::Left, to_x, y);
            self.apply(a);
        }

        /// Every tile in its tab's slot, side by side in the tabs' order.
        fn in_order(&self) -> bool {
            let rects: Vec<RectF> = self.tabs.iter().map(|t| self.dock.rect_of(t.id).unwrap()).collect();
            rects.windows(2).all(|w| w[0].right() < w[1].x + 0.5) && rects.iter().all(|r| (r.y - rects[0].y).abs() < 0.5)
        }
    }

    /// The owner, 2026-12-09: after dragging tabs back and forth a couple
    /// of times the dock stopped bouncing and a tab stuck to the pointer.
    /// However often it is dragged, each drop lands, and nothing is held.
    #[test]
    fn a_tab_dragged_back_and_forth_lands_every_time() {
        let mut d = Driven::new(4);
        let far_left = d.centre(1).0 - 20.0;
        let far_right = d.centre(4).0 + 20.0;
        for round in 0..6 {
            let id = 2 + round % 2;
            let to = if round % 2 == 0 { far_right } else { far_left };
            d.drag(id, to);
            assert_eq!(d.dock.held(), None, "round {round}: nothing is held after the release");
            d.settle();
            assert!(d.dock.at_rest(), "round {round}: the tiles come to rest");
            assert!(d.in_order(), "round {round}: every tile lands in its slot");
            let want = if round % 2 == 0 { 3 } else { 0 };
            assert_eq!(d.tabs.iter().position(|t| t.id == TabId(id)), Some(want), "round {round}: the tab went where it was dropped");
        }
        let starts = d.said.iter().filter(|a| matches!(a, UiAction::DockDrag(DockDrag::Start(_)))).count();
        let drops = d.said.iter().filter(|a| matches!(a, UiAction::DockDrag(DockDrag::Drop(_)))).count();
        assert_eq!((starts, drops), (6, 6));
        // And the pointer over it afterwards moves nothing.
        let before: Vec<RectF> = d.tabs.iter().map(|t| d.dock.rect_of(t.id).unwrap()).collect();
        let (x, y) = d.centre(1);
        for dx in [-30.0, 0.0, 30.0, 60.0] {
            let a = d.dock.pointer_move(x + dx, y);
            d.apply(a);
            d.settle();
        }
        let after: Vec<RectF> = d.tabs.iter().map(|t| d.dock.rect_of(t.id).unwrap()).collect();
        assert_eq!(before, after);
    }

    /// While the chip in front folds into a tile, the pill re-centres under
    /// it: the dragged tile stays under the pointer all the same.
    #[test]
    fn a_dragged_tile_stays_under_the_pointer_while_the_pill_moves() {
        let mut d = Driven::new(3);
        let (x0, y) = d.centre(1);
        let a = d.dock.pointer_down(Button::Left, x0, y);
        d.apply(a);
        let x = x0 + 30.0;
        let a = d.dock.pointer_move(x, y);
        d.apply(a);
        for _ in 0..30 {
            d.frames(1);
            let r = d.dock.rect_of(TabId(1)).unwrap();
            assert!(r.x <= x + 0.5 && x <= r.right() + 0.5, "under the pointer at {x}: {r:?}");
        }
        // Held, the others come to rest in their places, which can be told
        // (the trace's "dock-held"), while the dock as a whole is not.
        d.frames(60);
        assert_eq!(d.dock.dragged(), Some(TabId(1)));
        assert!(d.dock.held_at_rest() && !d.dock.at_rest());
        let a = d.dock.pointer_up(Button::Left, x, y);
        d.apply(a);
        d.settle();
        assert!(d.in_order());
    }

    /// Picked up, the tab in front folds into a tile and the pill closes up
    /// around it; a short pull does not move it a place while the pill is
    /// on its way (Windows run 83: it jumped one to the right).
    #[test]
    fn picking_up_the_tab_in_front_moves_it_nowhere() {
        let mut d = Driven::new(4);
        let (x0, y) = d.centre(1);
        let a = d.dock.pointer_down(Button::Left, x0, y);
        d.apply(a);
        // Quicker than frames come, as a mouse's moves do.
        for i in 1..=8 {
            let a = d.dock.pointer_move(x0 + 2.0 * i as f32, y);
            d.apply(a);
        }
        d.frames(60);
        let a = d.dock.pointer_move(x0 + 16.0, y);
        d.apply(a);
        assert!(!d.said.iter().any(|a| matches!(a, UiAction::MoveTab(..))), "{:?}", d.said);
        let a = d.dock.pointer_up(Button::Left, x0 + 16.0, y);
        d.apply(a);
        d.settle();
        assert_eq!(d.tabs[0].id, TabId(1));
        assert!(d.in_order());
    }

    /// A page that asks the dock to step aside while a tab is held on it
    /// does not take it away from under the press.
    #[test]
    fn the_dock_does_not_tuck_away_from_under_a_press() {
        let mut d = Driven::new(3);
        let (x, y) = d.centre(2);
        let a = d.dock.pointer_down(Button::Left, x, y);
        d.apply(a);
        let a = d.dock.pointer_move(x + 20.0, y);
        d.apply(a);
        d.dock.set_tucked(true);
        assert!(!d.dock.tucked());
        assert_eq!(d.dock.held(), Some(Button::Left));
        let a = d.dock.pointer_up(Button::Left, x + 20.0, y);
        d.apply(a);
        d.dock.set_tucked(true);
        assert!(d.dock.tucked(), "once let go, it may");
    }

    #[test]
    fn coming_onto_a_tile_out_of_sight_says_so_once() {
        let mut dock = settled_dock();
        let hovers = |actions: Vec<UiAction>| actions.into_iter().filter(|a| matches!(a, UiAction::HoverTab(_))).collect::<Vec<_>>();
        // The tab in front needs no waking.
        let (x, y) = centre(&dock, 1);
        assert!(hovers(dock.pointer_move(x, y)).is_empty());
        let (x, y) = centre(&dock, 2);
        assert_eq!(hovers(dock.pointer_move(x, y)), vec![UiAction::HoverTab(TabId(2))]);
        assert!(hovers(dock.pointer_move(x + 1.0, y)).is_empty(), "once per visit");
        let (x, y) = centre(&dock, 3);
        assert_eq!(hovers(dock.pointer_move(x, y)), vec![UiAction::HoverTab(TabId(3))]);
        // Out and back in: a new visit.
        dock.pointer_leave();
        assert_eq!(hovers(dock.pointer_move(x, y)), vec![UiAction::HoverTab(TabId(3))]);
    }
}
