//! Renders the shell to PNG files under `target/snapshots/` so its look can
//! be reviewed without opening a window. These tests assert very little on
//! purpose: their product is the images (see docs/TESTING.md).

use super::*;
use skanpro_core::settings::DockSize;
use std::rc::Rc;
use tiny_skia::{PixmapPaint, Transform};

struct Scene {
    shell: Shell,
    width: f32,
    height: f32,
    scale: f32,
}

fn scene(width: f32, height: f32, scale: f32, dark: bool, size: DockSize, compact: bool) -> Scene {
    let mut shell = Shell::new(ShellOptions {
        caption_buttons: true,
        left_inset: 8.0,
        theme: Theme::made(dark, None, false),
        metrics: DockMetrics::new(size, compact),
        reduce_motion: false,
        placeholder: "Tìm với Google hoặc nhập địa chỉ".into(),
        floating_dock: false,
    });
    shell.resize(width, height, scale);
    Scene { shell, width, height, scale }
}

fn tab(id: u64, label: &str, url: &str) -> TabView {
    TabView { id: TabId(id), label: label.into(), url: url.into(), loading: false, asleep: false, audible: false }
}

fn sample_tabs() -> Vec<TabView> {
    vec![
        tab(1, "VnExpress - Báo tiếng Việt nhiều người xem nhất", "https://vnexpress.net/"),
        tab(2, "YouTube", "https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
        tab(3, "Thời tiết Hà Nội hôm nay", "https://www.google.com/search?q=thoi+tiet"),
        tab(4, "GitHub", "https://github.com/"),
        tab(5, "Thẻ mới", "skanpro://localhost/newtab"),
    ]
}

impl Scene {
    fn settle(&mut self) {
        for _ in 0..120 {
            self.shell.tick(1.0 / 60.0);
        }
    }

    fn save(&mut self, name: &str) {
        let page = if self.shell.theme().dark { Rgba::hex(0x121212) } else { Rgba::WHITE };
        self.save_over(name, page, page);
    }

    /// As `save`, over a page whose header (its first 64 px) is `header`
    /// and whose body is `body`: the top bar's ground takes the header's
    /// colour (D-092).
    fn save_over(&mut self, name: &str, header: Rgba, body: Rgba) {
        self.shell.paint();
        let (w, h) = ((self.width * self.scale) as u32, (self.height * self.scale) as u32);
        let mut out = Pixmap::new(w, h).unwrap();
        out.fill(body.skia());
        let top = topbar::HEIGHT * self.scale;
        if let Some(rect) = tiny_skia::Rect::from_xywh(0.0, top, w as f32, 64.0 * self.scale) {
            let mut paint = tiny_skia::Paint::default();
            paint.set_color(header.skia());
            out.fill_rect(rect, &paint, Transform::identity(), None);
        }
        let paint = PixmapPaint::default();
        out.draw_pixmap(0, 0, self.shell.top_pixels().as_ref(), &paint, Transform::identity(), None);
        let dock = self.shell.dock_pixels();
        out.draw_pixmap(0, (h - dock.height()) as i32, dock.as_ref(), &paint, Transform::identity(), None);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        out.save_png(dir.join(format!("{name}.png"))).unwrap();
        assert!(out.pixels().iter().any(|p| p.alpha() > 0));
    }
}

fn youtube_page() -> PageState {
    PageState { url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(), loading: false, can_back: true, can_forward: false, blocked: 12, shield_on: true, zoom: None, band: None, pinned: false, can_pin: true }
}

#[test]
fn snapshot_light() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.shell.set_page(youtube_page());
    s.settle();
    s.save("light-medium");
}

#[test]
fn snapshot_dark_hidpi() {
    let mut s = scene(1100.0, 300.0, 2.0, true, DockSize::Medium, false);
    s.shell.set_tabs(&sample_tabs(), Some(TabId(1)));
    s.shell.set_page(PageState { url: "https://vnexpress.net/the-thao/bong-da".into(), loading: true, can_back: true, can_forward: true, blocked: 148, shield_on: true, zoom: None, band: None, pinned: false, can_pin: true });
    for _ in 0..20 {
        s.shell.tick(1.0 / 60.0);
    }
    s.save("dark-medium-2x");
}

/// A page shown smaller or bigger than the default: its size at the end of
/// the address pill (D-090), which a press puts back and the wheel steps.
#[test]
fn snapshot_zoom() {
    for (name, dark, scale, badge) in [
        ("zoom-out-light", false, 1.0, ZoomBadge { percent: 90, bigger: false }),
        ("zoom-in-dark-2x", true, 2.0, ZoomBadge { percent: 125, bigger: true }),
    ] {
        let mut s = scene(1100.0, 300.0, scale, dark, DockSize::Medium, false);
        s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
        s.shell.set_page(PageState { zoom: Some(badge), ..youtube_page() });
        s.settle();
        s.save(&format!("topbar-{name}"));
    }
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.shell.set_page(youtube_page());
    s.settle();
    let whole = s.shell.top.text_area();
    assert_eq!(s.shell.zoom_badge(), None, "nothing at the default size");
    s.shell.set_page(PageState { zoom: Some(ZoomBadge { percent: 80, bigger: false }), ..youtube_page() });
    s.settle();
    let badge = s.shell.zoom_badge().expect("the size shows");
    let field = s.shell.top.field_rect();
    assert!(badge.right() <= field.right() && badge.x > field.cx(), "at the pill's end: {badge:?} in {field:?}");
    assert!(s.shell.top.text_area().right() <= badge.x, "the address keeps clear of it");
    assert!(s.shell.top.text_area().w < whole.w);
    // A press puts the default back; the field is not focused by it.
    let (x, y) = (badge.cx(), badge.cy());
    s.shell.input(Input::Move { x, y }, &mut MemoryClipboard::default());
    s.shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut MemoryClipboard::default());
    s.shell.input(Input::Up { button: Button::Left }, &mut MemoryClipboard::default());
    assert_eq!(s.shell.take_actions(), vec![UiAction::ZoomReset]);
    assert!(!s.shell.address_focused());
    // The wheel: a step for each notch, up is bigger; a touchpad's small
    // moves add up first.
    s.shell.input(Input::Wheel { dx: 0.0, dy: 40.0 }, &mut MemoryClipboard::default());
    s.shell.input(Input::Wheel { dx: 0.0, dy: -40.0 }, &mut MemoryClipboard::default());
    for _ in 0..3 {
        s.shell.input(Input::Wheel { dx: 0.0, dy: -10.0 }, &mut MemoryClipboard::default());
    }
    assert_eq!(s.shell.take_actions(), vec![UiAction::ZoomStep(true), UiAction::ZoomStep(false)]);
    s.shell.input(Input::Wheel { dx: 0.0, dy: -10.0 }, &mut MemoryClipboard::default());
    assert_eq!(s.shell.take_actions(), vec![UiAction::ZoomStep(false)]);
    // While typing the size steps aside.
    s.shell.focus_address();
    s.settle();
    assert_eq!(s.shell.top.button_at(x, y), None);
    // The default again: it shrinks away. (The pointer leaves the pill
    // first, which swells under it since D-092.)
    s.shell.blur_address();
    s.shell.input(Input::Leave, &mut MemoryClipboard::default());
    s.shell.set_page(youtube_page());
    s.settle();
    assert_eq!(s.shell.zoom_badge(), None);
    assert!((s.shell.top.text_area().w - whole.w).abs() < 0.5);
}

/// A colour of the person's choosing tints the bars and the dock (D-081).
#[test]
fn snapshot_tinted() {
    for (name, colour) in [("pink", 0xD6457A), ("green", 0x2F9E6A), ("violet", 0x7B5CD6), ("amber", 0xD9922B)] {
        for dark in [false, true] {
            let mut s = scene(1100.0, 300.0, 1.0, dark, DockSize::Medium, false);
            s.shell.set_theme(Theme::made(dark, Some(Rgba::hex(colour)), true));
            assert_eq!(s.shell.theme().accent, Rgba::hex(colour));
            assert_ne!(s.shell.theme().bg_top, if dark { Theme::dark() } else { Theme::light() }.bg_top, "the bars take a shade of it");
            s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
            s.shell.set_page(youtube_page());
            s.settle();
            s.save(&format!("tinted-{}-{name}", if dark { "dark" } else { "light" }));
        }
    }
    // The system's accent alone leaves the grounds as they are.
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    s.shell.set_theme(Theme::made(false, Some(Rgba::hex(0x0067C0)), false));
    assert_eq!(s.shell.theme().bg_top, Theme::light().bg_top);
}

/// A theme from the Chrome Web Store (D-082): the toolbar's colour on the
/// top bar, the frame's on the dock, text that reads on each.
#[test]
fn snapshot_store_themes() {
    use skanpro_core::settings::StoreTheme;
    let themes = [
        ("night", "#0B1020", "#1C2541", "#E0E6FF", "#2E3A5C", ""),
        ("blue", "#1A73E8", "#E8F0FE", "", "", "#FFFFFF"),
        ("pink", "#F8BBD0", "#FCE4EC", "", "", ""),
        ("black-white", "#000000", "#FFFFFF", "", "", ""),
    ];
    for (name, frame, toolbar, text, field, frame_text) in themes {
        let store = StoreTheme {
            id: "a".repeat(32),
            name: name.into(),
            frame: frame.into(),
            frame_text: frame_text.into(),
            toolbar: toolbar.into(),
            toolbar_text: text.into(),
            omnibox: field.into(),
            ..Default::default()
        };
        let theme = Theme::from_store(&store, |dark| Some(if dark { Rgba::hex(0x4CC2FF) } else { Rgba::hex(0x0067C0) })).unwrap();
        let mut s = scene(1100.0, 300.0, 1.0, theme.dark, DockSize::Medium, false);
        s.shell.set_theme(theme);
        s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
        s.shell.set_page(youtube_page());
        s.settle();
        s.save(&format!("store-{name}"));
    }
}

/// The top bar on a page's own colour (D-092): no strip of its own, the
/// controls in glass pills, the caption buttons in a colour that reads on
/// the ground, and the address pill swelling under the pointer.
#[test]
fn snapshot_top_follows_page() {
    for (name, dark, header) in [
        ("white", false, Rgba::WHITE),
        ("youtube-dark", false, Rgba::hex(0x0F0F0F)),
        ("green-on-dark", true, Rgba::hex(0x1E6B52)),
    ] {
        let mut s = scene(1100.0, 300.0, 1.0, dark, DockSize::Medium, false);
        s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
        s.shell.set_page(PageState { band: Some(header), ..youtube_page() });
        s.settle();
        let body = if header == Rgba::hex(0x0F0F0F) || dark { Rgba::hex(0x121212) } else { Rgba::WHITE };
        s.save_over(&format!("topbar-band-{name}"), header, body);
        // The ground between the controls is the page's colour.
        s.shell.paint();
        let top = s.shell.top_pixels();
        let field = s.shell.top.field_rect();
        let gap = top.pixel((field.x - 12.0) as u32, 3).unwrap();
        assert_eq!((gap.red(), gap.green(), gap.blue()), (header.0, header.1, header.2), "{name}");
    }

    // Under the pointer the pill swells, and settles back after.
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.shell.set_page(PageState { band: Some(Rgba::WHITE), ..youtube_page() });
    s.settle();
    let rest = s.shell.top.field_rect();
    s.shell.input(Input::Move { x: rest.cx(), y: rest.cy() }, &mut MemoryClipboard::default());
    for _ in 0..4 {
        s.shell.tick(1.0 / 60.0);
    }
    s.save_over("topbar-swell-midway", Rgba::WHITE, Rgba::WHITE);
    s.settle();
    let swollen = s.shell.top.field_rect();
    assert!(swollen.w > rest.w + 10.0 && swollen.h > rest.h, "{swollen:?} vs {rest:?}");
    assert!((swollen.cx() - rest.cx()).abs() < 0.5, "it swells around its middle");
    s.save_over("topbar-swell", Rgba::WHITE, Rgba::WHITE);
    s.shell.input(Input::Leave, &mut MemoryClipboard::default());
    s.settle();
    assert!((s.shell.top.field_rect().w - rest.w).abs() < 0.5);

    // Pressed, it opens wide with a bounce: past the wide size for a moment.
    s.shell.focus_address();
    let mut widest = 0.0f32;
    for _ in 0..40 {
        s.shell.tick(1.0 / 60.0);
        widest = widest.max(s.shell.top.field_rect().w);
    }
    let wide = s.shell.top.field_rect().w;
    assert!(widest > wide + 2.0, "a bounce past {wide}: {widest}");
    s.save_over("topbar-focused-on-page", Rgba::WHITE, Rgba::WHITE);

    // A theme from the store keeps its own colour: the app gives no band.
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    s.shell.set_page(PageState { band: Some(Rgba::hex(0x0F0F0F)), ..youtube_page() });
    s.settle();
    s.shell.set_page(PageState { band: None, ..youtube_page() });
    s.settle();
    s.shell.paint();
    let field = s.shell.top.field_rect();
    let gap = s.shell.top_pixels().pixel((field.x - 12.0) as u32, 3).unwrap();
    let theme = s.shell.theme().bg_top;
    assert_eq!((gap.red(), gap.green(), gap.blue()), (theme.0, theme.1, theme.2), "back to the theme's ground");
}

