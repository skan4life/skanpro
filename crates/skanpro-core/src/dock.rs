//! Geometry of the tab dock. Given the strip width and the number of tabs it
//! decides how wide everything is; the UI crate animates toward the result.
//!
//! Fitting order when tabs run out of room (UI.md, "Dock geometry"):
//! the active chip gives up its title, then every tile shrinks, then the
//! dock scrolls.

use crate::settings::DockSize;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockMetrics {
    /// Height of the whole strip at the bottom of the window.
    pub strip_h: f32,
    pub pill_h: f32,
    /// Natural tile size.
    pub tile: f32,
    /// Smallest tile; past this the dock scrolls.
    pub min_tile: f32,
    pub gap: f32,
    /// Space between the pill's edge and its content.
    pub pad: f32,
    /// Minimum distance between the pill and the window edges.
    pub margin: f32,
    /// Widest the active tab's chip may get.
    pub chip_max: f32,
    /// Narrower than this, a chip cannot show a useful title and becomes a tile.
    pub chip_min: f32,
    /// Whether the active tab shows its title at all (off in compact mode).
    pub titles: bool,
}

impl DockMetrics {
    pub fn new(size: DockSize, compact: bool) -> Self {
        if compact {
            return Self { strip_h: 44.0, pill_h: 34.0, tile: 26.0, min_tile: 20.0, gap: 4.0, pad: 4.0, margin: 12.0, chip_max: 26.0, chip_min: 26.0, titles: false };
        }
        let (strip_h, pill_h, tile, min_tile, gap, chip_max) = match size {
            DockSize::Small => (52.0, 40.0, 30.0, 22.0, 5.0, 160.0),
            DockSize::Medium => (64.0, 48.0, 36.0, 24.0, 6.0, 190.0),
            DockSize::Large => (76.0, 58.0, 44.0, 26.0, 7.0, 220.0),
        };
        Self { strip_h, pill_h, tile, min_tile, gap, pad: gap, margin: 16.0, chip_max, chip_min: tile + 60.0, titles: true }
    }
}

/// One tab's place, measured from the left edge of the scrolling content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub x: f32,
    pub w: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DockLayout {
    /// The pill, in strip coordinates.
    pub pill_x: f32,
    pub pill_w: f32,
    /// The window onto the tab slots (clipped, scrollable), in strip coordinates.
    pub view_x: f32,
    pub view_w: f32,
    /// Total width of all slots; larger than `view_w` when the dock scrolls.
    pub content_w: f32,
    /// Tile size after shrinking.
    pub tile: f32,
    pub slots: Vec<Slot>,
    /// The "+" tile, in strip coordinates. It keeps its natural size.
    pub plus_x: f32,
    pub plus_w: f32,
}

impl DockLayout {
    pub fn max_scroll(&self) -> f32 {
        (self.content_w - self.view_w).max(0.0)
    }

    /// The scroll offset closest to `scroll` that shows slot `index` fully.
    pub fn reveal(&self, index: usize, scroll: f32) -> f32 {
        let Some(s) = self.slots.get(index) else { return scroll.clamp(0.0, self.max_scroll()) };
        let mut out = scroll;
        if s.x < out {
            out = s.x;
        }
        if s.x + s.w > out + self.view_w {
            out = s.x + s.w - self.view_w;
        }
        out.clamp(0.0, self.max_scroll())
    }
}

