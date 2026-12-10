//! The SKANPro shell: everything the browser draws itself (top bar and tab
//! dock), with its own input handling and animation. It knows nothing about
//! windows or webviews: the app feeds it input and state, and gets back
//! pixels and `UiAction`s. That is what lets the whole shell be rendered and
//! tested without opening a window.

pub mod canvas;
pub mod dockbar;
pub mod downloadspanel;
pub mod extpanel;
pub mod field;
pub mod historypanel;
pub mod icons;
pub mod keybox;
pub mod menu;
pub mod shelf;
pub mod shieldpanel;
pub mod suggestbox;
pub mod text;
pub mod theme;
pub mod topbar;
pub mod videopanel;

pub use canvas::RectF;
pub use dockbar::TabView;
pub use downloadspanel::{DownloadRow, DownloadsInfo, DownloadsPart, RowState};
pub use extpanel::{ExtInfo, ExtPart, ExtRow};
pub use historypanel::{HistoryDay, HistoryInfo, HistoryPart, HistoryRow};
pub use keybox::{KeyPart, KeyRow, KeyView};
pub use menu::{MenuAnchor, MenuRow};
pub use shelf::{PinView, ShelfHit};
pub use shieldpanel::{PanelPart, PanelView, ShieldInfo, ShieldLogLine, ShieldRefresh, ShieldSwitch};
pub use topbar::{AddPill, DownloadBadge, PillState};
pub use suggestbox::SuggestRow;
pub use text::MoreFonts;
pub use theme::{Rgba, Theme};
pub use videopanel::{VideoInfo, VideoPart, VideoRow, VideoState, VideoWhy};
pub use tiny_skia::Pixmap;

use canvas::Canvas;
use dockbar::Dock;
use downloadspanel::DownloadsPanel;
use extpanel::ExtPanel;
use field::FieldEvent;
use historypanel::{HistoryAsk, HistoryPanel};
use keybox::KeyBox;
use menu::{MenuKey, PopMenu};
use shieldpanel::ShieldPanel;
use suggestbox::SuggestBox;
use skanpro_core::dock::DockMetrics;
use skanpro_core::{omnibox, TabId};
use std::rc::Rc;
use text::TextEngine;
use topbar::{TopBar, TopButton};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    /// The platform's shortcut key: Ctrl on Windows, Command on macOS.
    pub primary: bool,
    /// The platform's "by word" key: Ctrl on Windows, Option on macOS.
    pub word: bool,
}

/// Keys the text field understands. The app maps real keys to these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditKey {
    Left,
    Right,
    Home,
    End,
    Backspace,
    Delete,
    Enter,
    Escape,
    /// Arrow keys: through the suggestions, or to the ends of the text.
    Up,
    Down,
    SelectAll,
    Copy,
    Cut,
    Paste,
}

/// Input, in logical pixels relative to the window's client area.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Move { x: f32, y: f32 },
    Leave,
    Down { button: Button, clicks: u8, shift: bool },
    Up { button: Button },
    Wheel { dx: f32, dy: f32 },
    Key { key: EditKey, mods: Mods },
    Text(String),
    /// IME composition in progress; empty when it ends.
    Preedit(String),
}

pub trait Clipboard {
    fn get(&mut self) -> Option<String>;
    fn set(&mut self, text: &str);
}

/// A clipboard that lives in memory (tests, and platforms without one).
#[derive(Default)]
pub struct MemoryClipboard(pub String);

impl Clipboard for MemoryClipboard {
    fn get(&mut self) -> Option<String> {
        Some(self.0.clone())
    }
    fn set(&mut self, text: &str) {
        self.0 = text.to_string();
    }
}

/// What the top bar shows about the active page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageState {
    pub url: String,
    pub loading: bool,
    pub can_back: bool,
    pub can_forward: bool,
    /// Requests Shield blocked on this page.
    pub blocked: u32,
    /// Shield is on for this page (not disabled, not paused for the site).
    pub shield_on: bool,
    /// The page is shown at a size other than the default (D-090).
    pub zoom: Option<ZoomBadge>,
    /// The colour at the top of the page, which the top bar's ground takes
    /// (D-092). None: the page gave none, or the ground keeps the theme's.
    pub band: Option<Rgba>,
    /// The page is pinned to the top bar (D-093).
    pub pinned: bool,
    /// The page can be pinned: a web page, not in an incognito window.
    pub can_pin: bool,
}

/// A page's size while it is not the default one (D-090).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZoomBadge {
    pub percent: u32,
    /// Bigger than the default (the glass shows a plus), or smaller.
    pub bigger: bool,
}

/// Something the user asked for through the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum UiAction {
    /// Enter pressed in the address bar, with the text as typed.
    Navigate(String),
    /// The user typed in the address bar; the app may offer a completion.
    Typed(String),
    /// What is in the address bar changed (typed, deleted, pasted): the
    /// suggestions under it are for this text now.
    Query(String),
    /// A suggestion under the address bar was picked (by its number).
    Pick(usize),
    /// A part of SKANFkinAD's panel was pressed.
    Panel(PanelPart),
    /// The downloads button was pressed.
    DownloadsButton,
    /// The update button was pressed: put the newer version in place and
    /// start again (D-078).
    Update,
    /// A part of the downloads panel was pressed.
    Downloads(DownloadsPart),
    /// The extensions button (the puzzle piece) was pressed (D-079).
    ExtensionsButton,
    /// "Add to SKANPro" was pressed, on an extension's page in a store.
    AddExtension,
    /// A part of the extensions panel was pressed.
    Extensions(ExtPart),
    /// A part of the saved-passwords box was pressed: an account to fill
    /// in, or an answer to "save this password?" (D-110).
    Keys(KeyPart),
    /// The video button was pressed (D-120).
    VideoButton,
    /// A quality in the video panel was pressed.
    Video(VideoPart),
    /// A part of the history panel was pressed (D-170); `middle`: with the
    /// middle button, which opens a page in a new tab behind.
    History { part: HistoryPart, middle: bool },
    /// The history panel's search box holds this now: the pages that
    /// match, please.
    HistoryQuery(String),
    Back,
    Forward,
    Reload,
    Stop,
    ActivateTab(TabId),
    /// The pointer came onto the tile of a tab out of sight: a click may
    /// follow, so its page can be woken now (D-086).
    HoverTab(TabId),
    CloseTab(TabId),
    NewTab,
    MoveTab(TabId, usize),
    /// A tab was picked up off the dock, or put down (D-162): for the trace.
    DockDrag(DockDrag),
    TabMenu(TabId),
    ShieldMenu,
    MainMenu,
    Minimize,
    ToggleMaximize,
    CloseWindow,
    DragWindow,
    /// A row of the open menu was chosen (by its number); the menu is gone.
    MenuPick(usize),
    /// The address bar took focus: the app must take the keyboard from the page.
    FocusAddress,
    /// The address bar let go: give the keyboard back to the page.
    FocusPage,
    /// The pointer came onto the handle of the tucked-away dock, or pressed
    /// it: the dock should come up for a look (D-070).
    DockPeek,
    /// The page's size in the address bar was pressed: the default size
    /// again (D-090).
    ZoomReset,
    /// The wheel turned over the page's size in the address bar: a step
    /// bigger or smaller.
    ZoomStep(bool),
    /// The pin button in the address pill: pin the page, or take its pin
    /// away (D-093).
    PinToggle,
    /// A pinned shortcut was pressed: its page in the tab in front, or, with
    /// the middle button, in a new tab behind it.
    PinOpen { index: usize, middle: bool },
    /// A pinned shortcut was right-clicked, at this point.
    PinMenu { index: usize, x: f32, y: f32 },
    /// The last chip, for the pins that do not fit: a menu of them, its
    /// corner here.
    PinsMore { x: f32, y: f32 },
}

/// A tab's tile being dragged in the dock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockDrag {
    Start(TabId),
    Drop(TabId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorKind {
    Default,
    Text,
}

/// What a point of the window is, for the Windows non-client hit test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    Client,
    /// Empty top bar: drags the window.
    Caption,
    /// Our maximize button (Windows shows the snap layouts flyout over it).
    Maximize,
}

/// The top bar as the Windows non-client hit test needs it: plain numbers
/// it can keep, because that test can arrive while the shell itself is busy.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrameMap {
    /// Height of the band that moves the window when it is dragged.
    pub height: f32,
    /// The parts of that band that are ours: buttons and the address pill.
    pub client: Vec<RectF>,
    pub maximize: Option<RectF>,
}

impl FrameMap {
    pub fn region_at(&self, x: f32, y: f32) -> Region {
        if y < 0.0 || y >= self.height {
            Region::Client
        } else if self.maximize.is_some_and(|r| r.contains(x, y)) {
            Region::Maximize
        } else if self.client.iter().any(|r| r.contains(x, y)) {
            Region::Client
        } else {
            Region::Caption
        }
    }
}

pub struct ShellOptions {
    pub caption_buttons: bool,
    pub left_inset: f32,
    /// The colours: light or dark with an accent (`Theme::made`), or a
    /// theme from the Chrome Web Store (`Theme::from_store`).
    pub theme: Theme,
    pub metrics: DockMetrics,
    pub reduce_motion: bool,
    pub placeholder: String,
    /// The dock floats over the page (in a window of its own) instead of
    /// standing in a strip under it. Suggestions under the address bar
    /// need the same kind of window, so they come with it.
    pub floating_dock: bool,
}

/// The panels that share the window over the page: one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Shield,
    Downloads,
    Extensions,
    Video,
    /// The history panel (D-170), under the main menu's button.
    History,
    /// One of SKANPro's menus (D-089).
    Menu,
}