#[test]
fn snapshot_hover_and_sizes() {
    for (name, size, compact) in [("small", DockSize::Small, false), ("large", DockSize::Large, false), ("compact", DockSize::Medium, true)] {
        let mut s = scene(1100.0, 300.0, 1.0, false, size, compact);
        s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
        s.shell.set_page(youtube_page());
        s.settle();
        // Rest the pointer on the fourth tab to show the swell.
        let r = s.shell.tab_rect(TabId(4)).unwrap();
        s.shell.input(Input::Move { x: r.cx(), y: r.cy() }, &mut MemoryClipboard::default());
        s.settle();
        s.save(&format!("light-{name}-hover"));
    }
}

#[test]
fn snapshot_many_tabs() {
    for (name, count) in [("tabs-24", 24u64), ("tabs-40", 40), ("tabs-90", 90)] {
        let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
        let tabs: Vec<TabView> = (1..=count).map(|i| tab(i, &format!("Trang số {i}"), &format!("https://site{}.vn/", i % 13))).collect();
        s.shell.set_tabs(&tabs, Some(TabId(count)));
        s.shell.set_page(PageState { url: "http://site1.vn/".into(), shield_on: false, ..PageState::default() });
        s.settle();
        s.save(name);
    }
}

/// The browser's own pages each have their own sign in the dock.
#[test]
fn snapshot_our_pages_tabs() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Large, false);
    let pages = [("Cài đặt", "settings"), ("Lịch sử", "history"), ("Tải xuống", "downloads"), ("Mật khẩu", "passwords"), ("Góp ý", "feedback")];
    let tabs: Vec<TabView> = pages.iter().enumerate().map(|(i, (label, page))| tab(i as u64 + 1, label, &format!("skanpro://localhost/{page}"))).collect();
    s.shell.set_tabs(&tabs, Some(TabId(5)));
    s.shell.set_page(PageState { url: "skanpro://localhost/feedback".into(), shield_on: true, ..PageState::default() });
    s.settle();
    s.save("our-pages");
}

#[test]
fn snapshot_typing_in_the_address_bar() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    let mut clip = MemoryClipboard::default();
    s.shell.set_tabs(&sample_tabs(), Some(TabId(5)));
    s.shell.set_page(PageState { url: "skanpro://localhost/newtab".into(), shield_on: true, ..PageState::default() });
    s.settle();
    s.save("newtab-resting");
    s.shell.focus_address();
    s.shell.input(Input::Text("yo".into()), &mut clip);
    assert_eq!(s.shell.take_actions(), vec![UiAction::Typed("yo".into()), UiAction::Query("yo".into())]);
    s.shell.offer_completion("youtube.com");
    s.settle();
    s.shell.tick(0.0);
    s.save("typing-completion");
    s.shell.input(Input::Key { key: EditKey::Enter, mods: Mods::default() }, &mut clip);
    assert_eq!(s.shell.take_actions(), vec![UiAction::Navigate("youtube.com".into())]);
    assert!(!s.shell.address_focused());
}

#[test]
fn clicks_reach_the_right_targets() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    let mut clip = MemoryClipboard::default();
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.shell.set_page(youtube_page());
    s.settle();
    let mut click = |shell: &mut Shell, x: f32, y: f32, button: Button| {
        shell.input(Input::Move { x, y }, &mut clip);
        shell.input(Input::Down { button, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button }, &mut clip);
        shell.take_actions()
    };
    // A tab tile activates on press. Coming onto it said so first, so that
    // its page can wake before the click (D-086), once per visit.
    let r = s.shell.tab_rect(TabId(4)).unwrap();
    assert_eq!(click(&mut s.shell, r.cx(), r.cy(), Button::Left), vec![UiAction::HoverTab(TabId(4)), UiAction::ActivateTab(TabId(4))]);
    // Middle click closes, right click asks for the tab menu.
    assert_eq!(click(&mut s.shell, r.cx(), r.cy(), Button::Middle), vec![UiAction::CloseTab(TabId(4))]);
    assert_eq!(click(&mut s.shell, r.cx(), r.cy(), Button::Right), vec![UiAction::TabMenu(TabId(4))]);
    // The active chip's close button.
    let chip = s.shell.tab_rect(TabId(2)).unwrap();
    assert_eq!(click(&mut s.shell, chip.right() - 16.0, chip.cy(), Button::Left), vec![UiAction::CloseTab(TabId(2))]);
    // Back is enabled, forward is not.
    assert_eq!(click(&mut s.shell, 24.0, 22.0, Button::Left), vec![UiAction::Back]);
    assert_eq!(click(&mut s.shell, 58.0, 22.0, Button::Left), vec![UiAction::DragWindow]);
    assert_eq!(click(&mut s.shell, 180.0, 22.0, Button::Left), vec![UiAction::DragWindow]);
    // Caption buttons and the regions Windows asks about.
    assert_eq!(click(&mut s.shell, 1100.0 - 20.0, 20.0, Button::Left), vec![UiAction::CloseWindow]);
    assert_eq!(s.shell.region_at(1100.0 - 70.0, 20.0), Region::Maximize);
    assert_eq!(s.shell.region_at(200.0, 20.0), Region::Caption);
    assert_eq!(s.shell.region_at(550.0, 20.0), Region::Client);
    assert_eq!(s.shell.region_at(550.0, 150.0), Region::Client);
    // A button that can be pressed is ours; one that cannot (forward, here)
    // moves the window like the bar around it.
    assert_eq!(s.shell.region_at(24.0, 22.0), Region::Client);
    assert_eq!(s.shell.region_at(58.0, 22.0), Region::Caption);
    // With the bars hidden (a video in fullscreen) nothing is caption.
    s.shell.set_hidden(true);
    assert_eq!(s.shell.region_at(200.0, 20.0), Region::Client);
    s.shell.set_hidden(false);
    // Clicking the address pill focuses it and asks for the keyboard.
    assert_eq!(click(&mut s.shell, 550.0, 22.0, Button::Left), vec![UiAction::FocusAddress]);
    assert!(s.shell.address_focused());
    assert_eq!(s.shell.cursor(), CursorKind::Text);
}

/// A tab's menu is asked for when the right button comes up over the same
/// tab, as menus are everywhere: not on the press, and not after the
/// pointer slid off the tab.
#[test]
fn a_tab_menu_is_asked_for_on_release() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    let mut clip = MemoryClipboard::default();
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.settle();
    let r = s.shell.tab_rect(TabId(4)).unwrap();
    s.shell.input(Input::Move { x: r.cx(), y: r.cy() }, &mut clip);
    s.shell.input(Input::Down { button: Button::Right, clicks: 1, shift: false }, &mut clip);
    assert_eq!(s.shell.take_actions(), vec![UiAction::HoverTab(TabId(4))]);
    s.shell.input(Input::Up { button: Button::Right }, &mut clip);
    assert_eq!(s.shell.take_actions(), vec![UiAction::TabMenu(TabId(4))]);
    // Pressed on the tab, let go above the dock: no menu.
    s.shell.input(Input::Move { x: r.cx(), y: r.cy() }, &mut clip);
    s.shell.input(Input::Down { button: Button::Right, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Move { x: r.cx(), y: r.y - 60.0 }, &mut clip);
    s.shell.input(Input::Up { button: Button::Right }, &mut clip);
    assert_eq!(s.shell.take_actions(), vec![]);
    // A right press does not switch tabs and does not drag one.
    s.shell.input(Input::Move { x: r.cx(), y: r.cy() }, &mut clip);
    s.shell.input(Input::Down { button: Button::Right, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Move { x: r.cx() + 80.0, y: r.cy() }, &mut clip);
    s.shell.input(Input::Up { button: Button::Right }, &mut clip);
    assert!(!s.shell.take_actions().iter().any(|a| matches!(a, UiAction::MoveTab(..) | UiAction::ActivateTab(_))));
}

/// Whoever wants to point at a tab from outside (the trace, a test) must
/// know when the tiles are where they will stay: not from the moment the
/// tabs change until the last tile has arrived, however long that takes.
#[test]
fn the_dock_says_when_its_tabs_have_come_to_rest() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    let mut tabs = sample_tabs();
    s.shell.set_tabs(&tabs, Some(TabId(2)));
    s.settle();
    assert!(s.shell.tabs_at_rest());
    let before = s.shell.tab_rect(TabId(2)).unwrap();

    // One more tab: the others make room, and that takes a while.
    tabs.push(tab(9, "One more", "https://example.com/more"));
    s.shell.set_tabs(&tabs, Some(TabId(9)));
    assert!(!s.shell.tabs_at_rest());
    s.shell.tick(1.0 / 60.0);
    s.shell.tick(1.0 / 60.0);
    assert!(!s.shell.tabs_at_rest());
    s.settle();
    assert!(s.shell.tabs_at_rest());
    assert_ne!(s.shell.tab_rect(TabId(2)).unwrap(), before);

    // A tab on its way out still takes up room until it is gone.
    tabs.pop();
    s.shell.set_tabs(&tabs, Some(TabId(2)));
    assert!(!s.shell.tabs_at_rest());
    s.settle();
    assert!(s.shell.tabs_at_rest());
    assert_eq!(s.shell.tab_rect(TabId(2)).unwrap(), before);

    // The pointer over the dock lifts tiles but moves none of them.
    s.shell.input(Input::Move { x: before.cx(), y: before.cy() }, &mut MemoryClipboard::default());
    s.shell.tick(1.0 / 60.0);
    s.shell.tick(1.0 / 60.0);
    assert!(s.shell.tabs_at_rest());
}

