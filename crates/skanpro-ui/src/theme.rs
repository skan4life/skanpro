//! Colours. See docs/UI.md for the reasoning behind the palette.

use skanpro_core::settings::StoreTheme;

/// A colour with straight (not premultiplied) alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba(0, 0, 0, 0);
    pub const WHITE: Rgba = Rgba(255, 255, 255, 255);

    pub const fn hex(rgb: u32) -> Self {
        Rgba((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255)
    }

    /// The same colour at `alpha` (0.0 to 1.0) of its current opacity.
    pub fn alpha(self, alpha: f32) -> Self {
        Rgba(self.0, self.1, self.2, (self.3 as f32 * alpha.clamp(0.0, 1.0)).round() as u8)
    }

    pub fn mix(self, other: Rgba, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgba(f(self.0, other.0), f(self.1, other.1), f(self.2, other.2), f(self.3, other.3))
    }

    pub(crate) fn skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.0, self.1, self.2, self.3)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    /// The chrome's background, a barely visible vertical gradient.
    pub bg_top: Rgba,
    pub bg_bottom: Rgba,
    /// The address pill.
    pub surface: Rgba,
    pub surface_focus: Rgba,
    pub ink: Rgba,
    pub ink2: Rgba,
    pub ink3: Rgba,
    pub hairline: Rgba,
    pub hover: Rgba,
    pub pressed: Rgba,
    pub accent: Rgba,
    pub ok: Rgba,
    pub danger: Rgba,
    pub selection: Rgba,
    /// The dock's glass pill.
    pub pill: Rgba,
    pub pill_edge: Rgba,
    pub pill_shine: Rgba,
    pub shadow: Rgba,
    /// A tab's tile, and the active tab's chip.
    pub tile: Rgba,
    pub chip: Rgba,
    pub chip_edge: Rgba,
    /// The dock's own colours, where they differ: a store theme's frame
    /// colour may be dark under a light toolbar (D-082).
    pub dock: Option<Box<Theme>>,
}

/// The accent until the app passes the operating system's own (see
/// `Theme::set_accent`): each system's default blue, for light and dark.
#[cfg(windows)]
const DEFAULT_ACCENT: (u32, u32) = (0x0067C0, 0x4CC2FF);
#[cfg(not(windows))]
const DEFAULT_ACCENT: (u32, u32) = (0x007AFF, 0x0A84FF);

impl Theme {
    pub fn light() -> Self {
        let ink = Rgba::hex(0x1B1B1F);
        let accent = Rgba::hex(DEFAULT_ACCENT.0);
        Self {
            dark: false,
            bg_top: Rgba::hex(0xF4F4F6),
            bg_bottom: Rgba::hex(0xECECEF),
            surface: Rgba::WHITE.alpha(0.78),
            surface_focus: Rgba::WHITE,
            ink,
            ink2: Rgba::hex(0x62626B),
            ink3: Rgba::hex(0x9898A1),
            hairline: ink.alpha(0.09),
            hover: ink.alpha(0.06),
            pressed: ink.alpha(0.11),
            accent,
            ok: Rgba::hex(0x1A7F4B),
            danger: Rgba::hex(0xD93025),
            selection: accent.alpha(0.22),
            pill: Rgba::WHITE.alpha(0.62),
            pill_edge: ink.alpha(0.10),
            pill_shine: Rgba::WHITE.alpha(0.95),
            shadow: Rgba::hex(0x14161F).alpha(0.15),
            tile: ink.alpha(0.055),
            chip: Rgba::WHITE,
            chip_edge: ink.alpha(0.08),
            dock: None,
        }
    }

    pub fn dark() -> Self {
        let ink = Rgba::hex(0xEDEDF0);
        let accent = Rgba::hex(DEFAULT_ACCENT.1);
        Self {
            dark: true,
            bg_top: Rgba::hex(0x232326),
            bg_bottom: Rgba::hex(0x1C1C1F),
            surface: Rgba::WHITE.alpha(0.07),
            surface_focus: Rgba::hex(0x303034),
            ink,
            ink2: Rgba::hex(0xA2A2AB),
            ink3: Rgba::hex(0x70707A),
            hairline: ink.alpha(0.10),
            hover: ink.alpha(0.08),
            pressed: ink.alpha(0.14),
            accent,
            ok: Rgba::hex(0x5BC98F),
            danger: Rgba::hex(0xF2675C),
            selection: accent.alpha(0.32),
            pill: Rgba::WHITE.alpha(0.075),
            pill_edge: Rgba::WHITE.alpha(0.09),
            pill_shine: Rgba::WHITE.alpha(0.16),
            shadow: Rgba::hex(0x000000).alpha(0.40),
            tile: ink.alpha(0.07),
            chip: Rgba::hex(0x3B3B40),
            chip_edge: Rgba::WHITE.alpha(0.08),
            dock: None,
        }
    }

