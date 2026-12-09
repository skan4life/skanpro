//! The rows that hang under the address pill while the user types: at most
//! three, a page from history or a search each. Painted into a pixmap of
//! their own, which the app shows in a window over the page.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR};
use crate::theme::{Rgba, Theme};

/// One row as the app words it.
#[derive(Clone, Debug, PartialEq)]
pub struct SuggestRow {
    /// The strong part: a page's title, or what to search for.
    pub main: String,
    /// The quiet part after it: the page's address, or "Search with Google".
    pub detail: String,
    /// A page from history (a clock), not a search (a magnifier).
    pub page: bool,
}

pub const ROW_H: f32 = 34.0;
/// Room around the panel for its shadow.
pub const MARGIN: f32 = 14.0;
const PAD: f32 = 4.0;
const TEXT_SIZE: f32 = 13.0;

#[derive(Default)]
pub struct SuggestBox {
    pub rows: Vec<SuggestRow>,
    pub selected: Option<usize>,
    pub hover: Option<usize>,
}

impl SuggestBox {
    /// The whole picture's size for a pill `width` wide, shadow included.
    pub fn size(&self, width: f32) -> (f32, f32) {
        (width + 2.0 * MARGIN, self.rows.len() as f32 * ROW_H + 2.0 * PAD + 2.0 * MARGIN)
    }

    /// The panel inside the picture.
    pub fn panel(&self, width: f32) -> RectF {
        let (w, h) = self.size(width);
        RectF::new(MARGIN, MARGIN, w - 2.0 * MARGIN, h - 2.0 * MARGIN)
    }

    /// Which row a point of the picture is on.
    pub fn row_at(&self, width: f32, x: f32, y: f32) -> Option<usize> {
        let p = self.panel(width);
        if !p.contains(x, y) {
            return None;
        }
        let i = ((y - p.y - PAD) / ROW_H).floor();
        (i >= 0.0 && (i as usize) < self.rows.len()).then_some(i as usize)
    }

    pub fn paint(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, width: f32) {
        canvas.clear(Rgba(0, 0, 0, 0));
        if self.rows.is_empty() {
            return;
        }
        let p = self.panel(width);
        let radius = 14.0;
        canvas.shadow(p, radius, 12.0, 4.0, Rgba(0, 0, 0, if theme.dark { 120 } else { 60 }));
        canvas.rrect(p, radius, theme.bg_top);
        canvas.rrect(p, radius, theme.surface_focus.alpha(0.5));
        canvas.rrect_stroke(p, radius, 1.0, theme.hairline);
        let s = canvas.scale;
        for (i, row) in self.rows.iter().enumerate() {
            let r = RectF::new(p.x + PAD, p.y + PAD + i as f32 * ROW_H, p.w - 2.0 * PAD, ROW_H);
            if self.selected == Some(i) {
                canvas.rrect(r, 10.0, theme.pressed);
            } else if self.hover == Some(i) {
                canvas.rrect(r, 10.0, theme.hover);
            }
            let icon = if row.page { Icon::Clock } else { Icon::Search };
            icons::draw(canvas, icon, RectF::new(r.x + 8.0, r.y, 20.0, r.h), 14.0, theme.ink3);
            let x = r.x + 36.0;
            let room = r.right() - 12.0 - x;
            let main_w = engine.width(&row.main, TEXT_SIZE, REGULAR, s).min(room);
            engine.draw(canvas, &row.main, x, r.cy(), TEXT_SIZE, REGULAR, theme.ink, Some(main_w + 1.0));
            let rest = room - main_w - 12.0;
            if rest > 30.0 && !row.detail.is_empty() {
                engine.draw(canvas, &row.detail, x + main_w + 12.0, r.cy(), TEXT_SIZE, REGULAR, theme.ink3, Some(rest));
            }
        }
    }
}