/// The dock floating over a page: only the pill is painted, everything
/// around it stays transparent so the page shows through.
#[test]
fn snapshot_floating_dock() {
    for (name, dark) in [("floating-light", false), ("floating-dark", true)] {
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: true,
            left_inset: 8.0,
            theme: Theme::made(dark, None, false),
            metrics: DockMetrics::new(DockSize::Medium, false),
            reduce_motion: false,
            placeholder: String::new(),
            floating_dock: true,
        });
        shell.resize(1100.0, 300.0, 1.0);
        shell.set_tabs(&sample_tabs(), Some(TabId(2)));
        shell.set_page(youtube_page());
        for _ in 0..120 {
            shell.tick(1.0 / 60.0);
        }
        assert_eq!(shell.page_bottom(), 0.0);
        shell.paint();
        let dock = shell.dock_pixels();
        // The corners of the strip are see-through, the pill's middle is not.
        assert_eq!(dock.pixel(0, 0).unwrap().alpha(), 0);
        assert_eq!(dock.pixel(dock.width() - 1, dock.height() - 1).unwrap().alpha(), 0);
        let mid = shell.tab_rect(TabId(2)).unwrap();
        assert!(dock.pixel(mid.cx() as u32, dock.height() / 2).unwrap().alpha() > 200);
        // Over a busy page, to look at.
        let (w, h) = (1100u32, 300u32);
        let mut out = Pixmap::new(w, h).unwrap();
        let stripes = |y: u32| if (y / 24).is_multiple_of(2) { Rgba::hex(0xD9E6F2) } else { Rgba::hex(0x3B4A5A) };
        for y in 0..h {
            out.fill_rect(tiny_skia::Rect::from_xywh(0.0, y as f32, w as f32, 1.0).unwrap(), &{
                let mut p = tiny_skia::Paint::default();
                p.set_color(stripes(y).skia());
                p
            }, Transform::identity(), None);
        }
        let paint = PixmapPaint::default();
        out.draw_pixmap(0, 0, shell.top_pixels().as_ref(), &paint, Transform::identity(), None);
        out.draw_pixmap(0, (h - dock.height()) as i32, dock.as_ref(), &paint, Transform::identity(), None);
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        out.save_png(dir.join(format!("{name}.png"))).unwrap();
    }
}

/// The address pill is small at rest and grows while the user types in it.
#[test]
fn the_address_pill_grows_while_typing() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    s.shell.set_page(youtube_page());
    s.settle();
    let rest = s.shell.top.field_rect();
    s.shell.focus_address();
    s.settle();
    let full = s.shell.top.field_rect();
    assert!(full.w > rest.w + 200.0, "{rest:?} -> {full:?}");
    assert!((full.cx() - rest.cx()).abs() < 40.0);
    s.save("address-focused");
    s.shell.blur_address();
    s.settle();
    assert_eq!(s.shell.top.field_rect(), rest);
}

/// Dragging the active tab folds its chip into a plain tile, and it opens
/// again when let go.
#[test]
fn a_dragged_chip_folds_into_a_tile() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    let mut clip = MemoryClipboard::default();
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.settle();
    let chip = s.shell.tab_rect(TabId(2)).unwrap();
    let tile = s.shell.tab_rect(TabId(4)).unwrap();
    assert!(chip.w > tile.w + 40.0);
    s.shell.input(Input::Move { x: chip.x + 10.0, y: chip.cy() }, &mut clip);
    s.shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Move { x: chip.x + 30.0, y: chip.cy() }, &mut clip);
    s.settle();
    let folded = s.shell.tab_rect(TabId(2)).unwrap();
    assert!((folded.w - tile.w).abs() < 1.0, "{folded:?} vs {tile:?}");
    // Carried to the right end, it becomes the last tab.
    s.shell.input(Input::Move { x: 1000.0, y: chip.cy() }, &mut clip);
    let actions = s.shell.take_actions();
    assert!(actions.iter().any(|a| matches!(a, UiAction::MoveTab(TabId(2), _))), "{actions:?}");
    s.shell.input(Input::Up { button: Button::Left }, &mut clip);
    s.settle();
    assert!(s.shell.tab_rect(TabId(2)).unwrap().w > tile.w + 40.0);
}

/// Up to three rows hang under the address bar while the user types; the
/// arrow keys walk them, Enter or a click picks one, and they go when the
/// address bar lets go. Only where the dock floats: the rows need a window
/// over the page like it.
#[test]
fn suggestions_under_the_address_bar() {
    let mut shell = Shell::new(ShellOptions {
        caption_buttons: true,
        left_inset: 8.0,
        theme: Theme::made(false, None, false),
        metrics: DockMetrics::new(DockSize::Medium, false),
        reduce_motion: false,
        placeholder: String::new(),
        floating_dock: true,
    });
    shell.resize(1100.0, 400.0, 1.0);
    let mut clip = MemoryClipboard::default();
    let rows = vec![
        SuggestRow { main: "YouTube".into(), detail: "youtube.com".into(), page: true },
        SuggestRow { main: "youtube lofi".into(), detail: "Tìm với Google".into(), page: false },
        SuggestRow { main: "youtube music".into(), detail: "Tìm với Google".into(), page: false },
    ];
    // Not while the address bar is not being typed in.
    shell.set_suggestions(rows.clone());
    assert!(shell.suggest_rect().is_none());
    shell.focus_address();
    shell.input(Input::Text("you".into()), &mut clip);
    assert_eq!(shell.take_actions(), vec![UiAction::Typed("you".into()), UiAction::Query("you".into())]);
    shell.set_suggestions(rows.clone());
    let r = shell.suggest_rect().unwrap();
    assert!(r.y < topbar::HEIGHT && r.bottom() > topbar::HEIGHT + 3.0 * suggestbox::ROW_H);
    // Backspace asks again, without a completion.
    shell.input(Input::Key { key: EditKey::Backspace, mods: Mods::default() }, &mut clip);
    assert_eq!(shell.take_actions(), vec![UiAction::Query("yo".into())]);
    shell.set_suggestions(rows.clone());
    // Down, down, up, Enter: the second row.
    for key in [EditKey::Down, EditKey::Down, EditKey::Down, EditKey::Up] {
        shell.input(Input::Key { key, mods: Mods::default() }, &mut clip);
    }
    shell.input(Input::Key { key: EditKey::Enter, mods: Mods::default() }, &mut clip);
    assert_eq!(shell.take_actions(), vec![UiAction::Pick(1)]);
    assert!(!shell.address_focused());
    assert!(shell.suggest_rect().is_none());
    // Gone, they keep no picture.
    shell.paint();
    assert!(shell.suggest_pixels().width() <= 2 && shell.suggest_pixels().height() <= 2);
    // A click on the third row.
    shell.focus_address();
    shell.set_suggestions(rows.clone());
    for _ in 0..60 {
        shell.tick(1.0 / 60.0);
    }
    let r = shell.suggest_rect().unwrap();
    let (x, y) = (r.cx(), r.y + suggestbox::MARGIN + 4.0 + 2.5 * suggestbox::ROW_H);
    shell.input(Input::Move { x, y }, &mut clip);
    shell.paint();
    assert!(shell.take_suggest_fresh());
    shell.suggest_pixels().save_png(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots/suggestions.png")).unwrap();
    shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
    assert_eq!(shell.take_actions(), vec![UiAction::Pick(2)]);
    // Without rows the arrows still go to the ends of the text.
    shell.focus_address();
    shell.input(Input::Key { key: EditKey::Up, mods: Mods::default() }, &mut clip);
    assert_eq!(shell.take_actions(), vec![]);
}

fn panel_switch(id: &str, name: &str, on: bool, on_words: &str, off_words: &str) -> ShieldSwitch {
    let hint = if id == "youtube_guard" { "Tự bỏ qua quảng cáo lọt qua bộ lọc." } else { "" };
    ShieldSwitch { id: id.into(), name: name.into(), on, hint: hint.into(), on_words: on_words.into(), off_words: off_words.into() }
}

fn panel_info(on: bool) -> ShieldInfo {
    let group = |id: &str, name: &str, on: bool| panel_switch(&format!("group:{id}"), name, on, "Các thứ đó bị chặn hoặc ẩn đi.", "Các thứ đó hiện như bình thường.");
    ShieldInfo {
        title: "SKANFkinAD".into(),
        site: Some("youtube.com".into()),
        blocked: if on { "Đã chặn: 133".into() } else { "Đang tắt".into() },
        total: "Đã chặn tổng cộng: 87.644".into(),
        on,
        state: if on { "Đang chặn trên trang này".into() } else { "Đã tắt trên trang này".into() },
        settings: "Cài đặt SKANFkinAD".into(),
        log: "Nhật ký lỗi".into(),
        switches: vec![
            panel_switch("enabled", "Chặn quảng cáo và trình theo dõi", true, "Quảng cáo, trình theo dõi và trang độc hại bị chặn trên mọi trang, trừ trang bạn đã tạm tắt. Nút khiên cho biết đã chặn bao nhiêu.", "Không chặn gì ở bất kỳ trang nào; trang có thể chậm hơn và nhiều quảng cáo hơn."),
            panel_switch("youtube_guard", "Bảo vệ thêm cho YouTube", true, "Khi một quảng cáo YouTube lọt qua bộ lọc, SKANFkinAD tắt tiếng nó, tua tới cuối, bấm Bỏ qua và lấy bộ lọc mới.", "Quảng cáo lọt qua bộ lọc sẽ phát như bình thường."),
        ],
        lists_title: "Bộ lọc".into(),
        lists: vec![
            group("ads", "Quảng cáo", true),
            group("privacy", "Trình theo dõi", true),
            group("malware", "Trang độc hại", true),
            group("vietnamese", "Trang tiếng Việt", true),
            group("youtube-cookies", "Câu hỏi cookie của YouTube", true),
            group("cookies", "Thông báo cookie", false),
            group("annoyances", "Phiền toái khác", false),
        ],
        refresh: Some(ShieldRefresh {
            name: "Cập nhật bộ lọc".into(),
            state: "Kiểm tra 12 phút trước".into(),
            button: "Cập nhật".into(),
            busy: false,
            hint: "SKANFkinAD tự lấy bộ lọc mới: bản sửa nhanh mỗi 6 giờ, phần lớn mỗi ngày, và ngay khi một quảng cáo YouTube lọt qua. Nút bên phải lấy ngay bây giờ.".into(),
        }),
        more: "Mở trong trang Cài đặt".into(),
        on_word: "Bật".into(),
        off_word: "Tắt".into(),
        log_switch: panel_switch("diagnostics", "Ghi lại các lỗi chặn", true, "Khi SKANFkinAD làm hỏng một trang hay không tải được bộ lọc, nó ghi lại ở đây để dễ sửa.", "Không ghi thêm gì; nhật ký cũ vẫn còn đến khi bạn xoá."),
        log_empty: "Chưa có lỗi nào.".into(),
        log_clear: "Xoá nhật ký".into(),
    }
}

/// SKANFkinAD's panel opens under the shield button with a bounce, its
/// switch and rows answer clicks, and a press anywhere else closes it.
#[test]
fn the_shield_panel() {
    for (name, dark) in [("panel-light", false), ("panel-dark", true)] {
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: true,
            left_inset: 8.0,
            theme: Theme::made(dark, None, false),
            metrics: DockMetrics::new(DockSize::Medium, false),
            reduce_motion: false,
            placeholder: String::new(),
            floating_dock: true,
        });
        shell.resize(1100.0, 500.0, 1.0);
        shell.set_page(youtube_page());
        let mut clip = MemoryClipboard::default();
        shell.open_panel(panel_info(true));
        assert!(shell.panel_open());
        let r = shell.panel_rect().unwrap();
        let button = shell.menu_anchor(true);
        assert!(r.y < topbar::HEIGHT && r.x < button.x && r.right() > button.right());
        // Still opening: it overshoots on the way.
        let mut biggest: f32 = 0.0;
        for _ in 0..90 {
            shell.tick(1.0 / 60.0);
            biggest = biggest.max(shell.panel.pop_value());
        }
        assert!(biggest > 1.0, "a bounce: {biggest}");
        shell.paint();
        assert!(shell.take_panel_fresh());
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        shell.panel_pixels().save_png(dir.join(format!("{name}.png"))).unwrap();
        // The switch.
        let parts = shell.panel_parts();
        let toggle = parts.iter().find(|(n, _)| n == "toggle").unwrap().1;
        shell.input(Input::Move { x: toggle.cx(), y: toggle.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::Panel(PanelPart::Toggle)]);
        shell.update_panel(panel_info(false));
        for _ in 0..60 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        shell.panel_pixels().save_png(dir.join(format!("{name}-off.png"))).unwrap();
        // The settings row.
        let settings = parts.iter().find(|(n, _)| n == "settings").unwrap().1;
        shell.input(Input::Move { x: settings.cx(), y: settings.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::Panel(PanelPart::Settings)]);
        // ... which opens the settings inside the panel, not a page.
        assert_eq!(shell.shield_view(), Some((PanelView::Settings, None)));
        let back = shell.panel_parts().into_iter().find(|(n, _)| n == "back").unwrap().1;
        shell.input(Input::Move { x: back.cx(), y: back.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::Panel(PanelPart::Back)]);
        assert_eq!(shell.shield_view(), Some((PanelView::Main, None)));
        // A press on the shield button closes it and does not open it again.
        shell.input(Input::Move { x: button.cx(), y: button.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![]);
        assert!(!shell.panel_open());
        // Closed, it keeps no picture.
        shell.paint();
        assert!(shell.panel_pixels().width() <= 2 && shell.panel_pixels().height() <= 2);
        // A press on a tab closes it and still switches.
        shell.set_tabs(&sample_tabs(), Some(TabId(2)));
        shell.open_panel(panel_info(true));
        for _ in 0..60 {
            shell.tick(1.0 / 60.0);
        }
        let t = shell.tab_rect(TabId(4)).unwrap();
        shell.input(Input::Move { x: t.cx(), y: t.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::HoverTab(TabId(4)), UiAction::ActivateTab(TabId(4))]);
        assert!(!shell.panel_open());
    }
}

