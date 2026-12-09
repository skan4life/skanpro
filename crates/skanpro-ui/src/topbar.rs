//! The top bar: navigation, the address pill (the chrome's focal point)
//! with the page's size in it when that is not the default (D-090), the
//! offer to add an extension (on its page in a store, D-079), the
//! update button (once a newer version is ready, D-078), the downloads
//! button (once something is downloaded), the extensions button, the
//! Shield counter, the menu button and, on Windows, the caption buttons.
//!
//! Since D-092 it has no strip of its own: its ground takes the colour at
//! the top of the page (or the theme's, where the page has none to give),
//! so that the page seems to run up to the window's edge, and the controls
//! float on it in glass pills like the dock's. The empty ground between
//! them is still what moves the window.

use crate::canvas::{Canvas, RectF};
use crate::field::TextField;
use crate::icons::{self, Icon};
use crate::shelf::{self, Shelf};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{luminance, Rgba, Theme};
use crate::{PageState, ZoomBadge};
use skanpro_core::omnibox;
use skanpro_core::spring::Spring;

pub const HEIGHT: f32 = 38.0;
const BUTTON: f32 = 30.0;
const FIELD_H: f32 = 30.0;
/// How much the address pill swells under the pointer (D-092): wider by
/// this, and taller by a fifth of it.
const FIELD_SWELL: f32 = 14.0;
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
/// Room for the tick before the words of an extension that was added.
const CHECK_ROOM: f32 = 18.0;
/// The page's size in the address pill (D-090): its words, the glass
/// before them, the room around them and between it and the pill's edge.
pub const ZOOM_TEXT: f32 = 11.5;
const ZOOM_ICON: f32 = 13.0;
const ZOOM_PAD: f32 = 7.0;
const ZOOM_INSET: f32 = 4.0;
/// The pin button at the address pill's right end (D-093).
const PIN: f32 = 24.0;
const PIN_INSET: f32 = 3.0;
/// The pinned shortcuts keep this far from the navigation buttons and from
/// the address pill (swollen).
const SHELF_GAP: f32 = 10.0;

/// A glass pill like the dock's (D-092): a soft shadow, the theme's ground
/// under it so that the page's colour does not show through, the dock's
/// translucent body, a bright upper lip and a hairline rim.
fn glass(canvas: &mut Canvas, theme: &Theme, r: RectF) {
    if r.w <= 0.0 {
        return;
    }
    let radius = r.h / 2.0;
    canvas.shadow(r, radius, 4.0, 1.0, theme.shadow);
    canvas.rrect(r, radius, theme.bg_top.alpha(0.96));
    canvas.rrect(r, radius, theme.pill);
    canvas.rrect_gradient(r, radius, theme.pill_shine.alpha(0.45), theme.pill_shine.alpha(0.0));
    canvas.rrect_stroke(r, radius, 1.0, theme.pill_edge);
}

/// What reads on the ground: dark on a light one, light on a dark one.
fn band_ink(band: Rgba) -> Rgba {
    if luminance(band) > 0.36 {
        Rgba::hex(0x1B1B1F)
    } else {
        Rgba::hex(0xF2F2F5)
    }
}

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
    /// The puzzle piece: what extensions there are (D-079).
    Extensions,
    /// "Add to SKANPro", on an extension's page in a store.
    AddExtension,
    /// The page's size, in the address pill while it is not the default:
    /// a press puts the default back (D-090).
    Zoom,
    /// Download the page's video (D-120): there while the page in front
    /// has one.
    Video,
    /// Pin the page to the top bar, or take its pin away (D-093): a star
    /// at the address pill's right end on every page that can be pinned,
    /// filled while it is (D-160). It stays while the address pill is
    /// pressed and wide, until something else is typed there.
    Pin,
}

const COUNT: usize = 15;

const BUTTONS: [TopButton; COUNT] = [
    TopButton::Back,
    TopButton::Forward,
    TopButton::Reload,
    TopButton::AddExtension,
    TopButton::Video,
    TopButton::Update,
    TopButton::Downloads,
    TopButton::Extensions,
    TopButton::Shield,
    TopButton::Menu,
    TopButton::Minimize,
    TopButton::Maximize,
    TopButton::Close,
    TopButton::Zoom,
    TopButton::Pin,
];

