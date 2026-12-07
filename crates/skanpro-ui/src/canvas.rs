//! A small drawing layer over tiny-skia: logical coordinates in, pixels out.

use crate::theme::Rgba;
use tiny_skia::{
    FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder, Pixmap, PixmapPaint, Point, Shader, SpreadMode,
    Stroke, Transform,
};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    /// Shrink (positive) or grow (negative) on every side.
    pub fn inset(&self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
    pub fn offset(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }
    /// The same centre, scaled.
    pub fn scaled(&self, s: f32) -> Self {
        let (w, h) = (self.w * s, self.h * s);
        Self::new(self.cx() - w / 2.0, self.cy() - h / 2.0, w, h)
    }
}

/// A clip rectangle in physical pixels (used by text and image blits).
#[derive(Clone, Copy, Debug)]
pub struct Clip {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

pub struct Canvas<'a> {
    pub pixmap: &'a mut Pixmap,
    /// Physical pixels per logical pixel.
    pub scale: f32,
}

/// A rounded rectangle whose corners are quarter circles.
pub fn rrect_path(r: RectF, radius: f32) -> Option<Path> {
    let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    if r.w <= 0.0 || r.h <= 0.0 {
        return None;
    }
    if rad < 0.05 {
        return tiny_skia::Rect::from_xywh(r.x, r.y, r.w, r.h).map(PathBuilder::from_rect);
    }
    // Distance of the control points for a circular arc.
    let k = rad * 0.447_715_25;
    let (l, t, rt, b) = (r.x, r.y, r.right(), r.bottom());
    let mut p = PathBuilder::new();
    p.move_to(l + rad, t);
    p.line_to(rt - rad, t);
    p.cubic_to(rt - k, t, rt, t + k, rt, t + rad);
    p.line_to(rt, b - rad);
    p.cubic_to(rt, b - k, rt - k, b, rt - rad, b);
    p.line_to(l + rad, b);
    p.cubic_to(l + k, b, l, b - k, l, b - rad);
    p.line_to(l, t + rad);
    p.cubic_to(l, t + k, l + k, t, l + rad, t);
    p.close();
    p.finish()
}

impl<'a> Canvas<'a> {
    pub fn new(pixmap: &'a mut Pixmap, scale: f32) -> Self {
        Self { pixmap, scale }
    }

    fn xf(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale)
    }

    fn solid(color: Rgba) -> Paint<'static> {
        let mut p = Paint::default();
        p.set_color(color.skia());
        p.anti_alias = true;
        p
    }

    pub fn clear(&mut self, color: Rgba) {
        self.pixmap.fill(color.skia());
    }

    /// Fill the whole canvas with a top-to-bottom gradient.
    pub fn clear_gradient(&mut self, top: Rgba, bottom: Rgba) {
        let h = self.pixmap.height() as f32 / self.scale;
        let w = self.pixmap.width() as f32 / self.scale;
        self.rrect_gradient(RectF::new(0.0, 0.0, w, h), 0.0, top, bottom);
    }

    pub fn rect(&mut self, r: RectF, color: Rgba) {
        self.rrect(r, 0.0, color);
    }

    pub fn rrect(&mut self, r: RectF, radius: f32, color: Rgba) {
        if color.3 == 0 {
            return;
        }
        if let Some(path) = rrect_path(r, radius) {
            let xf = self.xf();
            self.pixmap.fill_path(&path, &Self::solid(color), FillRule::Winding, xf, None);
        }
    }

    pub fn rrect_gradient(&mut self, r: RectF, radius: f32, top: Rgba, bottom: Rgba) {
        let Some(path) = rrect_path(r, radius) else { return };
        let stops = vec![GradientStop::new(0.0, top.skia()), GradientStop::new(1.0, bottom.skia())];
        let shader = LinearGradient::new(Point::from_xy(0.0, r.y), Point::from_xy(0.0, r.bottom()), stops, SpreadMode::Pad, Transform::identity());
        let paint = Paint { shader: shader.unwrap_or(Shader::SolidColor(top.skia())), anti_alias: true, ..Paint::default() };
        let xf = self.xf();
        self.pixmap.fill_path(&path, &paint, FillRule::Winding, xf, None);
    }

    /// Outline a rounded rectangle with a line `width` wide drawn inside it.
    pub fn rrect_stroke(&mut self, r: RectF, radius: f32, width: f32, color: Rgba) {
        if color.3 == 0 {
            return;
        }
        let half = width / 2.0;
        if let Some(path) = rrect_path(r.inset(half), (radius - half).max(0.0)) {
            let stroke = Stroke { width, ..Stroke::default() };
            let xf = self.xf();
            self.pixmap.stroke_path(&path, &Self::solid(color), &stroke, xf, None);
        }
    }

    /// A soft shadow under a rounded rectangle. tiny-skia has no blur, so the
    /// falloff is built from a stack of slightly larger, fainter shapes.
    pub fn shadow(&mut self, r: RectF, radius: f32, blur: f32, dy: f32, color: Rgba) {
        const LAYERS: usize = 8;
        let base = color.3 as f32 / 255.0;
        for i in 0..LAYERS {
            let t = (i as f32 + 0.5) / LAYERS as f32;
            let grow = blur * (1.0 - t);
            // Each layer adds a little; together they approximate a Gaussian edge.
            let a = base * 1.9 / LAYERS as f32 * (0.35 + 0.65 * t);
            self.rrect(r.inset(-grow).offset(0.0, dy), radius + grow, Rgba(color.0, color.1, color.2, (a * 255.0).min(255.0) as u8));
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Rgba) {
        if let Some(path) = PathBuilder::from_circle(cx, cy, radius) {
            let xf = self.xf();
            self.pixmap.fill_path(&path, &Self::solid(color), FillRule::Winding, xf, None);
        }
    }

    /// Stroke a path given in its own coordinate space; `place` maps that
    /// space to logical pixels.
    pub fn stroke(&mut self, path: &Path, place: Transform, width: f32, color: Rgba) {
        let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        let xf = place.post_concat(self.xf());
        self.pixmap.stroke_path(path, &Self::solid(color), &stroke, xf, None);
    }

    pub fn fill(&mut self, path: &Path, place: Transform, color: Rgba) {
        let xf = place.post_concat(self.xf());
        self.pixmap.fill_path(path, &Self::solid(color), FillRule::Winding, xf, None);
    }

    /// Draw `image` scaled into `dest` (logical pixels).
    pub fn image(&mut self, image: &Pixmap, dest: RectF, opacity: f32) {
        if dest.w <= 0.0 || dest.h <= 0.0 {
            return;
        }
        let sx = dest.w * self.scale / image.width() as f32;
        let sy = dest.h * self.scale / image.height() as f32;
        let xf = Transform::from_row(sx, 0.0, 0.0, sy, dest.x * self.scale, dest.y * self.scale);
        let paint = PixmapPaint { opacity: opacity.clamp(0.0, 1.0), quality: tiny_skia::FilterQuality::Bilinear, ..PixmapPaint::default() };
        self.pixmap.draw_pixmap(0, 0, image.as_ref(), &paint, xf, None);
    }

    pub fn clip_for(&self, r: RectF) -> Clip {
        Clip {
            x0: (r.x * self.scale).floor() as i32,
            y0: (r.y * self.scale).floor() as i32,
            x1: (r.right() * self.scale).ceil() as i32,
            y1: (r.bottom() * self.scale).ceil() as i32,
        }
    }

    pub fn full_clip(&self) -> Clip {
        Clip { x0: 0, y0: 0, x1: self.pixmap.width() as i32, y1: self.pixmap.height() as i32 }
    }
}