/// Shell with a floating dock and SKANFkinAD's panel open, `height` tall.
fn panel_shell(dark: bool, height: f32) -> Shell {
    let mut shell = Shell::new(ShellOptions {
        caption_buttons: true,
        left_inset: 8.0,
        theme: Theme::made(dark, None, false),
        metrics: DockMetrics::new(DockSize::Medium, false),
        reduce_motion: false,
        placeholder: String::new(),
        floating_dock: true,
    });
    shell.resize(1100.0, height, 2.0);
    shell.set_page(youtube_page());
    shell.open_panel(panel_info(true));
    for _ in 0..60 {
        shell.tick(1.0 / 60.0);
    }
    shell
}

fn press(shell: &mut Shell, name: &str) {
    let mut clip = MemoryClipboard::default();
    let parts = shell.panel_parts();
    let r = parts.iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("no part {name} in {parts:?}")).1;
    shell.input(Input::Move { x: r.cx(), y: r.cy() }, &mut clip);
    shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
    shell.input(Input::Up { button: Button::Left }, &mut clip);
}

fn settle(shell: &mut Shell) {
    for _ in 0..90 {
        shell.tick(1.0 / 60.0);
    }
    shell.paint();
}

/// The panel's settings (D-102): every setting of SKANFkinAD with its
/// info dot, the lists, the refresh; the log with its switch; all without
/// leaving the panel. A short window scrolls the middle.
#[test]
fn the_shield_panel_settings() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, dark) in [("light", false), ("dark", true)] {
        let mut shell = panel_shell(dark, 900.0);
        press(&mut shell, "settings");
        assert_eq!(shell.take_actions(), vec![UiAction::Panel(PanelPart::Settings)]);
        settle(&mut shell);
        assert!(shell.take_panel_fresh());
        let px = shell.panel_pixels();
        assert_eq!(px.width(), ((shieldpanel::WIDE + 2.0 * shieldpanel::MARGIN) * 2.0).round() as u32, "the settings face is wider");
        px.save_png(dir.join(format!("panel-settings-{name}.png"))).unwrap();
        // Everything fits a tall window: each switch can be pressed.
        let parts = shell.panel_parts();
        for i in 0..9 {
            assert!(parts.iter().any(|(n, _)| *n == format!("switch({i})")), "switch {i} in {parts:?}");
            assert!(parts.iter().any(|(n, _)| *n == format!("info({i})")), "dot {i}");
        }
        assert!(!parts.iter().any(|(n, _)| n == "switch(9)"), "the log's switch is on the log's face");
        assert!(parts.iter().any(|(n, _)| n == "refresh") && parts.iter().any(|(n, _)| n == "more"));
        // A row turns its setting: the app is told which.
        press(&mut shell, "switch(7)");
        assert_eq!(shell.take_actions(), vec![UiAction::Panel(PanelPart::Switch(7))]);
        assert_eq!(shell.panel.info.switch_at(7).map(|s| s.id.as_str()), Some("group:cookies"));
        // Its dot says what on and off do, and does not turn it.
        let before = shell.panel_size();
        press(&mut shell, "info(1)");
        assert_eq!(shell.take_actions(), vec![UiAction::Panel(PanelPart::Info(1))]);
        assert_eq!(shell.shield_view(), Some((PanelView::Settings, Some(PanelPart::Info(1)))));
        assert!(shell.panel_size().1 > before.1, "the box makes room");
        settle(&mut shell);
        shell.panel_pixels().save_png(dir.join(format!("panel-settings-dot-{name}.png"))).unwrap();
        press(&mut shell, "info(1)");
        assert_eq!(shell.shield_view(), Some((PanelView::Settings, None)), "a second press closes it");
        let _ = shell.take_actions();
        // Back, then the log.
        press(&mut shell, "back");
        press(&mut shell, "log");
        assert_eq!(shell.take_actions(), vec![UiAction::Panel(PanelPart::Back), UiAction::Panel(PanelPart::Log)]);
        shell.set_panel_log(vec![
            ShieldLogLine { what: "Quảng cáo lọt qua trên YouTube (youtube.com)".into(), when: "5 phút trước".into() },
            ShieldLogLine { what: "Không cập nhật được bộ lọc".into(), when: "2 giờ trước".into() },
        ]);
        settle(&mut shell);
        let parts = shell.panel_parts();
        assert!(parts.iter().any(|(n, _)| n == "switch(9)") && parts.iter().any(|(n, _)| n == "clearlog"), "{parts:?}");
        shell.panel_pixels().save_png(dir.join(format!("panel-log-{name}.png"))).unwrap();
        shell.set_panel_log(Vec::new());
        settle(&mut shell);
        assert!(!shell.panel_parts().iter().any(|(n, _)| n == "clearlog"), "nothing to clear");
        shell.panel_pixels().save_png(dir.join(format!("panel-log-empty-{name}.png"))).unwrap();
    }
    // A short window: the panel stops above the dock and its middle scrolls.
    let mut shell = panel_shell(false, 560.0);
    press(&mut shell, "settings");
    settle(&mut shell);
    let r = shell.panel_rect().unwrap();
    assert!(r.bottom() - shieldpanel::MARGIN <= 560.0 - shell.dock_height(), "above the dock: {r:?}");
    let last = |shell: &Shell| shell.panel_parts().iter().any(|(n, _)| n == "refresh");
    assert!(!last(&shell), "the last row is out of sight");
    shell.panel_pixels().save_png(dir.join("panel-settings-short.png")).unwrap();
    let mut clip = MemoryClipboard::default();
    shell.input(Input::Move { x: r.cx(), y: r.cy() }, &mut clip);
    for _ in 0..20 {
        shell.input(Input::Wheel { dx: 0.0, dy: -60.0 }, &mut clip);
    }
    settle(&mut shell);
    assert!(last(&shell), "the wheel brings it in");
    shell.panel_pixels().save_png(dir.join("panel-settings-short-scrolled.png")).unwrap();
    // The panel opens on its first face again.
    shell.close_panel();
    shell.open_panel(panel_info(true));
    assert_eq!(shell.shield_view(), Some((PanelView::Main, None)));
}

fn downloads_info() -> DownloadsInfo {
    let row = |id: u64, name: &str, status: &str, state: RowState, fraction: Option<f32>| DownloadRow { id, name: name.into(), status: status.into(), state, fraction, can_pause: true };
    DownloadsInfo {
        title: "Tải xuống".into(),
        rows: vec![
            row(4, "SKANPro-ban-thu-4-windows.zip", "12,4 MB / 29,8 MB, còn 8 giây", RowState::Running, Some(0.42)),
            row(3, "Bao cao quy 3.pdf", "Đã tạm dừng, 1,1 MB / 4,0 MB", RowState::Paused, Some(0.27)),
            row(2, "anh-gia-dinh.jpg", "2,3 MB", RowState::Done, Some(1.0)),
            row(1, "setup.exe", "Lỗi mạng", RowState::Failed, None),
        ],
        empty: "Chưa tải gì".into(),
        open_folder: "Mở thư mục tải về".into(),
        show_all: "Tất cả tải xuống".into(),
        labels: ["Tạm dừng".into(), "Tiếp tục".into(), "Hủy".into(), "Thử lại".into(), "Hiện trong thư mục".into()],
    }
}

#[test]
fn the_downloads_button_and_panel() {
    for (name, dark) in [("downloads-light", false), ("downloads-dark", true)] {
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: true,
            left_inset: 8.0,
            theme: Theme::made(dark, None, false),
            metrics: DockMetrics::new(DockSize::Medium, false),
            reduce_motion: false,
            placeholder: String::new(),
            floating_dock: true,
        });
        shell.resize(1100.0, 560.0, 2.0);
        shell.set_page(youtube_page());
        let mut clip = MemoryClipboard::default();
        assert!(shell.downloads_button().is_none(), "no button before a download");
        assert!(!shell.open_downloads(downloads_info()), "nor a panel");
        let field_before = shell.top.field_rect();
        shell.set_downloads(DownloadBadge { shown: true, active: 2, fraction: Some(0.42) });
        let button = shell.downloads_button().unwrap();
        assert!(button.right() <= shell.menu_anchor(true).x, "left of the shield");
        assert!(shell.top.field_rect().right() < button.x, "the pill keeps clear of it");
        assert!(shell.top.field_rect().w <= field_before.w);
        for _ in 0..90 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        shell.top_pixels().save_png(dir.join(format!("{name}-bar.png"))).unwrap();
        // The button asks for the panel.
        shell.input(Input::Move { x: button.cx(), y: button.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::DownloadsButton]);
        assert!(shell.open_downloads(downloads_info()));
        assert!(shell.downloads_open() && !shell.shield_panel_open());
        let r = shell.panel_rect().unwrap();
        assert!(r.y < topbar::HEIGHT && r.x < button.x);
        for _ in 0..90 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        assert!(shell.take_panel_fresh());
        shell.panel_pixels().save_png(dir.join(format!("{name}-panel.png"))).unwrap();
        // Its parts do what they say.
        let parts = shell.panel_parts();
        for (part, want) in [("pause(4)", DownloadsPart::Pause(4)), ("showinfolder(2)", DownloadsPart::ShowInFolder(2)), ("open(2)", DownloadsPart::Open(2)), ("retry(1)", DownloadsPart::Retry(1)), ("showall", DownloadsPart::ShowAll)] {
            let rect = parts.iter().find(|(n, _)| n == part).unwrap_or_else(|| panic!("{part} in {parts:?}")).1;
            let (x, y) = if part.starts_with("open") { (rect.x + 30.0, rect.cy()) } else { (rect.cx(), rect.cy()) };
            shell.input(Input::Move { x, y }, &mut clip);
            shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
            shell.input(Input::Up { button: Button::Left }, &mut clip);
            assert_eq!(shell.take_actions(), vec![UiAction::Downloads(want)], "{part}");
        }
        // The shield panel takes its place, and the other way round.
        shell.open_panel(panel_info(true));
        assert!(shell.shield_panel_open() && !shell.downloads_open());
        assert!(shell.open_downloads(downloads_info()));
        assert!(!shell.shield_panel_open());
        // A press on its button closes it without opening it again.
        shell.input(Input::Move { x: button.cx(), y: button.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![]);
        assert!(!shell.panel_open());
        // All done: the tick, and the ring goes.
        shell.set_downloads(DownloadBadge { shown: true, active: 0, fraction: None });
        shell.download_done();
        for _ in 0..12 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        shell.top_pixels().save_png(dir.join(format!("{name}-done.png"))).unwrap();
    }
}

