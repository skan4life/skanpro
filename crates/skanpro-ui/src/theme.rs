//! Colours. See docs/UI.md for the reasoning behind the palette.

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