    /// Light or dark, with an accent (the person's or the system's), and a
    /// shade of it on the grounds when the person chose it.
    pub fn made(dark: bool, accent: Option<Rgba>, tinted: bool) -> Self {
        let mut theme = if dark { Self::dark() } else { Self::light() };
        match accent {
            Some(accent) if tinted => theme.tint(accent),
            Some(accent) => theme.set_accent(accent),
            None => {}
        }
        theme
    }

    /// Use the operating system's accent colour.
    pub fn set_accent(&mut self, accent: Rgba) {
        self.accent = accent;
        self.selection = accent.alpha(if self.dark { 0.32 } else { 0.22 });
    }

    /// A colour the person chose (D-081): the accent, and a light shade of
    /// it on the bars, the dock and SKANPro's own pages. Ink and surfaces
    /// keep their contrast; only the grounds take the colour.
    pub fn tint(&mut self, colour: Rgba) {
        let base = if self.dark { Self::dark() } else { Self::light() };
        self.set_accent(colour);
        if self.dark {
            self.bg_top = base.bg_top.mix(colour, 0.15);
            self.bg_bottom = base.bg_bottom.mix(colour, 0.12);
            self.surface_focus = base.surface_focus.mix(colour, 0.10);
            self.pill = Rgba::WHITE.mix(colour, 0.55).alpha(0.09);
            self.tile = colour.alpha(0.16);
            self.chip = base.chip.mix(colour, 0.18);
        } else {
            self.bg_top = base.bg_top.mix(colour, 0.12);
            self.bg_bottom = base.bg_bottom.mix(colour, 0.15);
            self.pill = Rgba::WHITE.mix(colour, 0.07).alpha(0.66);
            self.pill_edge = colour.mix(self.ink, 0.5).alpha(0.12);
            self.tile = colour.alpha(0.10);
            self.chip_edge = colour.alpha(0.18);
        }
    }

    /// SKANPro's light or dark theme, whichever suits `ground`, on that
    /// ground, with `text` for the ink where it reads well on it (4.5 to 1,
    /// WCAG's AA): the base for a theme from the store.
    fn on_ground(ground: Rgba, text: Option<Rgba>) -> Self {
        let text = text.filter(|t| contrast(*t, ground) >= 4.5);
        // Dark means light text: the theme's text decides on a ground in
        // the middle, where either would do.
        let dark = match text {
            Some(text) => luminance(text) > luminance(ground),
            None => is_dark(ground),
        };
        let mut theme = if dark { Self::dark() } else { Self::light() };
        if let Some(text) = text {
            theme.ink = text;
        }
        let ink = theme.ink;
        theme.bg_top = ground;
        theme.bg_bottom = ground;
        theme.ink2 = ink.mix(ground, 0.3);
        theme.ink3 = ink.mix(ground, 0.55);
        theme.hairline = ink.alpha(if dark { 0.10 } else { 0.09 });
        theme.hover = ink.alpha(if dark { 0.08 } else { 0.06 });
        theme.pressed = ink.alpha(if dark { 0.14 } else { 0.11 });
        theme.tile = ink.alpha(if dark { 0.07 } else { 0.055 });
        theme.chip_edge = ink.alpha(0.08);
        theme.chip = lifted(ground, ink, if dark { 0.12 } else { 0.7 });
        theme
    }

    /// A theme from the Chrome Web Store (D-082). Its toolbar colour is the
    /// top bar's, its frame colour (behind Chrome's tabs) the dock's, each
    /// with SKANPro's light or dark colours for what is on it, whichever
    /// suits, and the theme's own text colours where they read well. Its
    /// address field colour where the text reads on it. `accent` gives the
    /// accent for light (false) or dark (true). None without colours for
    /// the bars.
    pub fn from_store(store: &StoreTheme, accent: impl Fn(bool) -> Option<Rgba>) -> Option<Self> {
        let colour = |text: &str| StoreTheme::rgb(text).map(Rgba::hex);
        let (toolbar, frame) = (colour(&store.toolbar)?, colour(&store.frame)?);
        let mut theme = Self::on_ground(toolbar, colour(&store.toolbar_text));
        let mut dock = Self::on_ground(frame, colour(&store.frame_text));
        for t in [&mut theme, &mut dock] {
            if let Some(accent) = accent(t.dark) {
                t.set_accent(accent);
            }
        }
        match colour(&store.omnibox).filter(|o| contrast(theme.ink, *o) >= 4.5) {
            Some(field) => {
                theme.surface = field;
                theme.surface_focus = field;
            }
            None if theme.dark => theme.surface_focus = toolbar.mix(Rgba::WHITE, 0.1),
            None => {}
        }
        // The dock: the frame's colour through and through, with a lip of
        // light along its top, and the tab in front lifted from it.
        dock.pill = frame.alpha(0.97);
        dock.pill_shine = Rgba::WHITE.alpha(if dock.dark { 0.14 } else { 0.6 });
        dock.pill_edge = dock.ink.alpha(0.10);
        theme.dock = Some(Box::new(dock));
        Some(theme)
    }