#[test]
fn the_update_button() {
    for (name, dark) in [("update-light", false), ("update-dark", true)] {
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: true,
            left_inset: 8.0,
            theme: Theme::made(dark, None, false),
            metrics: DockMetrics::new(DockSize::Medium, false),
            reduce_motion: false,
            placeholder: String::new(),
            floating_dock: true,
        });
        shell.resize(1100.0, 560.0, 2.0);
        shell.set_page(youtube_page());
        let mut clip = MemoryClipboard::default();
        assert!(shell.update_button().is_none(), "no button before an update is ready");
        shell.set_downloads(DownloadBadge { shown: true, active: 0, fraction: None });
        let downloads = shell.downloads_button().unwrap();
        let field_before = shell.top.field_rect();
        shell.set_update(Some("Cập nhật"));
        let button = shell.update_button().unwrap();
        assert!(button.right() < downloads.x, "left of the downloads button");
        assert!(button.w > 60.0 && button.w < 110.0, "as wide as its words: {}", button.w);
        assert!(shell.top.field_rect().right() < button.x, "the pill keeps clear of it");
        assert!(shell.top.field_rect().w <= field_before.w);
        for _ in 0..90 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        shell.top_pixels().save_png(dir.join(format!("{name}-bar.png"))).unwrap();
        // A press on it asks for the update.
        shell.input(Input::Move { x: button.cx(), y: button.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.tick(1.0 / 60.0);
        shell.paint();
        shell.top_pixels().save_png(dir.join(format!("{name}-pressed.png"))).unwrap();
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::Update]);
        // And it goes when there is nothing to update to.
        shell.set_update(None);
        assert!(shell.update_button().is_none());
        assert_eq!(shell.top.button_at(button.cx(), button.cy()), None);
    }
}

fn sample_icon(rgb: u32) -> Rc<Pixmap> {
    let mut icon = Pixmap::new(48, 48).unwrap();
    let mut paint = tiny_skia::Paint::default();
    paint.set_color(Rgba::hex(rgb).skia());
    paint.anti_alias = true;
    let circle = tiny_skia::PathBuilder::from_circle(24.0, 24.0, 20.0).unwrap();
    icon.fill_path(&circle, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
    Rc::new(icon)
}

fn extensions_list() -> ExtInfo {
    let row = |id: &str, name: &str, note: &str, icon: Option<Rc<Pixmap>>, on: bool| ExtRow { id: id.into(), name: name.into(), note: note.into(), icon, on };
    ExtInfo::List {
        title: "Tiện ích mở rộng".into(),
        rows: vec![
            row("eimadpbcbfnmbkopoojfekhnkhdbieeh", "Dark Reader", "", Some(sample_icon(0x2B2B2B)), true),
            row("nngceckbapebfimnlniiiahkandclblb", "Bitwarden Password Manager", "", Some(sample_icon(0x175DDC)), true),
            row("aapbdbdomjkkjkaonfhkkikfgjllcleb", "Google Dịch", "Đang tắt", None, false),
        ],
        empty: "Chưa có tiện ích nào".into(),
        manage: "Quản lý tiện ích".into(),
        store: "Tìm thêm".into(),
    }
}

fn extensions_ask() -> ExtInfo {
    ExtInfo::Ask {
        icon: Some(sample_icon(0x2B2B2B)),
        title: "Thêm “Dark Reader”?".into(),
        intro: "Tiện ích này sẽ có thể:".into(),
        lines: vec!["Đọc và thay đổi mọi thứ trên mọi trang web".into(), "Xem các thẻ của bạn đang mở trang nào".into()],
        note: "Vài phần của nó (mục chuột phải, bảng bên, phím tắt) có thể chưa chạy trong SKANPro.".into(),
        cancel: "Hủy".into(),
        confirm: "Thêm".into(),
    }
}

/// The puzzle button, the offer to add an extension on a store's page in
/// each of its states, and the panel's three faces (D-079).
#[test]
fn the_extensions_button_panel_and_pill() {
    for (name, dark) in [("extensions-light", false), ("extensions-dark", true)] {
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: true,
            left_inset: 8.0,
            theme: Theme::made(dark, None, false),
            metrics: DockMetrics::new(DockSize::Medium, false),
            reduce_motion: false,
            placeholder: String::new(),
            floating_dock: true,
        });
        shell.resize(1100.0, 560.0, 2.0);
        shell.set_page(PageState { url: "https://chromewebstore.google.com/detail/dark-reader/eimadpbcbfnmbkopoojfekhnkhdbieeh".into(), ..youtube_page() });
        let mut clip = MemoryClipboard::default();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        let mut press = |shell: &mut Shell, x: f32, y: f32| {
            shell.input(Input::Move { x, y }, &mut clip);
            shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
            shell.input(Input::Up { button: Button::Left }, &mut clip);
            shell.take_actions()
        };
        let settle = |shell: &mut Shell| {
            for _ in 0..90 {
                shell.tick(1.0 / 60.0);
            }
            shell.paint();
        };

        assert!(shell.extensions_button().is_none(), "no button where extensions do not run");
        assert!(!shell.open_extensions(extensions_list()), "nor a panel");
        let field_before = shell.top.field_rect();
        shell.set_extensions_button(true);
        let button = shell.extensions_button().unwrap();
        assert!(button.right() <= shell.menu_anchor(true).x, "left of the shield");
        assert!(shell.top.field_rect().right() < button.x, "the pill keeps clear of it");

        // The offer, on a store's page of an extension.
        shell.set_add_pill(Some(AddPill { label: "Thêm vào SKANPro".into(), state: PillState::Offer }));
        let pill = shell.add_pill_rect().unwrap();
        assert!(pill.right() < button.x, "left of the puzzle button");
        assert!(pill.w > 100.0 && pill.w < 180.0, "as wide as its words: {}", pill.w);
        assert!(shell.top.field_rect().right() < pill.x, "the address keeps clear of it");
        assert!(shell.top.field_rect().w <= field_before.w);
        settle(&mut shell);
        shell.top_pixels().save_png(dir.join(format!("{name}-offer.png"))).unwrap();
        assert_eq!(press(&mut shell, pill.cx(), pill.cy()), vec![UiAction::AddExtension]);
        let offer = Some(pill);

        // Fetching: a bar fills the pill. It stays ours: a press there does
        // not drag the window (and the app has nothing to do).
        shell.set_add_pill(Some(AddPill { label: "Đang tải…".into(), state: PillState::Busy(Some(0.45)) }));
        settle(&mut shell);
        shell.top_pixels().save_png(dir.join(format!("{name}-fetching.png"))).unwrap();
        let pill = shell.add_pill_rect().unwrap();
        assert_eq!(Some(pill), offer, "the pill keeps its width, so nothing beside it moves");
        assert_eq!(shell.region_at(pill.cx(), pill.cy()), Region::Client);
        assert_eq!(press(&mut shell, pill.cx(), pill.cy()), vec![UiAction::AddExtension]);
        shell.set_add_pill(Some(AddPill { label: "Đang tải…".into(), state: PillState::Busy(None) }));
        settle(&mut shell);
        shell.top_pixels().save_png(dir.join(format!("{name}-fetching-unknown.png"))).unwrap();

        // The question: what it may do, and yes or no.
        assert!(shell.open_extensions(extensions_ask()));
        settle(&mut shell);
        assert!(shell.take_panel_fresh());
        shell.panel_pixels().save_png(dir.join(format!("{name}-ask.png"))).unwrap();
        let parts = shell.panel_parts();
        let at = |part: &str| parts.iter().find(|(n, _)| n == part).unwrap_or_else(|| panic!("{part} in {parts:?}")).1;
        let (cancel, confirm) = (at("cancel"), at("confirm"));
        assert!(cancel.right() <= confirm.x, "yes on the right");
        assert_eq!(press(&mut shell, confirm.cx(), confirm.cy()), vec![UiAction::Extensions(ExtPart::Confirm)]);
        assert_eq!(press(&mut shell, cancel.cx(), cancel.cy()), vec![UiAction::Extensions(ExtPart::Cancel)]);

        // Added: a chip with a tick.
        shell.set_add_pill(Some(AddPill { label: "Đã thêm".into(), state: PillState::Done }));
        assert_eq!(shell.add_pill_rect(), offer);
        settle(&mut shell);
        shell.top_pixels().save_png(dir.join(format!("{name}-added.png"))).unwrap();

        // The list, from the puzzle button.
        shell.close_panel();
        assert_eq!(press(&mut shell, button.cx(), button.cy()), vec![UiAction::ExtensionsButton]);
        assert!(shell.open_extensions(extensions_list()));
        assert!(!shell.shield_panel_open() && !shell.downloads_open());
        let r = shell.panel_rect().unwrap();
        assert!(r.y < topbar::HEIGHT && r.x < button.x);
        settle(&mut shell);
        assert!(shell.take_panel_fresh());
        shell.panel_pixels().save_png(dir.join(format!("{name}-list.png"))).unwrap();
        let parts = shell.panel_parts();
        for (part, want) in [("row(0)", ExtPart::Row(0)), ("row(2)", ExtPart::Row(2)), ("manage", ExtPart::Manage), ("store", ExtPart::Store)] {
            let rect = parts.iter().find(|(n, _)| n == part).unwrap_or_else(|| panic!("{part} in {parts:?}")).1;
            assert_eq!(press(&mut shell, rect.cx(), rect.cy()), vec![UiAction::Extensions(want)], "{part}");
        }
        // The shield panel takes its place.
        shell.open_panel(panel_info(true));
        assert!(shell.shield_panel_open() && shell.extensions_open().is_none());

        // Could not be added, and why.
        assert!(shell.open_extensions(ExtInfo::Failed {
            title: "Chưa thêm được tiện ích".into(),
            why: "Cửa hàng không trả về tiện ích này. Có thể nó không có ở nước bạn, hoặc cửa hàng đang bận: thử lại sau.".into(),
            close: "Đóng".into(),
        }));
        settle(&mut shell);
        shell.panel_pixels().save_png(dir.join(format!("{name}-failed.png"))).unwrap();
        let close = shell.panel_parts().into_iter().find(|(n, _)| n == "close").unwrap().1;
        assert_eq!(press(&mut shell, close.cx(), close.cy()), vec![UiAction::Extensions(ExtPart::Close)]);
        shell.set_add_pill(Some(AddPill { label: "Thử lại".into(), state: PillState::Retry }));
        settle(&mut shell);
        shell.top_pixels().save_png(dir.join(format!("{name}-retry.png"))).unwrap();

        // No extensions yet.
        let ExtInfo::List { title, empty, manage, store, .. } = extensions_list() else { unreachable!() };
        assert!(shell.open_extensions(ExtInfo::List { title, rows: Vec::new(), empty, manage, store }));
        settle(&mut shell);
        shell.panel_pixels().save_png(dir.join(format!("{name}-empty.png"))).unwrap();

        // Off the store's page the offer goes, and the button with the
        // last extension.
        shell.set_add_pill(None);
        assert!(shell.add_pill_rect().is_none());
        shell.set_extensions_button(false);
        assert!(shell.extensions_button().is_none() && shell.extensions_open().is_none());
    }
}

