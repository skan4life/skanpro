//! The downloads panel: the latest downloads under the top bar's button,
//! each with how far along it is and what can be done to it, and the ways
//! to the folder and to the downloads page (D-073). It pops open like
//! SKANFkinAD's panel, into the same window over the page.

use crate::canvas::{Canvas, RectF};
use crate::icons::{self, Icon};
use crate::text::{TextEngine, REGULAR, SEMIBOLD};
use crate::theme::{Rgba, Theme};
use skanpro_core::spring::Spring;

/// A download's state, as the panel draws it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    Running,
    Paused,
    Done,
    Failed,
    Cancelled,
}

/// One download, worded by the app.
#[derive(Clone, Debug, PartialEq)]
pub struct DownloadRow {
    pub id: u64,
    pub name: String,
    /// "3,2 MB / 10 MB, còn 1 phút", "10 MB", "Lỗi mạng"...
    pub status: String,
    pub state: RowState,
    /// How far along, when known.
    pub fraction: Option<f32>,
    /// The engine can pause and go on with it (not every engine can).
    pub can_pause: bool,
}

/// What the panel says, worded by the app.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DownloadsInfo {
    pub title: String,
    /// Newest first; the panel shows `MAX_ROWS` of them.
    pub rows: Vec<DownloadRow>,
    /// Said when there are none.
    pub empty: String,
    pub open_folder: String,
    pub show_all: String,
    /// The labels of the small buttons, for whoever reads them aloud and
    /// for the trace: pause, resume, cancel, retry, show in folder.
    pub labels: [String; 5],
}

/// The parts of the panel that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadsPart {
    /// The row itself: opens a complete file.
    Open(u64),
    Pause(u64),
    Resume(u64),
    Cancel(u64),
    Retry(u64),
    ShowInFolder(u64),
    OpenFolder,
    ShowAll,
}

/// A file's kind as people know it: its ending, in capitals ("ZIP"),
/// when it is short enough to be one. Empty otherwise.
pub fn ending(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e).filter(|e| !e.is_empty() && e.len() <= 4 && e.chars().all(char::is_alphanumeric)).unwrap_or("").to_uppercase()
}

pub const WIDTH: f32 = 340.0;
/// Room around the panel for its shadow.
pub const MARGIN: f32 = 16.0;
/// The newest downloads the panel holds; more than `SHOWN_ROWS` scroll
/// (D-171: Ctrl+J opens this panel, so it must reach further back than
/// five).
pub const MAX_ROWS: usize = 50;
/// Rows in sight at once, at most (fewer in a short window).
pub const SHOWN_ROWS: usize = 6;
const HEAD_H: f32 = 44.0;
const ROW_H: f32 = 58.0;
const FOOT_ROW_H: f32 = 38.0;
const SMALL: f32 = 28.0;

pub struct DownloadsPanel {
    pub info: DownloadsInfo,
    pub open: bool,
    pub hover: Option<DownloadsPart>,
    pub pressed: Option<DownloadsPart>,
    pop: Spring,
    /// Each shown row's bar, following its download smoothly, by id.
    bars: Vec<(u64, Spring)>,
    /// How far the rows are scrolled.
    scroll: f32,
    /// How tall the panel may be (from under the top bar to above the dock).
    room: f32,
}

impl Default for DownloadsPanel {
    fn default() -> Self {
        Self { info: DownloadsInfo::default(), open: false, hover: None, pressed: None, pop: Spring::bouncy(0.0), bars: Vec::new(), scroll: 0.0, room: 1000.0 }
    }
}

impl DownloadsPanel {
    fn rows(&self) -> usize {
        self.info.rows.len().min(MAX_ROWS)
    }

    /// Rows in sight: as many as there are, up to `SHOWN_ROWS` and what the
    /// window has room for, at least one.
    fn shown(&self) -> usize {
        let fits = ((self.room - Self::fixed_h()) / ROW_H).floor().max(1.0) as usize;
        self.rows().clamp(1, SHOWN_ROWS.min(fits))
    }

    fn fixed_h() -> f32 {
        HEAD_H + 10.0 + 2.0 * FOOT_ROW_H + 8.0
    }

    fn body_h(&self) -> f32 {
        Self::fixed_h() + self.shown() as f32 * ROW_H
    }

