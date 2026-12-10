//! The pinned shortcuts in the top bar (D-093, D-161). They sit in a glass
//! pill like the dock's, right up against the address pill and from the
//! inside out: the newest pin next to the address, older ones further
//! out towards the navigation buttons. When the address pill grows (it is
//! pressed, and opens to its wide size) it pushes them out with it, and the
//! ones that no longer fit fold, oldest first, behind a last chip ("»")
//! that opens a menu of the rest. They stay out by default; with the
//! setting off they wait out of sight and come out when the pointer comes
//! to the bar.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, SEMIBOLD};
use crate::theme::Theme;
use skanpro_core::spring::Spring;
use std::rc::Rc;
use tiny_skia::Pixmap;

/// A chip is as big as the buttons beside it, with their 2 px between.
pub const CHIP: f32 = 30.0;
const STEP: f32 = CHIP + 2.0;
/// Each chip pops this long after the one before it...
const STAGGER: f32 = 0.028;
/// ...but the last no later than this.
const STAGGER_MAX: f32 = 0.22;
/// The pointer rests this long in the bar before they come out (a pointer
/// that only passes through on its way to the page does not call them)...
const INTENT: f32 = 0.09;
/// ...and is away this long before they go back.
const LINGER: f32 = 0.45;
/// How long they stay out to show where a new pin went (Ctrl+D).
const PEEK: f32 = 1.8;

/// A pin as the shelf shows it.
#[derive(Clone, Debug)]
pub struct PinView {
    pub title: String,
    pub url: String,
    pub icon: Option<Rc<Pixmap>>,
}

impl PartialEq for PinView {
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
            && self.url == other.url
            && match (&self.icon, &other.icon) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

/// What is under the pointer on the shelf.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShelfHit {
    /// A pin, by its place in the list (the order they were pinned in).
    Pin(usize),
    /// The last chip, for the pins that do not fit.
    More,
}

pub struct Shelf {
    /// In the order they were pinned: the last one is the newest, and sits
    /// next to the address pill.
    pins: Vec<PinView>,
    /// How many chips fit, counted from the inside; the older rest are
    /// behind `More`.
    fit: usize,
    more: bool,
    /// The outer bound: just right of the navigation buttons.
    from: f32,
    /// Where the pill's inner end goes while the address pill is at rest.
    rest_to: f32,
    /// Where it is now: pushed out while the address pill is wide.
    to: f32,
    out: bool,
    reveal: Spring,
    /// The pill's length in chips, following the count that fits.
    span: Spring,
    /// Each pin's size, by its place in the list, popping out in turn...
    pops: Vec<Spring>,
    glows: Vec<Spring>,
    /// ...and the More chip's.
    more_pop: Spring,
    more_glow: Spring,
    since: f32,
    peek: f32,
    in_bar: bool,
    in_for: f32,
    away_for: f32,
    pub always: bool,
    pub hover: Option<ShelfHit>,
    pub pressed: Option<ShelfHit>,
}

impl Default for Shelf {
    fn default() -> Self {
        Self {
            pins: Vec::new(),
            fit: 0,
            more: false,
            from: 0.0,
            rest_to: 0.0,
            to: 0.0,
            out: false,
            reveal: Spring::bouncy(0.0),
            span: Spring::with(0.0, 420.0, 26.0),
            pops: Vec::new(),
            glows: Vec::new(),
            more_pop: Spring::bouncy(0.0),
            more_glow: Spring::snappy(0.0),
            since: 0.0,
            peek: 0.0,
            in_bar: false,
            in_for: 0.0,
            away_for: 0.0,
            always: true,
            hover: None,
            pressed: None,
        }
    }
}

impl Shelf {
    pub fn pins(&self) -> &[PinView] {
        &self.pins
    }