/// The top bar button a menu hangs under: a press on it while the menu is
/// open only closes the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuButton {
    Main,
    Shield,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Band {
    Top,
    Dock,
    Suggest,
    Panel,
    Keys,
    Page,
}

pub struct Shell {
    theme: Theme,
    engine: TextEngine,
    top: TopBar,
    dock: Dock,
    width: f32,
    height: f32,
    scale: f32,
    top_px: Pixmap,
    dock_px: Pixmap,
    suggest: SuggestBox,
    suggest_px: Pixmap,
    /// The suggestions were painted again since the app last showed them.
    suggest_fresh: bool,
    suggest_dirty: bool,
    panel: ShieldPanel,
    /// The downloads panel: in the same window as SKANFkinAD's, never
    /// open at the same time.
    dl_panel: DownloadsPanel,
    video_panel: videopanel::VideoPanel,
    /// The extensions panel, the same.
    ext_panel: ExtPanel,
    /// The history panel, the same (D-170).
    hist_panel: HistoryPanel,
    /// The button a row of the history panel was pressed with.
    hist_button: Option<Button>,
    /// The open panel has the keyboard (it was opened by a key, or it has
    /// a box to type in): when a press elsewhere or Escape closes it, the
    /// keyboard goes back to the page.
    panel_keys: bool,
    /// The open menu, the same (D-089).
    menu: PopMenu,
    menu_button: Option<MenuButton>,
    panel_px: Pixmap,
    panel_fresh: bool,
    panel_dirty: bool,
    /// Saved passwords: the accounts under a sign-in field, or the bubble
    /// that offers to save one (D-110). A window of its own, over the page.
    keys: KeyBox,
    /// Where the list hangs from: the sign-in field, in window coordinates.
    keys_anchor: RectF,
    keys_px: Pixmap,
    keys_fresh: bool,
    keys_dirty: bool,
    reduce_motion: bool,
    top_dirty: bool,
    dock_dirty: bool,
    pointer: (f32, f32),
    actions: Vec<UiAction>,
    /// Both bands collapsed (a page is in fullscreen).
    hidden: bool,
    /// Something was still animating at the last tick.
    moving: bool,
    /// The wheel's turn over the page's size, until it makes a notch.
    zoom_wheel: f32,
    /// The button a pinned shortcut was pressed with.
    pin_button: Option<Button>,
}

/// One notch of a mouse wheel, as the app reports it (logical pixels).
const WHEEL_NOTCH: f32 = 40.0;

fn pixmap(width: f32, height: f32, scale: f32) -> Pixmap {
    Pixmap::new(((width * scale).round() as u32).max(1), ((height * scale).round() as u32).max(1)).expect("non-zero size")
}

impl Shell {
    pub fn new(o: ShellOptions) -> Self {
        let mut top = TopBar::new(o.caption_buttons, o.left_inset);
        top.placeholder = o.placeholder;
        top.set_band(o.theme.bg_top, true);
        let mut dock = Dock::new(o.metrics);
        dock.reduce_motion = o.reduce_motion;
        dock.floating = o.floating_dock;
        Self {
            theme: o.theme,
            engine: TextEngine::new(),
            top,
            dock,
            width: 1.0,
            height: 1.0,
            scale: 1.0,
            top_px: pixmap(1.0, 1.0, 1.0),
            dock_px: pixmap(1.0, 1.0, 1.0),
            suggest: SuggestBox::default(),
            suggest_px: pixmap(1.0, 1.0, 1.0),
            suggest_fresh: false,
            suggest_dirty: false,
            panel: ShieldPanel::default(),
            dl_panel: DownloadsPanel::default(),
            video_panel: videopanel::VideoPanel::default(),
            ext_panel: ExtPanel::default(),
            hist_panel: HistoryPanel::default(),
            hist_button: None,
            panel_keys: false,
            menu: PopMenu::default(),
            menu_button: None,
            panel_px: pixmap(1.0, 1.0, 1.0),
            panel_fresh: false,
            panel_dirty: false,
            keys: KeyBox::default(),
            keys_anchor: RectF::new(0.0, 0.0, 0.0, 0.0),
            keys_px: pixmap(1.0, 1.0, 1.0),
            keys_fresh: false,
            keys_dirty: false,
            reduce_motion: o.reduce_motion,
            top_dirty: true,
            dock_dirty: true,
            pointer: (-1.0, -1.0),
            actions: Vec::new(),
            hidden: false,
            moving: false,
            zoom_wheel: 0.0,
            pin_button: None,
        }
    }

    /// The window's client size in logical pixels and its scale factor.
    pub fn resize(&mut self, width: f32, height: f32, scale: f32) {
        self.width = width;
        self.height = height;
        self.scale = scale;
        self.top.layout(width);
        self.dock.resize(width, &mut self.engine, scale);
        self.top_px = pixmap(width, topbar::HEIGHT, scale);
        self.dock_px = pixmap(width, self.dock.height(), scale);
        self.suggest_px = self.suggest_picture();
        self.panel.set_room(self.panel_room());
        self.hist_panel.set_room(self.panel_room());
        self.dl_panel.set_room(self.panel_room());
        self.panel_px = if self.panel_open() {
            let (w, h) = self.panel_size();
            pixmap(w, h, scale)
        } else {
            pixmap(1.0, 1.0, 1.0)
        };
        self.keys_px = self.keys_picture();
        self.dirty();
    }

    fn dirty(&mut self) {
        self.top_dirty = true;
        self.dock_dirty = true;
        // (A pending repaint stays: for a panel that just closed, it is
        // what lets its picture go.)
        self.suggest_dirty |= !self.suggest.rows.is_empty();
        self.panel_dirty |= self.panel_open();
        self.keys_dirty |= self.keys.open();
    }

    /// The fonts for emoji and for scripts the UI font lacks have been
    /// found: what was drawn without them is drawn again, and laid out
    /// again, since a title may have another width now.
    pub fn add_fonts(&mut self, more: MoreFonts) {
        self.engine.add_fonts(more);
        self.dock.resize(self.width, &mut self.engine, self.scale);
        self.dirty();
    }

    /// Height of the top bar in logical pixels (0 while hidden).
    pub fn top_height(&self) -> f32 {
        if self.hidden { 0.0 } else { topbar::HEIGHT }
    }

    /// Height of the dock strip in logical pixels (0 while hidden).
    pub fn dock_height(&self) -> f32 {
        if self.hidden { 0.0 } else { self.dock.height() }
    }

    /// How much of the window's bottom the page must leave free: the dock's
    /// strip, unless the dock floats over the page.
    pub fn page_bottom(&self) -> f32 {
        if self.dock.floating { 0.0 } else { self.dock_height() }
    }

    pub fn dock_floats(&self) -> bool {
        self.dock.floating
    }

    /// Tuck the floating dock away below the window's edge (it leaves a
    /// handle), or bring it back (D-070).
    pub fn set_dock_tucked(&mut self, on: bool) {
        if self.dock.tucked() != (on && self.dock.floating) {
            self.dock.set_tucked(on);
            self.dock_dirty = true;
        }
    }

    pub fn dock_tucked(&self) -> bool {
        self.dock.tucked()
    }

    /// A button is held down on the dock: it does not tuck away now (D-162).
    pub fn dock_held(&self) -> bool {
        self.dock.held().is_some()
    }