/// SKANPro's own menus (D-089): a page's right-click menu on a picture,
/// light and dark, at rest with a row under the pointer, and a moment
/// after it opened, on its way out of the click.
#[test]
fn snapshot_menus() {
    use crate::icons::Icon;
    let item = |label: &str, keys: &str| MenuRow::Item { icon: None, label: label.into(), keys: keys.into(), enabled: true, more: false, checked: false };
    let rows = || {
        vec![
            item("Mở liên kết trong thẻ mới", ""),
            item("Mở liên kết trong cửa sổ ẩn danh", ""),
            MenuRow::Item { icon: Some(Icon::Search), label: "Tìm bằng hình ảnh với Google Lens".into(), keys: String::new(), enabled: true, more: false, checked: false },
            MenuRow::Rule,
            item("Sao chép địa chỉ liên kết", ""),
            MenuRow::Rule,
            item("Lưu ảnh thành...", ""),
            item("Sao chép ảnh", "Ctrl+C"),
            MenuRow::Item { icon: None, label: "Lặp lại".into(), keys: String::new(), enabled: true, more: false, checked: true },
            MenuRow::Item { icon: None, label: "Dán".into(), keys: "Ctrl+V".into(), enabled: false, more: false, checked: false },
            MenuRow::Item { icon: None, label: "Công cụ khác".into(), keys: String::new(), enabled: true, more: true, checked: false },
        ]
    };
    // A video's menu: its frame to Lens, the mini player, its file (D-120).
    let video = || {
        vec![
            MenuRow::Item { icon: Some(Icon::Search), label: "Tìm khung hình này với Google Lens".into(), keys: String::new(), enabled: true, more: false, checked: false },
            item("Video thu nhỏ", "Alt+P"),
            MenuRow::Item { icon: Some(Icon::Video), label: "Tải video".into(), keys: String::new(), enabled: true, more: false, checked: false },
            MenuRow::Rule,
            MenuRow::Item { icon: None, label: "Lặp lại".into(), keys: String::new(), enabled: true, more: false, checked: true },
            item("Hiện các nút điều khiển", ""),
            MenuRow::Rule,
            item("Lưu video thành...", ""),
        ]
    };
    for (name, dark, scale, rows) in [("menu-light", false, 1.0, rows()), ("menu-dark-hidpi", true, 1.5, rows()), ("menu-video-light", false, 1.0, video()), ("menu-video-dark", true, 1.0, video())] {
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: true,
            left_inset: 8.0,
            theme: Theme::made(dark, None, false),
            metrics: DockMetrics::new(DockSize::Medium, false),
            reduce_motion: false,
            placeholder: String::new(),
            floating_dock: true,
        });
        shell.resize(900.0, 560.0, scale);
        shell.set_tabs(&sample_tabs(), Some(TabId(2)));
        shell.set_page(youtube_page());
        shell.open_menu(rows, MenuAnchor::Point { x: 320.0, y: 150.0 }, None);
        let picture = |shell: &mut Shell, file: &str| {
            shell.paint();
            let (w, h) = ((900.0 * scale) as u32, (560.0 * scale) as u32);
            let mut out = Pixmap::new(w, h).unwrap();
            let stripes = |y: u32| if (y / (30.0 * scale) as u32).is_multiple_of(2) { Rgba::hex(0xE4ECF4) } else { Rgba::hex(0x52606E) };
            for y in 0..h {
                let mut p = tiny_skia::Paint::default();
                p.set_color(stripes(y).skia());
                out.fill_rect(tiny_skia::Rect::from_xywh(0.0, y as f32, w as f32, 1.0).unwrap(), &p, Transform::identity(), None);
            }
            let paint = PixmapPaint::default();
            out.draw_pixmap(0, 0, shell.top_pixels().as_ref(), &paint, Transform::identity(), None);
            let dock = shell.dock_pixels();
            out.draw_pixmap(0, (h - dock.height()) as i32, dock.as_ref(), &paint, Transform::identity(), None);
            let r = shell.panel_rect().unwrap();
            out.draw_pixmap((r.x * scale).round() as i32, (r.y * scale).round() as i32, shell.panel_pixels().as_ref(), &paint, Transform::identity(), None);
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
            std::fs::create_dir_all(&dir).unwrap();
            out.save_png(dir.join(format!("{file}.png"))).unwrap();
        };
        // A moment after the click: still growing out of it.
        for _ in 0..4 {
            shell.tick(1.0 / 60.0);
        }
        picture(&mut shell, &format!("{name}-opening"));
        for _ in 0..120 {
            shell.tick(1.0 / 60.0);
        }
        // The pointer on the third row (Lens; the video's file).
        let (_, lens) = shell.panel_parts().into_iter().find(|(part, _)| part == "row2").unwrap();
        shell.input(Input::Move { x: lens.cx(), y: lens.cy() }, &mut MemoryClipboard::default());
        for _ in 0..60 {
            shell.tick(1.0 / 60.0);
        }
        picture(&mut shell, name);
        assert!(shell.menu_open());
    }
}

fn video_rows() -> Vec<VideoRow> {
    let row = |label: &str, badge: &str, detail: &str, best: bool, sound: bool| VideoRow { label: label.into(), badge: badge.into(), detail: detail.into(), best, sound };
    vec![
        row("2160p60", "4K", "60 hình/giây · HDR · AV1 · khoảng 1,8 GB", true, false),
        row("1440p60", "2K", "60 hình/giây · VP9 · khoảng 920 MB", false, false),
        row("1080p", "Full HD", "30 hình/giây · H.264 · khoảng 410 MB", false, false),
        row("720p", "HD", "30 hình/giây · H.264 · khoảng 190 MB", false, false),
        row("480p", "", "H.264 · khoảng 85 MB", false, false),
        row("Chỉ tiếng", "", "AAC · khoảng 9,6 MB", false, true),
    ]
}

fn video_info(state: VideoState) -> VideoInfo {
    VideoInfo {
        title: "Tải video".into(),
        subtitle: "Hà Nội về đêm - thước phim 4K từ trên cao".into(),
        state,
        looking: "Đang tìm video trên trang…".into(),
        best_mark: "Gốc".into(),
    }
}

#[test]
fn the_video_button_and_its_panel() {
    for (name, dark) in [("video-light", false), ("video-dark", true)] {
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: true,
            left_inset: 8.0,
            theme: Theme::made(dark, None, false),
            metrics: DockMetrics::new(DockSize::Medium, false),
            reduce_motion: false,
            placeholder: String::new(),
            floating_dock: true,
        });
        shell.resize(1100.0, 640.0, 2.0);
        shell.set_page(youtube_page());
        let mut clip = MemoryClipboard::default();
        assert!(shell.video_button().is_none(), "no button on a page without a video");
        assert!(!shell.open_video(video_info(VideoState::Looking)), "nor a panel");
        shell.set_downloads(DownloadBadge { shown: true, active: 0, fraction: None });
        shell.set_video_button(true);
        let button = shell.video_button().unwrap();
        let downloads = shell.downloads_button().unwrap();
        assert!(button.right() <= downloads.x, "left of the downloads button");
        assert!(shell.top.field_rect().right() < button.x, "the pill keeps clear of it");
        for _ in 0..90 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        shell.top_pixels().save_png(dir.join(format!("{name}-bar.png"))).unwrap();
        // The button asks for the panel, which looks first.
        shell.input(Input::Move { x: button.cx(), y: button.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::VideoButton]);
        assert!(shell.open_video(video_info(VideoState::Looking)));
        assert!(shell.video_open() && !shell.downloads_open());
        for _ in 0..40 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        shell.panel_pixels().save_png(dir.join(format!("{name}-looking.png"))).unwrap();
        // What was found comes in, row after row.
        shell.update_video(video_info(VideoState::Offers(video_rows())));
        for _ in 0..8 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        shell.panel_pixels().save_png(dir.join(format!("{name}-coming.png"))).unwrap();
        for _ in 0..90 {
            shell.tick(1.0 / 60.0);
        }
        let parts = shell.panel_parts();
        assert_eq!(parts.len(), 6, "{parts:?}");
        let third = parts.iter().find(|(n, _)| n == "pick(2)").unwrap().1;
        shell.input(Input::Move { x: third.cx(), y: third.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        for _ in 0..20 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        shell.panel_pixels().save_png(dir.join(format!("{name}-offers.png"))).unwrap();
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::Video(VideoPart::Pick(2))]);
        // Why nothing can be downloaded.
        shell.update_video(video_info(VideoState::Message {
            why: VideoWhy::Protected,
            headline: "Video này được bảo vệ".into(),
            detail: "Trang khoá video bằng DRM hoặc mã hoá. SKANPro không phá khoá, nên không tải được.".into(),
        }));
        for _ in 0..30 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        shell.panel_pixels().save_png(dir.join(format!("{name}-protected.png"))).unwrap();
        assert!(shell.panel_parts().is_empty());
        // Another panel takes its place; the button going takes the panel.
        shell.open_downloads(downloads_info());
        assert!(!shell.video_open());
        assert!(shell.open_video(video_info(VideoState::Looking)));
        shell.set_video_button(false);
        assert!(!shell.video_open() && shell.video_button().is_none());
    }
}

/// A round icon of one colour, as a site's might be.
fn dot_icon(colour: u32) -> Rc<Pixmap> {
    let mut icon = Pixmap::new(32, 32).unwrap();
    let mut paint = tiny_skia::Paint::default();
    paint.set_color(Rgba::hex(colour).skia());
    paint.anti_alias = true;
    let circle = tiny_skia::PathBuilder::from_circle(16.0, 16.0, 14.0).unwrap();
    icon.fill_path(&circle, &paint, tiny_skia::FillRule::Winding, Transform::identity(), None);
    Rc::new(icon)
}

fn sample_pins(n: usize) -> Vec<PinView> {
    let named = [
        ("VnExpress", "https://vnexpress.net/", Some(0xA0_1F_3A)),
        ("Gmail", "https://mail.google.com/", Some(0xEA_43_35)),
        ("Thời tiết", "https://nchmf.gov.vn/", None),
        ("GitHub", "https://github.com/", Some(0x24_29_2F)),
        ("Zing MP3", "https://zingmp3.vn/", None),
    ];
    (0..n)
        .map(|i| {
            let (title, url, icon) = named[i % named.len()];
            PinView { title: if i < named.len() { title.to_string() } else { format!("{title} {i}") }, url: format!("{url}{i}"), icon: icon.map(dot_icon) }
        })
        .collect()
}

/// The pinned shortcuts (D-093, D-161): out at rest, up against the
/// address pill, the newest nearest it; with the setting off, out of sight
/// until the pointer comes to the bar.
#[test]
fn snapshot_pins() {
    for (name, dark, scale) in [("light", false, 1.0), ("dark-2x", true, 2.0)] {
        let mut s = scene(1100.0, 300.0, scale, dark, DockSize::Medium, false);
        s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
        s.shell.set_page(youtube_page());
        s.shell.set_pins(sample_pins(5));
        s.settle();
        assert!(s.shell.pins_out(), "at rest they are out");
        s.save(&format!("topbar-pins-rest-{name}"));
        // Over a pin: it lights up, and the address pill says where it goes.
        let first = s.shell.pin_rect(ShelfHit::Pin(1)).unwrap();
        s.shell.input(Input::Move { x: first.cx(), y: first.cy() }, &mut MemoryClipboard::default());
        s.settle();
        s.save(&format!("topbar-pins-hover-{name}"));
        // The address pill pressed: it opens wide and pushes them aside.
        s.shell.focus_address();
        s.settle();
        assert!(s.shell.pins_out(), "they stay while the address is typed in");
        s.save(&format!("topbar-pins-typing-{name}"));
        s.shell.blur_address();
        // Put out of sight (Ctrl+Shift+B): out when the pointer comes.
        s.shell.set_pins_always(false);
        s.shell.input(Input::Leave, &mut MemoryClipboard::default());
        s.settle();
        s.settle();
        assert!(!s.shell.pins_out());
        let close = s.shell.top.rect_of(TopButton::Minimize);
        s.shell.input(Input::Move { x: close.x - 40.0, y: 19.0 }, &mut MemoryClipboard::default());
        s.settle();
        assert!(s.shell.pins_out());
        s.save(&format!("topbar-pins-out-{name}"));
    }
    // More than fit: the oldest behind a last chip; a narrow window.
    let mut s = scene(760.0, 300.0, 1.0, false, DockSize::Medium, false);
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.shell.set_page(youtube_page());
    s.shell.set_pins(sample_pins(12));
    s.settle();
    assert!(s.shell.pins_out());
    assert!(s.shell.pin_rect(ShelfHit::More).is_some());
    let hidden = s.shell.pins_hidden();
    assert!(!hidden.is_empty());
    assert_eq!(hidden.iter().max(), hidden.first(), "the one nearest the bar first");
    assert!(s.shell.pin_rect(ShelfHit::Pin(11)).is_some(), "the newest shows");
    assert!(s.shell.pin_rect(ShelfHit::Pin(0)).is_none(), "the oldest waits behind »");
    s.save("topbar-pins-more");
}