    /// New pins. True when they changed.
    pub fn set_pins(&mut self, pins: Vec<PinView>) -> bool {
        if pins == self.pins {
            return false;
        }
        // A pin that was there keeps its springs (it does not pop in again);
        // a new one pops in.
        let mut pops = Vec::with_capacity(pins.len());
        let mut glows = Vec::with_capacity(pins.len());
        for pin in &pins {
            match self.pins.iter().position(|p| p.url == pin.url) {
                Some(i) => {
                    pops.push(self.pops[i]);
                    glows.push(self.glows[i]);
                }
                None => {
                    pops.push(Spring::bouncy(0.0));
                    glows.push(Spring::snappy(0.0));
                }
            }
        }
        self.pins = pins;
        self.pops = pops;
        self.glows = glows;
        self.place();
        true
    }

    /// The stretch of the bar it may take: `from` (just right of the
    /// navigation buttons) to `to` (short of the address pill at rest,
    /// swollen).
    pub fn layout(&mut self, from: f32, to: f32) {
        if (from, to) != (self.from, self.rest_to) {
            self.from = from;
            self.rest_to = to;
            self.to = to;
            self.place();
        }
    }

    /// The address pill's left edge, less the gap, as it is now: the pins
    /// keep out of its way. True when they moved.
    pub fn follow(&mut self, edge: f32) -> bool {
        let to = self.rest_to.min(edge);
        if (to - self.to).abs() < 0.01 {
            return false;
        }
        self.to = to;
        self.place();
        true
    }

    /// The chip `k` places from the inside.
    fn slot(&self, k: usize) -> RectF {
        let y = (crate::topbar::HEIGHT - CHIP) / 2.0;
        RectF::new(self.to - (k + 1) as f32 * STEP + 2.0, y, CHIP, CHIP)
    }

    /// How many places from the inside the pin at `index` sits.
    fn place_of(&self, index: usize) -> usize {
        self.pins.len() - 1 - index
    }

    fn place(&mut self) {
        let room = (self.to - self.from).max(0.0);
        // Chips that fit side by side, 2 px apart.
        let fits = ((room + 2.0) / STEP).floor().max(0.0) as usize;
        let n = self.pins.len();
        (self.fit, self.more) = if n <= fits { (n, false) } else if fits >= 1 { (fits - 1, true) } else { (0, false) };
        let chips = (self.fit + usize::from(self.more)) as f32;
        self.span.set(chips);
        if !self.out {
            self.span.jump(chips);
        }
        if self.hover.is_some_and(|h| !self.holds(h)) {
            self.hover = None;
        }
    }

    fn holds(&self, hit: ShelfHit) -> bool {
        match hit {
            ShelfHit::Pin(i) => i < self.pins.len() && self.place_of(i) < self.fit,
            ShelfHit::More => self.more,
        }
    }

    /// The pins behind the More chip, by their place in the list, the one
    /// nearest the bar first.
    pub fn hidden(&self) -> Vec<usize> {
        (0..self.pins.len().saturating_sub(self.fit)).rev().collect()
    }

    /// Whether the pointer is in the top bar.
    pub fn set_in_bar(&mut self, on: bool) -> bool {
        if on == self.in_bar {
            return false;
        }
        self.in_bar = on;
        true
    }

    /// Out for a moment, to show where a pin went or that one went away.
    pub fn peek(&mut self) {
        self.peek = PEEK;
    }

    /// Whether the chips are out (or on their way).
    pub fn out(&self) -> bool {
        self.out
    }

    /// Where a chip is, and whether it shows.
    pub fn rect(&self, hit: ShelfHit) -> Option<RectF> {
        if !self.out || !self.holds(hit) {
            return None;
        }
        Some(match hit {
            ShelfHit::Pin(i) => self.slot(self.place_of(i)),
            ShelfHit::More => self.slot(self.fit),
        })
    }