    /// The button held down on a part of the shell (the dock, a button of
    /// the top bar, a pin) whose release is still to come. The app asks the
    /// system whether it really still is down (D-162): a release that went
    /// to another window must not leave a tab stuck to the pointer.
    pub fn held_button(&self) -> Option<Button> {
        self.dock.held().or(self.top.pressed.map(|_| Button::Left)).or(self.pin_button)
    }

    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.dirty();
    }

    /// New colours: another mode, accent, or theme.
    pub fn set_theme(&mut self, theme: Theme) {
        if theme != self.theme {
            self.theme = theme;
            // The ground changes with everything else, at once.
            self.top.set_band(self.top.page.band.unwrap_or(self.theme.bg_top), true);
            self.dirty();
        }
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn set_dock_metrics(&mut self, metrics: DockMetrics) {
        self.dock.set_metrics(metrics, &mut self.engine, self.scale);
        self.dock_px = pixmap(self.width, self.dock.height(), self.scale);
        self.dirty();
    }

    pub fn set_reduce_motion(&mut self, on: bool) {
        self.dock.reduce_motion = on;
        self.reduce_motion = on;
    }

    /// Open a menu (D-089) at `anchor`, in the window over the page where
    /// the panels go. `button`: the top bar button it hangs under.
    pub fn open_menu(&mut self, rows: Vec<MenuRow>, anchor: MenuAnchor, button: Option<MenuButton>) {
        self.panel.close();
        self.dl_panel.close();
        self.ext_panel.close();
        self.video_panel.close();
        self.hist_panel.close();
        self.menu.open(rows, anchor, (self.width, self.height), &mut self.engine, self.scale, self.reduce_motion);
        self.menu_button = button;
        let (w, h) = self.menu.size();
        self.panel_px = pixmap(w, h, self.scale);
        self.panel_dirty = true;
    }

    /// A menu is open (D-089).
    pub fn menu_open(&self) -> bool {
        self.menu.open
    }

    /// Open SKANFkinAD's panel under the shield button (only where the
    /// dock floats: the panel needs a window over the page like it).
    pub fn open_panel(&mut self, info: ShieldInfo) {
        if !self.dock.floating {
            return;
        }
        self.blur_address();
        self.menu.close();
        self.dl_panel.close();
        self.ext_panel.close();
        self.video_panel.close();
        self.hist_panel.close();
        self.panel.set_room(self.panel_room());
        self.panel.open_with(info, &mut self.engine, self.reduce_motion);
        let (w, h) = self.panel_size();
        self.panel_px = pixmap(w, h, self.scale);
        self.panel_dirty = true;
    }

    /// Open the downloads panel under its button (where the dock floats,
    /// like SKANFkinAD's). False where it cannot open.
    pub fn open_downloads(&mut self, info: DownloadsInfo) -> bool {
        if !self.dock.floating || !self.top.downloads.shown {
            return false;
        }
        self.blur_address();
        self.menu.close();
        self.panel.close();
        self.ext_panel.close();
        self.video_panel.close();
        self.hist_panel.close();
        self.dl_panel.set_room(self.panel_room());
        self.dl_panel.open_with(info, self.reduce_motion);
        let (w, h) = self.panel_size();
        self.panel_px = pixmap(w, h, self.scale);
        self.panel_dirty = true;
        true
    }

    /// New rows for the open downloads panel.
    pub fn update_downloads(&mut self, info: DownloadsInfo) {
        if self.dl_panel.open && info != self.dl_panel.info {
            if self.dl_panel.update(info) {
                let (w, h) = self.panel_size();
                self.panel_px = pixmap(w, h, self.scale);
            }
            self.panel_dirty = true;
        }
    }

    pub fn downloads_open(&self) -> bool {
        self.dl_panel.open
    }

    /// Open the history panel under the main menu's button (where the dock
    /// floats, like the others), its search box with the keyboard. False
    /// where it cannot open.
    pub fn open_history(&mut self, info: HistoryInfo) -> bool {
        if !self.dock.floating {
            return false;
        }
        self.blur_address();
        self.menu.close();
        self.panel.close();
        self.dl_panel.close();
        self.ext_panel.close();
        self.video_panel.close();
        self.hist_panel.set_room(self.panel_room());
        self.hist_panel.open_with(info, self.reduce_motion);
        self.panel_keys = true;
        let (w, h) = self.panel_size();
        self.panel_px = pixmap(w, h, self.scale);
        self.panel_dirty = true;
        true
    }

    /// The pages that match the history panel's search box now.
    pub fn update_history(&mut self, info: HistoryInfo) {
        if self.hist_panel.open && info != self.hist_panel.info {
            self.hist_panel.update(info);
            self.panel_dirty = true;
        }
    }

    /// A page was taken off the history: the panel's list without it, the
    /// list staying where it was scrolled.
    pub fn history_removed(&mut self, info: HistoryInfo) {
        if self.hist_panel.open {
            self.hist_panel.removed(info);
            self.hist_panel.hover = None;
            self.panel_dirty = true;
        }
    }

    pub fn history_open(&self) -> bool {
        self.hist_panel.open
    }

    /// What the history panel's search box holds, while it is open.
    pub fn history_query(&self) -> Option<&str> {
        self.hist_panel.open.then(|| self.hist_panel.field.text())
    }

    /// Text typed now goes into the shell (the address bar, or the history
    /// panel's search box), not into the page.
    pub fn typing(&self) -> bool {
        self.top.focused || (self.hist_panel.open && self.hist_panel.focused)
    }

    /// The video button comes or goes (D-120): it is there while the page
    /// in front has a video that may be downloaded. Its panel goes with it.
    pub fn set_video_button(&mut self, on: bool) {
        // Its panel needs a window over the page, like the others.
        let on = on && self.dock.floating;
        if self.top.set_video(on, self.reduce_motion) {
            self.top.layout(self.width);
            self.top_dirty = true;
        }
        if !on && self.video_panel.open {
            self.video_panel.close();
            self.panel_dirty = true;
        }
    }

    /// Open the video panel under its button (where the dock floats, like
    /// the others). False where it cannot open.
    pub fn open_video(&mut self, info: VideoInfo) -> bool {
        if !self.dock.floating || !self.top.video {
            return false;
        }
        self.blur_address();
        self.menu.close();
        self.panel.close();
        self.dl_panel.close();
        self.ext_panel.close();
        self.hist_panel.close();
        self.video_panel.open_with(info, self.reduce_motion);
        let (w, h) = self.panel_size();
        self.panel_px = pixmap(w, h, self.scale);
        self.panel_dirty = true;
        true
    }

    /// What was found for the open video panel.
    pub fn update_video(&mut self, info: VideoInfo) {
        if self.video_panel.open && info != self.video_panel.info {
            if self.video_panel.update(info) {
                let (w, h) = self.panel_size();
                self.panel_px = pixmap(w, h, self.scale);
            }
            self.panel_dirty = true;
        }
    }

    pub fn video_open(&self) -> bool {
        self.video_panel.open
    }

    /// Open the extensions panel under its button (where the dock floats,
    /// like the others), showing `info`. False where it cannot open.
    pub fn open_extensions(&mut self, info: ExtInfo) -> bool {
        if !self.dock.floating || !self.top.extensions {
            return false;
        }
        self.blur_address();
        self.menu.close();
        self.panel.close();
        self.dl_panel.close();
        self.video_panel.close();
        self.hist_panel.close();
        self.ext_panel.open_with(info, &mut self.engine, self.reduce_motion);
        let (w, h) = self.panel_size();
        self.panel_px = pixmap(w, h, self.scale);
        self.panel_dirty = true;
        true
    }

    /// New words for the open extensions panel.
    pub fn update_extensions(&mut self, info: ExtInfo) {
        if self.ext_panel.open && info != self.ext_panel.info {
            if self.ext_panel.update(info, &mut self.engine) {
                let (w, h) = self.panel_size();
                self.panel_px = pixmap(w, h, self.scale);
            }
            self.panel_dirty = true;
        }
    }

    /// What the extensions panel shows, while it is open.
    pub fn extensions_open(&self) -> Option<&ExtInfo> {
        self.ext_panel.open.then_some(&self.ext_panel.info)
    }

    /// The extensions button is there (D-079).
    pub fn set_extensions_button(&mut self, on: bool) {
        if self.top.extensions != on {
            self.top.extensions = on;
            if !on {
                self.ext_panel.close();
            }
            self.top.layout(self.width);
            self.top_dirty = true;
            self.panel_dirty = true;
        }
    }

    /// The offer to add an extension (None: no offer).
    pub fn set_add_pill(&mut self, pill: Option<AddPill>) {
        if pill.as_ref() == self.top.add_pill() {
            return;
        }
        let pill = pill.map(|p| {
            let w = self.engine.width(&p.label, topbar::UPDATE_TEXT, text::SEMIBOLD, self.scale);
            (p, w)
        });
        if self.top.set_add(pill, self.reduce_motion) {
            self.top.layout(self.width);
        }
        self.top_dirty = true;
    }

    /// Where the extensions button is, while it is there: an extension's
    /// window hangs under it.
    pub fn extensions_button(&self) -> Option<RectF> {
        self.top.extensions.then(|| self.top.rect_of(TopButton::Extensions))
    }

    /// Where the offer to add an extension is, while it is there (tests).
    pub fn add_pill_rect(&self) -> Option<RectF> {
        self.top.add_pill().map(|_| self.top.rect_of(TopButton::AddExtension))
    }

    pub fn shield_panel_open(&self) -> bool {
        self.panel.open
    }

    /// Which face SKANFkinAD's panel shows, while it is open, and which
    /// info dot in it is open.
    pub fn shield_view(&self) -> Option<(PanelView, Option<PanelPart>)> {
        self.panel.open.then(|| (self.panel.view(), self.panel.explained()))
    }

    /// The lines of SKANFkinAD's log, for its panel's log face.
    pub fn set_panel_log(&mut self, lines: Vec<ShieldLogLine>) {
        if self.panel.open {
            self.panel.set_log(lines, &mut self.engine);
            self.panel_dirty = true;
        }
    }

    /// How tall a panel may be: from under the top bar to above the dock.
    fn panel_room(&self) -> f32 {
        self.height - (topbar::HEIGHT + 2.0) - self.dock.height() - 10.0
    }

    /// The panel's picture takes the panel's size again (it changes with
    /// what the panel shows).
    fn fit_panel_px(&mut self) {
        let (w, h) = self.panel_size();
        let (pw, ph) = (((w * self.scale).round() as u32).max(1), ((h * self.scale).round() as u32).max(1));
        if self.panel_px.width() != pw || self.panel_px.height() != ph {
            self.panel_px = pixmap(w, h, self.scale);
        }
    }

    /// What the downloads button shows.
    pub fn set_downloads(&mut self, badge: DownloadBadge) {
        if badge == self.top.downloads {
            return;
        }
        if self.top.set_downloads(badge) {
            self.top.layout(self.width);
        }
        if self.reduce_motion {
            self.top.settle_downloads();
        }
        if !badge.shown && self.dl_panel.open {
            self.dl_panel.close();
            self.panel_dirty = true;
        }
        self.top_dirty = true;
        self.panel_dirty |= self.dl_panel.open;
    }

    /// The update button's words, while a newer version is ready (None:
    /// no button).
    pub fn set_update(&mut self, label: Option<&str>) {
        let label = label.map(|l| (l.to_string(), self.engine.width(l, topbar::UPDATE_TEXT, text::SEMIBOLD, self.scale)));
        if label.as_ref().map(|(l, _)| l) == self.top_update_label().as_ref() {
            return;
        }
        if self.top.set_update(label, self.reduce_motion) {
            self.top.layout(self.width);
        }
        self.top_dirty = true;
    }

    fn top_update_label(&self) -> Option<String> {
        self.top.update_label().map(str::to_string)
    }

    /// Where the update button is, if it is there (tests).
    pub fn update_button(&self) -> Option<canvas::RectF> {
        self.top.update_label().map(|_| self.top.rect_of(TopButton::Update))
    }

    /// A download is complete: the button says so for a moment.
    pub fn download_done(&mut self) {
        if self.top.downloads.shown && !self.reduce_motion {
            self.top.download_done();
            self.top_dirty = true;
        }
    }

    fn which(&self) -> Option<Which> {
        if self.menu.open {
            Some(Which::Menu)
        } else if self.hist_panel.open {
            Some(Which::History)
        } else if self.dl_panel.open {
            Some(Which::Downloads)
        } else if self.video_panel.open {
            Some(Which::Video)
        } else if self.ext_panel.open {
            Some(Which::Extensions)
        } else if self.panel.open {
            Some(Which::Shield)
        } else {
            None
        }
    }

    fn panel_size(&self) -> (f32, f32) {
        match self.which() {
            Some(Which::Menu) => self.menu.size(),
            Some(Which::Downloads) => self.dl_panel.size(),
            Some(Which::Extensions) => self.ext_panel.size(),
            Some(Which::Video) => self.video_panel.size(),
            Some(Which::History) => self.hist_panel.size(),
            _ => self.panel.size(),
        }
    }

    /// New numbers for the open panel (it keeps its place and its size).
    pub fn update_panel(&mut self, info: ShieldInfo) {
        if self.panel.open && info != self.panel.info {
            self.panel.update(info, &mut self.engine);
            self.panel_dirty = true;
        }
    }

    /// Close whichever panel is open.
    pub fn close_panel(&mut self) {
        if self.panel_open() {
            self.panel.close();
            self.dl_panel.close();
            self.ext_panel.close();
            self.video_panel.close();
            self.hist_panel.close();
            self.menu.close();
            self.panel_keys = false;
            self.panel_dirty = true;
        }
    }

    /// The app gave the keyboard to the open panel (it was opened by a
    /// key): Escape and a press elsewhere hand it back to the page.
    pub fn panel_takes_keyboard(&mut self) {
        if self.panel_open() {
            self.panel_keys = true;
        }
    }

    /// The open panel has the keyboard.
    pub fn panel_has_keyboard(&self) -> bool {
        self.panel_open() && self.panel_keys
    }

    /// Close the open panel as the person asked (Escape, a press beside
    /// it): the keyboard it had goes back to the page.
    fn dismiss_panel(&mut self) {
        let keys = self.panel_keys;
        self.close_panel();
        if keys {
            self.actions.push(UiAction::FocusPage);
        }
    }

    /// One of the panels is open.
    pub fn panel_open(&self) -> bool {
        self.which().is_some()
    }

    /// The top bar button a panel hangs under.
    fn panel_button(which: Option<Which>) -> TopButton {
        match which {
            Some(Which::Downloads) => TopButton::Downloads,
            Some(Which::Extensions) => TopButton::Extensions,
            Some(Which::Video) => TopButton::Video,
            Some(Which::History) => TopButton::Menu,
            _ => TopButton::Shield,
        }
    }

    /// Where the panel's picture goes, in window coordinates (its shadow
    /// included), while it is open: under the shield button, right edges
    /// in line.
    pub fn panel_rect(&self) -> Option<RectF> {
        if !self.panel_open() || self.hidden {
            return None;
        }
        if self.menu.open {
            return Some(self.menu.rect());
        }
        let button = self.top.rect_of(Self::panel_button(self.which()));
        let (w, h) = self.panel_size();
        // Both panels leave the same room for their shadows.
        let right = (button.right() + 40.0).min(self.width - 6.0) + shieldpanel::MARGIN;
        Some(RectF::new((right - w).max(6.0 - shieldpanel::MARGIN), topbar::HEIGHT + 2.0 - shieldpanel::MARGIN, w, h))
    }

    pub fn panel_pixels(&self) -> &Pixmap {
        &self.panel_px
    }

    pub fn take_panel_fresh(&mut self) -> bool {
        std::mem::take(&mut self.panel_fresh)
    }

    /// The panel's parts by name, in window coordinates (for the trace).
    pub fn panel_parts(&self) -> Vec<(String, RectF)> {
        let Some(r) = self.panel_rect() else { return Vec::new() };
        let named = |parts: Vec<(String, RectF)>| -> Vec<(String, RectF)> { parts.into_iter().map(|(name, rect)| (name, rect.offset(r.x, r.y))).collect() };
        match self.which() {
            Some(Which::Menu) => named(self.menu.parts().into_iter().map(|(row, rect)| (format!("row{row}"), rect)).collect()),
            Some(Which::Downloads) => named(self.dl_panel.parts().into_iter().map(|(part, rect)| (format!("{part:?}").to_lowercase(), rect)).collect()),
            Some(Which::Extensions) => named(self.ext_panel.parts().into_iter().map(|(part, rect)| (format!("{part:?}").to_lowercase(), rect)).collect()),
            Some(Which::Video) => named(self.video_panel.parts().into_iter().map(|(part, rect)| (format!("{part:?}").to_lowercase(), rect)).collect()),
            // Pages by their place ("row3"), never by what they say.
            Some(Which::History) => named(
                self.hist_panel
                    .parts()
                    .into_iter()
                    .map(|(part, rect)| {
                        let name = match part {
                            HistoryPart::Row(i) => format!("row{i}"),
                            HistoryPart::Remove(i) => format!("remove{i}"),
                            other => format!("{other:?}").to_lowercase(),
                        };
                        (name, rect)
                    })
                    .collect(),
            ),
            _ => named(self.panel.parts().into_iter().map(|(part, rect)| (format!("{part:?}").to_lowercase(), rect)).collect()),
        }
    }

    fn in_panel(&self, x: f32, y: f32) -> bool {
        let inner = match self.which() {
            Some(Which::Menu) => self.menu.panel(),
            Some(Which::Downloads) => self.dl_panel.panel(),
            Some(Which::Extensions) => self.ext_panel.panel(),
            Some(Which::Video) => self.video_panel.panel(),
            Some(Which::History) => self.hist_panel.panel(),
            _ => self.panel.panel(),
        };
        self.panel_rect().is_some_and(|r| inner.offset(r.x, r.y).contains(x, y))
    }

    /// A press outside the open panel closes it. Returns false: the press
    /// goes on to do what it does there (except on the shield button,
    /// whose press would only open the panel again).
    fn close_panel_for(&mut self, band: Band) -> bool {
        let own = match self.which() {
            Some(Which::Menu) => self.menu_button.map(|button| match button {
                MenuButton::Main => TopButton::Menu,
                MenuButton::Shield => TopButton::Shield,
            }),
            which => Some(Self::panel_button(which)),
        };
        self.dismiss_panel();
        let (x, y) = self.pointer;
        band == Band::Top && own.is_some() && self.top.button_at(x, y) == own
    }

    /// The menu's row at a point of the window.
    fn menu_row_at(&self, x: f32, y: f32) -> Option<usize> {
        let r = self.panel_rect().filter(|_| self.menu.open)?;
        self.menu.row_at(x - r.x, y - r.y)
    }

    fn panel_part_at(&self, x: f32, y: f32) -> Option<PanelPart> {
        let r = self.panel_rect().filter(|_| self.panel.open)?;
        self.panel.part_at(x - r.x, y - r.y)
    }

    fn downloads_part_at(&self, x: f32, y: f32) -> Option<DownloadsPart> {
        let r = self.panel_rect().filter(|_| self.dl_panel.open)?;
        self.dl_panel.part_at(x - r.x, y - r.y)
    }

    fn video_part_at(&self, x: f32, y: f32) -> Option<VideoPart> {
        let r = self.panel_rect().filter(|_| self.video_panel.open)?;
        self.video_panel.part_at(x - r.x, y - r.y)
    }

    fn history_part_at(&self, x: f32, y: f32) -> Option<HistoryPart> {
        let r = self.panel_rect().filter(|_| self.hist_panel.open)?;
        self.hist_panel.part_at(x - r.x, y - r.y)
    }

    /// What the history panel asks for, as actions for the app.
    fn history_ask(&mut self, ask: Option<HistoryAsk>) {
        match ask {
            Some(HistoryAsk::Query(text)) => self.actions.push(UiAction::HistoryQuery(text)),
            Some(HistoryAsk::Open(index)) => self.actions.push(UiAction::History { part: HistoryPart::Row(index), middle: false }),
            Some(HistoryAsk::Close) => self.dismiss_panel(),
            None => {}
        }
        self.panel_dirty = true;
    }

    fn ext_part_at(&self, x: f32, y: f32) -> Option<ExtPart> {
        let r = self.panel_rect().filter(|_| self.ext_panel.open)?;
        self.ext_panel.part_at(x - r.x, y - r.y)
    }

    pub fn set_placeholder(&mut self, text: &str) {
        self.top.placeholder = text.to_string();
        self.top_dirty = true;
    }

    pub fn set_maximized(&mut self, maximized: bool) {
        if self.top.maximized != maximized {
            self.top.maximized = maximized;
            self.top_dirty = true;
        }
    }

    pub fn set_tabs(&mut self, tabs: &[TabView], active: Option<TabId>) {
        self.dock.sync(tabs, active, &mut self.engine, self.scale);
        self.dock_dirty = true;
    }

    pub fn set_icon(&mut self, id: TabId, icon: Option<Rc<Pixmap>>) {
        self.dock.set_icon(id, icon);
        self.dock_dirty = true;
    }

    pub fn set_page(&mut self, page: PageState) {
        if self.top.page != page {
            if page.zoom != self.top.zoom_badge() {
                let zoom = page.zoom.map(|badge| (badge, self.engine.width(&format!("{}%", badge.percent), topbar::ZOOM_TEXT, text::SEMIBOLD, self.scale)));
                self.top.set_zoom(zoom, self.reduce_motion);
            }
            self.top.set_band(page.band.unwrap_or(self.theme.bg_top), self.reduce_motion);
            self.top.page = page;
            self.top_dirty = true;
        }
    }

    /// The pinned shortcuts (D-093), in their order.
    pub fn set_pins(&mut self, pins: Vec<PinView>) {
        if self.top.shelf.set_pins(pins) {
            self.top_dirty = true;
        }
    }

    /// Ctrl+Shift+B: the pinned shortcuts stay out, or come out only when
    /// the pointer comes to the bar.
    pub fn set_pins_always(&mut self, on: bool) {
        if self.top.shelf.always != on {
            self.top.shelf.always = on;
            self.top_dirty = true;
        }
    }

    /// A pin came or went by the keys or a menu: the pins come out for a
    /// moment to show it, and the pin button bounces.
    pub fn pins_changed_by_hand(&mut self) {
        self.top.shelf.peek();
        self.top.pin_bounce();
        self.top_dirty = true;
    }

    /// Where a pinned shortcut is while the pins are out (tests, menus).
    pub fn pin_rect(&self, hit: ShelfHit) -> Option<RectF> {
        self.top.shelf.rect(hit)
    }

    /// Whether the pinned shortcuts are out.
    pub fn pins_out(&self) -> bool {
        self.top.shelf.out()
    }

    /// The pins that do not fit in the bar, behind its last chip: by their
    /// place in the list, the one nearest the bar first.
    pub fn pins_hidden(&self) -> Vec<usize> {
        self.top.shelf.hidden()
    }

    /// Where the page's size is in the address bar, while it shows (tests).
    pub fn zoom_badge(&self) -> Option<RectF> {
        self.top.zoom_badge().map(|_| self.top.rect_of(TopButton::Zoom))
    }

    pub fn address_focused(&self) -> bool {
        self.top.focused
    }

    /// What the address bar holds while it is being edited.
    pub fn address_text(&self) -> &str {
        self.top.field.text()
    }

    /// Put the caret in the address bar with the whole address selected
    /// (Ctrl+L, or a new tab).
    pub fn focus_address(&mut self) {
        if !self.top.focused {
            self.top.focused = true;
            self.top.field.set_text(&omnibox::editable(&self.top.page.url));
        }
        self.top.field.select_all();
        self.top_dirty = true;
    }

    pub fn blur_address(&mut self) {
        if self.top.focused {
            self.top.focused = false;
            self.top.field.pointer_up();
            self.top_dirty = true;
        }
        self.set_suggestions(Vec::new());
    }

    /// The rows to show under the address bar (none to hide them). Only
    /// while the user is typing there, and only where the dock floats
    /// (the rows need a window over the page just like it).
    pub fn set_suggestions(&mut self, rows: Vec<SuggestRow>) {
        let rows = if self.top.focused && self.dock.floating { rows } else { Vec::new() };
        if rows == self.suggest.rows {
            return;
        }
        self.suggest.rows = rows;
        self.suggest.selected = None;
        self.suggest.hover = None;
        self.suggest_px = self.suggest_picture();
        self.suggest_dirty = true;
    }

    /// A picture the size of the suggestions, or a dot while there are
    /// none: what is not shown keeps no memory.
    fn suggest_picture(&self) -> Pixmap {
        if self.suggest.rows.is_empty() {
            return pixmap(1.0, 1.0, 1.0);
        }
        let (w, h) = self.suggest.size(self.top.field_full().w);
        pixmap(w, h, self.scale)
    }

    /// Where the suggestions' picture goes, in window coordinates (its
    /// shadow included), while there are any.
    pub fn suggest_rect(&self) -> Option<RectF> {
        if self.suggest.rows.is_empty() || self.hidden {
            return None;
        }
        let full = self.top.field_full();
        let (w, h) = self.suggest.size(full.w);
        Some(RectF::new(full.x - suggestbox::MARGIN, topbar::HEIGHT + 2.0 - suggestbox::MARGIN, w, h))
    }

    pub fn suggest_pixels(&self) -> &Pixmap {
        &self.suggest_px
    }

    /// True once after the suggestions were painted again.
    pub fn take_suggest_fresh(&mut self) -> bool {
        std::mem::take(&mut self.suggest_fresh)
    }

    /// Which suggestion a point of the window is on.
    fn suggest_row_at(&self, x: f32, y: f32) -> Option<usize> {
        let r = self.suggest_rect()?;
        self.suggest.row_at(self.top.field_full().w, x - r.x, y - r.y)
    }

    fn in_suggestions(&self, x: f32, y: f32) -> bool {
        self.suggest_rect().is_some_and(|r| self.suggest.panel(self.top.field_full().w).offset(r.x, r.y).contains(x, y))
    }

    /// Offer an inline completion for what was typed (see `UiAction::Typed`).
    /// Show the saved-passwords box (D-110). A list hangs from `field`, the
    /// sign-in field in window coordinates; the bubble that offers to save
    /// a password sits at the right, under the top bar.
    pub fn show_keys(&mut self, view: KeyView, field: RectF) {
        let width = if matches!(view, KeyView::Pick { .. }) { field.w } else { 0.0 };
        self.keys.show(view, width, self.reduce_motion);
        self.keys_anchor = field;
        self.keys_px = self.keys_picture();
        self.keys_dirty = true;
    }

    /// Move the list with its field (the page scrolled or was laid out
    /// again).
    pub fn move_keys(&mut self, field: RectF) {
        self.keys_anchor = field;
    }

    pub fn hide_keys(&mut self) {
        if self.keys.open() {
            self.keys.close();
            self.keys_px = pixmap(1.0, 1.0, 1.0);
            self.keys_dirty = true;
        }
    }

    pub fn keys_view(&self) -> Option<&KeyView> {
        self.keys.view.as_ref()
    }

    /// A part of the box is held down: the page's field losing the
    /// keyboard to that press must not close the box under it.
    pub fn keys_pressed(&self) -> bool {
        self.keys.pressed.is_some()
    }

    fn keys_picture(&self) -> Pixmap {
        if !self.keys.open() {
            return pixmap(1.0, 1.0, 1.0);
        }
        let (w, h) = self.keys.size();
        pixmap(w, h, self.scale)
    }

    /// Where the box's picture goes, in window coordinates (its shadow
    /// included). Under the field when there is room, else above it; never
    /// over the top bar or out of the window.
    pub fn keys_rect(&self) -> Option<RectF> {
        let view = self.keys.view.as_ref()?;
        if self.hidden {
            return None;
        }
        let (w, h) = self.keys.size();
        let m = keybox::MARGIN;
        let (x, y) = match view {
            KeyView::Save { .. } => (self.width - w - 6.0 + m, topbar::HEIGHT + 4.0 - m),
            KeyView::Pick { .. } => {
                let f = self.keys_anchor;
                let floor = self.height - self.dock.height();
                let below = f.bottom() + 4.0;
                let body = h - 2.0 * m;
                let y = if below + body > floor && f.y - 4.0 - body >= topbar::HEIGHT { f.y - 4.0 - body } else { below };
                // Gone with its field: scrolled out of the page's view.
                if f.bottom() < topbar::HEIGHT || f.y > floor {
                    return None;
                }
                (f.x - m, y.max(topbar::HEIGHT) - m)
            }
        };
        let x = x.min(self.width - w + m).max(-m);
        Some(RectF::new(x, y, w, h))
    }

    pub fn keys_pixels(&self) -> &Pixmap {
        &self.keys_px
    }

    /// True once after the box was painted again.
    pub fn take_keys_fresh(&mut self) -> bool {
        std::mem::take(&mut self.keys_fresh)
    }

    /// Where the box's parts are in the window, for the trace: rows by
    /// their place ("row0"), never by what they say.
    pub fn keys_parts(&self) -> Vec<(String, RectF)> {
        let Some(r) = self.keys_rect() else { return Vec::new() };
        let mut row = 0;
        self.keys
            .parts()
            .into_iter()
            .map(|(part, rect)| {
                let name = match part {
                    KeyPart::Row(_) => {
                        row += 1;
                        format!("row{}", row - 1)
                    }
                    other => format!("{other:?}").to_lowercase(),
                };
                (name, rect.offset(r.x, r.y))
            })
            .collect()
    }

    fn keys_part_at(&self, x: f32, y: f32) -> Option<KeyPart> {
        let r = self.keys_rect()?;
        self.keys.part_at(x - r.x, y - r.y)
    }

    fn in_keys(&self, x: f32, y: f32) -> bool {
        self.keys_rect().is_some_and(|r| self.keys.panel().offset(r.x, r.y).contains(x, y))
    }

    pub fn offer_completion(&mut self, full: &str) {
        if self.top.focused {
            self.top.field.offer_completion(full);
            self.top_dirty = true;
        }
    }

    fn band(&self, y: f32) -> Band {
        if self.hidden {
            Band::Page
        } else if self.in_panel(self.pointer.0, y) {
            Band::Panel
        } else if self.in_suggestions(self.pointer.0, y) {
            Band::Suggest
        } else if self.in_keys(self.pointer.0, y) {
            Band::Keys
        } else if y < topbar::HEIGHT {
            Band::Top
        } else if y >= self.height - self.dock.height() {
            Band::Dock
        } else {
            Band::Page
        }
    }

    fn dock_y(&self, y: f32) -> f32 {
        y - (self.height - self.dock.height())
    }

    pub fn input(&mut self, input: Input, clipboard: &mut dyn Clipboard) {
        let (x, y) = self.pointer;
        match input {
            Input::Move { x, y } => {
                self.pointer = (x, y);
                let band = self.band(y);
                let hover = if band == Band::Top { self.top.button_at(x, y) } else { None };
                if hover != self.top.hover {
                    self.top.set_hover(hover);
                    self.top_dirty = true;
                }
                // The address pill swells under the pointer (D-092).
                let on_field = band == Band::Top && self.top.field_rect().contains(x, y);
                if on_field != self.top.field_hover {
                    self.top.set_field_hover(on_field, self.reduce_motion);
                    self.top_dirty = true;
                }
                // The pinned shortcuts come out while the pointer is in the
                // bar (D-093); the one under it lights up.
                if self.top.shelf.set_in_bar(band == Band::Top) {
                    self.top_dirty = true;
                }
                let pin = if band == Band::Top { self.top.shelf.hit(x, y) } else { None };
                if pin != self.top.shelf.hover {
                    self.top.shelf.hover = pin;
                    self.top_dirty = true;
                }
                if self.top.focused {
                    let area = self.top.text_area();
                    self.top.field.pointer_drag(x - area.x, &mut self.engine, topbar::TEXT_SIZE, self.scale);
                    self.top_dirty = true;
                }
                let actions = self.dock.pointer_move(x, self.dock_y(y));
                self.actions.extend(actions);
                self.dock.relayout_if_wanted(&mut self.engine, self.scale);
                self.dock_dirty = true;
                let row = self.suggest_row_at(x, y);
                if row != self.suggest.hover {
                    self.suggest.hover = row;
                    self.suggest_dirty = true;
                }
                let part = self.panel_part_at(x, y);
                if part != self.panel.hover {
                    self.panel.hover = part;
                    self.panel_dirty = true;
                }
                let part = self.downloads_part_at(x, y);
                if part != self.dl_panel.hover {
                    self.dl_panel.hover = part;
                    self.panel_dirty = true;
                }
                let part = self.ext_part_at(x, y);
                if part != self.ext_panel.hover {
                    self.ext_panel.hover = part;
                    self.panel_dirty = true;
                }
                let part = self.keys_part_at(x, y);
                if part != self.keys.hover {
                    self.keys.hover = part;
                    self.keys_dirty = true;
                }
                let part = self.video_part_at(x, y);
                if part != self.video_panel.hover {
                    self.video_panel.hover = part;
                    self.panel_dirty = true;
                }
                let part = self.history_part_at(x, y);
                if part != self.hist_panel.hover {
                    self.hist_panel.hover = part;
                    self.panel_dirty = true;
                }
                if self.hist_panel.open && self.hist_panel.pressed == Some(HistoryPart::Field) {
                    if let Some(r) = self.panel_rect() {
                        let area = self.hist_panel.text_area().offset(r.x, r.y);
                        self.hist_panel.field.pointer_drag(x - area.x, &mut self.engine, historypanel::TEXT_SIZE, self.scale);
                        self.panel_dirty = true;
                    }
                }
                if self.menu.open {
                    // Off the rows the highlight stays where the keys or the
                    // pointer left it, as in other menus.
                    if let Some(row) = self.menu_row_at(x, y) {
                        self.menu.hover_row(Some(row));
                        self.panel_dirty = true;
                    }
                }
            }
            Input::Leave => {
                if self.keys.hover.take().is_some() {
                    self.keys_dirty = true;
                }
                if self.suggest.hover.take().is_some() {
                    self.suggest_dirty = true;
                }
                self.top.set_hover(None);
                self.top.set_field_hover(false, self.reduce_motion);
                self.top.shelf.set_in_bar(false);
                self.top.shelf.hover = None;
                self.dock.pointer_leave();
                self.dirty();
            }
            Input::Down { button, clicks, shift } => match self.band(y) {
                Band::Panel if self.menu.open => {
                    if button != Button::Middle {
                        // A menu's row takes a press of either button, as
                        // Windows' menus do.
                        self.menu.press(self.menu_row_at(x, y));
                        self.panel_dirty = true;
                    }
                }
                Band::Panel if self.hist_panel.open => {
                    let part = self.history_part_at(x, y);
                    match (button, part) {
                        (Button::Left, Some(HistoryPart::Field)) => {
                            if let Some(r) = self.panel_rect() {
                                let area = self.hist_panel.text_area().offset(r.x, r.y);
                                self.hist_panel.field.pointer_down(x - area.x, clicks, shift, &mut self.engine, historypanel::TEXT_SIZE, self.scale);
                            }
                            if !self.hist_panel.focused {
                                self.hist_panel.focused = true;
                                self.actions.push(UiAction::FocusAddress);
                            }
                            self.hist_panel.press(part, self.reduce_motion);
                        }
                        (Button::Left, _) | (Button::Middle, Some(HistoryPart::Row(_))) => {
                            self.hist_panel.press(part, self.reduce_motion);
                            self.hist_button = Some(button);
                        }
                        _ => {}
                    }
                    self.panel_dirty = true;
                }
                Band::Panel => {
                    if button == Button::Left {
                        self.panel.pressed = self.panel_part_at(x, y);
                        self.dl_panel.pressed = self.downloads_part_at(x, y);
                        self.ext_panel.pressed = self.ext_part_at(x, y);
                        self.video_panel.pressed = self.video_part_at(x, y);
                        self.panel_dirty = true;
                    }
                }
                // A press anywhere else of ours closes the panel (and then
                // does what it does).
                band if self.panel_open() && self.close_panel_for(band) => {}
                Band::Top => {
                    if let Some(hit) = self.top.shelf.hit(x, y) {
                        match (button, hit) {
                            (Button::Right, ShelfHit::Pin(index)) => {
                                self.actions.push(UiAction::PinMenu { index, x, y });
                            }
                            (Button::Left, _) | (Button::Middle, ShelfHit::Pin(_)) => {
                                // The pins stay out while the address is
                                // typed in (D-161): a press on one leaves it.
                                if matches!(hit, ShelfHit::Pin(_)) {
                                    self.release_address();
                                }
                                self.top.shelf.pressed = Some(hit);
                                self.pin_button = Some(button);
                            }
                            _ => {}
                        }
                    } else if let Some(b) = self.top.button_at(x, y) {
                        if button == Button::Left {
                            self.top.pressed = Some(b);
                        }
                    } else if self.top.field_rect().contains(x, y) {
                        if button == Button::Left {
                            let area = self.top.text_area();
                            if self.top.focused {
                                self.top.field.pointer_down(x - area.x, clicks, shift, &mut self.engine, topbar::TEXT_SIZE, self.scale);
                            } else {
                                // First click selects everything, as in every browser.
                                self.focus_address();
                                self.actions.push(UiAction::FocusAddress);
                            }
                        }
                    } else if button == Button::Left {
                        self.release_address();
                        self.actions.push(if clicks >= 2 { UiAction::ToggleMaximize } else { UiAction::DragWindow });
                    }
                    self.top_dirty = true;
                }
                Band::Dock => {
                    self.release_address();
                    let actions = self.dock.pointer_down(button, x, self.dock_y(y));
                    self.actions.extend(actions);
                    self.dock_dirty = true;
                }
                Band::Suggest => {
                    if let (Button::Left, Some(i)) = (button, self.suggest_row_at(x, y)) {
                        self.blur_address();
                        self.actions.push(UiAction::Pick(i));
                    }
                }
                Band::Keys => {
                    if button == Button::Left {
                        self.keys.press(self.keys_part_at(x, y), self.reduce_motion);
                        self.keys_dirty = true;
                    }
                }
                Band::Page => {}
            },
            Input::Up { button } => {
                if self.menu.open && self.menu.pressed.is_some() && button != Button::Middle {
                    self.menu.release(self.menu_row_at(x, y));
                    self.panel_dirty = true;
                }
                if let (Button::Left, Some(part)) = (button, self.panel.pressed.take()) {
                    if self.panel_part_at(x, y) == Some(part) {
                        // Another face or an info dot: the panel itself.
                        self.panel.go(part, &mut self.engine, self.reduce_motion);
                        self.panel.hover = self.panel_part_at(x, y);
                        self.actions.push(UiAction::Panel(part));
                    }
                    self.panel_dirty = true;
                }
                if let (Button::Left, Some(part)) = (button, self.dl_panel.pressed.take()) {
                    if self.downloads_part_at(x, y) == Some(part) {
                        self.actions.push(UiAction::Downloads(part));
                    }
                    self.panel_dirty = true;
                }
                if let (Button::Left, Some(part)) = (button, self.ext_panel.pressed.take()) {
                    if self.ext_part_at(x, y) == Some(part) {
                        self.actions.push(UiAction::Extensions(part));
                    }
                    self.panel_dirty = true;
                }
                if button == Button::Left && self.keys.pressed.is_some() {
                    let over = self.keys_part_at(x, y);
                    if let Some(part) = self.keys.release() {
                        if over == Some(part) {
                            self.actions.push(UiAction::Keys(part));
                        }
                    }
                    self.keys_dirty = true;
                }
                if self.hist_panel.open && self.hist_panel.pressed.is_some() && (self.hist_button == Some(button) || self.hist_panel.pressed == Some(HistoryPart::Field)) {
                    self.hist_button = None;
                    let over = self.history_part_at(x, y);
                    self.hist_panel.field.pointer_up();
                    if let Some(part) = self.hist_panel.release() {
                        if over == Some(part) {
                            match part {
                                HistoryPart::Field => {}
                                HistoryPart::Clear => {
                                    let ask = self.hist_panel.clear();
                                    self.history_ask(Some(ask));
                                }
                                part => self.actions.push(UiAction::History { part, middle: button == Button::Middle }),
                            }
                        }
                    }
                    self.panel_dirty = true;
                }
                if let (Button::Left, Some(part)) = (button, self.video_panel.pressed.take()) {
                    if self.video_part_at(x, y) == Some(part) {
                        self.actions.push(UiAction::Video(part));
                    }
                    self.panel_dirty = true;
                }
                if self.pin_button == Some(button) {
                    self.pin_button = None;
                    if let Some(hit) = self.top.shelf.pressed.take() {
                        if self.top.shelf.hit(x, y) == Some(hit) {
                            match hit {
                                ShelfHit::Pin(index) => self.actions.push(UiAction::PinOpen { index, middle: button == Button::Middle }),
                                ShelfHit::More => {
                                    if let Some(r) = self.top.shelf.rect(hit) {
                                        self.actions.push(UiAction::PinsMore { x: r.x, y: r.bottom() + 4.0 });
                                    }
                                }
                            }
                        }
                    }
                }
                if button == Button::Left {
                    if let Some(b) = self.top.pressed.take() {
                        if self.top.button_at(x, y) == Some(b) {
                            self.actions.push(match b {
                                TopButton::Back => UiAction::Back,
                                TopButton::Forward => UiAction::Forward,
                                TopButton::Reload if self.top.page.loading => UiAction::Stop,
                                TopButton::Reload => UiAction::Reload,
                                TopButton::Shield => UiAction::ShieldMenu,
                                TopButton::Downloads => UiAction::DownloadsButton,
                                TopButton::Update => UiAction::Update,
                                TopButton::Extensions => UiAction::ExtensionsButton,
                                TopButton::AddExtension => UiAction::AddExtension,
                                TopButton::Video => UiAction::VideoButton,
                                TopButton::Menu => UiAction::MainMenu,
                                TopButton::Minimize => UiAction::Minimize,
                                TopButton::Maximize => UiAction::ToggleMaximize,
                                TopButton::Close => UiAction::CloseWindow,
                                TopButton::Zoom => UiAction::ZoomReset,
                                TopButton::Pin => UiAction::PinToggle,
                            });
                        }
                    }
                    self.top.field.pointer_up();
                }
                let actions = self.dock.pointer_up(button, x, self.dock_y(y));
                self.actions.extend(actions);
                self.dock.relayout_if_wanted(&mut self.engine, self.scale);
                self.dirty();
            }
            Input::Wheel { dx, dy } => {
                match self.band(y) {
                    Band::Panel if self.panel.open && self.panel.wheel(dy) => {
                        self.panel.hover = self.panel_part_at(x, y);
                        self.panel_dirty = true;
                    }
                    Band::Panel if self.hist_panel.open && self.hist_panel.wheel(dy) => {
                        self.hist_panel.hover = self.history_part_at(x, y);
                        self.panel_dirty = true;
                    }
                    Band::Panel if self.dl_panel.open && self.dl_panel.wheel(dy) => {
                        self.dl_panel.hover = self.downloads_part_at(x, y);
                        self.panel_dirty = true;
                    }
                    Band::Dock => {
                        self.dock.wheel(dx, dy);
                        self.dock_dirty = true;
                    }
                    // Over the page's size: a step for each notch, as the
                    // wheel with Ctrl does over the page. A touchpad's
                    // little moves add up to a notch first.
                    Band::Top if dy != 0.0 && self.top.button_at(x, y) == Some(TopButton::Zoom) => {
                        if self.zoom_wheel * dy < 0.0 {
                            self.zoom_wheel = 0.0;
                        }
                        self.zoom_wheel += dy;
                        if self.zoom_wheel.abs() >= WHEEL_NOTCH {
                            self.actions.push(UiAction::ZoomStep(self.zoom_wheel > 0.0));
                            self.zoom_wheel = 0.0;
                        }
                    }
                    _ => {}
                }
            }
            Input::Key { key, mods } => {
                if self.menu.open {
                    if self.menu.key(key) == MenuKey::Dismiss {
                        self.close_panel();
                    }
                    self.panel_dirty = true;
                    return;
                }
                if self.hist_panel.open && self.hist_panel.focused && !self.top.focused {
                    let ask = self.hist_panel.key(key, mods, clipboard);
                    self.history_ask(ask);
                    return;
                }
                // A panel without a box of its own: Escape puts it away.
                if key == EditKey::Escape && !self.top.focused && self.panel_open() {
                    self.dismiss_panel();
                    return;
                }
                if self.top.focused {
                    let rows = self.suggest.rows.len();
                    let key = match key {
                        EditKey::Up | EditKey::Down if rows > 0 => {
                            self.suggest.selected = match (key, self.suggest.selected) {
                                (EditKey::Down, None) => Some(0),
                                (EditKey::Down, Some(i)) => Some((i + 1).min(rows - 1)),
                                (_, Some(0)) | (_, None) => None,
                                (_, Some(i)) => Some(i - 1),
                            };
                            self.suggest_dirty = true;
                            return;
                        }
                        EditKey::Up => EditKey::Home,
                        EditKey::Down => EditKey::End,
                        EditKey::Enter if self.suggest.selected.is_some() => {
                            let i = self.suggest.selected.unwrap_or(0);
                            self.blur_address();
                            self.actions.push(UiAction::Pick(i));
                            return;
                        }
                        EditKey::Escape if self.suggest.selected.is_some() => {
                            self.suggest.selected = None;
                            self.suggest_dirty = true;
                            return;
                        }
                        other => other,
                    };
                    match self.top.field.key(key, mods, clipboard) {
                        FieldEvent::Submit => {
                            let text = self.top.field.text().to_string();
                            self.blur_address();
                            self.actions.push(UiAction::Navigate(text));
                        }
                        FieldEvent::Cancel => self.release_address(),
                        FieldEvent::Edited => self.actions.push(UiAction::Query(self.top.field.typed().to_string())),
                        _ => {}
                    }
                    self.top_dirty = true;
                }
            }
            Input::Text(s) => {
                if self.hist_panel.open && self.hist_panel.focused && !self.top.focused {
                    let ask = self.hist_panel.text(&s);
                    self.history_ask(ask);
                } else if self.top.focused {
                    self.top.field.insert(&s);
                    let typed = self.top.field.typed().to_string();
                    self.actions.push(UiAction::Typed(typed.clone()));
                    self.actions.push(UiAction::Query(typed));
                    self.top_dirty = true;
                }
            }
            Input::Preedit(s) => {
                if self.hist_panel.open && self.hist_panel.focused && !self.top.focused {
                    self.hist_panel.field.set_preedit(&s);
                    self.panel_dirty = true;
                } else if self.top.focused {
                    self.top.field.set_preedit(&s);
                    self.top_dirty = true;
                }
            }
        }
    }

    /// Leave the address bar and hand the keyboard back to the page.
    fn release_address(&mut self) {
        if self.top.focused {
            self.blur_address();
            self.actions.push(UiAction::FocusPage);
        }
    }

    pub fn take_actions(&mut self) -> Vec<UiAction> {
        std::mem::take(&mut self.actions)
    }

    /// Advance animations by `dt` seconds. Returns true while something is
    /// still moving and another frame is wanted.
    pub fn tick(&mut self, dt: f32) -> bool {
        // The first frame after an idle spell only starts the clock: the
        // time spent idle must not be played back as motion.
        let motion_dt = if self.moving { dt } else { 0.0 };
        let top = self.top.tick(motion_dt);
        let (shelf, waiting) = self.top.shelf.tick(motion_dt, self.top.focused, self.reduce_motion);
        let top = top || shelf;
        let dock = self.dock.tick(motion_dt);
        let mut panel = (self.panel.open && self.panel.tick(motion_dt, self.reduce_motion))
            | (self.dl_panel.open && self.dl_panel.tick(motion_dt, self.reduce_motion))
            | (self.ext_panel.open && self.ext_panel.tick(motion_dt, self.reduce_motion))
            | (self.video_panel.open && self.video_panel.tick(motion_dt, self.reduce_motion))
            | (self.hist_panel.open && self.hist_panel.tick(motion_dt, self.reduce_motion));
        if self.hist_panel.open && self.hist_panel.blink(dt) {
            self.panel_dirty = true;
        }
        let keys = self.keys.open() && self.keys.tick(motion_dt, self.reduce_motion);
        if self.menu.open {
            // (A menu's first frame counts: its blink is timed.)
            let (moving, picked) = self.menu.tick(if self.moving { dt } else { dt.min(1.0 / 60.0) }, self.reduce_motion);
            panel |= moving;
            if let Some(row) = picked {
                self.actions.push(UiAction::MenuPick(row));
                self.panel_dirty = true;
            }
        }
        self.panel_dirty |= panel;
        self.keys_dirty |= keys;
        self.top_dirty |= top;
        self.dock_dirty |= dock;
        if self.top.focused && self.top.field.tick(dt) {
            self.top_dirty = true;
        }
        // Waiting for the pins to come out or go back draws nothing new, but
        // the frames must go on for the time to pass.
        self.moving = top || dock || panel || keys || waiting;
        self.moving
    }

    /// While the caret blinks, the app must wake up even with no input.
    pub fn idle_wake_seconds(&self) -> Option<f32> {
        (self.top.focused || (self.hist_panel.open && self.hist_panel.focused)).then_some(0.265)
    }

    /// Something of the shell is on its way somewhere though nothing asked
    /// for a frame: the list of saved passwords, put up by a page's word
    /// (not by input to the window) just after a frame went.
    pub fn settling(&self) -> bool {
        self.keys.moving()
    }

    pub fn needs_paint(&self) -> bool {
        self.top_dirty || self.dock_dirty || self.suggest_dirty || self.panel_dirty || self.keys_dirty
    }

    /// Repaint whatever changed. Returns which bands were repainted
    /// `(top, dock)`.
    pub fn paint(&mut self) -> (bool, bool) {
        let done = (self.top_dirty, self.dock_dirty);
        if self.top_dirty {
            let mut canvas = Canvas::new(&mut self.top_px, self.scale);
            self.top.paint(&mut canvas, &mut self.engine, &self.theme);
        }
        if self.dock_dirty {
            let mut canvas = Canvas::new(&mut self.dock_px, self.scale);
            self.dock.paint(&mut canvas, &mut self.engine, self.theme.dock());
        }
        if self.panel_dirty {
            let which = self.which();
            if which.is_none() {
                // Closed: its picture goes (it comes back when one opens).
                self.panel_px = pixmap(1.0, 1.0, 1.0);
            } else {
                self.fit_panel_px();
                let mut canvas = Canvas::new(&mut self.panel_px, self.scale);
                match which {
                    Some(Which::Menu) => self.menu.paint(&mut canvas, &mut self.engine, &self.theme),
                    Some(Which::Downloads) => self.dl_panel.paint(&mut canvas, &mut self.engine, &self.theme),
                    Some(Which::Extensions) => self.ext_panel.paint(&mut canvas, &mut self.engine, &self.theme),
                    Some(Which::Video) => self.video_panel.paint(&mut canvas, &mut self.engine, &self.theme),
                    Some(Which::History) => self.hist_panel.paint(&mut canvas, &mut self.engine, &self.theme),
                    _ => self.panel.paint(&mut canvas, &mut self.engine, &self.theme),
                }
                self.panel_fresh = true;
            }
            self.panel_dirty = false;
        }
        if self.suggest_dirty {
            if !self.suggest.rows.is_empty() {
                let mut canvas = Canvas::new(&mut self.suggest_px, self.scale);
                self.suggest.paint(&mut canvas, &mut self.engine, &self.theme, self.top.field_full().w);
                self.suggest_fresh = true;
            }
            self.suggest_dirty = false;
        }
        if self.keys_dirty {
            if self.keys.open() {
                let mut canvas = Canvas::new(&mut self.keys_px, self.scale);
                self.keys.paint(&mut canvas, &mut self.engine, &self.theme);
                self.keys_fresh = true;
            } else {
                self.keys_px = pixmap(1.0, 1.0, 1.0);
            }
            self.keys_dirty = false;
        }
        self.top_dirty = false;
        self.dock_dirty = false;
        done
    }

    /// The painted bands (premultiplied RGBA, physical pixels).
    pub fn top_pixels(&self) -> &Pixmap {
        &self.top_px
    }
    pub fn dock_pixels(&self) -> &Pixmap {
        &self.dock_px
    }

    pub fn cursor(&self) -> CursorKind {
        let (x, y) = self.pointer;
        if self.band(y) == Band::Top && self.top.field_rect().contains(x, y) && self.top.button_at(x, y).is_none() {
            CursorKind::Text
        } else {
            CursorKind::Default
        }
    }

    pub fn region_at(&self, x: f32, y: f32) -> Region {
        self.frame_map().region_at(x, y)
    }

    pub fn frame_map(&self) -> FrameMap {
        let mut map = FrameMap { height: self.top_height(), client: vec![self.top.field_rect()], maximize: None };
        // The pinned shortcuts are ours while they are out, the gaps
        // between them too.
        map.client.extend(self.top.shelf.pill());
        for (button, rect) in self.top.buttons() {
            if button == TopButton::Maximize {
                map.maximize = Some(rect);
            } else {
                map.client.push(rect);
            }
        }
        map
    }

    /// The parts of the top bar by name, in logical pixels: the address
    /// field and the buttons that can be pressed now.
    pub fn top_parts(&self) -> Vec<(String, RectF)> {
        let mut parts = vec![("field".to_string(), self.top.field_rect())];
        parts.extend(self.top.buttons().map(|(button, rect)| (format!("{button:?}").to_lowercase(), rect)));
        parts.extend(self.top.shelf.parts());
        parts
    }

    /// Forget a button press whose release will never arrive (the pointer
    /// left through the window frame).
    pub fn cancel_press(&mut self) {
        if self.top.pressed.take().is_some() {
            self.top_dirty = true;
        }
        if self.top.shelf.pressed.take().is_some() {
            self.pin_button = None;
            self.top_dirty = true;
        }
    }

    /// Where the caret is in window coordinates, for the IME candidate window.
    pub fn caret_rect(&mut self) -> Option<RectF> {
        if !self.top.focused {
            if self.hist_panel.open && self.hist_panel.focused {
                let r = self.panel_rect()?;
                return Some(self.hist_panel.caret_rect(&mut self.engine, self.scale).offset(r.x, r.y));
            }
            return None;
        }
        let area = self.top.text_area();
        let x = area.x + self.top.field.caret_offset(&mut self.engine, topbar::TEXT_SIZE, self.scale);
        Some(RectF::new(x, area.y, 2.0, area.h))
    }

    /// Where a tab's tile is in window coordinates (to anchor its menu).
    pub fn tab_rect(&self, id: TabId) -> Option<RectF> {
        self.dock.rect_of(id).map(|r| r.offset(0.0, self.height - self.dock.height()))
    }

    /// True when the tabs' tiles are where they will stay, which is when
    /// `tab_rect` is worth telling anyone.
    pub fn tabs_at_rest(&self) -> bool {
        self.dock.at_rest()
    }

    /// A tab held in a drag, the others at rest in their places.
    pub fn tabs_held_at_rest(&self) -> bool {
        self.dock.held_at_rest()
    }

    /// The tab being dragged in the dock, if one is.
    pub fn dock_dragged(&self) -> Option<TabId> {
        self.dock.dragged()
    }

    /// Where a top bar button is in window coordinates (to anchor its menu).
    pub fn menu_anchor(&self, shield: bool) -> RectF {
        self.top.rect_of(if shield { TopButton::Shield } else { TopButton::Menu })
    }

    /// Where the downloads button is, while it is there.
    pub fn downloads_button(&self) -> Option<RectF> {
        self.top.downloads.shown.then(|| self.top.rect_of(TopButton::Downloads))
    }

    /// Where the video button is, while it is there (D-120).
    pub fn video_button(&self) -> Option<RectF> {
        self.top.video.then(|| self.top.rect_of(TopButton::Video))
    }
}