/// Lay out `count` tabs in a strip `strip_w` wide. `chip_want` is how wide
/// the active tab would like to be to show its whole title.
pub fn layout(m: &DockMetrics, strip_w: f32, count: usize, active: Option<usize>, chip_want: f32) -> DockLayout {
    let plus_w = m.tile;
    let avail = (strip_w - 2.0 * m.margin - 2.0 * m.pad - plus_w - m.gap).max(m.min_tile);
    let active = active.filter(|&i| i < count);
    let has_chip = m.titles && active.is_some();
    let n = count as f32;
    let gaps = (n - 1.0).max(0.0) * m.gap;
    let others = if has_chip { n - 1.0 } else { n };
    let total = |chip: f32, tile: f32| if has_chip { chip + others * tile + gaps } else { n * tile + gaps };

    let mut tile = m.tile;
    let mut chip = if has_chip { chip_want.clamp(m.tile, m.chip_max) } else { m.tile };
    if count > 0 && total(chip, tile) > avail {
        let room = avail - (others * tile + gaps);
        chip = if has_chip && room >= m.chip_min { room.min(chip) } else { tile };
        if total(chip, tile) > avail {
            tile = ((avail - gaps) / n).clamp(m.min_tile, m.tile);
            chip = tile;
        }
    }

    let mut slots = Vec::with_capacity(count);
    let mut x = 0.0;
    for i in 0..count {
        let w = if has_chip && Some(i) == active { chip } else { tile };
        slots.push(Slot { x, w });
        x += w + m.gap;
    }
    let content_w = if count == 0 { 0.0 } else { x - m.gap };
    let view_w = content_w.min(avail);
    let lead = if count == 0 { 0.0 } else { view_w + m.gap };
    let pill_w = 2.0 * m.pad + lead + plus_w;
    let pill_x = ((strip_w - pill_w) / 2.0).floor().max(0.0);
    let view_x = pill_x + m.pad;
    DockLayout { pill_x, pill_w, view_x, view_w, content_w, tile, slots, plus_x: view_x + lead, plus_w }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn medium() -> DockMetrics {
        DockMetrics::new(DockSize::Medium, false)
    }

    #[test]
    fn a_few_tabs_sit_centred_at_natural_size() {
        let m = medium();
        let l = layout(&m, 1200.0, 4, Some(1), 150.0);
        assert_eq!(l.tile, 36.0);
        assert_eq!(l.slots[1].w, 150.0);
        assert_eq!(l.max_scroll(), 0.0);
        let left = l.pill_x;
        let right = 1200.0 - (l.pill_x + l.pill_w);
        assert!((left - right).abs() <= 1.0, "centred: {left} vs {right}");
        assert!((l.plus_x + l.plus_w + m.pad - (l.pill_x + l.pill_w)).abs() < 0.01, "plus tile hugs the pill's right edge");
    }

    #[test]
    fn chip_gives_up_width_before_tiles_shrink() {
        let m = medium();
        // 20 tabs in 1000 px: tiles still fit at full size if the chip narrows.
        let l = layout(&m, 1000.0, 20, Some(0), 190.0);
        assert_eq!(l.tile, 36.0);
        assert!(l.slots[0].w < 190.0 && l.slots[0].w >= m.chip_min);
        assert_eq!(l.max_scroll(), 0.0);
    }

    #[test]
    fn tiles_shrink_then_the_dock_scrolls() {
        let m = medium();
        let shrunk = layout(&m, 1000.0, 28, Some(0), 190.0);
        assert!(shrunk.tile < 36.0 && shrunk.tile >= m.min_tile);
        assert_eq!(shrunk.slots[0].w, shrunk.tile, "the chip becomes a plain tile");
        assert!(shrunk.max_scroll() < 0.5);

        let overflow = layout(&m, 1000.0, 80, Some(79), 190.0);
        assert_eq!(overflow.tile, m.min_tile);
        assert!(overflow.max_scroll() > 0.0);
        assert!(overflow.pill_x >= m.margin - 1.0 && overflow.pill_x + overflow.pill_w <= 1000.0 - m.margin + 1.0);
        // The last tab is revealed by scrolling to the end, the first by scrolling back.
        assert_eq!(overflow.reveal(79, 0.0), overflow.max_scroll());
        assert_eq!(overflow.reveal(0, overflow.max_scroll()), 0.0);
    }

    #[test]
    fn compact_mode_never_shows_a_chip() {
        let m = DockMetrics::new(DockSize::Medium, true);
        let l = layout(&m, 1200.0, 5, Some(2), 200.0);
        assert!(l.slots.iter().all(|s| s.w == 26.0));
    }

    #[test]
    fn empty_dock_is_just_the_plus_tile() {
        let m = medium();
        let l = layout(&m, 800.0, 0, None, 0.0);
        assert!(l.slots.is_empty());
        assert_eq!(l.pill_w, 2.0 * m.pad + m.tile);
        assert_eq!(l.plus_x, l.pill_x + m.pad);
    }

    #[test]
    fn tiny_window_does_not_panic_or_go_negative() {
        let m = medium();
        let l = layout(&m, 60.0, 10, Some(3), 190.0);
        assert!(l.view_w > 0.0 && l.pill_x >= 0.0 && l.tile >= m.min_tile);
    }
}