    /// The pill with every chip that shows, while they are out: the
    /// window's frame counts it as ours, gaps and all.
    pub fn pill(&self) -> Option<RectF> {
        let chips = self.fit + usize::from(self.more);
        (self.out && chips > 0).then(|| {
            let left = self.slot(chips - 1).x;
            RectF::new(left, self.slot(0).y, self.to - left, CHIP)
        })
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<ShelfHit> {
        if !self.out || self.reveal.value < 0.5 {
            return None;
        }
        if let Some(i) = (0..self.pins.len()).find(|&i| self.holds(ShelfHit::Pin(i)) && self.slot(self.place_of(i)).contains(x, y)) {
            return Some(ShelfHit::Pin(i));
        }
        (self.more && self.slot(self.fit).contains(x, y)).then_some(ShelfHit::More)
    }

    /// The pin the pointer is on, whose address the address pill shows
    /// meanwhile.
    pub fn preview(&self) -> Option<&PinView> {
        match self.hover {
            Some(ShelfHit::Pin(i)) if self.out => self.pins.get(i),
            _ => None,
        }
    }

    /// Advance its timers and springs. `focused`: the address pill is being
    /// typed in. Returns (something moved, a timer still runs).
    pub fn tick(&mut self, dt: f32, focused: bool, reduce_motion: bool) -> (bool, bool) {
        if self.in_bar {
            self.in_for += dt;
            self.away_for = 0.0;
        } else {
            self.away_for += dt;
            self.in_for = 0.0;
        }
        self.peek = (self.peek - dt).max(0.0);
        let any = !self.pins.is_empty() && (self.fit > 0 || self.more);
        // Kept out, they stay while the address is typed in too (pushed
        // aside); called by the pointer, they go while it is.
        let called = self.peek > 0.0 || (self.in_bar && (self.out || self.in_for >= INTENT)) || (self.out && self.away_for < LINGER);
        let want = any && (self.always || (!focused && called));
        if want != self.out {
            self.out = want;
            self.since = 0.0;
            if !want {
                self.hover = None;
                self.pressed = None;
            }
        }
        self.since += dt;
        let mut moving = false;
        self.reveal.set(if self.out { 1.0 } else { 0.0 });
        if reduce_motion {
            self.reveal.jump(self.reveal.target);
            self.span.jump(self.span.target);
        }
        moving |= self.reveal.step(dt);
        moving |= self.span.step(dt);
        // From the inside out: the newest first, the More chip last.
        let shown = self.fit + usize::from(self.more);
        let stagger = if shown > 1 { STAGGER.min(STAGGER_MAX / (shown - 1) as f32) } else { 0.0 };
        let (out, since, fit, n) = (self.out, self.since, self.fit, self.pins.len());
        let due = |k: usize| out && (reduce_motion || since >= k as f32 * stagger);
        for (i, pop) in self.pops.iter_mut().enumerate() {
            let k = n - 1 - i;
            let target = if k < fit && due(k) { 1.0 } else { 0.0 };
            pop.set(target);
            if reduce_motion {
                pop.jump(target);
            }
            moving |= pop.step(dt);
        }
        self.more_pop.set(if self.more && due(fit) { 1.0 } else { 0.0 });
        if reduce_motion {
            self.more_pop.jump(self.more_pop.target);
        }
        moving |= self.more_pop.step(dt);
        let lit = |hit: ShelfHit| if self.hover == Some(hit) || self.pressed == Some(hit) { 1.0 } else { 0.0 };
        let targets: Vec<f32> = (0..n).map(|i| lit(ShelfHit::Pin(i))).collect();
        for (glow, target) in self.glows.iter_mut().zip(targets) {
            glow.set(target);
            moving |= glow.step(dt);
        }
        self.more_glow.set(lit(ShelfHit::More));
        moving |= self.more_glow.step(dt);
        // Waiting to come out or to go back: another frame is wanted, but
        // nothing new is drawn for it.
        let waiting = any && !self.always && !focused && (self.peek > 0.0 || (self.in_bar && !self.out && self.in_for < INTENT) || (self.out && !self.in_bar && self.away_for < LINGER));
        (moving, waiting)
    }

    /// Draw the pill and its chips, as far out as they are.
    pub fn paint(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, glass: impl Fn(&mut Canvas, &Theme, RectF)) {
        let reveal = self.reveal.value.clamp(0.0, 1.12);
        let span = self.span.value.max(0.0);
        if reveal < 0.02 || span < 0.02 || self.pins.is_empty() {
            return;
        }
        // The pill grows out of its inner end, by the address pill, a
        // little past and back.
        let full = span * STEP - 2.0;
        let w = (full * reveal).max(CHIP * reveal.min(1.0) * span.min(1.0));
        let y = self.slot(0).y;
        glass(canvas, theme, RectF::new(self.to - w, y, w, CHIP));
        let n = self.pins.len();
        for i in 0..n {
            let pop = self.pops[i].value.clamp(0.0, 1.3);
            if pop < 0.05 {
                continue;
            }
            let k = n - 1 - i;
            let r = self.slot(k);
            let hit = ShelfHit::Pin(i);
            let squash = self.paint_glow(canvas, theme, hit, r, pop, self.glows[i].value);
            let alpha = pop.min(1.0);
            let pin = &self.pins[i];
            let size = 16.0 * pop * squash;
            let place = RectF::new(r.cx() - size / 2.0, r.cy() - size / 2.0, size, size);
            match &pin.icon {
                Some(icon) => canvas.image(icon, place, alpha),
                None => letter(canvas, engine, theme, &pin.url, &pin.title, place, alpha),
            }
        }
        let pop = self.more_pop.value.clamp(0.0, 1.3);
        if pop >= 0.05 {
            let r = self.slot(self.fit);
            let squash = self.paint_glow(canvas, theme, ShelfHit::More, r, pop, self.more_glow.value);
            let size = 15.0 * pop * squash;
            let w = engine.width("»", size, SEMIBOLD, canvas.scale);
            engine.draw(canvas, "»", r.cx() - w / 2.0, r.cy() - 0.5, size, SEMIBOLD, theme.ink2.alpha(pop.min(1.0)), None);
        }
    }

    /// A chip's glow under the pointer or a press; returns how much the
    /// press squashes it.
    fn paint_glow(&self, canvas: &mut Canvas, theme: &Theme, hit: ShelfHit, r: RectF, pop: f32, glow: f32) -> f32 {
        let pressed = self.pressed == Some(hit);
        let squash = if pressed { 0.9 } else { 1.0 };
        let glow = glow.clamp(0.0, 1.0);
        if glow > 0.01 {
            let fill = if pressed { theme.pressed } else { theme.hover };
            let g = r.inset(2.5).scaled(pop.min(1.0) * squash);
            canvas.rrect(g, g.h / 2.0, fill.alpha(glow));
        }
        squash
    }

    /// The chips' places as the trace tells them (`pin0`, `pin1`... by
    /// their place in the list, `pinmore`), while they are out.
    pub fn parts(&self) -> Vec<(String, RectF)> {
        if !self.out {
            return Vec::new();
        }
        let mut parts: Vec<(String, RectF)> = (0..self.pins.len()).filter_map(|i| self.rect(ShelfHit::Pin(i)).map(|r| (format!("pin{i}"), r))).collect();
        if let Some(r) = self.rect(ShelfHit::More) {
            parts.push(("pinmore".into(), r));
        }
        parts
    }
}

/// A site with no icon: the first letter of its name on a tile of its own
/// colour, as the dock and the extensions panel draw one.
fn letter(canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, url: &str, title: &str, r: RectF, alpha: f32) {
    let host = skanpro_core::omnibox::host(url).unwrap_or_default();
    let name = if host.is_empty() { title } else { host.as_str() };
    let tint = theme.tint_for(name);
    canvas.rrect(r, r.w * 0.28, tint.alpha(if theme.dark { 0.36 } else { 0.2 } * alpha));
    let letter: String = name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
    let size = r.w * 0.62;
    let w = engine.width(&letter, size, SEMIBOLD, canvas.scale);
    engine.draw(canvas, &letter, r.cx() - w / 2.0, r.cy(), size, SEMIBOLD, tint.mix(theme.ink, 0.35).alpha(alpha), Some(r.w));
}

/// The pin's star (D-160), drawn in the address pill before a pin's title
/// while the pointer is on that pin (`topbar`), and on the button that
/// pins the page.
pub fn pin_icon(canvas: &mut Canvas, r: RectF, size: f32, theme: &Theme, filled: bool) {
    let colour = if filled { theme.accent } else { theme.ink2 };
    icons::draw(canvas, if filled { Icon::StarFilled } else { Icon::Star }, r, size, colour);
}