/// What the offer to add an extension says (D-079).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PillState {
    /// Add it.
    Offer,
    /// It is being fetched, this far along when known.
    Busy(Option<f32>),
    /// It is there already.
    Done,
    /// The last try failed: try again.
    Retry,
}

/// The offer to add an extension: its words and what it is about.
#[derive(Clone, Debug, PartialEq)]
pub struct AddPill {
    pub label: String,
    pub state: PillState,
}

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
    rects: [RectF; COUNT],
    /// The pill at rest and while typing; it springs between the two.
    field_rest: RectF,
    field_full: RectF,
    /// Hover glow per button, 0 to 1.
    glow: [Spring; COUNT],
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
    /// The extensions button is there (where the engine runs extensions,
    /// never in an incognito window).
    pub extensions: bool,
    /// The offer to add an extension, with the width of its words.
    add: Option<(AddPill, f32)>,
    add_pop: Spring,
    /// How far along the fetching shows, following it smoothly.
    add_fill: Spring,
    /// The page's size while it is not the default, with the width of its
    /// words (D-090).
    zoom: Option<(ZoomBadge, f32)>,
    /// The last one shown, drawn while it goes.
    zoom_last: Option<(ZoomBadge, f32)>,
    /// Its size: it pops in, bounces at each change, shrinks away.
    zoom_pop: Spring,
    /// The video button is there: the page in front has a video that may
    /// be downloaded (D-120).
    pub video: bool,
    /// Its size: it pops in.
    video_pop: Spring,
    /// The ground's colour (D-092): the one it comes from, the one it goes
    /// to, and how far along it is.
    band_from: Rgba,
    band_to: Rgba,
    band_mix: Spring,
    /// The pointer is on the address pill, which swells under it.
    pub field_hover: bool,
    field_swell: Spring,
    /// Where the right-hand pill begins: it grows to take a button that
    /// comes, and shrinks after one that goes.
    group_left: Spring,
    /// The pinned shortcuts (D-093).
    pub shelf: Shelf,
    /// The pin button's size: it pops in and out.
    pin_pop: Spring,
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
            rects: [RectF::default(); COUNT],
            field_rest: RectF::default(),
            field_full: RectF::default(),
            glow: [Spring::snappy(0.0); COUNT],
            hover: None,
            pressed: None,
            // Wide when pressed, with a bounce (D-092).
            focus: Spring::with(0.0, 420.0, 26.0),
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
            extensions: false,
            add: None,
            add_pop: Spring::bouncy(0.0),
            add_fill: Spring::snappy(0.0),
            zoom: None,
            zoom_last: None,
            zoom_pop: Spring::bouncy(0.0),
            video: false,
            video_pop: Spring::bouncy(0.0),
            band_from: Rgba::hex(0xF4F4F6),
            band_to: Rgba::hex(0xF4F4F6),
            band_mix: Spring::snappy(1.0),
            field_hover: false,
            field_swell: Spring::bouncy(0.0),
            group_left: Spring::with(0.0, 420.0, 26.0),
            shelf: Shelf::default(),
            pin_pop: Spring::bouncy(0.0),
        }
    }

    /// Something else than the page's address is in the address pill: the
    /// person has typed there.
    fn editing(&self) -> bool {
        self.focused && self.field.text() != omnibox::editable(&self.page.url)
    }

    /// Whether the pin button is wanted: on every page that can be pinned,
    /// whether the pointer is on the pill or not (D-160), and while the
    /// pill is pressed too, until something else is typed in it (the star
    /// speaks of the page, not of what is typed).
    fn pin_wanted(&self) -> bool {
        self.page.can_pin && !self.editing()
    }

    fn pin_shown(&self) -> f32 {
        self.pin_pop.value.clamp(0.0, 1.3)
    }

    /// The pin button, at the pill's right end.
    fn pin_rect(&self) -> RectF {
        let r = self.field_rect();
        RectF::new(r.right() - PIN_INSET - PIN, r.cy() - PIN / 2.0, PIN, PIN)
    }

    /// A pin was added or taken away with the keys or the menu: the button
    /// bounces as a press would make it.
    pub fn pin_bounce(&mut self) {
        self.pin_pop = Spring { target: 1.0, velocity: 6.0, ..Spring::bouncy(self.pin_pop.value.max(0.85)) };
    }

    /// The ground's colour: the page's (D-092) or the theme's. A change
    /// fades over a moment, from wherever the last one had got to.
    pub fn set_band(&mut self, colour: Rgba, reduce_motion: bool) {
        if colour == self.band_to {
            return;
        }
        self.band_from = self.band_shown();
        self.band_to = colour;
        if reduce_motion {
            self.band_mix.jump(1.0);
        } else {
            self.band_mix.jump(0.0);
            self.band_mix.set(1.0);
        }
    }

    /// The ground's colour as it shows now.
    pub fn band_shown(&self) -> Rgba {
        self.band_from.mix(self.band_to, self.band_mix.value.clamp(0.0, 1.0))
    }

    /// The pointer came onto the address pill or left it: it swells or
    /// settles back, with a bounce.
    pub fn set_field_hover(&mut self, on: bool, reduce_motion: bool) {
        if on == self.field_hover {
            return;
        }
        self.field_hover = on;
        if reduce_motion {
            self.field_swell.jump(if on { 1.0 } else { 0.0 });
        } else {
            self.field_swell.set(if on { 1.0 } else { 0.0 });
        }
    }

    /// The page's size in the address pill (None: the default size), with
    /// the width of its words. It pops in, gives a little bounce at every
    /// change, and shrinks away when the default is back.
    pub fn set_zoom(&mut self, zoom: Option<(ZoomBadge, f32)>, reduce_motion: bool) {
        let before = self.zoom.map(|(badge, _)| badge);
        if before == zoom.map(|(badge, _)| badge) {
            return;
        }
        match (before, zoom) {
            (None, Some(_)) => self.zoom_pop = Spring { target: 1.0, ..Spring::bouncy(0.3) },
            (Some(_), Some(_)) => self.zoom_pop = Spring { target: 1.0, velocity: 5.0, ..Spring::bouncy(self.zoom_pop.value.max(0.9)) },
            (Some(_), None) => self.zoom_pop.set(0.0),
            (None, None) => {}
        }
        if reduce_motion {
            self.zoom_pop.jump(if zoom.is_some() { 1.0 } else { 0.0 });
        }
        if zoom.is_some() {
            self.zoom_last = zoom;
        }
        self.zoom = zoom;
    }

    /// The page's size as the address pill shows it (tests, the trace).
    pub fn zoom_badge(&self) -> Option<ZoomBadge> {
        self.zoom.map(|(badge, _)| badge)
    }

    /// How much of the page's size shows: 0 gone, 1 there (it overshoots
    /// while it bounces). Hidden while the person types.
    fn zoom_shown(&self) -> f32 {
        if self.focused {
            0.0
        } else {
            self.zoom_pop.value.clamp(0.0, 1.3)
        }
    }

    /// Where the page's size sits: at the pill's right end, at its full size.
    fn zoom_rect(&self) -> RectF {
        let Some((_, text_w)) = self.zoom.or(self.zoom_last) else { return RectF::default() };
        let r = self.field_rect();
        let w = (ZOOM_ICON + 3.0 + text_w + 2.0 * ZOOM_PAD).round();
        let h = r.h - 2.0 * ZOOM_INSET;
        let pin = self.pin_shown().min(1.0) * (PIN + 2.0);
        RectF::new(r.right() - ZOOM_INSET - w - pin, r.y + ZOOM_INSET, w, h)
    }

    /// The video button comes or goes. True when it did, which changes the
    /// layout.
    pub fn set_video(&mut self, on: bool, reduce_motion: bool) -> bool {
        if on == self.video {
            return false;
        }
        self.video = on;
        if on && !reduce_motion {
            self.video_pop = Spring { target: 1.0, ..Spring::bouncy(0.3) };
        } else {
            self.video_pop.jump(if on { 1.0 } else { 0.0 });
        }
        true
    }

    /// The offer to add an extension, with the width of its words (None:
    /// no offer). True when it came, went or changed its width, which
    /// changes the layout. While it stays it keeps the widest it has been,
    /// so that the address pill beside it does not move as its words
    /// change (the offer, then "fetching", then "added").
    pub fn set_add(&mut self, add: Option<(AddPill, f32)>, reduce_motion: bool) -> bool {
        let add = add.map(|(pill, text_w)| {
            let w = text_w + if matches!(pill.state, PillState::Done) { CHECK_ROOM } else { 0.0 };
            let w = self.add.as_ref().map_or(w, |(_, before)| w.max(*before));
            (pill, w)
        });
        let came = add.is_some() && self.add.is_none();
        let went = add.is_none() && self.add.is_some();
        let resized = match (&add, &self.add) {
            (Some((_, a)), Some((_, b))) => (a - b).abs() > 0.5,
            _ => false,
        };
        if let Some((pill, _)) = &add {
            match pill.state {
                PillState::Busy(Some(f)) => self.add_fill.set(f),
                PillState::Busy(None) | PillState::Offer | PillState::Retry => self.add_fill.jump(0.0),
                PillState::Done => self.add_fill.set(1.0),
            }
            // A change of state gives a little bounce.
            let changed = self.add.as_ref().is_some_and(|(before, _)| std::mem::discriminant(&before.state) != std::mem::discriminant(&pill.state));
            if changed && !reduce_motion {
                self.add_pop = Spring { target: 1.0, velocity: 5.0, ..Spring::bouncy(self.add_pop.value.max(0.9)) };
            }
        }
        if came {
            self.add_pop = Spring { target: 1.0, ..Spring::bouncy(0.3) };
        }
        if went || reduce_motion {
            self.add_pop.jump(if went { 0.0 } else { 1.0 });
            if reduce_motion {
                self.add_fill.jump(self.add_fill.target);
            }
        }
        self.add = add;
        came || went || resized
    }

    /// What the offer to add an extension says now.
    pub fn add_pill(&self) -> Option<&AddPill> {
        self.add.as_ref().map(|(pill, _)| pill)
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
        let mut right_group = shield_x;
        self.rects[TopButton::Extensions as usize] = if self.extensions {
            right_group -= BUTTON + 2.0;
            RectF::new(right_group, y, BUTTON, BUTTON)
        } else {
            RectF::default()
        };
        self.rects[TopButton::Downloads as usize] = if self.downloads.shown {
            right_group -= BUTTON + 2.0;
            RectF::new(right_group, y, BUTTON, BUTTON)
        } else {
            RectF::default()
        };
        self.rects[TopButton::Video as usize] = if self.video {
            right_group -= BUTTON + 2.0;
            RectF::new(right_group, y, BUTTON, BUTTON)
        } else {
            RectF::default()
        };
        self.rects[TopButton::Update as usize] = match &self.update {
            Some((_, text_w)) => {
                let w = (text_w + 2.0 * UPDATE_PAD).round();
                right_group -= w + 6.0;
                RectF::new(right_group, y + 2.0, w, BUTTON - 4.0)
            }
            None => RectF::default(),
        };
        self.rects[TopButton::AddExtension as usize] = match &self.add {
            Some((_, content_w)) => {
                let w = (content_w + 2.0 * UPDATE_PAD).round();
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
        // The pinned shortcuts: between the navigation buttons and the
        // address pill, swollen (D-093), up against the pill; pushed out
        // when it grows (D-161, `tick`).
        self.shelf.layout(left_end + SHELF_GAP, self.field_rest.x - FIELD_SWELL / 2.0 - SHELF_GAP);
        self.shelf.follow(self.field_rect().x - SHELF_GAP);
    }

    /// Where the pill is now: small at rest, wide while the user types,
    /// a little past either while its spring bounces (D-092), and swollen
    /// a little under the pointer.
    pub fn field_rect(&self) -> RectF {
        let f = self.focus.value.clamp(-0.04, 1.08);
        let (a, b) = (self.field_rest, self.field_full);
        let lerp = |p: f32, q: f32| p + (q - p) * f;
        let swell = self.field_swell.value.clamp(-0.2, 1.3) * (1.0 - f.clamp(0.0, 1.0));
        let w = lerp(a.w, b.w) + FIELD_SWELL * swell;
        let h = a.h + FIELD_SWELL * 0.2 * swell;
        RectF::new(lerp(a.cx(), b.cx()) - w / 2.0, (HEIGHT - h) / 2.0, w, h)
    }

    /// Where the pill ends up when typing, which is where the suggestions
    /// hang from.
    pub fn field_full(&self) -> RectF {
        self.field_full
    }

    /// The part of the pill that holds editable text: less the page's size
    /// at its end, while that shows.
    pub fn text_area(&self) -> RectF {
        let r = self.field_rect();
        let zoom = self.zoom_shown().min(1.0);
        let taken = if zoom > 0.0 { (self.zoom_rect().w + ZOOM_INSET - FIELD_PAD + 6.0).max(0.0) * zoom } else { 0.0 };
        // The pin button takes room at both ends of the resting address,
        // which is centred, so that it stays where it is when the button
        // comes or goes; at the right end only of an address being edited,
        // which starts at the left.
        let pin = self.pin_shown().min(1.0) * (PIN + PIN_INSET);
        let left = if self.focused { 0.0 } else { pin };
        RectF::new(r.x + FIELD_PAD + left, r.y, (r.w - 2.0 * FIELD_PAD - taken - pin - left).max(0.0), r.h)
    }

    pub fn rect_of(&self, b: TopButton) -> RectF {
        if b == TopButton::Zoom {
            return self.zoom_rect();
        }
        if b == TopButton::Pin {
            return self.pin_rect();
        }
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

    pub(crate) fn enabled(&self, b: TopButton) -> bool {
        match b {
            TopButton::Back => self.page.can_back,
            TopButton::Forward => self.page.can_forward,
            TopButton::Minimize | TopButton::Maximize | TopButton::Close => self.caption_buttons,
            TopButton::Downloads => self.downloads.shown,
            TopButton::Update => self.update.is_some(),
            TopButton::Extensions => self.extensions,
            TopButton::Video => self.video,
            // Ours in every state, so that a press while it fetches does
            // not drag the window (the app has nothing to do then).
            TopButton::AddExtension => self.add.is_some(),
            TopButton::Zoom => self.zoom.is_some() && !self.focused,
            TopButton::Pin => self.pin_wanted() && self.pin_shown() > 0.5,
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
        moving |= self.band_mix.step(dt);
        moving |= self.field_swell.step(dt);
        // The pins keep out of the address pill's way as it grows and
        // shrinks back (D-161).
        moving |= self.shelf.follow(self.field_rect().x - SHELF_GAP);
        self.pin_pop.set(if self.pin_wanted() { 1.0 } else { 0.0 });
        moving |= self.pin_pop.step(dt);
        let left = self.group_target().x;
        if self.group_left.value <= 0.0 {
            self.group_left.jump(left);
        }
        self.group_left.set(left);
        moving |= self.group_left.step(dt);
        self.loading.set(if self.page.loading { 1.0 } else { 0.0 });
        moving |= self.loading.step(dt);
        if self.page.loading || self.loading.value > 0.02 {
            self.phase = (self.phase + dt * 0.85) % 1.0;
            moving = true;
        }
        if self.update.is_some() {
            moving |= self.up_pop.step(dt);
        }
        if self.zoom.is_some() || self.zoom_pop.value > 0.001 {
            moving |= self.zoom_pop.step(dt);
            if self.zoom.is_none() && self.zoom_pop.value < 0.02 {
                self.zoom_pop.jump(0.0);
                self.zoom_last = None;
            }
        }
        if self.video {
            moving |= self.video_pop.step(dt);
        }
        if let Some((pill, _)) = &self.add {
            moving |= self.add_pop.step(dt);
            moving |= self.add_fill.step(dt);
            if matches!(pill.state, PillState::Busy(None)) {
                self.phase = (self.phase + dt * 0.85) % 1.0;
                moving = true;
            }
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
        let squash = if self.pressed == Some(b) { 0.9 } else { 1.0 };
        if glow > 0.01 {
            let fill = if self.pressed == Some(b) { theme.pressed } else { theme.hover };
            let g = r.inset(2.5).scaled(squash);
            canvas.rrect(g, g.h / 2.0, fill.alpha(glow));
        }
        icons::draw(canvas, icon, r, 16.0 * squash, color);
    }

    /// The buttons right of the address pill that share one glass pill:
    /// video, downloads, extensions, the shield and the menu, as they are
    /// laid out now.
    fn group_target(&self) -> RectF {
        let menu = self.rects[TopButton::Menu as usize];
        let left = [TopButton::Video, TopButton::Downloads, TopButton::Extensions, TopButton::Shield]
            .into_iter()
            .map(|b| self.rects[b as usize])
            .filter(|r| r.w > 0.0)
            .map(|r| r.x)
            .fold(menu.x, f32::min);
        RectF::new(left, menu.y, menu.right() - left, menu.h)
    }

    /// The right-hand pill as it shows, its left edge following its springs.
    fn group_rect(&self) -> RectF {
        let target = self.group_target();
        let left = if self.group_left.value > 0.0 { self.group_left.value } else { target.x };
        RectF::new(left, target.y, target.right() - left, target.h)
    }

    pub fn paint(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        // No strip of its own (D-092): the ground is the page's colour, or
        // the theme's, and the controls float on it in glass pills.
        let band = self.band_shown();
        canvas.clear(band);
        let back = self.rects[TopButton::Back as usize];
        let reload = self.rects[TopButton::Reload as usize];
        glass(canvas, theme, RectF::new(back.x, back.y, reload.right() - back.x, back.h));
        glass(canvas, theme, self.group_rect());
        self.shelf.paint(canvas, engine, theme, glass);

        let dim = |on: bool| if on { theme.ink } else { theme.ink3.alpha(0.55) };
        self.icon_button(canvas, theme, TopButton::Back, Icon::Back, dim(self.page.can_back));
        self.icon_button(canvas, theme, TopButton::Forward, Icon::Forward, dim(self.page.can_forward));
        let reload = if self.page.loading { Icon::Close } else { Icon::Reload };
        self.icon_button(canvas, theme, TopButton::Reload, reload, theme.ink);

        self.paint_field(canvas, engine, theme);
        if self.add.is_some() {
            self.paint_add(canvas, engine, theme);
        }
        if self.update.is_some() {
            self.paint_update(canvas, engine, theme);
        }
        if self.video {
            self.paint_video(canvas, theme);
        }
        if self.downloads.shown {
            self.paint_downloads(canvas, theme);
        }
        if self.extensions {
            self.icon_button(canvas, theme, TopButton::Extensions, Icon::Puzzle, theme.ink);
        }
        self.paint_shield(canvas, engine, theme);
        self.icon_button(canvas, theme, TopButton::Menu, Icon::Menu, theme.ink);

        if self.caption_buttons {
            // On the ground itself, in a colour that reads on it.
            let ink = band_ink(band);
            for (b, icon) in [
                (TopButton::Minimize, Icon::WinMinimize),
                (TopButton::Maximize, if self.maximized { Icon::WinRestore } else { Icon::WinMaximize }),
                (TopButton::Close, Icon::WinClose),
            ] {
                let r = self.rects[b as usize];
                let glow = self.glow[b as usize].value.clamp(0.0, 1.0);
                let mut color = ink;
                if glow > 0.01 {
                    if b == TopButton::Close {
                        canvas.rect(r, Rgba::hex(0xC42B1C).alpha(glow));
                        color = ink.mix(Rgba::WHITE, glow);
                    } else {
                        canvas.rect(r, ink.alpha(if self.pressed == Some(b) { 0.16 } else { 0.09 } * glow));
                    }
                }
                icons::draw(canvas, icon, r, 16.0, color);
            }
        }
    }

    /// The video button: it pops in, and gives under a press like the others.
    fn paint_video(&self, canvas: &mut Canvas, theme: &Theme) {
        let b = TopButton::Video;
        let r = self.rect_of(b);
        let pop = self.video_pop.value.clamp(0.0, 1.3);
        if pop < 0.05 {
            return;
        }
        let glow = self.glow[b as usize].value.clamp(0.0, 1.0);
        let squash = if self.pressed == Some(b) { 0.9 } else { 1.0 };
        if glow > 0.01 {
            let fill = if self.pressed == Some(b) { theme.pressed } else { theme.hover };
            let g = r.inset(2.5).scaled(pop.min(1.0) * squash);
            canvas.rrect(g, g.h / 2.0, fill.alpha(glow));
        }
        icons::draw(canvas, Icon::Video, r, 17.0 * squash * pop, theme.ink.alpha(pop.min(1.0)));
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
            let g = r.inset(2.5).scaled(squash);
            canvas.rrect(g, g.h / 2.0, fill.alpha(glow));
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

    /// The offer to add an extension: a pill in the accent colour, like the
    /// update button. While the extension is fetched it fills from the left
    /// (or a short segment glides along it, when the size is not known);
    /// once it is there the pill is quiet, with a tick.
    fn paint_add(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        let b = TopButton::AddExtension;
        let Some((pill, _)) = &self.add else { return };
        let pop = self.add_pop.value.clamp(0.0, 1.3);
        if pop < 0.02 {
            return;
        }
        let squash = if self.pressed == Some(b) { 0.94 } else { 1.0 };
        let r = self.rects[b as usize].scaled(pop * squash);
        let glow = self.glow[b as usize].value.clamp(0.0, 1.0);
        let accent_ink = on_accent(theme.accent);
        let (fill, ink) = match pill.state {
            PillState::Offer => (if self.pressed == Some(b) { theme.accent.mix(accent_ink, 0.18) } else { theme.accent.mix(accent_ink, 0.1 * glow) }, accent_ink),
            PillState::Busy(_) => (theme.chip, theme.ink2),
            PillState::Done => (theme.chip.mix(theme.hover, glow), theme.ink2),
            PillState::Retry => (theme.danger.alpha(if theme.dark { 0.28 } else { 0.14 }).mix(theme.hover, 0.3 * glow), theme.danger),
        };
        canvas.rrect(r, r.h / 2.0, fill);
        if let PillState::Busy(known) = pill.state {
            let inner = r.inset(1.5);
            let (x0, x1) = match known {
                Some(_) => (inner.x, inner.x + inner.w * self.add_fill.value.clamp(0.0, 1.0)),
                None => {
                    // As the address pill's loading segment.
                    let seg = inner.w * 0.3;
                    let t = self.phase;
                    let x = inner.x - seg + (inner.w + seg) * t * t * (3.0 - 2.0 * t);
                    (x.max(inner.x), (x + seg).min(inner.right()))
                }
            };
            if x1 > x0 + 1.0 {
                canvas.rrect(RectF::new(x0, inner.y, x1 - x0, inner.h), inner.h / 2.0, theme.accent.alpha(0.35));
            }
        }
        let text_size = UPDATE_TEXT * pop.min(1.0) * squash;
        if text_size > 4.0 {
            let w = engine.width(&pill.label, text_size, SEMIBOLD, canvas.scale);
            let icon = if matches!(pill.state, PillState::Done) { CHECK_ROOM } else { 0.0 };
            let x = r.cx() - (w + icon) / 2.0;
            if icon > 0.0 {
                icons::draw(canvas, Icon::Check, RectF::new(x, r.y, 14.0, r.h), 12.0 * pop.min(1.0), theme.ok);
            }
            engine.draw(canvas, &pill.label, x + icon, r.cy(), text_size, SEMIBOLD, ink, None);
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
            let squash = if self.pressed == Some(TopButton::Shield) { 0.94 } else { 1.0 };
            let g = r.inset(2.5).scaled(squash);
            canvas.rrect(g, g.h / 2.0, fill.alpha(glow));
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
        let swell = self.field_swell.value.clamp(0.0, 1.0) * (1.0 - f);
        let radius = r.h / 2.0;
        // Raised a little more under the pointer and while typing.
        let lift = swell.max(f);
        canvas.shadow(r, radius, 4.0 + 3.0 * lift, 1.0 + lift, theme.shadow.alpha(0.9 + 0.4 * lift));
        // The theme's ground under it, so that the page's colour does not
        // show through the glass.
        canvas.rrect(r, radius, theme.bg_top);
        canvas.rrect(r, radius, theme.surface.mix(theme.surface_focus, f.max(0.5 * swell)));
        canvas.rrect_stroke(r, radius, 1.0, theme.pill_edge.alpha(1.0 - f));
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

        self.paint_zoom(canvas, engine, theme);
        self.paint_pin(canvas, theme);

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

    /// The page's size at the address pill's end (D-090): a magnifying glass
    /// with a plus or a minus, and the percentage, on a soft accent capsule.
    /// It brightens under the pointer and gives under a press.
    fn paint_zoom(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme) {
        let pop = self.zoom_shown();
        let Some((badge, _)) = self.zoom.or(self.zoom_last) else { return };
        if pop < 0.02 {
            return;
        }
        let b = TopButton::Zoom;
        let squash = if self.pressed == Some(b) { 0.92 } else { 1.0 };
        let r = self.zoom_rect().scaled(pop * squash);
        let glow = self.glow[b as usize].value.clamp(0.0, 1.0);
        let fill = theme.accent.alpha(if theme.dark { 0.22 } else { 0.13 } + 0.1 * glow);
        canvas.rrect(r, r.h / 2.0, fill);
        let ink = theme.accent.mix(theme.ink, if theme.dark { 0.15 } else { 0.3 });
        let text_size = ZOOM_TEXT * pop.min(1.0) * squash;
        if text_size < 4.0 {
            return;
        }
        let label = format!("{}%", badge.percent);
        let text_w = engine.width(&label, text_size, SEMIBOLD, canvas.scale);
        let icon = ZOOM_ICON * pop.min(1.0) * squash;
        let x = r.cx() - (icon + 3.0 + text_w) / 2.0;
        icons::draw(canvas, if badge.bigger { Icon::ZoomIn } else { Icon::ZoomOut }, RectF::new(x, r.y, icon, r.h), icon, ink);
        engine.draw(canvas, &label, x + icon + 3.0, r.cy(), text_size, SEMIBOLD, ink, None);
    }

    /// The pin button (D-093): a star, outlined, filled in the accent while
    /// the page is pinned (D-160). It pops in and gives under a press.
    fn paint_pin(&self, canvas: &mut Canvas, theme: &Theme) {
        let pop = self.pin_shown();
        if pop < 0.05 {
            return;
        }
        let b = TopButton::Pin;
        let r = self.pin_rect();
        let squash = if self.pressed == Some(b) { 0.88 } else { 1.0 };
        let glow = self.glow[b as usize].value.clamp(0.0, 1.0);
        if glow > 0.01 {
            let fill = if self.pressed == Some(b) { theme.pressed } else { theme.hover };
            let g = r.scaled(pop.min(1.0) * squash);
            canvas.rrect(g, g.h / 2.0, fill.alpha(glow));
        }
        shelf::pin_icon(canvas, r, 15.0 * pop * squash, theme, self.page.pinned);
    }

    /// The pill while not being edited: site first and strong, the rest
    /// quiet, everything centred. While the pointer is on a pinned
    /// shortcut, that pin's name and site instead (D-093).
    fn paint_resting(&mut self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, area: RectF) {
        let s = canvas.scale;
        if let Some(pin) = self.shelf.preview() {
            let site = omnibox::display_parts(&pin.url).0;
            let title_room = (area.w - 20.0).max(0.0);
            let title_w = engine.width(&pin.title, TEXT_SIZE, REGULAR, s).min(title_room);
            let site_room = (title_room - title_w - 8.0).max(0.0);
            let site_w = if site.is_empty() || site == pin.title || site_room < 40.0 { 0.0 } else { engine.width(&site, TEXT_SIZE, REGULAR, s).min(site_room) };
            let gap = if site_w > 0.0 { 8.0 } else { 0.0 };
            let x = (area.cx() - (20.0 + title_w + gap + site_w) / 2.0).max(area.x);
            shelf::pin_icon(canvas, RectF::new(x, area.y, 14.0, area.h), 13.0, theme, true);
            engine.draw(canvas, &pin.title, x + 20.0, area.cy(), TEXT_SIZE, REGULAR, theme.ink, Some(title_w + 1.0));
            if site_w > 0.0 {
                engine.draw(canvas, &site, x + 20.0 + title_w + gap, area.cy(), TEXT_SIZE, REGULAR, theme.ink3, Some(site_w + 1.0));
            }
            return;
        }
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