    /// The dock's colours.
    pub fn dock(&self) -> &Theme {
        self.dock.as_deref().unwrap_or(self)
    }

    /// SKANPro's own pages under a store theme: light or dark as its toolbar
    /// is, with a shade of its most coloured colour, as for a colour the
    /// person chose (`tint`, D-081): a strong colour across a whole page
    /// would tire the eyes.
    pub fn store_pages(store: &StoreTheme, accent: impl Fn(bool) -> Option<Rgba>) -> Option<Self> {
        let colour = |text: &str| StoreTheme::rgb(text).map(Rgba::hex);
        let (toolbar, frame) = (colour(&store.toolbar)?, colour(&store.frame)?);
        let dark = is_dark(toolbar);
        let mut theme = if dark { Self::dark() } else { Self::light() };
        let default_accent = theme.accent;
        theme.tint(if chroma(frame) >= chroma(toolbar) { frame } else { toolbar });
        theme.set_accent(accent(dark).unwrap_or(default_accent));
        Some(theme)
    }

    /// The new tab page under a store theme: on the theme's colour for it,
    /// with its text colour where that reads; else as the other pages.
    pub fn store_new_tab(store: &StoreTheme, pages: &Theme) -> Self {
        let colour = |text: &str| StoreTheme::rgb(text).map(Rgba::hex);
        match colour(&store.ntp) {
            Some(ground) => {
                let mut theme = Self::on_ground(ground, colour(&store.ntp_text));
                theme.set_accent(pages.accent);
                theme
            }
            None => pages.clone(),
        }
    }

    /// Muted tints for sites without an icon. Chosen by hashing the host so
    /// a site always gets the same colour.
    pub fn tint_for(&self, key: &str) -> Rgba {
        const TINTS: [u32; 8] = [0xC2573A, 0x3A7CA5, 0x4E8D5B, 0x8C5BA8, 0xB8862B, 0x3F8F8A, 0xA84F6C, 0x5F6CAF];
        let mut h = key.bytes().fold(0x811C_9DC5_u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
        // FNV's low bits alone put too many everyday sites on one tint.
        h ^= h >> 16;
        h = h.wrapping_mul(0x85EB_CA6B);
        h ^= h >> 13;
        h = h.wrapping_mul(0xC2B2_AE35);
        h ^= h >> 16;
        Rgba::hex(TINTS[(h % TINTS.len() as u32) as usize])
    }
}

/// WCAG's relative luminance: 0 for black, 1 for white.
pub fn luminance(c: Rgba) -> f32 {
    let f = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2)
}

/// WCAG's contrast between two colours: 1 (none) to 21 (black on white).
pub fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// White text reads better on it than black.
pub fn is_dark(c: Rgba) -> bool {
    contrast(c, Rgba::WHITE) > contrast(c, Rgba::hex(0))
}

/// A tile lifted from `ground` toward white, by `most` or as much less as
/// `ink` needs to read on it (4.5 to 1).
fn lifted(ground: Rgba, ink: Rgba, most: f32) -> Rgba {
    [1.0, 0.75, 0.5, 0.25, 0.0].into_iter().map(|part| ground.mix(Rgba::WHITE, most * part)).find(|c| contrast(ink, *c) >= 4.5).unwrap_or(ground)
}

