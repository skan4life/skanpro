//! Icons, drawn as vector paths in a 16 x 16 design box (1.5 px round
//! strokes). No icon font and no bitmap assets: they stay sharp at any scale
//! and add nothing to the download.

use crate::canvas::{Canvas, RectF};
use crate::theme::Rgba;
use tiny_skia::{PathBuilder, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Back,
    Forward,
    Reload,
    Close,
    Plus,
    Menu,
    Shield,
    ShieldOff,
    Lock,
    Warning,
    Search,
    Gear,
    Clock,
    Download,
    Speaker,
    Check,
    Folder,
    Pause,
    Play,
    List,
    /// Extensions (D-079): a piece of a jigsaw puzzle, as in Chrome.
    Puzzle,
    /// Saved passwords (D-110): a key.
    Key,
    /// The feedback corner (D-191): a speech bubble.
    Speech,
    /// A page shown bigger or smaller than the default (D-090): a
    /// magnifying glass with a plus or a minus in it.
    ZoomIn,
    ZoomOut,
    /// Downloading a page's video (D-120): a screen with an arrow down
    /// into it, over a tray.
    Video,
    /// A star: pin the page to the top bar (D-093, a star since D-160, as
    /// the owner asked); filled once it is.
    Star,
    StarFilled,
    WinMinimize,
    WinMaximize,
    WinRestore,
    WinClose,
}

fn polyline(points: &[(f32, f32)]) -> PathBuilder {
    let mut p = PathBuilder::new();
    if let Some(&(x, y)) = points.first() {
        p.move_to(x, y);
        for &(x, y) in &points[1..] {
            p.line_to(x, y);
        }
    }
    p
}

/// Append an arc of a circle as short line segments (plenty at icon sizes).
fn arc(p: &mut PathBuilder, cx: f32, cy: f32, r: f32, from_deg: f32, to_deg: f32, start_new: bool) {
    let steps = 24;
    for i in 0..=steps {
        let a = (from_deg + (to_deg - from_deg) * i as f32 / steps as f32).to_radians();
        let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 && start_new {
            p.move_to(x, y);
        } else {
            p.line_to(x, y);
        }
    }
}

