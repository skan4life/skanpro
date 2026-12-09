//! The pinned shortcuts in the top bar (D-093). They wait out of sight;
//! when the pointer comes to the bar they pop out one after another beside
//! the navigation buttons, in a glass pill like the dock's, and go back a
//! moment after it leaves. Ctrl+Shift+B keeps them out. What does not fit
//! waits behind a last chip that opens a menu of the rest.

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
    Pin(usize),
    /// The last chip, for the pins that do not fit.
    More,
}

pub struct Shelf {
    pins: Vec<PinView>,
    /// How many chips fit; the rest are behind `More`.
    fit: usize,
    more: bool,
    rects: Vec<RectF>,
    more_rect: RectF,
    /// The pill with every chip that fits in it, all the way out.
    pill: RectF,
    /// Where it may go: from the navigation buttons to the address pill.
    room: (f32, f32),
    out: bool,
    reveal: Spring,
    /// Each chip's size (and More's, last), popping out in turn.
    pops: Vec<Spring>,
    glows: Vec<Spring>,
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
            rects: Vec::new(),
            more_rect: RectF::default(),
            pill: RectF::default(),
            room: (0.0, 0.0),
            out: false,
            reveal: Spring::bouncy(0.0),
            pops: Vec::new(),
            glows: Vec::new(),
            since: 0.0,
            peek: 0.0,
            in_bar: false,
            in_for: 0.0,
            away_for: 0.0,
            always: false,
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
        self.pins = pins;
        self.place();
        true
    }

    /// The stretch of the bar it may take: `from` (just right of the
    /// navigation buttons) to `to` (short of the address pill).
    pub fn layout(&mut self, from: f32, to: f32) {
        if (from, to) != self.room {
            self.room = (from, to);
            self.place();
        }
    }

    fn place(&mut self) {
        let (from, to) = self.room;
        let room = (to - from).max(0.0);
        // Chips that fit side by side, 2 px apart.
        let fits = ((room + 2.0) / STEP).floor().max(0.0) as usize;
        let n = self.pins.len();
        (self.fit, self.more) = if n <= fits { (n, false) } else if fits >= 1 { (fits - 1, true) } else { (0, false) };
        let y = (crate::topbar::HEIGHT - CHIP) / 2.0;
        self.rects = (0..self.fit).map(|i| RectF::new(from + i as f32 * STEP, y, CHIP, CHIP)).collect();
        self.more_rect = if self.more { RectF::new(from + self.fit as f32 * STEP, y, CHIP, CHIP) } else { RectF::default() };
        let chips = self.fit + usize::from(self.more);
        self.pill = if chips > 0 { RectF::new(from, y, chips as f32 * STEP - 2.0, CHIP) } else { RectF::default() };
        let out = if self.out { 1.0 } else { 0.0 };
        self.pops.resize_with(chips, || Spring::bouncy(out));
        self.glows.resize_with(chips, || Spring::snappy(0.0));
        if self.hover.is_some_and(|h| !self.holds(h)) {
            self.hover = None;
        }
    }

    fn holds(&self, hit: ShelfHit) -> bool {
        match hit {
            ShelfHit::Pin(i) => i < self.fit,
            ShelfHit::More => self.more,
        }
    }

    /// The pins behind the More chip, by their place in the list.
    pub fn hidden(&self) -> std::ops::Range<usize> {
        self.fit..self.pins.len()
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
            ShelfHit::Pin(i) => self.rects[i],
            ShelfHit::More => self.more_rect,
        })
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<ShelfHit> {
        if !self.out || self.reveal.value < 0.5 {
            return None;
        }
        if let Some(i) = self.rects.iter().position(|r| r.contains(x, y)) {
            return Some(ShelfHit::Pin(i));
        }
        (self.more && self.more_rect.contains(x, y)).then_some(ShelfHit::More)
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
    /// typed in, wide over where the chips go. Returns (something moved,
    /// a timer still runs).
    pub fn tick(&mut self, dt: f32, focused: bool, reduce_motion: bool) -> (bool, bool) {
        if self.in_bar {
            self.in_for += dt;
            self.away_for = 0.0;
        } else {
            self.away_for += dt;
            self.in_for = 0.0;
        }
        self.peek = (self.peek - dt).max(0.0);
        let any = !self.pins.is_empty() && self.pill.w > 0.0;
        let called = self.always || self.peek > 0.0 || (self.in_bar && (self.out || self.in_for >= INTENT)) || (self.out && self.away_for < LINGER);
        let want = any && !focused && called;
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
        }
        moving |= self.reveal.step(dt);
        let chips = self.pops.len();
        let stagger = if chips > 1 { STAGGER.min(STAGGER_MAX / (chips - 1) as f32) } else { 0.0 };
        for (i, pop) in self.pops.iter_mut().enumerate() {
            let target = if self.out && (reduce_motion || self.since >= i as f32 * stagger) { 1.0 } else { 0.0 };
            pop.set(target);
            if reduce_motion {
                pop.jump(target);
            }
            moving |= pop.step(dt);
        }
        for (i, glow) in self.glows.iter_mut().enumerate() {
            let hit = if i < self.fit { ShelfHit::Pin(i) } else { ShelfHit::More };
            glow.set(if self.hover == Some(hit) || self.pressed == Some(hit) { 1.0 } else { 0.0 });
            moving |= glow.step(dt);
        }
        // Waiting to come out or to go back: another frame is wanted, but
        // nothing new is drawn for it.
        let waiting = any && !focused && (self.peek > 0.0 || (self.in_bar && !self.out && self.in_for < INTENT) || (self.out && !self.in_bar && !self.always && self.away_for < LINGER));
        (moving, waiting)
    }

    /// Draw the pill and its chips, as far out as they are.
    pub fn paint(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, glass: impl Fn(&mut Canvas, &Theme, RectF)) {
        let reveal = self.reveal.value.clamp(0.0, 1.12);
        if reveal < 0.02 || self.pill.w <= 0.0 {
            return;
        }
        // The pill grows out of its left end, a little past and back.
        let w = (self.pill.w * reveal).max(CHIP * reveal.min(1.0));
        glass(canvas, theme, RectF::new(self.pill.x, self.pill.y, w, self.pill.h));
        for i in 0..self.pops.len() {
            let pop = self.pops[i].value.clamp(0.0, 1.3);
            if pop < 0.05 {
                continue;
            }
            let (hit, r) = if i < self.fit { (ShelfHit::Pin(i), self.rects[i]) } else { (ShelfHit::More, self.more_rect) };
            let squash = if self.pressed == Some(hit) { 0.9 } else { 1.0 };
            let glow = self.glows[i].value.clamp(0.0, 1.0);
            if glow > 0.01 {
                let fill = if self.pressed == Some(hit) { theme.pressed } else { theme.hover };
                let g = r.inset(2.5).scaled(pop.min(1.0) * squash);
                canvas.rrect(g, g.h / 2.0, fill.alpha(glow));
            }
            let alpha = pop.min(1.0);
            match hit {
                ShelfHit::Pin(i) => {
                    let pin = &self.pins[i];
                    let size = 16.0 * pop * squash;
                    let place = RectF::new(r.cx() - size / 2.0, r.cy() - size / 2.0, size, size);
                    match &pin.icon {
                        Some(icon) => canvas.image(icon, place, alpha),
                        None => letter(canvas, engine, theme, &pin.url, &pin.title, place, alpha),
                    }
                }
                ShelfHit::More => {
                    let size = 15.0 * pop * squash;
                    let w = engine.width("»", size, SEMIBOLD, canvas.scale);
                    engine.draw(canvas, "»", r.cx() - w / 2.0, r.cy() - 0.5, size, SEMIBOLD, theme.ink2.alpha(alpha), None);
                }
            }
        }
    }

    /// The chips' places as the trace tells them (`pin0`, `pin1`...,
    /// `pinmore`), while they are out.
    pub fn parts(&self) -> Vec<(String, RectF)> {
        if !self.out {
            return Vec::new();
        }
        let mut parts: Vec<(String, RectF)> = self.rects.iter().enumerate().map(|(i, r)| (format!("pin{i}"), *r)).collect();
        if self.more {
            parts.push(("pinmore".into(), self.more_rect));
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

/// Its pin, drawn in the address pill before a pin's title while the
/// pointer is on that pin (`topbar`), and on the button that pins the page.
pub fn pin_icon(canvas: &mut Canvas, r: RectF, size: f32, theme: &Theme, filled: bool) {
    let colour = if filled { theme.accent } else { theme.ink2 };
    icons::draw(canvas, if filled { Icon::PinFilled } else { Icon::Pin }, r, size, colour);
}
