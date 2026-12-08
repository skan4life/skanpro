//! SKANFkinAD's panel: what the ad blocker did on the page in front, a big
//! switch for this site, and the ways to its settings and its log. It
//! hangs under the shield button like an extension's popup and pops open
//! with a little bounce. Painted into a pixmap of its own, which the app
//! shows in a window over the page.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{Rgba, Theme};
use skanpro_core::spring::Spring;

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
    pub settings: String,
    pub log: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPart {
    Toggle,
    Settings,
    Log,
}

pub const WIDTH: f32 = 280.0;
/// Room around the panel for its shadow.
pub const MARGIN: f32 = 16.0;
const ROW_H: f32 = 40.0;

pub struct ShieldPanel {
    pub info: ShieldInfo,
    pub open: bool,
    pub hover: Option<PanelPart>,
    pub pressed: Option<PanelPart>,
    /// 0 closed, 1 open; bouncy.
    pop: Spring,
    /// Where the switch's knob is: 0 off, 1 on.
    knob: Spring,
}

impl Default for ShieldPanel {
    fn default() -> Self {
        Self { info: ShieldInfo::default(), open: false, hover: None, pressed: None, pop: Spring::bouncy(0.0), knob: Spring::bouncy(0.0) }
    }
}

impl ShieldPanel {
    fn body_h(&self) -> f32 {
        let switch = if self.info.site.is_some() { 96.0 } else { 0.0 };
        16.0 + 26.0 + 22.0 + 34.0 + 22.0 + switch + 10.0 + 2.0 * ROW_H + 8.0
    }

    /// The whole picture's size, shadow included.
    pub fn size(&self) -> (f32, f32) {
        (WIDTH + 2.0 * MARGIN, self.body_h() + 2.0 * MARGIN)
    }

    pub fn panel(&self) -> RectF {
        RectF::new(MARGIN, MARGIN, WIDTH, self.body_h())
    }

    pub fn open_with(&mut self, info: ShieldInfo, reduce_motion: bool) {
        self.knob.jump(if info.on { 1.0 } else { 0.0 });
        self.info = info;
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

    pub fn update(&mut self, info: ShieldInfo) {
        self.knob.set(if info.on { 1.0 } else { 0.0 });
        self.info = info;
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

    /// Where each part is, in the picture.
    pub fn parts(&self) -> Vec<(PanelPart, RectF)> {
        let mut out = Vec::new();
        if let Some(r) = self.switch_rect() {
            out.push((PanelPart::Toggle, r));
        }
        out.push((PanelPart::Settings, self.row_rect(0)));
        out.push((PanelPart::Log, self.row_rect(1)));
        out
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<PanelPart> {
        self.parts().into_iter().find(|(_, r)| r.inset(-4.0).contains(x, y)).map(|(p, _)| p)
    }

    /// Advance the springs; true while something moves.
    pub fn tick(&mut self, dt: f32, reduce_motion: bool) -> bool {
        let mut moving = false;
        for s in [&mut self.pop, &mut self.knob] {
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
        let s = canvas.scale;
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
        let ink = |c: Rgba| c.alpha(fade);
        let p = full;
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
        // The two ways further in.
        let rule_y = self.row_rect(0).y - 5.0;
        canvas.rect(RectF::new(p.x + 16.0, rule_y, p.w - 32.0, 1.0), ink(theme.hairline));
        for (i, (part, icon, label)) in [(PanelPart::Settings, Icon::Gear, &self.info.settings), (PanelPart::Log, Icon::Clock, &self.info.log)].into_iter().enumerate() {
            let r = self.row_rect(i);
            if self.pressed == Some(part) {
                canvas.rrect(r, 10.0, ink(theme.pressed));
            } else if self.hover == Some(part) {
                canvas.rrect(r, 10.0, ink(theme.hover));
            }
            icons::draw(canvas, icon, RectF::new(r.x + 8.0, r.y, 22.0, r.h), 15.0, ink(theme.ink2));
            engine.draw(canvas, label, r.x + 38.0, r.cy(), 13.0, REGULAR, ink(theme.ink), Some(r.w - 46.0));
        }
    }
}