/// Draw `icon` centred in `rect`, scaled so the 16 px design box fills `size`.
pub fn draw(canvas: &mut Canvas, icon: Icon, rect: RectF, size: f32, color: Rgba) {
    let k = size / 16.0;
    let place = Transform::from_row(k, 0.0, 0.0, k, rect.cx() - size / 2.0, rect.cy() - size / 2.0);
    let width = 1.5;
    fn st(canvas: &mut Canvas, place: Transform, k: f32, color: Rgba, b: PathBuilder, w: f32) {
        if let Some(path) = b.finish() {
            canvas.stroke(&path, place, w * k, color);
        }
    }
    match icon {
        Icon::Back => st(canvas, place, k, color, polyline(&[(9.75, 3.5), (5.25, 8.0), (9.75, 12.5)]), width),
        Icon::Forward => st(canvas, place, k, color, polyline(&[(6.25, 3.5), (10.75, 8.0), (6.25, 12.5)]), width),
        Icon::Reload => {
            let mut p = PathBuilder::new();
            arc(&mut p, 8.0, 8.0, 5.0, -50.0, 250.0, true);
            // Arrow head at the open end of the arc.
            p.move_to(11.2, 1.3);
            p.line_to(11.25, 4.2);
            p.line_to(8.4, 4.25);
            st(canvas, place, k, color, p, width);
        }
        Icon::Close => {
            let mut p = polyline(&[(4.5, 4.5), (11.5, 11.5)]);
            p.move_to(11.5, 4.5);
            p.line_to(4.5, 11.5);
            st(canvas, place, k, color, p, width);
        }
        Icon::Plus => {
            let mut p = polyline(&[(8.0, 3.5), (8.0, 12.5)]);
            p.move_to(3.5, 8.0);
            p.line_to(12.5, 8.0);
            st(canvas, place, k, color, p, width);
        }
        Icon::Menu => {
            for x in [3.5, 8.0, 12.5] {
                if let Some(path) = PathBuilder::from_circle(x, 8.0, 1.15) {
                    canvas.fill(&path, place, color);
                }
            }
        }
        Icon::Shield | Icon::ShieldOff => {
            let mut p = PathBuilder::new();
            p.move_to(8.0, 1.9);
            p.line_to(13.0, 3.7);
            p.line_to(13.0, 7.6);
            p.cubic_to(13.0, 10.8, 10.9, 13.1, 8.0, 14.2);
            p.cubic_to(5.1, 13.1, 3.0, 10.8, 3.0, 7.6);
            p.line_to(3.0, 3.7);
            p.close();
            if icon == Icon::Shield {
                p.move_to(5.9, 8.1);
                p.line_to(7.4, 9.6);
                p.line_to(10.2, 6.5);
            } else {
                p.move_to(2.2, 13.8);
                p.line_to(13.8, 2.2);
            }
            st(canvas, place, k, color, p, width);
        }
        Icon::Lock => {
            let mut p = PathBuilder::new();
            p.move_to(5.6, 7.3);
            p.line_to(5.6, 5.6);
            arc(&mut p, 8.0, 5.6, 2.4, 180.0, 360.0, false);
            p.line_to(10.4, 7.3);
            st(canvas, place, k, color, p, 1.4);
            if let Some(body) = crate::canvas::rrect_path(RectF::new(4.3, 7.3, 7.4, 6.0), 1.6) {
                canvas.fill(&body, place, color);
            }
        }
        Icon::Warning => {
            let mut p = PathBuilder::new();
            p.move_to(8.0, 2.4);
            p.line_to(14.0, 13.0);
            p.line_to(2.0, 13.0);
            p.close();
            p.move_to(8.0, 6.4);
            p.line_to(8.0, 9.4);
            p.move_to(8.0, 11.2);
            p.line_to(8.0, 11.25);
            st(canvas, place, k, color, p, 1.4);
        }
        Icon::Search => {
            let mut p = PathBuilder::new();
            arc(&mut p, 7.0, 7.0, 4.2, 0.0, 360.0, true);
            p.move_to(10.2, 10.2);
            p.line_to(13.4, 13.4);
            st(canvas, place, k, color, p, width);
        }
        Icon::ZoomIn | Icon::ZoomOut => {
            let mut p = PathBuilder::new();
            arc(&mut p, 7.0, 7.0, 4.6, 0.0, 360.0, true);
            p.move_to(10.5, 10.5);
            p.line_to(13.6, 13.6);
            p.move_to(5.0, 7.0);
            p.line_to(9.0, 7.0);
            if icon == Icon::ZoomIn {
                p.move_to(7.0, 5.0);
                p.line_to(7.0, 9.0);
            }
            st(canvas, place, k, color, p, width);
        }
        Icon::Gear => {
            // Two sliders: quieter and more legible at 16 px than a cog.
            let mut p = polyline(&[(2.5, 5.0), (13.5, 5.0)]);
            p.move_to(2.5, 11.0);
            p.line_to(13.5, 11.0);
            st(canvas, place, k, color, p, width);
            for (x, y) in [(10.2, 5.0), (5.8, 11.0)] {
                if let Some(path) = PathBuilder::from_circle(x, y, 2.0) {
                    canvas.fill(&path, place, color);
                }
            }
        }
        Icon::Clock => {
            let mut p = PathBuilder::new();
            arc(&mut p, 8.0, 8.0, 5.6, 0.0, 360.0, true);
            p.move_to(8.0, 4.8);
            p.line_to(8.0, 8.2);
            p.line_to(10.3, 9.6);
            st(canvas, place, k, color, p, width);
        }
        Icon::Download => {
            let mut p = polyline(&[(8.0, 2.5), (8.0, 10.5)]);
            p.move_to(4.6, 7.2);
            p.line_to(8.0, 10.6);
            p.line_to(11.4, 7.2);
            p.move_to(3.2, 13.4);
            p.line_to(12.8, 13.4);
            st(canvas, place, k, color, p, width);
        }
        Icon::Video => {
            if let Some(frame) = crate::canvas::rrect_path(RectF::new(2.2, 2.4, 11.6, 9.0), 2.1) {
                canvas.stroke(&frame, place, 1.4 * k, color);
            }
            let mut p = polyline(&[(8.0, 4.6), (8.0, 9.0)]);
            p.move_to(6.0, 7.1);
            p.line_to(8.0, 9.1);
            p.line_to(10.0, 7.1);
            p.move_to(4.6, 13.9);
            p.line_to(11.4, 13.9);
            st(canvas, place, k, color, p, 1.4);
        }
        Icon::Star | Icon::StarFilled => {
            // Five points with softly rounded tips (round joins), the inner
            // corners at 0.43 of the outer radius, sitting a hair low so
            // that it looks centred.
            let (cx, cy, outer, inner) = (8.0, 8.35, 6.4, 2.75);
            let points: Vec<(f32, f32)> = (0..10)
                .map(|i| {
                    let r = if i % 2 == 0 { outer } else { inner };
                    let a = (-90.0 + 36.0 * i as f32).to_radians();
                    (cx + r * a.cos(), cy + r * a.sin())
                })
                .collect();
            if icon == Icon::StarFilled {
                let mut f = polyline(&points);
                f.close();
                if let Some(path) = f.finish() {
                    canvas.fill(&path, place, color);
                }
            }
            let mut p = polyline(&points);
            p.close();
            st(canvas, place, k, color, p, 1.4);
        }
        Icon::Speaker => {
            let mut p = PathBuilder::new();
            p.move_to(2.6, 6.3);
            p.line_to(5.0, 6.3);
            p.line_to(8.2, 3.6);
            p.line_to(8.2, 12.4);
            p.line_to(5.0, 9.7);
            p.line_to(2.6, 9.7);
            p.close();
            if let Some(path) = p.finish() {
                canvas.fill(&path, place, color);
            }
            let mut w = PathBuilder::new();
            arc(&mut w, 8.6, 8.0, 3.0, -50.0, 50.0, true);
            arc(&mut w, 8.6, 8.0, 5.4, -50.0, 50.0, true);
            st(canvas, place, k, color, w, 1.3);
        }
        Icon::Check => st(canvas, place, k, color, polyline(&[(3.4, 8.4), (6.6, 11.4), (12.8, 4.8)]), 1.8),
        Icon::Folder => {
            let mut p = PathBuilder::new();
            p.move_to(2.4, 4.6);
            p.cubic_to(2.4, 3.9, 2.9, 3.4, 3.6, 3.4);
            p.line_to(6.3, 3.4);
            p.line_to(7.8, 5.0);
            p.line_to(12.4, 5.0);
            p.cubic_to(13.1, 5.0, 13.6, 5.5, 13.6, 6.2);
            p.line_to(13.6, 11.6);
            p.cubic_to(13.6, 12.3, 13.1, 12.8, 12.4, 12.8);
            p.line_to(3.6, 12.8);
            p.cubic_to(2.9, 12.8, 2.4, 12.3, 2.4, 11.6);
            p.close();
            st(canvas, place, k, color, p, 1.4);
        }
        Icon::Pause => {
            let mut p = polyline(&[(5.8, 4.0), (5.8, 12.0)]);
            p.move_to(10.2, 4.0);
            p.line_to(10.2, 12.0);
            st(canvas, place, k, color, p, 1.9);
        }
        Icon::Play => {
            let mut p = PathBuilder::new();
            p.move_to(5.4, 3.6);
            p.line_to(12.4, 8.0);
            p.line_to(5.4, 12.4);
            p.close();
            if let Some(path) = p.finish() {
                canvas.fill(&path, place, color);
            }
        }
        Icon::List => {
            let mut p = PathBuilder::new();
            for y in [4.5, 8.0, 11.5] {
                p.move_to(6.0, y);
                p.line_to(13.2, y);
            }
            st(canvas, place, k, color, p, width);
            for y in [4.5, 8.0, 11.5] {
                if let Some(path) = PathBuilder::from_circle(3.0, y, 0.95) {
                    canvas.fill(&path, place, color);
                }
            }
        }
        Icon::Key => {
            // The bow, a ring on the left; the blade to the right, two teeth down.
            let mut p = PathBuilder::new();
            arc(&mut p, 5.2, 8.0, 2.7, 0.0, 360.0, true);
            p.move_to(7.9, 8.0);
            p.line_to(14.0, 8.0);
            p.move_to(11.4, 8.0);
            p.line_to(11.4, 10.2);
            p.move_to(13.4, 8.0);
            p.line_to(13.4, 9.6);
            st(canvas, place, k, color, p, width);
        }
        Icon::Speech => {
            // A rounded box with its tail down at the left.
            let mut p = PathBuilder::new();
            p.move_to(4.6, 3.0);
            p.line_to(11.4, 3.0);
            p.quad_to(13.6, 3.0, 13.6, 5.2);
            p.line_to(13.6, 8.8);
            p.quad_to(13.6, 11.0, 11.4, 11.0);
            p.line_to(7.8, 11.0);
            p.line_to(4.9, 13.5);
            p.line_to(5.1, 11.0);
            p.line_to(4.6, 11.0);
            p.quad_to(2.4, 11.0, 2.4, 8.8);
            p.line_to(2.4, 5.2);
            p.quad_to(2.4, 3.0, 4.6, 3.0);
            p.close();
            st(canvas, place, k, color, p, 1.4);
        }
        Icon::Puzzle => {
            // A square with a knob on top and one on the right.
            let mut p = PathBuilder::new();
            p.move_to(2.8, 5.6);
            p.line_to(5.3, 5.6);
            arc(&mut p, 7.0, 4.5, 1.9, 144.6, 395.4, false);
            p.line_to(11.0, 5.6);
            p.line_to(11.0, 7.4);
            arc(&mut p, 12.1, 9.0, 1.9, 234.6, 485.4, false);
            p.line_to(11.0, 13.2);
            p.line_to(2.8, 13.2);
            p.close();
            st(canvas, place, k, color, p, 1.4);
        }
        // Caption glyphs follow Windows 11: 10 px shapes, 1 px lines.
        Icon::WinMinimize => st(canvas, place, k, color, polyline(&[(3.0, 8.5), (13.0, 8.5)]), 1.0),
        Icon::WinMaximize => {
            if let Some(path) = crate::canvas::rrect_path(RectF::new(3.5, 3.5, 9.0, 9.0), 1.4) {
                canvas.stroke(&path, place, k, color);
            }
        }
        Icon::WinRestore => {
            if let Some(path) = crate::canvas::rrect_path(RectF::new(3.5, 5.5, 7.0, 7.0), 1.2) {
                canvas.stroke(&path, place, k, color);
            }
            let mut p = PathBuilder::new();
            p.move_to(5.6, 3.5);
            p.line_to(10.9, 3.5);
            p.cubic_to(11.8, 3.5, 12.5, 4.2, 12.5, 5.1);
            p.line_to(12.5, 10.4);
            st(canvas, place, k, color, p, 1.0);
        }
        Icon::WinClose => {
            let mut p = polyline(&[(3.2, 3.2), (12.8, 12.8)]);
            p.move_to(12.8, 3.2);
            p.line_to(3.2, 12.8);
            st(canvas, place, k, color, p, 1.0);
        }
    }
}
