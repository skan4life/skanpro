//! The top bar: navigation, the address pill (the chrome's focal point),
//! the update button (once a newer version is ready, D-078), the downloads
//! button (once something is downloaded), the Shield counter, the menu
//! button and, on Windows, the caption buttons.

use crate::canvas::{Canvas, RectF};
use crate::field::TextField;
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{Rgba, Theme};
use crate::PageState;
use skanpro_core::omnibox;
use skanpro_core::spring::Spring;

pub const HEIGHT: f32 = 38.0;
const BUTTON: f32 = 30.0;
const FIELD_H: f32 = 28.0;
/// The pill at rest: as wide as an address needs to be read.
const FIELD_REST: f32 = 400.0;
/// The pill while typing: room for long addresses and the suggestions.
const FIELD_MAX: f32 = 720.0;
const FIELD_PAD: f32 = 14.0;
const CAPTION_W: f32 = 46.0;
const SHIELD_RESERVED: f32 = 62.0;
pub const TEXT_SIZE: f32 = 13.0;
/// The update button's words.
pub const UPDATE_TEXT: f32 = 12.0;
const UPDATE_PAD: f32 = 12.0;

/// Words on the accent colour: dark on a light accent (Windows' dark
/// theme), white on a deep one.
fn on_accent(accent: Rgba) -> Rgba {
    let light = 0.2126 * f32::from(accent.0) + 0.7152 * f32::from(accent.1) + 0.0722 * f32::from(accent.2);
    if light > 150.0 {
        Rgba::hex(0x101014)
    } else {
        Rgba::WHITE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopButton {
    Back,
    Forward,
    Reload,
    Shield,
    Menu,
    Minimize,
    Maximize,
    Close,
    Downloads,
    Update,
}

const BUTTONS: [TopButton; 10] = [
    TopButton::Back,
    TopButton::Forward,
    TopButton::Reload,
    TopButton::Update,
    TopButton::Downloads,
    TopButton::Shield,
    TopButton::Menu,
    TopButton::Minimize,
    TopButton::Maximize,
    TopButton::Close,
];

/// What the downloads button shows (D-073).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DownloadBadge {
    /// The button is there: something was downloaded since the window
    /// opened, as in Chrome and Edge.
    pub shown: bool,
    /// Downloads going now (running or paused).
    pub active: usize,
    /// How far along the running ones are together; None while none of
    /// them knows its size.
    pub fraction: Option<f32>,
}

pub struct TopBar {
    /// Draw our own minimize / maximize / close (Windows).
    pub caption_buttons: bool,
    /// Space kept free on the left (the macOS traffic lights).
    pub left_inset: f32,
    pub page: PageState,
    pub field: TextField,
    pub focused: bool,
    pub placeholder: String,
    pub maximized: bool,
    width: f32,
    rects: [RectF; 10],
    /// The pill at rest and while typing; it springs between the two.
    field_rest: RectF,
    field_full: RectF,
    /// Hover glow per button, 0 to 1.
    glow: [Spring; 10],
    pub hover: Option<TopButton>,
    pub pressed: Option<TopButton>,
    focus: Spring,
    loading: Spring,
    phase: f32,
    pub downloads: DownloadBadge,
    /// The button's size: it pops in, and bounces when a download starts.
    dl_pop: Spring,
    /// The arrow's drop when a download starts, 1 at the bottom.
    dl_drop: Spring,
    /// The ring's progress, following the downloads' smoothly.
    dl_ring: Spring,
    /// How much of the ring shows (it fades out when all are done).
    dl_ring_alpha: Spring,
    /// Where the turning arc is, for downloads of unknown size.
    dl_spin: f32,
    /// Seconds left of the tick shown when a download is complete.
    dl_done: f32,
    /// The update button's words and their width, while a newer version
    /// is ready (D-078).
    update: Option<(String, f32)>,
    /// The update button's size: it pops in.
    up_pop: Spring,
}

impl TopBar {
    pub fn new(caption_buttons: bool, left_inset: f32) -> Self {
        Self {
            caption_buttons,
            left_inset,
            page: PageState::default(),
            field: TextField::default(),
            focused: false,
            placeholder: String::new(),
            maximized: false,
            width: 0.0,
            rects: [RectF::default(); 10],
            field_rest: RectF::default(),
            field_full: RectF::default(),
            glow: [Spring::snappy(0.0); 10],
            hover: None,
            pressed: None,
            focus: Spring::snappy(0.0),
            loading: Spring::snappy(0.0),
            phase: 0.0,
            downloads: DownloadBadge::default(),
            dl_pop: Spring::bouncy(0.0),
            dl_drop: Spring::bouncy(0.0),
            dl_ring: Spring::snappy(0.0),
            dl_ring_alpha: Spring::snappy(0.0),
            dl_spin: 0.0,
            dl_done: 0.0,
            update: None,
            up_pop: Spring::bouncy(0.0),
        }
    }

    /// The update button's words, while it is there.
    pub fn update_label(&self) -> Option<&str> {
        self.update.as_ref().map(|(label, _)| label.as_str())
    }

    /// The update button's words and their width (None: no button). True
    /// when it came or went, which changes the layout.
    pub fn set_update(&mut self, label: Option<(String, f32)>, reduce_motion: bool) -> bool {
        let came = label.is_some() && self.update.is_none();
        let went = label.is_none() && self.update.is_some();
        self.update = label;
        if came {
            self.up_pop = Spring { target: 1.0, ..Spring::bouncy(0.3) };
        }
        if went || reduce_motion {
            self.up_pop.jump(if went { 0.0 } else { 1.0 });
        }
        came || went
    }

    /// New numbers for the downloads button. True when it came or went,
    /// which changes the layout.
    pub fn set_downloads(&mut self, badge: DownloadBadge) -> bool {
        let before = self.downloads;
        self.downloads = badge;
        if badge.shown && !before.shown {
            self.dl_pop = Spring { target: 1.0, ..Spring::bouncy(0.35) };
        }
        if !badge.shown {
            self.dl_pop.jump(0.0);
        }
        if badge.active > before.active {
            // A new download: the arrow drops into the tray and the button
            // gives a little bounce.
            self.dl_drop.jump(1.0);
            self.dl_drop.set(0.0);
            self.dl_pop = Spring { target: 1.0, velocity: 6.0, ..Spring::bouncy(self.dl_pop.value.max(0.88)) };
            if before.active == 0 {
                self.dl_ring.jump(badge.fraction.unwrap_or(0.0));
            }
        }
        self.dl_ring.set(badge.fraction.unwrap_or(0.0));
        self.dl_ring_alpha.set(if badge.active > 0 { 1.0 } else { 0.0 });
        badge.shown != before.shown
    }

    /// Put the downloads button's springs where they are going (reduced
    /// motion).
    pub fn settle_downloads(&mut self) {
        for spring in [&mut self.dl_pop, &mut self.dl_drop, &mut self.dl_ring, &mut self.dl_ring_alpha] {
            spring.jump(spring.target);
        }
    }

    /// A download is complete: the tick shows for a moment.
    pub fn download_done(&mut self) {
        self.dl_done = 1.6;
        self.dl_ring.set(1.0);
        self.dl_pop = Spring { target: 1.0, velocity: 5.0, ..Spring::bouncy(self.dl_pop.value.max(0.9)) };
    }

    pub fn layout(&mut self, width: f32) {
        self.width = width;
        let y = (HEIGHT - BUTTON) / 2.0;
        let left = self.left_inset.max(8.0);
        for (i, b) in [TopButton::Back, TopButton::Forward, TopButton::Reload].into_iter().enumerate() {
            self.rects[b as usize] = RectF::new(left + i as f32 * (BUTTON + 2.0), y, BUTTON, BUTTON);
        }
        let left_end = left + 3.0 * BUTTON + 4.0;

        let mut right = width - 8.0;
        if self.caption_buttons {
            for (i, b) in [TopButton::Close, TopButton::Maximize, TopButton::Minimize].into_iter().enumerate() {
                self.rects[b as usize] = RectF::new(width - (i as f32 + 1.0) * CAPTION_W, 0.0, CAPTION_W, HEIGHT);
            }
            right = width - 3.0 * CAPTION_W - 6.0;
        } else {
            for b in [TopButton::Close, TopButton::Maximize, TopButton::Minimize] {
                self.rects[b as usize] = RectF::default();
            }
        }
        self.rects[TopButton::Menu as usize] = RectF::new(right - BUTTON, y, BUTTON, BUTTON);
        let shield_x = right - BUTTON - 2.0 - SHIELD_RESERVED;
        self.rects[TopButton::Shield as usize] = RectF::new(shield_x, y, SHIELD_RESERVED, BUTTON);
        let mut right_group = if self.downloads.shown {
            let x = shield_x - BUTTON - 2.0;
            self.rects[TopButton::Downloads as usize] = RectF::new(x, y, BUTTON, BUTTON);
            x
        } else {
            self.rects[TopButton::Downloads as usize] = RectF::default();
            shield_x
        };
        self.rects[TopButton::Update as usize] = match &self.update {
            Some((_, text_w)) => {
                let w = (text_w + 2.0 * UPDATE_PAD).round();
                right_group -= w + 6.0;
                RectF::new(right_group, y + 2.0, w, BUTTON - 4.0)
            }
            None => RectF::default(),
        };

        // The address pill: centred on the window when there is room,
        // otherwise centred in what is left between the two button groups.
        // It never takes the whole bar: the empty space beside it is what the
        // user grabs to move the window.
        let (min_x, max_x) = (left_end + 24.0, right_group - 12.0);
        let place = |want: f32| {
            let w = want.min(max_x - min_x).max(40.0);
            let x = ((width - w) / 2.0).clamp(min_x, (max_x - w).max(min_x));
            RectF::new(x.round(), (HEIGHT - FIELD_H) / 2.0, w.round(), FIELD_H)
        };
        self.field_full = place((width * 0.6).min(FIELD_MAX));
        self.field_rest = place((width * 0.36).min(FIELD_REST));
    }

    /// Where the pill is now: small at rest, wide while the user types.
    pub fn field_rect(&self) -> RectF {
        let f = self.focus.value.clamp(0.0, 1.0);
        if f <= 0.0 {
            return self.field_rest;
        }
        let (a, b) = (self.field_rest, self.field_full);
        let lerp = |p: f32, q: f32| p + (q - p) * f;
        RectF::new(lerp(a.x, b.x), a.y, lerp(a.w, b.w), a.h)
    }

    /// Where the pill ends up when typing, which is where the suggestions
    /// hang from.
    pub fn field_full(&self) -> RectF {
        self.field_full
    }

    /// The part of the pill that holds editable text.
    pub fn text_area(&self) -> RectF {
        {
        let r = self.field_rect();
        RectF::new(r.x + FIELD_PAD, r.y, r.w - 2.0 * FIELD_PAD, r.h)
        }
    }

    pub fn rect_of(&self, b: TopButton) -> RectF {
        if b == TopButton::Shield {
            // Only the icon and the number are the button, not the whole
            // reserved slot.
            let r = self.rects[b as usize];
            return RectF::new(r.x, r.y, self.shield_width(None), r.h);
        }
        self.rects[b as usize]
    }

    /// The buttons that can be pressed right now, with where they are.
    pub fn buttons(&self) -> impl Iterator<Item = (TopButton, RectF)> + '_ {
        BUTTONS.into_iter().filter(|&b| self.enabled(b)).map(|b| (b, self.rect_of(b)))
    }

    pub fn button_at(&self, x: f32, y: f32) -> Option<TopButton> {
        BUTTONS.into_iter().find(|&b| self.rect_of(b).contains(x, y) && self.enabled(b))
    }

    fn enabled(&self, b: TopButton) -> bool {
        match b {
            TopButton::Back => self.page.can_back,
            TopButton::Forward => self.page.can_forward,
            TopButton::Minimize | TopButton::Maximize | TopButton::Close => self.caption_buttons,
            TopButton::Downloads => self.downloads.shown,
            TopButton::Update => self.update.is_some(),
            _ => true,
        }
    }

    fn shield_label(&self) -> String {
        match self.page.blocked {
            0 => String::new(),
            n if n > 9999 => "9999+".into(),
            n => n.to_string(),
        }
    }

    fn shield_width(&self, measured: Option<f32>) -> f32 {
        let label = self.shield_label();
        if label.is_empty() || !self.page.shield_on {
            return BUTTON;
        }
        // Without a text engine at hand (hit testing) estimate the digits.
        let text_w = measured.unwrap_or(label.len() as f32 * 6.6);
        (26.0 + text_w + 8.0).min(SHIELD_RESERVED)
    }

    pub fn set_hover(&mut self, hover: Option<TopButton>) {
        self.hover = hover;
    }

    /// Advance animations. Returns true while anything is still moving.
    pub fn tick(&mut self, dt: f32) -> bool {
        let mut moving = false;
        for b in BUTTONS {
            let target = if self.hover == Some(b) || self.pressed == Some(b) { 1.0 } else { 0.0 };
            self.glow[b as usize].set(target);
            moving |= self.glow[b as usize].step(dt);
        }
        self.focus.set(if self.focused { 1.0 } else { 0.0 });
        moving |= self.focus.step(dt);
        self.loading.set(if self.page.loading { 1.0 } else { 0.0 });
        moving |= self.loading.step(dt);
        if self.page.loading || self.loading.value > 0.02 {
            self.phase = (self.phase + dt * 0.85) % 1.0;
            moving = true;
        }
        if self.update.is_some() {
            moving |= self.up_pop.step(dt);
        }
        if self.downloads.shown {
            for spring in [&mut self.dl_pop, &mut self.dl_drop, &mut self.dl_ring, &mut self.dl_ring_alpha] {
                moving |= spring.step(dt);
            }
            if self.downloads.active > 0 && self.downloads.fraction.is_none() {
                self.dl_spin = (self.dl_spin + dt * 1.1) % 1.0;
                moving = true;
            }
            if self.dl_done > 0.0 {
                self.dl_done = (self.dl_done - dt).max(0.0);
                moving = true;
            }
        }
        moving
    }

    fn icon_button(&self, canvas: &mut Canvas, theme: &Theme, b: TopButton, icon: Icon, color: Rgba) {
        let r = self.rect_of(b);
        let glow = self.glow[b as usize].value.clamp(0.0, 1.0);
        if glow > 0.01 {
            let fill = if self.pressed == Some(b) { theme.pressed } else { theme.hover };
            canvas.rrect(r.inset(1.0), 9.0, fill.alpha(glow));
        }
        let squash = if self.pressed == Some(b) { 0.9 } else { 1.0 };
        icons::draw(canvas, icon, r, 16.0 * squash, color);
    }

    pub fn paint(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        canvas.clear(theme.bg_top);
        // One hairline separates the chrome from the page.
        canvas.rect(RectF::new(0.0, HEIGHT - 1.0, self.width, 1.0), theme.hairline);

        let dim = |on: bool| if on { theme.ink } else { theme.ink3.alpha(0.55) };
        self.icon_button(canvas, theme, TopButton::Back, Icon::Back, dim(self.page.can_back));
        self.icon_button(canvas, theme, TopButton::Forward, Icon::Forward, dim(self.page.can_forward));
        let reload = if self.page.loading { Icon::Close } else { Icon::Reload };
        self.icon_button(canvas, theme, TopButton::Reload, reload, theme.ink);

        self.paint_field(canvas, engine, theme);
        if self.update.is_some() {
            self.paint_update(canvas, engine, theme);
        }
        if self.downloads.shown {
            self.paint_downloads(canvas, theme);
        }
        self.paint_shield(canvas, engine, theme);
        self.icon_button(canvas, theme, TopButton::Menu, Icon::Menu, theme.ink);

        if self.caption_buttons {
            for (b, icon) in [
                (TopButton::Minimize, Icon::WinMinimize),
                (TopButton::Maximize, if self.maximized { Icon::WinRestore } else { Icon::WinMaximize }),
                (TopButton::Close, Icon::WinClose),
            ] {
                let r = self.rects[b as usize];
                let glow = self.glow[b as usize].value.clamp(0.0, 1.0);
                let mut color = theme.ink;
                if glow > 0.01 {
                    if b == TopButton::Close {
                        canvas.rect(r, Rgba::hex(0xC42B1C).alpha(glow));
                        color = theme.ink.mix(Rgba::WHITE, glow);
                    } else {
                        canvas.rect(r, if self.pressed == Some(b) { theme.pressed } else { theme.hover }.alpha(glow));
                    }
                }
                icons::draw(canvas, icon, r, 16.0, color);
            }
        }
    }

    /// The downloads button: the arrow into a tray, a ring around it while
    /// something downloads (a turning arc when the size is not known), a
    /// tick for a moment when a download is complete.
    fn paint_downloads(&self, canvas: &mut Canvas, theme: &Theme) {
        let b = TopButton::Downloads;
        let pop = self.dl_pop.value.clamp(0.0, 1.3);
        if pop < 0.02 {
            return;
        }
        let squash = if self.pressed == Some(b) { 0.9 } else { 1.0 };
        let r = self.rects[b as usize];
        let glow = self.glow[b as usize].value.clamp(0.0, 1.0);
        if glow > 0.01 {
            let fill = if self.pressed == Some(b) { theme.pressed } else { theme.hover };
            canvas.rrect(r.inset(1.0).scaled(squash), 9.0, fill.alpha(glow));
        }
        let (cx, cy) = (r.cx(), r.cy());
        let ring = self.dl_ring_alpha.value.clamp(0.0, 1.0);
        if ring > 0.01 {
            let radius = 11.0 * pop * squash;
            let mut track = tiny_skia::PathBuilder::new();
            track.push_circle(cx, cy, radius);
            if let Some(path) = track.finish() {
                canvas.stroke(&path, tiny_skia::Transform::identity(), 2.0, theme.hairline.alpha(ring * 1.6));
            }
            let (from, sweep) = match self.downloads.fraction {
                Some(_) => (-90.0, 360.0 * self.dl_ring.value.clamp(0.0, 1.0)),
                None => (self.dl_spin * 360.0 - 90.0, 100.0),
            };
            if sweep > 1.0 {
                let mut arc = tiny_skia::PathBuilder::new();
                let steps = (sweep / 6.0).ceil().max(2.0) as usize;
                for i in 0..=steps {
                    let a = (from + sweep * i as f32 / steps as f32).to_radians();
                    let (x, y) = (cx + radius * a.cos(), cy + radius * a.sin());
                    if i == 0 {
                        arc.move_to(x, y);
                    } else {
                        arc.line_to(x, y);
                    }
                }
                if let Some(path) = arc.finish() {
                    canvas.stroke(&path, tiny_skia::Transform::identity(), 2.0, theme.accent.alpha(ring));
                }
            }
        }
        let size = 16.0 * pop.min(1.15) * squash;
        if self.dl_done > 0.0 {
            // The tick grows in, then gives way to the arrow again.
            let t = self.dl_done.min(1.6);
            let fade = (t / 0.3).min(1.0);
            let grow = ((1.6 - t) / 0.18).min(1.0);
            icons::draw(canvas, Icon::Check, r, size * (0.6 + 0.4 * grow), theme.ok.alpha(fade));
            icons::draw(canvas, Icon::Download, r, size, theme.ink.alpha(1.0 - fade));
        } else {
            // The arrow falls into the tray from a little above.
            let drop = -self.dl_drop.value * 4.0;
            icons::draw(canvas, Icon::Download, r.offset(0.0, drop), size, if self.downloads.active > 0 { theme.accent } else { theme.ink });
        }
    }

    /// The update button: a pill in the accent colour with its words, as
    /// Chrome's. It pops in when the update is ready, brightens under the
    /// pointer and gives under a press.
    fn paint_update(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        let b = TopButton::Update;
        let Some((label, _)) = &self.update else { return };
        let pop = self.up_pop.value.clamp(0.0, 1.3);
        if pop < 0.02 {
            return;
        }
        let squash = if self.pressed == Some(b) { 0.94 } else { 1.0 };
        let r = self.rects[b as usize].scaled(pop * squash);
        let glow = self.glow[b as usize].value.clamp(0.0, 1.0);
        let ink = on_accent(theme.accent);
        let fill = if self.pressed == Some(b) { theme.accent.mix(ink, 0.18) } else { theme.accent.mix(ink, 0.1 * glow) };
        canvas.rrect(r, r.h / 2.0, fill);
        let text_size = UPDATE_TEXT * pop.min(1.0) * squash;
        if text_size > 4.0 {
            let w = engine.width(label, text_size, SEMIBOLD, canvas.scale);
            engine.draw(canvas, label, r.cx() - w / 2.0, r.cy(), text_size, SEMIBOLD, ink, None);
        }
    }

    fn paint_shield(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        let slot = self.rects[TopButton::Shield as usize];
        let label = self.shield_label();
        let text_w = if label.is_empty() { 0.0 } else { engine.width(&label, 11.5, SEMIBOLD, canvas.scale) };
        let r = RectF::new(slot.x, slot.y, self.shield_width(Some(text_w)), slot.h);
        let glow = self.glow[TopButton::Shield as usize].value.clamp(0.0, 1.0);
        if glow > 0.01 {
            let fill = if self.pressed == Some(TopButton::Shield) { theme.pressed } else { theme.hover };
            canvas.rrect(r.inset(1.0), 9.0, fill.alpha(glow));
        }
        let icon_box = RectF::new(r.x, r.y, BUTTON, r.h);
        if self.page.shield_on {
            icons::draw(canvas, Icon::Shield, icon_box, 16.0, theme.ok);
            if !label.is_empty() {
                engine.draw(canvas, &label, r.x + 26.0, r.cy(), 11.5, SEMIBOLD, theme.ink2, None);
            }
        } else {
            icons::draw(canvas, Icon::ShieldOff, icon_box, 16.0, theme.ink3);
        }
    }

    fn paint_field(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        let r = self.field_rect();
        let f = self.focus.value.clamp(0.0, 1.0);
        let radius = r.h / 2.0;
        canvas.rrect(r, radius, theme.surface.mix(theme.surface_focus, f));
        canvas.rrect_stroke(r, radius, 1.0, theme.hairline.alpha(1.0 - f));
        if f > 0.01 {
            canvas.rrect_stroke(r, radius, 1.5, theme.accent.alpha(0.85 * f));
        }
        let area = self.text_area();

        if self.focused {
            if self.field.text().is_empty() {
                engine.draw(canvas, &self.placeholder, area.x, area.cy(), TEXT_SIZE, REGULAR, theme.ink3, Some(area.w));
            }
            self.field.paint(canvas, engine, theme, area, TEXT_SIZE);
        } else {
            self.paint_resting(canvas, engine, theme, area);
        }

        // Loading: a short accent segment gliding along the pill's lower edge.
        let a = self.loading.value.clamp(0.0, 1.0);
        if a > 0.02 {
            let track = RectF::new(r.x + radius, r.bottom() - 3.0, r.w - 2.0 * radius, 2.0);
            let seg = track.w * 0.28;
            // Ease in and out so the segment seems to breathe rather than scan.
            let t = self.phase;
            let eased = t * t * (3.0 - 2.0 * t);
            let x = track.x - seg + (track.w + seg) * eased;
            let x0 = x.max(track.x);
            let x1 = (x + seg).min(track.right());
            if x1 > x0 {
                canvas.rrect(RectF::new(x0, track.y, x1 - x0, track.h), 1.0, theme.accent.alpha(a));
            }
        }
    }

    /// The pill while not being edited: site first and strong, the rest
    /// quiet, everything centred.
    fn paint_resting(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, area: RectF) {
        let s = canvas.scale;
        let (site, rest) = omnibox::display_parts(&self.page.url);
        if site.is_empty() {
            let text_w = engine.width(&self.placeholder, TEXT_SIZE, REGULAR, s).min(area.w - 22.0);
            let x = area.cx() - (text_w + 22.0) / 2.0;
            icons::draw(canvas, Icon::Search, RectF::new(x, area.y, 16.0, area.h), 14.0, theme.ink3);
            engine.draw(canvas, &self.placeholder, x + 22.0, area.cy(), TEXT_SIZE, REGULAR, theme.ink3, Some(area.w - 22.0));
            return;
        }
        // A lock for an encrypted page, a warning for plain HTTP, nothing
        // for the browser's own pages and for this computer.
        let mark = match omnibox::security(&self.page.url) {
            _ if omnibox::is_internal(&self.page.url) => None,
            omnibox::Security::Secure => Some((Icon::Lock, theme.ink3)),
            omnibox::Security::Insecure => Some((Icon::Warning, theme.danger)),
            omnibox::Security::Local => None,
        };
        let badge = if mark.is_some() { 18.0 } else { 0.0 };
        let site_w = engine.width(&site, TEXT_SIZE, REGULAR, s).min(area.w - badge);
        let rest_room = (area.w - badge - site_w).max(0.0);
        let rest_w = if rest.is_empty() || rest_room < 24.0 { 0.0 } else { engine.width(&rest, TEXT_SIZE, REGULAR, s).min(rest_room) };
        let mut x = (area.cx() - (badge + site_w + rest_w) / 2.0).max(area.x);
        if let Some((icon, color)) = mark {
            icons::draw(canvas, icon, RectF::new(x, area.y, 12.0, area.h), 12.0, color);
            x += badge;
        }
        engine.draw(canvas, &site, x, area.cy(), TEXT_SIZE, REGULAR, theme.ink, Some(site_w + 1.0));
        if rest_w > 0.0 {
            engine.draw(canvas, &rest, x + site_w, area.cy(), TEXT_SIZE, REGULAR, theme.ink3, Some(rest_w + 1.0));
        }
    }
}