/// How coloured (not grey) a colour is, 0 to 255.
fn chroma(c: Rgba) -> u8 {
    c.0.max(c.1).max(c.2) - c.0.min(c.1).min(c.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(frame: &str, toolbar: &str) -> StoreTheme {
        StoreTheme { id: "a".repeat(32), name: "Test".into(), frame: frame.into(), toolbar: toolbar.into(), ..Default::default() }
    }

    #[test]
    fn contrast_is_wcags() {
        assert!((contrast(Rgba::WHITE, Rgba::hex(0)) - 21.0).abs() < 0.01);
        assert!((contrast(Rgba::hex(0x767676), Rgba::WHITE) - 4.54).abs() < 0.02);
        assert!(is_dark(Rgba::hex(0x202124)) && !is_dark(Rgba::hex(0xF1F3F4)) && !is_dark(Rgba::hex(0xFFD54F)));
    }

    #[test]
    fn a_store_theme_puts_its_colours_on_the_bars_with_text_that_reads() {
        // Dark frame, dark toolbar, light text: as the theme says.
        let mut night = store("#0B1020", "#1C2541");
        night.toolbar_text = "#E0E6FF".into();
        night.omnibox = "#2E3A5C".into();
        let t = Theme::from_store(&night, |dark| Some(if dark { Rgba::hex(0x4CC2FF) } else { Rgba::hex(0x0067C0) })).unwrap();
        assert!(t.dark && t.dock().dark);
        assert_eq!((t.bg_top, t.ink, t.surface), (Rgba::hex(0x1C2541), Rgba::hex(0xE0E6FF), Rgba::hex(0x2E3A5C)));
        assert_eq!((t.dock().bg_top, t.dock().pill), (Rgba::hex(0x0B1020), Rgba::hex(0x0B1020).alpha(0.97)), "the dock has the frame's colour");
        assert_eq!(t.accent, Rgba::hex(0x4CC2FF), "the accent for a dark theme");
        // A light toolbar with text that would not read: SKANPro's ink.
        let mut pale = store("#F8BBD0", "#FCE4EC");
        pale.toolbar_text = "#FFFFFF".into();
        pale.omnibox = "#000000".into();
        let t = Theme::from_store(&pale, |_| None).unwrap();
        assert!(!t.dark);
        assert_eq!(t.ink, Theme::light().ink);
        assert_eq!(t.surface, Theme::light().surface, "black field, dark text: not taken");
        assert_eq!(t.accent, Theme::light().accent);
        // A black frame under a white toolbar: the dock is dark with light
        // icons, the top bar light with dark ones; each reads.
        let mut two = store("#000000", "#FFFFFF");
        two.frame_text = "#FFEB3B".into();
        let t = Theme::from_store(&two, |_| None).unwrap();
        assert!(!t.dark && t.dock().dark);
        assert_eq!(t.dock().ink, Rgba::hex(0xFFEB3B), "the frame's text colour, which reads on black");
        for (ink, ground) in [(t.ink, t.bg_top), (t.ink2, t.bg_top), (t.dock().ink, t.dock().bg_top), (t.dock().ink2, t.dock().bg_top), (t.dock().ink, t.dock().chip)] {
            assert!(contrast(ink, ground) >= 3.0, "{ink:?} on {ground:?}");
        }
        assert_eq!(Theme::light().dock(), &Theme::light(), "SKANPro's own: one set of colours");
        // A blue in the middle with white text on it, as Chrome's colour
        // themes have: light text, and the tab in front still reads.
        let mut blue = store("#1A73E8", "#E8F0FE");
        blue.frame_text = "#FFFFFF".into();
        let t = Theme::from_store(&blue, |_| None).unwrap();
        assert!(t.dock().dark && !t.dark);
        assert_eq!(t.dock().ink, Rgba::WHITE);
        assert!(contrast(t.dock().ink, t.dock().chip) >= 4.5, "{:?}", t.dock().chip);
        // No colours for the bars: no theme.
        assert!(Theme::from_store(&store("", "#FFFFFF"), |_| None).is_none());
    }

    #[test]
    fn our_pages_take_a_shade_of_a_store_theme_and_the_new_tab_page_its_own_colour() {
        let mut theme = store("#6A1B9A", "#F3E5F5");
        let pages = Theme::store_pages(&theme, |_| Some(Rgba::hex(0x0067C0))).unwrap();
        assert!(!pages.dark);
        assert_ne!(pages.bg_top, Theme::light().bg_top, "a shade of the purple frame");
        assert_eq!(pages.accent, Rgba::hex(0x0067C0), "the accent stays the person's or the system's");
        assert_eq!(Theme::store_new_tab(&theme, &pages), pages, "no colour of its own: as the other pages");
        theme.ntp = "#311B92".into();
        theme.ntp_text = "#FFFFFF".into();
        let ntp = Theme::store_new_tab(&theme, &pages);
        assert!(ntp.dark);
        assert_eq!((ntp.bg_top, ntp.ink, ntp.accent), (Rgba::hex(0x311B92), Rgba::WHITE, pages.accent));
    }
}