#[cfg(test)]
mod snapshot;

/// A site's icon from its file (PNG, ICO, ...), at most 64 px on a side:
/// the dock never shows one larger, and a small one is cheap to draw every
/// frame.
pub fn decode_icon(bytes: &[u8]) -> Option<Pixmap> {
    const MAX: u32 = 64;
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width() > MAX || img.height() > MAX { img.resize(MAX, MAX, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    let mut out = Pixmap::new(rgba.width(), rgba.height())?;
    for (d, s) in out.data_mut().chunks_exact_mut(4).zip(rgba.as_raw().chunks_exact(4)) {
        // The pixmap holds premultiplied colour.
        let a = u16::from(s[3]);
        d[0] = ((u16::from(s[0]) * a + 127) / 255) as u8;
        d[1] = ((u16::from(s[1]) * a + 127) / 255) as u8;
        d[2] = ((u16::from(s[2]) * a + 127) / 255) as u8;
        d[3] = s[3];
    }
    Some(out)
}

/// A decoded icon as a PNG again, for places outside the shell (the new tab
/// page's tiles). The icon is at most 64 px, so this stays small.
pub fn icon_png(icon: &Pixmap) -> Option<Vec<u8>> {
    let mut rgba = Vec::with_capacity(icon.data().len());
    for p in icon.data().chunks_exact(4) {
        // Back from premultiplied colour.
        let a = u16::from(p[3]);
        let undo = |c: u8| (u16::from(c) * 255 + a / 2).checked_div(a).map_or(0, |v| v.min(255) as u8);
        rgba.extend_from_slice(&[undo(p[0]), undo(p[1]), undo(p[2]), p[3]]);
    }
    let picture = image::RgbaImage::from_raw(icon.width(), icon.height(), rgba)?;
    let mut png = Vec::new();
    picture.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

#[cfg(test)]
mod icon_tests {
    #[test]
    fn icons_are_decoded_and_kept_small() {
        let mut png = Vec::new();
        let big = image::RgbaImage::from_pixel(256, 128, image::Rgba([200, 100, 50, 128]));
        big.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let icon = super::decode_icon(&png).unwrap();
        assert_eq!((icon.width(), icon.height()), (64, 32));
        let p = icon.pixel(10, 10).unwrap();
        assert_eq!(p.alpha(), 128);
        assert!((i32::from(p.red()) - 100).abs() <= 2, "premultiplied: {}", p.red());
        assert!(super::decode_icon(b"not an image").is_none());
        assert!(super::decode_icon(&[]).is_none());
    }

    #[test]
    fn icons_go_back_to_png_with_their_colour() {
        let mut png = Vec::new();
        let picture = image::RgbaImage::from_pixel(16, 16, image::Rgba([200, 100, 50, 128]));
        picture.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let again = super::icon_png(&super::decode_icon(&png).unwrap()).unwrap();
        assert!(again.starts_with(b"\x89PNG"));
        let back = image::load_from_memory(&again).unwrap().to_rgba8();
        let p = back.get_pixel(3, 3).0;
        assert_eq!(p[3], 128);
        assert!((i32::from(p[0]) - 200).abs() <= 2 && (i32::from(p[1]) - 100).abs() <= 2, "{p:?}");
    }
}