/// The owner, 2026-12-09: pressing the address bar made the pins vanish.
/// It still opens wide, and pushes them out of its way from the inside out:
/// the newest stay, the oldest fold behind ». Let go, they come back.
#[test]
fn the_address_bar_pushes_the_pins_aside_and_keeps_the_newest() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    let mut clip = MemoryClipboard::default();
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.shell.set_page(youtube_page());
    s.shell.set_pins(sample_pins(6));
    s.settle();
    let reload = s.shell.top.rect_of(TopButton::Reload);
    let rest: Vec<Option<RectF>> = (0..6).map(|i| s.shell.pin_rect(ShelfHit::Pin(i))).collect();
    assert!(rest.iter().all(Option::is_some), "all six fit at rest: {rest:?}");
    // Inside out: the newest right against the address pill.
    let field = s.shell.top.field_rect();
    let newest = rest[5].unwrap();
    assert!(newest.right() < field.x && field.x - newest.right() < 24.0, "{newest:?} against {field:?}");
    assert!((0..5).all(|i| rest[i].unwrap().x < rest[i + 1].unwrap().x), "older ones further out");
    assert!(rest[0].unwrap().x > reload.right());
    // Pressed: wide, the pins pushed aside, never under it.
    let (x, y) = (field.cx(), field.cy());
    s.shell.input(Input::Move { x, y }, &mut clip);
    s.shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Up { button: Button::Left }, &mut clip);
    assert!(s.shell.address_focused());
    for _ in 0..40 {
        s.shell.tick(1.0 / 60.0);
        let field = s.shell.top.field_rect();
        for i in 0..6 {
            if let Some(r) = s.shell.pin_rect(ShelfHit::Pin(i)) {
                assert!(r.right() < field.x, "pin {i} at {r:?} under the address at {field:?}");
                assert!(r.x > reload.right(), "pin {i} at {r:?} over the buttons");
            }
        }
    }
    s.settle();
    assert!(s.shell.pins_out());
    let field = s.shell.top.field_rect();
    let wide: Vec<Option<RectF>> = (0..6).map(|i| s.shell.pin_rect(ShelfHit::Pin(i))).collect();
    assert!(wide[5].is_some(), "the newest stays");
    assert!(wide[5].unwrap().right() < field.x && field.x - wide[5].unwrap().right() < 24.0);
    if wide.iter().any(Option::is_none) {
        assert!(s.shell.pin_rect(ShelfHit::More).is_some(), "the rest behind »");
        let hidden = s.shell.pins_hidden();
        assert!(hidden.iter().all(|&i| wide[i].is_none()));
        assert_eq!(hidden.iter().copied().min(), Some(0), "the oldest fold first");
    }
    s.save("topbar-pins-pushed");
    // A press on a pin while typing: the address lets go, the pin opens.
    let r = wide[5].unwrap();
    s.shell.input(Input::Move { x: r.cx(), y: r.cy() }, &mut clip);
    s.shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Up { button: Button::Left }, &mut clip);
    assert!(!s.shell.address_focused());
    let said = s.shell.take_actions();
    assert!(said.contains(&UiAction::PinOpen { index: 5, middle: false }), "{said:?}");
    s.settle();
    let back: Vec<Option<RectF>> = (0..6).map(|i| s.shell.pin_rect(ShelfHit::Pin(i))).collect();
    assert_eq!(back, rest, "back where they were");
}

#[test]
fn pins_come_out_for_the_pointer_and_open_what_they_pin() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    let mut clip = MemoryClipboard::default();
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.shell.set_page(youtube_page());
    s.shell.set_pins(sample_pins(3));
    s.shell.set_pins_always(false);
    s.settle();
    assert!(!s.shell.pins_out());
    assert_eq!(s.shell.pin_rect(ShelfHit::Pin(0)), None, "nothing to press while they are away");
    // A pointer that only passes through the bar does not call them.
    let empty = s.shell.top.rect_of(TopButton::Minimize).x - 40.0;
    s.shell.input(Input::Move { x: empty, y: 19.0 }, &mut clip);
    s.shell.tick(0.05);
    assert!(!s.shell.pins_out());
    s.settle();
    assert!(s.shell.pins_out());
    // Between the navigation buttons and the address pill, the newest
    // nearest the address (D-161).
    let reload = s.shell.top.rect_of(TopButton::Reload);
    let field = s.shell.top.field_rect();
    let pins: Vec<RectF> = (0..3).map(|i| s.shell.pin_rect(ShelfHit::Pin(i)).unwrap()).collect();
    assert!(pins[0].x > reload.right() && pins[2].right() < field.x, "{pins:?} between {reload:?} and {field:?}");
    assert!(pins[0].x < pins[1].x && pins[1].x < pins[2].x);
    // A press opens it; the middle button in a new tab; the right one, its
    // menu.
    let (x, y) = (pins[1].cx(), pins[1].cy());
    s.shell.input(Input::Move { x, y }, &mut clip);
    s.shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Up { button: Button::Left }, &mut clip);
    assert_eq!(s.shell.take_actions(), vec![UiAction::PinOpen { index: 1, middle: false }]);
    s.shell.input(Input::Down { button: Button::Middle, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Up { button: Button::Middle }, &mut clip);
    assert_eq!(s.shell.take_actions(), vec![UiAction::PinOpen { index: 1, middle: true }]);
    s.shell.input(Input::Down { button: Button::Right, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Up { button: Button::Right }, &mut clip);
    assert_eq!(s.shell.take_actions(), vec![UiAction::PinMenu { index: 1, x, y }]);
    // Let go elsewhere: nothing.
    s.shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Move { x: x + 200.0, y: 150.0 }, &mut clip);
    s.shell.input(Input::Up { button: Button::Left }, &mut clip);
    assert!(s.shell.take_actions().iter().all(|a| !matches!(a, UiAction::PinOpen { .. })));
    // The pointer leaves the bar: a moment later they go back.
    s.shell.input(Input::Leave, &mut clip);
    s.shell.tick(0.1);
    assert!(s.shell.pins_out(), "not at once");
    s.settle();
    assert!(!s.shell.pins_out());
    // A pin made with Ctrl+D shows them a moment, without the pointer.
    s.shell.set_pins(sample_pins(4));
    s.shell.pins_changed_by_hand();
    s.shell.tick(1.0 / 60.0);
    for _ in 0..30 {
        s.shell.tick(1.0 / 60.0);
    }
    assert!(s.shell.pins_out());
    s.settle();
    s.settle();
    assert!(!s.shell.pins_out(), "and they go back by themselves");
}

/// The pin is a star (D-160), on every page that can be pinned, without
/// the pointer on the address pill, and it stays in the pill while that is
/// pressed and wide, until something else is typed there.
#[test]
fn the_pin_in_the_address_bar_pins_the_page() {
    let mut s = scene(1100.0, 300.0, 1.0, false, DockSize::Medium, false);
    let mut clip = MemoryClipboard::default();
    s.shell.set_tabs(&sample_tabs(), Some(TabId(2)));
    s.shell.set_page(youtube_page());
    s.settle();
    assert!(s.shell.top.enabled(TopButton::Pin), "there without the pointer");
    let pin = s.shell.top.rect_of(TopButton::Pin);
    assert!(pin.right() <= s.shell.top.field_rect().right() + 0.5 && pin.x > s.shell.top.field_rect().cx(), "at the pill's end: {pin:?}");
    assert!(s.shell.top.text_area().right() <= pin.x, "the address keeps clear of it");
    s.save("topbar-pin-button");
    s.shell.input(Input::Move { x: pin.cx(), y: pin.cy() }, &mut clip);
    s.shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
    s.shell.input(Input::Up { button: Button::Left }, &mut clip);
    assert_eq!(s.shell.take_actions(), vec![UiAction::PinToggle]);
    assert!(!s.shell.address_focused(), "the press does not take the keyboard");
    // A pinned page has its star filled, the pointer away or not.
    s.shell.set_page(PageState { pinned: true, ..youtube_page() });
    s.shell.input(Input::Leave, &mut clip);
    s.settle();
    s.save("topbar-pinned");
    assert!(s.shell.top.enabled(TopButton::Pin), "a pinned page shows its star");
    // The address pill pressed: wide, the star still at its end.
    s.shell.focus_address();
    s.settle();
    assert!(s.shell.top.enabled(TopButton::Pin), "it stays in the wide pill");
    let pin = s.shell.top.rect_of(TopButton::Pin);
    let wide = s.shell.top.field_rect();
    assert!(pin.right() <= wide.right() + 0.5 && pin.x > wide.cx(), "at the wide pill's end: {pin:?} in {wide:?}");
    assert!(s.shell.top.text_area().right() <= pin.x, "what is typed keeps clear of it");
    s.save("topbar-pin-focused");
    // Something else typed: it goes (it speaks of the page, not of that).
    s.shell.input(Input::Text("vnexpress".into()), &mut clip);
    s.settle();
    assert!(!s.shell.top.enabled(TopButton::Pin));
    s.shell.blur_address();
    s.settle();
    assert!(s.shell.top.enabled(TopButton::Pin), "back with the page's address");
    // A page that cannot be pinned (an incognito window, our own pages):
    // no star.
    s.shell.set_page(PageState { can_pin: false, ..youtube_page() });
    let field = s.shell.top.field_rect();
    s.shell.input(Input::Move { x: field.cx(), y: field.cy() }, &mut clip);
    s.settle();
    assert!(!s.shell.top.enabled(TopButton::Pin));
}