    /// How tall the panel may be.
    pub fn set_room(&mut self, room: f32) {
        self.room = room;
        self.scroll = self.scroll.min(self.max_scroll());
    }

    /// The band the rows scroll in.
    fn list(&self) -> RectF {
        let p = self.panel();
        RectF::new(p.x, p.y + HEAD_H, p.w, self.shown() as f32 * ROW_H)
    }

    fn max_scroll(&self) -> f32 {
        (self.rows() as f32 * ROW_H - self.list().h).max(0.0)
    }

    /// The wheel over the panel: true when the rows scrolled.
    pub fn wheel(&mut self, dy: f32) -> bool {
        let before = self.scroll;
        self.scroll = (self.scroll - dy).clamp(0.0, self.max_scroll());
        self.scroll != before
    }

    /// The whole picture's size, shadow included.
    pub fn size(&self) -> (f32, f32) {
        (WIDTH + 2.0 * MARGIN, self.body_h() + 2.0 * MARGIN)
    }

    pub fn panel(&self) -> RectF {
        RectF::new(MARGIN, MARGIN, WIDTH, self.body_h())
    }

    pub fn open_with(&mut self, info: DownloadsInfo, reduce_motion: bool) {
        self.bars.clear();
        self.scroll = 0.0;
        self.update(info);
        for (_, bar) in &mut self.bars {
            bar.jump(bar.target);
        }
        self.open = true;
        self.hover = None;
        self.pressed = None;
        if reduce_motion {
            self.pop.jump(1.0);
        } else {
            self.pop = Spring { target: 1.0, ..Spring::bouncy(0.82) };
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.pop.jump(0.0);
    }

    /// New rows. True when the panel's size changes with them.
    pub fn update(&mut self, info: DownloadsInfo) -> bool {
        let before = self.shown();
        let mut bars = Vec::new();
        for row in info.rows.iter().take(MAX_ROWS) {
            let target = row.fraction.unwrap_or(0.0);
            let mut bar = self.bars.iter().find(|(id, _)| *id == row.id).map_or_else(|| Spring::snappy(target), |(_, s)| *s);
            bar.set(target);
            bars.push((row.id, bar));
        }
        self.bars = bars;
        self.info = info;
        self.scroll = self.scroll.min(self.max_scroll());
        self.shown() != before
    }

    fn row_rect(&self, i: usize) -> RectF {
        let p = self.panel();
        RectF::new(p.x + 8.0, p.y + HEAD_H + i as f32 * ROW_H - self.scroll, p.w - 16.0, ROW_H)
    }

    /// The row is in sight (at least half of it), so it can be pressed.
    fn in_sight(&self, r: RectF) -> bool {
        let l = self.list();
        r.cy() >= l.y && r.cy() <= l.bottom()
    }

    fn foot_rect(&self, i: usize) -> RectF {
        let p = self.panel();
        let y = p.bottom() - 8.0 - (2 - i) as f32 * FOOT_ROW_H;
        RectF::new(p.x + 8.0, y, p.w - 16.0, FOOT_ROW_H)
    }

    /// The small buttons at a row's right end, right to left.
    fn buttons(row: &DownloadRow) -> Vec<DownloadsPart> {
        let id = row.id;
        match row.state {
            RowState::Running if row.can_pause => vec![DownloadsPart::Cancel(id), DownloadsPart::Pause(id)],
            RowState::Running => vec![DownloadsPart::Cancel(id)],
            RowState::Paused => vec![DownloadsPart::Cancel(id), DownloadsPart::Resume(id)],
            RowState::Done => vec![DownloadsPart::ShowInFolder(id)],
            RowState::Failed | RowState::Cancelled => vec![DownloadsPart::Retry(id)],
        }
    }

    fn button_rect(row: RectF, n: usize) -> RectF {
        RectF::new(row.right() - 6.0 - (n as f32 + 1.0) * (SMALL + 4.0) + 4.0, row.cy() - SMALL / 2.0, SMALL, SMALL)
    }

    /// Where each part is, in the picture.
    pub fn parts(&self) -> Vec<(DownloadsPart, RectF)> {
        let mut out = Vec::new();
        for (i, row) in self.info.rows.iter().take(MAX_ROWS).enumerate() {
            let r = self.row_rect(i);
            if !self.in_sight(r) {
                continue;
            }
            for (n, part) in Self::buttons(row).into_iter().enumerate() {
                out.push((part, Self::button_rect(r, n)));
            }
            if row.state == RowState::Done {
                out.push((DownloadsPart::Open(row.id), r));
            }
        }
        out.push((DownloadsPart::OpenFolder, self.foot_rect(0)));
        out.push((DownloadsPart::ShowAll, self.foot_rect(1)));
        out
    }

    /// The small buttons come first in `parts`, so a press on one is not
    /// taken for a press on its row.
    pub fn part_at(&self, x: f32, y: f32) -> Option<DownloadsPart> {
        self.parts().into_iter().find(|(_, r)| r.contains(x, y)).map(|(p, _)| p)
    }

    /// Advance the springs; true while something moves.
    pub fn tick(&mut self, dt: f32, reduce_motion: bool) -> bool {
        let mut moving = false;
        for s in std::iter::once(&mut self.pop).chain(self.bars.iter_mut().map(|(_, s)| s)) {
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
        let full = self.panel();
        // Pops open from under its button (the top right corner).
        let k = self.pop.value.clamp(0.0, 1.15);
        let fade = (self.pop.value * 2.0).clamp(0.0, 1.0);
        let p = RectF::new(full.right() - full.w * k, full.y, full.w * k, full.h * k);
        let radius = 16.0;
        canvas.shadow(p, radius, 14.0, 5.0, Rgba(0, 0, 0, if theme.dark { 130 } else { 70 }).alpha(fade));
        canvas.rrect(p, radius, theme.bg_top.alpha(fade));
        canvas.rrect(p, radius, theme.surface_focus.alpha(0.35 * fade));
        canvas.rrect_stroke(p, radius, 1.0, theme.hairline.alpha(fade));
        if k < 0.97 {
            return;
        }
        let ink = |c: Rgba| c.alpha(fade);
        let p = full;
        icons::draw(canvas, Icon::Download, RectF::new(p.x + 14.0, p.y + 10.0, 24.0, 26.0), 17.0, ink(theme.ink));
        engine.draw(canvas, &self.info.title, p.x + 44.0, p.y + 23.0, 15.0, SEMIBOLD, ink(theme.ink), Some(p.w - 60.0));

        if self.info.rows.is_empty() {
            let r = self.row_rect(0);
            let w = engine.width(&self.info.empty, 13.0, REGULAR, canvas.scale).min(r.w);
            engine.draw(canvas, &self.info.empty, r.cx() - w / 2.0, r.cy(), 13.0, REGULAR, ink(theme.ink3), Some(w + 1.0));
        }
        let l = self.list();
        for (i, row) in self.info.rows.iter().take(MAX_ROWS).enumerate() {
            let r = self.row_rect(i);
            if r.bottom() >= l.y && r.y <= l.bottom() {
                self.paint_row(canvas, engine, theme, row, r, fade);
            }
        }
        let max = self.max_scroll();
        if max > 0.0 {
            // What scrolled under the head and the foot goes under them,
            // and a thin bar says how far down the list is.
            cover(canvas, theme, RectF::new(p.x, p.y, p.w, l.y - p.y), 16.0, true, fade);
            cover(canvas, theme, RectF::new(p.x, l.bottom(), p.w, p.bottom() - l.bottom()), 16.0, false, fade);
            canvas.rrect_stroke(p, 16.0, 1.0, theme.hairline.alpha(fade));
            if self.scroll > 0.5 {
                canvas.rect(RectF::new(p.x + 12.0, l.y - 0.5, p.w - 24.0, 1.0), ink(theme.hairline));
            }
            let track = l.inset(6.0);
            let content = self.rows() as f32 * ROW_H;
            let h = (track.h * l.h / content).clamp(24.0, track.h);
            let y = track.y + (track.h - h) * (self.scroll / max);
            canvas.rrect(RectF::new(p.right() - 6.0, y, 3.0, h), 1.5, ink(theme.ink3.alpha(0.45)));
            icons::draw(canvas, Icon::Download, RectF::new(p.x + 14.0, p.y + 10.0, 24.0, 26.0), 17.0, ink(theme.ink));
            engine.draw(canvas, &self.info.title, p.x + 44.0, p.y + 23.0, 15.0, SEMIBOLD, ink(theme.ink), Some(p.w - 60.0));
        }

        let rule_y = self.foot_rect(0).y - 5.0;
        canvas.rect(RectF::new(p.x + 16.0, rule_y, p.w - 32.0, 1.0), ink(theme.hairline));
        for (i, (part, icon, label)) in [(DownloadsPart::OpenFolder, Icon::Folder, &self.info.open_folder), (DownloadsPart::ShowAll, Icon::List, &self.info.show_all)].into_iter().enumerate() {
            let r = self.foot_rect(i);
            let pressed = self.pressed == Some(part);
            if pressed {
                canvas.rrect(r, 10.0, ink(theme.pressed));
            } else if self.hover == Some(part) {
                canvas.rrect(r, 10.0, ink(theme.hover));
            }
            icons::draw(canvas, icon, RectF::new(r.x + 8.0, r.y, 22.0, r.h), if pressed { 13.5 } else { 15.0 }, ink(theme.ink2));
            engine.draw(canvas, label, r.x + 38.0, r.cy(), 13.0, REGULAR, ink(theme.ink), Some(r.w - 46.0));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_row(&self, canvas: &mut Canvas, engine: &mut TextEngine, theme: &Theme, row: &DownloadRow, r: RectF, fade: f32) {
        let ink = |c: Rgba| c.alpha(fade);
        let open = DownloadsPart::Open(row.id);
        if self.pressed == Some(open) {
            canvas.rrect(r, 12.0, ink(theme.pressed));
        } else if self.hover == Some(open) {
            canvas.rrect(r, 12.0, ink(theme.hover));
        }
        // The file's kind, as its ending, on a tile of its colour.
        let tile = RectF::new(r.x + 8.0, r.cy() - 18.0, 36.0, 36.0);
        let ext = ending(&row.name);
        let tint = theme.tint_for(&ext);
        canvas.rrect(tile, 9.0, ink(tint.alpha(if theme.dark { 0.32 } else { 0.18 })));
        if ext.is_empty() {
            icons::draw(canvas, Icon::Download, tile, 15.0, ink(tint));
        } else {
            let size = if ext.len() > 3 { 9.5 } else { 10.5 };
            let w = engine.width(&ext, size, SEMIBOLD, canvas.scale);
            engine.draw(canvas, &ext, tile.cx() - w / 2.0, tile.cy(), size, SEMIBOLD, ink(tint.mix(theme.ink, 0.35)), Some(tile.w));
        }
        let buttons = Self::buttons(row);
        let text_x = tile.right() + 12.0;
        let text_w = (Self::button_rect(r, buttons.len().saturating_sub(1)).x - 8.0 - text_x).max(40.0);
        let failed = matches!(row.state, RowState::Failed | RowState::Cancelled);
        let name_color = if failed { theme.ink3 } else { theme.ink };
        engine.draw(canvas, &row.name, text_x, r.y + 19.0, 13.0, SEMIBOLD, ink(name_color), Some(text_w));
        let status_color = match row.state {
            RowState::Failed => theme.danger,
            _ => theme.ink3,
        };
        if matches!(row.state, RowState::Running | RowState::Paused) {
            // The bar, and under it what it means.
            let track = RectF::new(text_x, r.y + 30.0, text_w, 4.0);
            canvas.rrect(track, 2.0, ink(theme.hairline));
            let bar = self.bars.iter().find(|(id, _)| *id == row.id).map_or(0.0, |(_, s)| s.value.clamp(0.0, 1.0));
            if row.fraction.is_some() && bar > 0.005 {
                let color = if row.state == RowState::Paused { theme.ink3 } else { theme.accent };
                canvas.rrect(RectF::new(track.x, track.y, (track.w * bar).max(4.0), track.h), 2.0, ink(color));
            }
            engine.draw(canvas, &row.status, text_x, r.y + 45.0, 11.5, REGULAR, ink(status_color), Some(text_w));
        } else {
            engine.draw(canvas, &row.status, text_x, r.y + 38.0, 12.0, REGULAR, ink(status_color), Some(text_w));
        }
        for (n, part) in buttons.into_iter().enumerate() {
            let b = Self::button_rect(r, n);
            let pressed = self.pressed == Some(part);
            if pressed {
                canvas.circle(b.cx(), b.cy(), SMALL / 2.0, ink(theme.pressed));
            } else if self.hover == Some(part) {
                canvas.circle(b.cx(), b.cy(), SMALL / 2.0, ink(theme.hover));
            }
            let icon = match part {
                DownloadsPart::Pause(_) => Icon::Pause,
                DownloadsPart::Resume(_) => Icon::Play,
                DownloadsPart::Cancel(_) => Icon::Close,
                DownloadsPart::Retry(_) => Icon::Reload,
                _ => Icon::Folder,
            };
            icons::draw(canvas, icon, b, if pressed { 12.5 } else { 14.0 }, ink(theme.ink2));
        }
    }
}

/// The panel's own ground over a band of it, to hide what has scrolled
/// under its head (`top`) or its foot.
fn cover(canvas: &mut Canvas, theme: &Theme, band: RectF, radius: f32, top: bool, fade: f32) {
    for color in [theme.bg_top.alpha(fade), theme.surface_focus.alpha(0.35 * fade)] {
        canvas.rrect(band, radius, color);
        let inner = if top { RectF::new(band.x, band.y + radius, band.w, (band.h - radius).max(0.0)) } else { RectF::new(band.x, band.y, band.w, (band.h - radius).max(0.0)) };
        canvas.rect(inner, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, state: RowState) -> DownloadRow {
        DownloadRow { id, name: format!("file{id}.zip"), status: String::new(), state, fraction: Some(0.5), can_pause: true }
    }

    #[test]
    fn each_state_has_its_buttons_and_a_done_row_opens() {
        let mut panel = DownloadsPanel::default();
        panel.open_with(DownloadsInfo { rows: vec![row(1, RowState::Running), row(2, RowState::Done), row(3, RowState::Failed)], ..Default::default() }, true);
        let parts: Vec<DownloadsPart> = panel.parts().into_iter().map(|(p, _)| p).collect();
        for want in [
            DownloadsPart::Pause(1),
            DownloadsPart::Cancel(1),
            DownloadsPart::ShowInFolder(2),
            DownloadsPart::Open(2),
            DownloadsPart::Retry(3),
            DownloadsPart::OpenFolder,
            DownloadsPart::ShowAll,
        ] {
            assert!(parts.contains(&want), "{want:?} in {parts:?}");
        }
        assert!(!parts.contains(&DownloadsPart::Open(1)), "a running file does not open");
        // A press on the small button is the button's, not the row's.
        let (_, folder) = panel.parts().into_iter().find(|(p, _)| *p == DownloadsPart::ShowInFolder(2)).unwrap();
        assert_eq!(panel.part_at(folder.cx(), folder.cy()), Some(DownloadsPart::ShowInFolder(2)));
        let (_, open) = panel.parts().into_iter().find(|(p, _)| *p == DownloadsPart::Open(2)).unwrap();
        assert_eq!(panel.part_at(open.x + 20.0, open.cy()), Some(DownloadsPart::Open(2)));
    }

    #[test]
    fn the_panel_grows_with_its_rows_then_scrolls() {
        let mut panel = DownloadsPanel::default();
        panel.open_with(DownloadsInfo::default(), true);
        let empty = panel.size().1;
        let rows: Vec<DownloadRow> = (1..=20).map(|id| row(id, RowState::Done)).collect();
        assert!(!panel.update(DownloadsInfo { rows: rows[..1].to_vec(), ..Default::default() }), "one row is as tall as the empty line");
        assert!(panel.update(DownloadsInfo { rows: rows.clone(), ..Default::default() }));
        assert_eq!(panel.size().1, empty + (SHOWN_ROWS - 1) as f32 * ROW_H);
        let open = |panel: &DownloadsPanel| panel.parts().iter().filter_map(|(p, _)| if let DownloadsPart::Open(id) = p { Some(*id) } else { None }).collect::<Vec<_>>();
        assert_eq!(open(&panel).len(), SHOWN_ROWS, "only the rows in sight can be pressed");
        assert_eq!(open(&panel)[0], 1);
        // The wheel brings the older ones.
        assert!(panel.wheel(-10_000.0));
        assert_eq!(open(&panel).last(), Some(&20));
        assert!(!panel.wheel(-40.0), "the end stops it");
        // A short window shows fewer at once.
        panel.set_room(DownloadsPanel::fixed_h() + 2.5 * ROW_H);
        assert_eq!(panel.shown(), 2);
    }
}