/// Saved passwords (D-110): the accounts hang under the sign-in field, go
/// above it when the page has no room below, follow it, and a press on one
/// asks for it to be filled in; the bubble after a sign-in has its three
/// answers. A press that slides off does nothing.
#[test]
fn saved_passwords_under_a_field_and_the_save_bubble() {
    for (name, dark) in [("passwords-light", false), ("passwords-dark", true)] {
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: true,
            left_inset: 8.0,
            theme: Theme::made(dark, None, false),
            metrics: DockMetrics::new(DockSize::Medium, false),
            reduce_motion: false,
            placeholder: String::new(),
            floating_dock: true,
        });
        shell.resize(1100.0, 640.0, 2.0);
        let mut clip = MemoryClipboard::default();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
        std::fs::create_dir_all(&dir).unwrap();
        let settle = |shell: &mut Shell| {
            for _ in 0..90 {
                shell.tick(1.0 / 60.0);
            }
            shell.paint();
        };
        let rows = vec![
            KeyRow { id: 7, user: "an.nguyen@example.com".into(), detail: "••••••••••".into(), letter: "M".into(), tint: "accounts.google.com".into() },
            KeyRow { id: 9, user: "duy.le".into(), detail: "••••••••".into(), letter: "D".into(), tint: "github.com".into() },
            KeyRow { id: 11, user: "Không có tên".into(), detail: "id.vn.example".into(), letter: "•".into(), tint: "id.vn.example".into() },
        ];
        let pick = KeyView::Pick { rows: rows.clone(), manage: "Quản lý mật khẩu".into() };
        let field = RectF::new(400.0, 220.0, 300.0, 40.0);
        assert!(shell.keys_rect().is_none());
        shell.show_keys(pick.clone(), field);
        // Put up by a page's word, between two frames: it asks for more.
        shell.paint();
        assert!(shell.settling() && !shell.needs_paint(), "opening, it asks for frames");
        settle(&mut shell);
        assert!(!shell.settling(), "at rest, none");
        assert!(shell.take_keys_fresh());
        let r = shell.keys_rect().unwrap();
        assert_eq!(r.x + keybox::MARGIN, field.x, "lined up with the field");
        assert!(r.y + keybox::MARGIN > field.bottom(), "under it");
        shell.keys_pixels().save_png(dir.join(format!("{name}-pick.png"))).unwrap();

        // Press the second account, slide off, let go: nothing.
        let second = |shell: &Shell| {
            let r = shell.keys_rect().unwrap();
            (r.x + r.w / 2.0, r.y + keybox::MARGIN + 6.0 + 1.5 * 46.0)
        };
        let (x, y) = second(&shell);
        shell.input(Input::Move { x, y }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        assert!(shell.keys_pressed());
        for _ in 0..5 {
            shell.tick(1.0 / 60.0);
        }
        shell.paint();
        shell.keys_pixels().save_png(dir.join(format!("{name}-pressed.png"))).unwrap();
        shell.input(Input::Move { x: 20.0, y: 600.0 }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![]);
        // Press and let go on it: that account.
        shell.input(Input::Move { x, y }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::Keys(KeyPart::Row(9))]);

        // A field near the bottom: the list goes above it.
        let low = RectF::new(400.0, 520.0, 300.0, 40.0);
        shell.move_keys(low);
        let r = shell.keys_rect().unwrap();
        assert!(r.bottom() - keybox::MARGIN < low.y, "above the field");
        // Scrolled out of the page's view: gone with it.
        shell.move_keys(RectF::new(400.0, -200.0, 300.0, 40.0));
        assert!(shell.keys_rect().is_none());
        shell.hide_keys();
        settle(&mut shell);
        assert!(shell.keys_pixels().width() <= 2, "closed, it keeps no picture");

        // After a sign-in: save it?
        shell.show_keys(
            KeyView::Save {
                title: "Lưu mật khẩu cho github.com?".into(),
                user: "duy.le".into(),
                dots: "••••••••••".into(),
                save: "Lưu".into(),
                later: "Để sau".into(),
                never: "Không bao giờ".into(),
            },
            RectF::new(0.0, 0.0, 0.0, 0.0),
        );
        settle(&mut shell);
        let r = shell.keys_rect().unwrap();
        assert!(r.right() - keybox::MARGIN <= 1100.0 && r.right() - keybox::MARGIN > 1050.0, "at the right");
        assert!(r.y + keybox::MARGIN >= topbar::HEIGHT, "under the top bar");
        shell.keys_pixels().save_png(dir.join(format!("{name}-save.png"))).unwrap();
        let parts = shell.keys_parts();
        let names: Vec<&str> = parts.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["save", "later", "never"]);
        let save = parts[0].1;
        shell.input(Input::Move { x: save.cx(), y: save.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::Keys(KeyPart::Save)]);
        // In fullscreen nothing of it shows.
        shell.set_hidden(true);
        assert!(shell.keys_rect().is_none());
    }
}

fn history_info(query: &str) -> HistoryInfo {
    let row = |title: &str, site: &str, time: &str, icon: Option<Rc<Pixmap>>| HistoryRow {
        title: title.into(),
        site: site.into(),
        time: time.into(),
        icon,
        letter: site.chars().next().unwrap_or('?').to_uppercase().collect(),
    };
    let mut days = vec![
        HistoryDay {
            label: "Hôm nay".into(),
            rows: vec![
                row("Sơn Tùng M-TP | Chúng Ta Của Tương Lai | Official MV - YouTube", "youtube.com", "23:41", Some(sample_icon(0xFF0033))),
                row("VnExpress - Báo tiếng Việt nhiều người xem nhất", "vnexpress.net", "22:15", None),
                row("skan4life/skanpro: SKANPro, a fast, light, no-AI web browser", "github.com", "21:03", Some(sample_icon(0x24292F))),
            ],
        },
        HistoryDay {
            label: "Hôm qua".into(),
            rows: vec![
                row("Tỷ giá ngoại tệ hôm nay", "vietcombank.com.vn", "18:20", None),
                row("Google", "google.com", "09:12", Some(sample_icon(0x4285F4))),
            ],
        },
        HistoryDay {
            label: "Thứ Hai".into(),
            rows: (0..12).map(|i| row(&format!("Trang đọc số {i}"), "dantri.com.vn", "08:00", None)).collect(),
        },
    ];
    if !query.is_empty() {
        days.retain(|d| d.label == "Hôm nay");
        days[0].rows.truncate(1);
    }
    HistoryInfo {
        title: "Lịch sử".into(),
        placeholder: "Tìm trong lịch sử".into(),
        empty: "Các trang bạn vào sẽ hiện ở đây.".into(),
        show_all: "Mở trang Lịch sử".into(),
        days,
    }
}

/// The history panel (D-170): under the menu button, its box with the
/// keyboard, pages by day with their icons; typing asks for matches, the
/// arrows walk, Enter opens; rows open here or (middle button) behind;
/// a press anywhere else or Escape puts it away and hands the keyboard back.
#[test]
fn the_history_panel() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, dark) in [("history-light", false), ("history-dark", true)] {
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: true,
            left_inset: 8.0,
            theme: Theme::made(dark, None, false),
            metrics: DockMetrics::new(DockSize::Medium, false),
            reduce_motion: false,
            placeholder: String::new(),
            floating_dock: true,
        });
        shell.resize(1100.0, 720.0, 2.0);
        shell.set_page(youtube_page());
        let mut clip = MemoryClipboard::default();
        assert!(shell.open_history(history_info("")));
        assert!(shell.history_open() && shell.typing() && shell.panel_has_keyboard());
        let menu = shell.top.rect_of(TopButton::Menu);
        let r = shell.panel_rect().unwrap();
        assert!(r.right() >= menu.right() && r.x < menu.x, "under the menu button, right edges in line");
        settle(&mut shell);
        shell.panel_pixels().save_png(dir.join(format!("{name}.png"))).unwrap();
        // Hovering a page shows its x.
        let parts = shell.panel_parts();
        let row1 = parts.iter().find(|(n, _)| n == "row1").unwrap().1;
        shell.input(Input::Move { x: row1.x + 60.0, y: row1.cy() }, &mut clip);
        settle(&mut shell);
        shell.panel_pixels().save_png(dir.join(format!("{name}-hover.png"))).unwrap();
        // Typing goes to the box and asks for matches.
        shell.input(Input::Text("sơn".into()), &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::HistoryQuery("sơn".into())]);
        shell.update_history(history_info("sơn"));
        assert_eq!(shell.history_query(), Some("sơn"));
        settle(&mut shell);
        shell.panel_pixels().save_png(dir.join(format!("{name}-search.png"))).unwrap();
        shell.input(Input::Key { key: EditKey::Enter, mods: Mods::default() }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::History { part: HistoryPart::Row(0), middle: false }]);
        // The x in the box empties it.
        press(&mut shell, "clear");
        assert_eq!(shell.take_actions(), vec![UiAction::HistoryQuery(String::new())]);
        shell.update_history(history_info(""));
        // A press on a row opens it; the middle button, behind.
        press(&mut shell, "row2");
        assert_eq!(shell.take_actions(), vec![UiAction::History { part: HistoryPart::Row(2), middle: false }]);
        let row = shell.panel_parts().into_iter().find(|(n, _)| n == "row0").unwrap().1;
        shell.input(Input::Move { x: row.x + 60.0, y: row.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Middle, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Middle }, &mut clip);
        assert_eq!(shell.take_actions(), vec![UiAction::History { part: HistoryPart::Row(0), middle: true }]);
        press(&mut shell, "remove1");
        assert_eq!(shell.take_actions(), vec![UiAction::History { part: HistoryPart::Remove(1), middle: false }]);
        press(&mut shell, "showall");
        assert_eq!(shell.take_actions(), vec![UiAction::History { part: HistoryPart::ShowAll, middle: false }]);
        // The wheel scrolls the list (it is longer than the panel).
        let before = shell.panel_parts().into_iter().find(|(n, _)| n == "row0").map(|(_, r)| r.y);
        let p = shell.panel_rect().unwrap();
        shell.input(Input::Move { x: p.cx(), y: p.y + p.h - 120.0 }, &mut clip);
        shell.input(Input::Wheel { dx: 0.0, dy: -160.0 }, &mut clip);
        let after = shell.panel_parts().into_iter().find(|(n, _)| n == "row0").map(|(_, r)| r.y);
        assert_ne!(before, after, "the rows moved up");
        settle(&mut shell);
        shell.panel_pixels().save_png(dir.join(format!("{name}-scrolled.png"))).unwrap();
        // Escape with an empty box puts it away, the keyboard back to the page.
        shell.input(Input::Key { key: EditKey::Escape, mods: Mods::default() }, &mut clip);
        assert!(!shell.panel_open());
        assert_eq!(shell.take_actions(), vec![UiAction::FocusPage]);
        // A press beside it (the dock) puts it away too.
        assert!(shell.open_history(history_info("")));
        let (w, h) = (shell.width, shell.height);
        shell.input(Input::Move { x: w / 2.0, y: h - 20.0 }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert!(!shell.panel_open());
        assert!(shell.take_actions().contains(&UiAction::FocusPage));
        // A press on the menu button only closes it.
        assert!(shell.open_history(history_info("")));
        shell.input(Input::Move { x: menu.cx(), y: menu.cy() }, &mut clip);
        shell.input(Input::Down { button: Button::Left, clicks: 1, shift: false }, &mut clip);
        shell.input(Input::Up { button: Button::Left }, &mut clip);
        assert!(!shell.panel_open());
        assert!(!shell.take_actions().contains(&UiAction::MainMenu));
    }
}

/// Ctrl+J opens the downloads panel (D-171): Escape puts it away once the
/// app has given it the keyboard, and a long list scrolls.
#[test]
fn the_downloads_panel_by_key_scrolls_and_escape_closes_it() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/snapshots");
    std::fs::create_dir_all(&dir).unwrap();
    let mut shell = panel_shell(true, 720.0);
    shell.close_panel();
    let mut clip = MemoryClipboard::default();
    shell.set_downloads(DownloadBadge { shown: true, active: 0, fraction: None });
    let mut info = downloads_info();
    for id in 5..30 {
        info.rows.push(DownloadRow { id, name: format!("anh-{id}.jpg"), status: "1,2 MB".into(), state: RowState::Done, fraction: Some(1.0), can_pause: false });
    }
    assert!(shell.open_downloads(info));
    shell.panel_takes_keyboard();
    let p = shell.panel_rect().unwrap();
    shell.input(Input::Move { x: p.cx(), y: p.y + 120.0 }, &mut clip);
    shell.input(Input::Wheel { dx: 0.0, dy: -120.0 }, &mut clip);
    settle(&mut shell);
    shell.panel_pixels().save_png(dir.join("downloads-scrolled.png")).unwrap();
    shell.input(Input::Key { key: EditKey::Escape, mods: Mods::default() }, &mut clip);
    assert!(!shell.panel_open());
    assert_eq!(shell.take_actions(), vec![UiAction::FocusPage]);
}
