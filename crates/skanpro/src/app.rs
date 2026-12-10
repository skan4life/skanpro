//! The application. All browser state lives here, on the main thread: winit
//! delivers window and input events, the engine's callbacks arrive as
//! `UserEvent`s, the shell turns input into `UiAction`s, and this is where
//! they meet.

use crate::keys::{self, Chord, Command};
use crate::menus::{self, Entry, Pick};
use crate::platform::{self, MenuLine, MenuPlace};
use crate::present::Presenter;
use crate::shield::{self, News, Runtime};
use crate::trace;
use crate::web::{TabHost, WebEvent};
use crate::{Args, FrameEvent, UserEvent};
use serde_json::{json, Value};
use skanpro_core::dock::DockMetrics;
use skanpro_core::history::History;
use skanpro_core::site_icons::SiteIcons;
use skanpro_core::i18n::{I18n, LANGUAGES};
use skanpro_core::naps::{self, Naps};
use skanpro_core::omnibox::{self, is_web};
use skanpro_core::paths::DataDirs;
use skanpro_core::session::{Session, SessionTab, WindowGeometry};
use skanpro_core::settings::{Settings, StoreTheme, ThemeMode};
use skanpro_core::tabs::{Placement, Tab, TabStrip};
use skanpro_core::TabId;
use skanpro_shield::catalog;
use skanpro_ui::{Button, CursorKind, DockDrag, EditKey, Input, MenuAnchor, MenuButton, Mods, MoreFonts, PageState, PanelPart, PanelView, Rgba, Shell, ShellOptions, ShieldInfo, ShieldLogLine, ShieldRefresh, ShieldSwitch, SuggestRow, TabView, Theme, UiAction};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalPosition};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::{Key as LogicalKey, ModifiersState, NamedKey, PhysicalKey};
use winit::window::{CursorIcon, Fullscreen, Theme as WindowTheme, Window, WindowId};

pub(crate) mod archive;
pub(crate) mod cookies;
mod downloads;
mod extensions;
mod feedback;
mod flyouts;
mod newtab;
mod ownmenu;
mod follow;
mod kept;
mod passwords;
mod pin_link;
mod pins;
mod updates;
mod video;
mod wallpapers;
mod zoom;

pub(crate) use passwords::PwNews;

const DEFAULT_SIZE: (u32, u32) = (1240, 800);
const MIN_SIZE: (u32, u32) = (480, 320);
/// Session and history are written this long after the last change.
const SAVE_DELAY: Duration = Duration::from_secs(2);
/// Shield's count of what it blocked moves all the time; it is written at
/// most this often.
const COUNT_SAVE_DELAY: Duration = Duration::from_secs(20);
/// How long a closing SKANPro waits at most for its engine to end (D-140).
/// Something that will not let go (a download, a page) can hold the engine
/// longer; SKANPro goes anyway then.
const ENGINE_END_WAIT: Duration = Duration::from_secs(5);
/// Once everything is written, the process ends within this, whatever
/// might hang on the way out (`ending`).
const ENDING_WAIT: Duration = Duration::from_secs(4);
/// Class and id names a page may report in one message.
const MAX_NAMES: usize = 4000;
const DOUBLE_CLICK: Duration = Duration::from_millis(500);
/// How long the dock stays up for a look (D-070) when the pointer does not
/// go onto it, and after the pointer has left it.
const PEEK_STAYS: Duration = Duration::from_millis(1600);
const PEEK_LEFT: Duration = Duration::from_millis(700);
/// How long the system must have said a held button is up before the
/// press counts as lost (D-162): its own release message, when it comes,
/// comes within a millisecond or two of that.
const LOST_AFTER: Duration = Duration::from_millis(150);
/// One wheel "line" in logical pixels.
const WHEEL_LINE: f32 = 40.0;
/// Messages from pages larger than this are dropped unread.
const MAX_IPC: usize = 16 * 1024;
/// ... except from our own pages, which may hand over a picture (the
/// settings page's, for the new tab page: D-081).
const MAX_OUR_IPC: usize = 4 * crate::wallpaper::MOST_OWN / 3 + 1024;
/// Tiles on the new tab page: two rows of four.
const MAX_SITES: usize = 8;
/// Pages that exist. Shortcuts to the others do nothing until they do.
pub(crate) const INTERNAL_PAGES: [&str; 8] = ["newtab", "settings", "tasks", "history", "downloads", "extensions", "passwords", "feedback"];
/// Visits the history page shows at a time.
const HISTORY_PAGE: usize = 150;

/// The window and everything attached to it. Fields drop in this order:
/// the pages go first, the window last.
struct Ui {
    /// An extension's window, while open (D-079): a page of its own, so it
    /// goes before the others.
    popup: Option<crate::web::Popup>,
    host: TabHost,
    presenter: Presenter,
    shell: Shell,
    /// The dock's own window over the page, where the dock floats.
    overlay: Option<platform::Overlay>,
    /// The same for the suggestions under the address bar.
    suggest_overlay: Option<platform::Overlay>,
    /// The same for SKANFkinAD's panel.
    panel_overlay: Option<platform::Overlay>,
    /// The same for saved passwords: the accounts under a sign-in field,
    /// the bubble that offers to save one (D-110).
    keys_overlay: Option<platform::Overlay>,
    window: Rc<Window>,
}

/// The system clipboard, opened the first time it is needed.
#[derive(Default)]
struct SystemClipboard(Option<arboard::Clipboard>);

impl SystemClipboard {
    fn board(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.0.is_none() {
            self.0 = arboard::Clipboard::new().ok();
        }
        self.0.as_mut()
    }
}

impl skanpro_ui::Clipboard for SystemClipboard {
    fn get(&mut self) -> Option<String> {
        self.board()?.get_text().ok()
    }
    fn set(&mut self, text: &str) {
        if let Some(board) = self.board() {
            let _ = board.set_text(text.to_string());
        }
    }
}

struct Click {
    at: Instant,
    x: f32,
    y: f32,
    button: Button,
    count: u8,
}

pub struct App {
    args: Args,
    proxy: EventLoopProxy<UserEvent>,
    dirs: DataDirs,
    /// An incognito window (D-074): nothing it sees is written down.
    incognito: bool,
    settings: Settings,
    i18n: I18n,
    history: History,
    /// The icons of the sites on the new tab page.
    site_icons: SiteIcons,
    /// The downloads list (D-073).
    downloads: skanpro_core::downloads::Downloads,
    /// The engine's keys of the downloads it still has, to our ids.
    download_keys: HashMap<u64, u64>,
    /// The top bar's downloads button is there (from the first download
    /// since the window opened, or Ctrl+J).
    downloads_shown: bool,
    /// What the history panel's rows stand for (D-170).
    history_panel: flyouts::HistoryPanelState,
    /// What a page's script carries to show that a message came from
    /// SKANPro's own switch on a video (D-173): made anew at each start,
    /// never seen by the pages' own scripts.
    page_key: String,
    /// When the downloads page last heard of progress.
    downloads_told_at: Option<Instant>,
    /// What the downloads page searches for.
    downloads_query: String,
    /// Tabs opened to download a file again, which close once it starts.
    retry_tabs: Vec<(TabId, Instant)>,
    /// Finished downloads whose files have gone, as last looked for.
    downloads_missing: HashSet<u64>,
    /// A look for them is under way.
    looking_for_missing: bool,
    shield: Rc<Runtime>,
    /// Newer filter lists were asked for, and have not come yet; and
    /// whether the last ask failed (SKANFkinAD's panel says so).
    shield_refreshing: bool,
    shield_refresh_failed: bool,
    tabs: TabStrip,
    ui: Option<Ui>,
    clipboard: SystemClipboard,
    mods: ModifiersState,
    pointer: (f32, f32),
    /// The window whose pointer report came last: the main window or one
    /// of the floating ones over the page.
    pointer_window: Option<WindowId>,
    /// Whether the panel was open at the last paint (for the trace).
    panel_was_open: bool,
    /// A menu of ours on the screen, and what its lines do (D-089).
    menu: Option<ownmenu::OpenMenu>,
    /// The window itself has the keyboard: the address bar or a menu of
    /// ours, not the page (which is a window of its own inside it).
    window_focused: bool,
    click: Option<Click>,
    cursor: CursorKind,
    title: String,
    /// Frame pacing (D-085, see `frame_times`): the moment the last frame
    /// stands for, when the next is due, and one refresh of the screen the
    /// window is on (from its rate; the timer's step where the compositor
    /// gives no timing).
    last_tick: Instant,
    next_frame: Instant,
    frame: Duration,
    /// The screen the window was last seen on, to notice a move to another.
    screen: Option<winit::monitor::MonitorHandle>,
    /// For the trace: the refresh the last frame was handed over in.
    frame_blank: Option<Instant>,
    moving: bool,
    save_at: Option<Instant>,
    /// When Shield's count is due to be written.
    count_save_at: Option<Instant>,
    /// The window's size and place while it is not maximised.
    geometry: Option<WindowGeometry>,
    /// The window's scale factor as last seen.
    scale: f64,
    /// The pointer was last seen on the window frame (see `FrameEvent`).
    frame_pointer: bool,
    /// The tab whose page fills the screen.
    fullscreen: Option<TabId>,
    /// What the trace last said about the top bar, the tabs, the address
    /// bar and the dock.
    traced: (String, String, String, String),
    /// Where the fonts for emoji and other scripts turn up once a thread
    /// has found them; `None` when the shell has them.
    more_fonts: Option<Receiver<MoreFonts>>,
    /// Each tab's site icon, as its page last told.
    icons: HashMap<TabId, Rc<skanpro_ui::Pixmap>>,
    /// The colour at the top of each tab's page, as page.js last told, with
    /// the site it came from (D-092): the top bar's ground takes it while
    /// the tab still shows that site.
    tops: HashMap<TabId, (String, Rgba)>,
    /// Asks the search engine for suggestions, off the main thread.
    asker: crate::suggest::Asker,
    /// What is typed in the address bar now, and the rows shown for it.
    typed_now: String,
    suggestions: Vec<skanpro_core::suggest::Row>,
    /// The new tab page's search box and the sites' big icons (D-130, D-131).
    newtab: newtab::NewTab,
    dislikes: crate::dislikes::Dislikes,
    /// Writes the session, history, site icons, downloads and Shield's
    /// count on a thread of its own (D-142).
    writer: skanpro_core::writer::Writer,
    /// Sites whose cookies were trimmed because a server refused them, the
    /// step taken and when (D-145).
    cookie_fixes: HashMap<String, (skanpro_core::cookie_fix::Step, Instant)>,
    /// Which tabs out of sight nap or sleep, and when (D-086).
    naps: Naps,
    /// How busy the pages out of sight keep the processor: a page naps
    /// only while it is (D-086).
    busy: crate::tasks::Busy,
    /// `--nap-quiet`: quiet pages nap too, for measuring.
    nap_quiet: bool,
    /// The tab just brought to the front, when, and how it was (`awake`,
    /// `frozen`, `woken`): for the time until its page shows again
    /// (`tab-back` in the trace).
    coming_back: Option<(TabId, Instant, &'static str)>,
    /// When to look at the tabs out of sight next (nap, sleep); none while
    /// nothing is due.
    sleep_check_at: Option<Instant>,
    /// Processor time between two looks of the task manager page.
    sampler: crate::tasks::Sampler,
    /// Whose video is in the engine's picture-in-picture window (D-063).
    mini: skanpro_core::mini::MiniPlayer,
    /// The tab shown last, for the mini player's look at a change of tabs.
    shown: Option<TabId>,
    /// The dock is up only for a look, while it is tucked away (D-070) ...
    dock_peek: bool,
    /// ... and goes down again at this time, unless the pointer is on it.
    retuck_at: Option<Instant>,
    /// Since when the system has said that the button of a press the
    /// shell still holds is up (D-162).
    press_up_since: Option<Instant>,
    /// Looks for newer versions and makes them ready (D-078), if this copy
    /// keeps itself up to date.
    updater: Option<crate::update::Updater>,
    /// What the updater said last.
    update_news: Option<crate::update::News>,
    /// Extensions, where this window runs them (D-079).
    extensions: Option<extensions::Extensions>,
    /// The new tab page's picture (D-081).
    wallpapers: wallpapers::Wallpapers,
    /// Saved passwords (D-110).
    passwords: passwords::Passwords,
    /// SKANPro's own video downloads (D-120).
    video: crate::video::Jobs,
    /// What each tab's page showed of its video.
    tab_videos: HashMap<TabId, video::TabVideo>,
    /// What each tab knew of the last pages it left, for a page that comes
    /// back whole from the engine's back/forward cache (D-096, `app/kept.rs`).
    left_pages: HashMap<TabId, kept::LeftPages<video::TabVideo>>,
    /// Tabs whose page came back whole and has had back what was known of
    /// it, until the tab's next page starts: one word of it is taken.
    pages_kept: HashSet<TabId>,
    /// The last look at a page for its video, and its number.
    video_look: Option<video::Look>,
    video_number: u64,
    /// The quality picked, until its download starts.
    video_picked: Option<video::Picked>,
    /// Behind our pages until they paint.
    grounds: Grounds,
    /// How big each tab's page is shown, and the sites' sizes (D-090).
    zoom: skanpro_core::zoom::Zoom,
    /// When the sites' sizes are due to be written.
    zoom_save_at: Option<Instant>,
    /// The pinned shortcuts (D-093), when they are due to be written, and
    /// their icons as the shelf shows them.
    pins: skanpro_core::pins::Pins,
    pins_save_at: Option<Instant>,
    pin_icons: pins::PinIcons,
    /// A pin's press handed to the page in front (D-200), and how many
    /// presses there have been, to tell their answers apart.
    pin_link: Option<pin_link::PinLink>,
    pin_presses: u64,
    /// A form the browser posts as a new tab's first page (D-091), until
    /// the tab's view is made.
    first_post: Option<(TabId, crate::web::Post)>,
    /// The feedback corner's pictures and state (D-190).
    corner: feedback::Corner,
}

/// The browser's menus (`menus.rs` says what is in them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Menu {
    Main,
    Shield,
    Tab(TabId),
}

/// The air between a menu and what it hangs on, in logical pixels.
const MENU_GAP: f32 = 4.0;

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What a page is told about the mini player's button on its videos, and
/// whether its videos go up by themselves when their tab is left, for the
/// switch beside it (page.js asks once per document, and hears again when
/// either setting changes).
fn mini_button_answer(settings: &Settings) -> String {
    format!("window.__skanproMiniButton && window.__skanproMiniButton({}, {});", settings.mini_button, settings.mini_on_tab_switch)
}

/// A colour a page told (D-092): exactly `#rrggbb`, nothing else. Any page
/// can send anything, so a name, a shorthand or anything longer is refused.
fn page_colour(text: &str) -> Option<Rgba> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(Rgba(byte(0)?, byte(2)?, byte(4)?, 255))
}

fn is_new_tab(url: &str) -> bool {
    matches!(omnibox::internal_page(url), Some("newtab") | Some(""))
}

/// What a tab is called in the dock and in the window title.
fn label(i18n: &I18n, tab: &Tab) -> String {
    match omnibox::internal_page(&tab.url) {
        Some("newtab") | Some("") => i18n.t("tab.new").to_string(),
        Some("settings") => i18n.t("settings.title").to_string(),
        Some("tasks") => i18n.t("tasks.title").to_string(),
        Some("history") => i18n.t("history.title").to_string(),
        Some("downloads") => i18n.t("downloads.title").to_string(),
        Some("extensions") => i18n.t("ext.title").to_string(),
        Some("passwords") => i18n.t("passwords.title").to_string(),
        Some("feedback") => i18n.t("feedback.title").to_string(),
        Some(page) => page.to_string(),
        None => tab.label(),
    }
}

/// What shows behind a page until it paints: our pages' colour (the new tab
/// page has its own under a store theme, D-082), white for the web (pages
/// assume it).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Grounds {
    pages: (u8, u8, u8),
    new_tab: (u8, u8, u8),
}

impl Grounds {
    fn of(pages: &Theme, new_tab: &Theme) -> Self {
        let rgb = |t: &Theme| (t.bg_top.0, t.bg_top.1, t.bg_top.2);
        Self { pages: rgb(pages), new_tab: rgb(new_tab) }
    }
}

fn page_background(grounds: &Grounds, url: &str) -> (u8, u8, u8) {
    match omnibox::internal_page(url) {
        Some("newtab") => grounds.new_tab,
        Some(_) => grounds.pages,
        None => (255, 255, 255),
    }
}

fn css(c: Rgba) -> String {
    format!("rgba({},{},{},{:.3})", c.0, c.1, c.2, c.3 as f32 / 255.0)
}

fn window_theme(mode: ThemeMode) -> Option<WindowTheme> {
    match mode {
        ThemeMode::System => None,
        ThemeMode::Light => Some(WindowTheme::Light),
        ThemeMode::Dark => Some(WindowTheme::Dark),
    }
}

/// A saved window position is only used if its title bar would be on a
/// screen that still exists.
fn on_some_monitor(el: &ActiveEventLoop, g: &WindowGeometry) -> bool {
    let (x, y) = (g.x + 80, g.y + 20);
    el.available_monitors().any(|m| {
        let (p, s) = (m.position(), m.size());
        x >= p.x && x < p.x + s.width as i32 && y >= p.y && y < p.y + s.height as i32
    })
}

/// The key as the shortcut table knows it. A Latin letter the layout
/// produces wins (AZERTY, QWERTZ, Dvorak); otherwise the key's position
/// decides, so shortcuts also work on layouts without Latin letters.
fn key_of(event: &KeyEvent) -> Option<keys::Key> {
    if let LogicalKey::Character(s) = &event.logical_key {
        let mut chars = s.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if c.is_ascii_alphabetic() {
                return Some(keys::Key::Letter(c.to_ascii_uppercase()));
            }
        }
    }
    if let PhysicalKey::Code(code) = event.physical_key {
        // winit's key codes print as the W3C names `from_code` understands.
        return keys::Key::from_code(&format!("{code:?}"));
    }
    // A key without a position (a program typed it and gave none): go by
    // its meaning. The named keys we know are called the same either way.
    match &event.logical_key {
        LogicalKey::Named(named) => keys::Key::from_code(&format!("{named:?}")),
        LogicalKey::Character(s) => match s.as_str() {
            "," => Some(keys::Key::Comma),
            "[" => Some(keys::Key::BracketLeft),
            "]" => Some(keys::Key::BracketRight),
            digit => digit.parse::<u8>().ok().filter(|n| *n <= 9).map(keys::Key::Digit),
        },
        _ => None,
    }
}

/// The key as the address field knows it, if it is an editing key.
fn edit_key(event: &KeyEvent, key: Option<keys::Key>, chord: Chord) -> Option<EditKey> {
    let mac = cfg!(target_os = "macos");
    if chord.primary && !chord.alt {
        match key {
            Some(keys::Key::Letter('A')) => return Some(EditKey::SelectAll),
            Some(keys::Key::Letter('C')) => return Some(EditKey::Copy),
            Some(keys::Key::Letter('X')) => return Some(EditKey::Cut),
            Some(keys::Key::Letter('V')) => return Some(EditKey::Paste),
            _ => {}
        }
    }
    let LogicalKey::Named(named) = &event.logical_key else { return None };
    Some(match named {
        // Outside macOS, Alt with an arrow is Back or Forward.
        NamedKey::ArrowLeft | NamedKey::ArrowRight if chord.alt && !mac => return None,
        NamedKey::ArrowLeft if mac && chord.primary => EditKey::Home,
        NamedKey::ArrowRight if mac && chord.primary => EditKey::End,
        NamedKey::ArrowLeft => EditKey::Left,
        NamedKey::ArrowRight => EditKey::Right,
        NamedKey::Home => EditKey::Home,
        NamedKey::End => EditKey::End,
        NamedKey::ArrowUp => EditKey::Up,
        NamedKey::ArrowDown => EditKey::Down,
        NamedKey::Backspace => EditKey::Backspace,
        NamedKey::Delete => EditKey::Delete,
        NamedKey::Enter => EditKey::Enter,
        NamedKey::Escape => EditKey::Escape,
        _ => return None,
    })
}

impl App {
    /// `dirs`: the profile, whose folder is there.
    pub fn new(args: Args, dirs: DataDirs, proxy: EventLoopProxy<UserEvent>) -> Self {
        trace::note("loop-ready");
        // Looked up while the window is being made: the first picture does
        // not wait for them.
        let (found, more_fonts) = channel();
        let wake = proxy.clone();
        std::thread::spawn(move || {
            let _ = found.send(MoreFonts::find());
            let _ = wake.send_event(UserEvent::MoreFonts);
        });
        let incognito = args.incognito;
        let freeze_after = args.freeze_after.map_or(naps::FREEZE_AFTER, Duration::from_secs);
        let nap_quiet = args.nap_quiet;
        // An incognito window borrows the person's settings, in a dark coat,
        // and keeps no history.
        let settings = match incognito {
            true => Settings { theme: ThemeMode::Dark, ..Settings::load(&DataDirs::resolve(args.data_dir.clone()).settings()) },
            false => Settings::load(&dirs.settings()),
        };
        let i18n = I18n::new(&settings.language);
        let history = if incognito { History::default() } else { History::load(&dirs.history()) };
        let site_icons = if incognito { SiteIcons::default() } else { SiteIcons::load(&dirs.site_icons()) };
        let downloads = if incognito { Default::default() } else { skanpro_core::downloads::Downloads::load(&dirs.downloads()) };
        // Shield starts building its engine now, beside everything else:
        // by the time a page asks, it is there.
        let wake = proxy.clone();
        let shield = Runtime::start(dirs.shield(), shield::find_pack(), &settings.shield, !args.no_updates && !incognito, move |news| {
            let _ = wake.send_event(UserEvent::Shield(news));
        });
        trace::note("shield-started");
        let updater = updates::start(&args, incognito, proxy.clone());
        let extensions = extensions::start(&args, incognito, &dirs);
        let zoom = Self::load_zoom(&args, &dirs, &settings);
        let pins = Self::load_pins(&args, &dirs);
        let now = Instant::now();
        Self {
            args,
            proxy: proxy.clone(),
            dirs,
            incognito,
            settings,
            i18n,
            history,
            site_icons,
            downloads,
            download_keys: HashMap::new(),
            downloads_shown: false,
            history_panel: Default::default(),
            page_key: crate::wallpaper::token(),
            downloads_told_at: None,
            downloads_query: String::new(),
            retry_tabs: Vec::new(),
            downloads_missing: HashSet::new(),
            looking_for_missing: false,
            shield,
            shield_refreshing: false,
            shield_refresh_failed: false,
            tabs: TabStrip::new(),
            ui: None,
            clipboard: SystemClipboard::default(),
            mods: ModifiersState::empty(),
            pointer: (-1.0, -1.0),
            pointer_window: None,
            panel_was_open: false,
            menu: None,
            window_focused: false,
            click: None,
            cursor: CursorKind::Default,
            title: String::new(),
            last_tick: now,
            next_frame: now,
            frame: Duration::from_micros(16_667),
            screen: None,
            frame_blank: None,
            moving: false,
            save_at: None,
            count_save_at: None,
            zoom,
            zoom_save_at: None,
            pins,
            pins_save_at: None,
            pin_icons: HashMap::new(),
            pin_link: None,
            pin_presses: 0,
            first_post: None,
            geometry: None,
            scale: 1.0,
            frame_pointer: false,
            fullscreen: None,
            traced: (String::new(), String::new(), String::new(), String::new()),
            more_fonts: Some(more_fonts),
            icons: HashMap::new(),
            tops: HashMap::new(),
            asker: crate::suggest::Asker::new(proxy.clone()),
            dislikes: crate::dislikes::Dislikes::new(proxy.clone()),
            writer: skanpro_core::writer::Writer::new(Box::new(|path, bytes, took, failed| {
                if trace::on() {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    trace::note(&format!("file-written\t{name}\t{bytes}\t{:.1}\t{}", took.as_secs_f64() * 1000.0, if failed.is_some() { "failed" } else { "ok" }));
                }
            })),
            cookie_fixes: HashMap::new(),
            naps: Naps::new(freeze_after),
            busy: crate::tasks::Busy::new(),
            nap_quiet,
            coming_back: None,
            sleep_check_at: None,
            sampler: crate::tasks::Sampler::new(),
            mini: Default::default(),
            shown: None,
            dock_peek: false,
            retuck_at: None,
            press_up_since: None,
            typed_now: String::new(),
            suggestions: Vec::new(),
            newtab: Default::default(),
            updater,
            update_news: None,
            extensions,
            wallpapers: Default::default(),
            corner: Default::default(),
            passwords: Default::default(),
            video: Default::default(),
            tab_videos: HashMap::new(),
            left_pages: HashMap::new(),
            pages_kept: HashSet::new(),
            video_look: None,
            video_number: 0,
            video_picked: None,
            grounds: Grounds::default(),
        }
    }

    /// Hand the shell the fonts to fall back on, if they have been found.
    fn add_more_fonts(&mut self) {
        let Some(ui) = &mut self.ui else { return };
        if let Some(more) = self.more_fonts.as_ref().and_then(|found| found.try_recv().ok()) {
            ui.shell.add_fonts(more);
            self.more_fonts = None;
            trace::note("more-fonts");
        }
    }

    fn placeholder(&self) -> String {
        self.i18n.tf("address.placeholder", &[("engine", omnibox::engine(&self.settings.search_engine).name)])
    }

    fn wants_dark(&self, window: &Window) -> bool {
        match self.settings.theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => window.theme() == Some(WindowTheme::Dark),
        }
    }

    // ----- startup -----

    fn open_window(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let session = Session::load(&self.dirs.session());
        let saved = session.window.filter(|g| g.width >= MIN_SIZE.0 && g.height >= MIN_SIZE.1);
        // `--window-size` (tests, screenshots) wins over what was remembered.
        let (size, position, maximized) = match (self.args.window_size, saved) {
            (Some(size), _) => (size, None, false),
            (None, Some(g)) => ((g.width, g.height), on_some_monitor(el, &g).then_some(PhysicalPosition::new(g.x, g.y)), g.maximized),
            (None, None) => (DEFAULT_SIZE, None, false),
        };
        self.geometry = saved;

        // Born hidden: the window is sized and placed before anyone sees it.
        let attrs = Window::default_attributes()
            .with_title("SKANPro")
            .with_min_inner_size(LogicalSize::new(MIN_SIZE.0, MIN_SIZE.1))
            .with_inner_size(LogicalSize::new(size.0, size.1))
            .with_theme(window_theme(self.settings.theme))
            .with_visible(false);
        let window = Rc::new(el.create_window(platform::window_attributes(attrs)).map_err(|e| e.to_string())?);
        platform::window_created(&window, &self.proxy);
        platform::place(&window, LogicalSize::new(f64::from(size.0), f64::from(size.1)), position);
        trace::note("window-created");
        self.screen_seen(window.current_monitor());

        let scale = window.scale_factor();
        let size = window.inner_size().to_logical::<f32>(scale);
        let dark = self.wants_dark(&window);
        let theme = self.shell_theme(dark);
        self.grounds = Grounds::of(&self.pages_theme(&theme, ""), &self.pages_theme(&theme, "newtab"));
        trace::note("colours-read");
        let overlay = platform::Overlay::new(el, &window);
        let suggest_overlay = if overlay.is_some() { platform::Overlay::new(el, &window) } else { None };
        let panel_overlay = if overlay.is_some() { platform::Overlay::new(el, &window) } else { None };
        let keys_overlay = if overlay.is_some() { platform::Overlay::new(el, &window) } else { None };
        let mut shell = Shell::new(ShellOptions {
            caption_buttons: platform::caption_buttons(),
            left_inset: platform::left_inset(),
            theme,
            metrics: DockMetrics::new(self.settings.dock_size, self.settings.dock_compact),
            reduce_motion: self.settings.reduce_motion,
            placeholder: self.placeholder(),
            floating_dock: overlay.is_some(),
        });
        shell.resize(size.width, size.height, scale as f32);
        trace::note("shell-ready");
        let presenter = Presenter::new(window.clone()).map_err(|e| e.to_string())?;
        trace::note("surface-ready");
        let mut labels = json!({ "open": self.i18n.t("mini.button.open"), "back": self.i18n.t("mini.button.back") });
        // The switch on videos (D-172), where there is a mini player: its
        // words, the colour it shows when on, and the key (D-173).
        if platform::has_mini_player() {
            if let Some(labels) = labels.as_object_mut() {
                let accent = self.accent(true).map_or_else(String::new, |c| format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2));
                labels.extend([
                    ("auto".to_string(), json!(self.i18n.t("mini.auto"))),
                    ("auto_on".to_string(), json!(self.i18n.t("mini.auto.on"))),
                    ("auto_off".to_string(), json!(self.i18n.t("mini.auto.off"))),
                    ("accent".to_string(), json!(accent)),
                    ("key".to_string(), json!(self.page_key)),
                ]);
            }
        }
        if let (Some(labels), Value::Object(video)) = (labels.as_object_mut(), self.video_labels(overlay.is_some())) {
            labels.extend(video);
        }
        let mut host = TabHost::new(window.clone(), self.proxy.clone(), self.dirs.webview(), self.incognito, self.shield.clone(), &self.args.sound_from, crate::web::page_script(&labels));
        host.set_insets(shell.top_height(), shell.page_bottom());
        host.set_language(skanpro_core::i18n::engine_tag(&self.settings.language));
        // The pages' right-click menus are ours where the shell can put
        // menus over the page (D-089).
        platform::take_page_menus(panel_overlay.is_some());
        host.set_download_rule(self.download_rule());
        self.scale = scale;
        self.ui = Some(Ui { popup: None, host, presenter, shell, overlay, suggest_overlay, panel_overlay, keys_overlay, window });
        trace::note("host-ready");
        self.push_pins();
        if let Some(ui) = &mut self.ui {
            ui.shell.set_pins_always(self.settings.pins_shown);
        }
        self.add_more_fonts();
        self.apply_wallpaper();

        // After an update the tabs come back whatever the setting says: the
        // person only pressed the update button. Otherwise closing SKANPro
        // ended them (D-140): they wait behind "Reopen closed tab", the one
        // that was in front first, and nothing of them loads.
        let last_time = session.tabs.iter().filter(|t| is_web(&t.url) || omnibox::is_internal(&t.url));
        if self.settings.reopen_tabs || self.args.after_update {
            for t in last_time {
                let id = self.tabs.open(&t.url, &t.title, Placement::End, false);
                // Restored tabs load when they are first shown.
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.asleep = true;
                }
            }
            if let Some(id) = self.tabs.tabs().get(session.active).or(self.tabs.tabs().last()).map(|t| t.id) {
                self.tabs.activate(id);
            }
        } else {
            let mut waiting: Vec<_> = last_time.enumerate().collect();
            // The tab in front last goes last, so that it comes back first.
            if let Some(at) = waiting.iter().position(|(index, _)| *index == session.active) {
                let front = waiting.remove(at);
                waiting.push(front);
            }
            for (index, t) in waiting {
                self.tabs.remember_closed(&t.url, &t.title, index);
            }
        }
        for input in std::mem::take(&mut self.args.open) {
            if let Some(target) = omnibox::resolve(&input, &self.settings.search_engine) {
                self.tabs.open(&target.into_url(), "", Placement::End, true);
            }
        }
        if self.tabs.is_empty() {
            self.tabs.open(&omnibox::internal_url("newtab"), "", Placement::End, true);
        }
        // The chrome, tabs and all, is on screen before the engine has even
        // started; the pages follow.
        self.sync();
        trace::note("laid-out");
        if let Some(ui) = &self.ui {
            platform::show(&ui.window, maximized);
        }
        trace::note("on-screen");
        self.on_resize();
        trace::note("window-shown");
        self.show_active();
        // The engine runs now (the first view started it).
        self.begin_extensions();
        // Another browser followed is looked at in a moment (D-113).
        self.follow_start();
        Ok(())
    }

    // ----- sleeping tabs -----

    /// A tab out of sight whose page keeps the processor busy naps a few
    /// seconds after it went (D-086): its page keeps everything and wakes
    /// as it was, without loading again. A quiet page stays awake. A tab out
    /// of sight longer than the setting says gives its page back: the
    /// engine's process for it ends and its memory with it; the tab stays
    /// in the dock and loads again when it is shown. Neither happens to a
    /// tab that plays sound or whose video is in the mini player (`naps`
    /// says what else keeps a page awake). With the setting off, neither
    /// happens at all.
    fn put_tabs_to_sleep(&mut self, now: Instant) {
        self.sleep_check_at = None;
        let Some(ui) = &self.ui else { return };
        let pages = self.pages(&ui.host.ids());
        let went = self.naps.look(&pages, self.tabs.active(), now);
        let limit = self.sleep_limit();
        let due = self.naps.due(&pages, now, limit);
        if self.nap_quiet {
            for id in due.nap {
                self.nap(id);
            }
        } else if limit.is_some() && (went || !due.nap.is_empty()) {
            // Whether a page out of sight is busy takes two looks at the
            // engine's processes: one after it went, one when it may nap
            // (`judge`).
            self.look_at_processes();
        }
        let Some(ui) = &mut self.ui else { return };
        let slept = !due.sleep.is_empty();
        for id in due.sleep {
            ui.host.destroy(id);
            self.zoom.gone(id);
            self.naps.slept(id);
            if let Some(tab) = self.tabs.get_mut(id) {
                tab.asleep = true;
                tab.loading = false;
            }
            trace::note(&format!("tab-slept\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
        }
        let ids = ui.host.ids();
        let pages = self.pages(&ids);
        self.sleep_check_at = self.naps.next(&pages, now, limit);
        if slept {
            self.sync();
        }
    }

    /// Ask the engine to freeze a tab's page; its answer comes as
    /// `UserEvent::Frozen`.
    fn nap(&mut self, id: TabId) {
        let Some(ui) = &self.ui else { return };
        self.naps.asked(id);
        let proxy = self.proxy.clone();
        ui.host.freeze(id, Box::new(move |frozen| {
            let _ = proxy.send_event(UserEvent::Frozen(id, frozen));
        }));
    }

    /// Measure the engine's processes; the answer comes as `UserEvent::Busy`.
    fn look_at_processes(&self) {
        let Some(ui) = &self.ui else { return };
        let proxy = self.proxy.clone();
        ui.host.processes(Box::new(move |procs| {
            let _ = proxy.send_event(UserEvent::Busy(procs));
        }));
    }

    /// The engine's processes, measured (D-086): of the pages out of sight
    /// that may nap now, those that keep the processor busy nap, the quiet
    /// ones are looked at again later, and one whose time out of sight has
    /// no look yet is looked at again in a moment. Every look is where the
    /// next one counts from. Engines that cannot say which process serves
    /// which page (WebKit) let no page nap.
    fn judge(&mut self, procs: Vec<crate::tasks::ProcessUse>) {
        use crate::tasks::Share;
        let now = Instant::now();
        let Some(ui) = &self.ui else { return };
        let ids = ui.host.ids();
        let pages = self.pages(&ids);
        let due = self.naps.due(&pages, now, self.sleep_limit());
        let frames: Vec<(TabId, u32)> = ids.iter().filter(|id| self.naps.out_of_sight_since(**id).is_some()).filter_map(|id| ui.host.frame_id(*id).map(|frame| (*id, frame))).collect();
        let hidden: Vec<u32> = frames.iter().map(|(_, frame)| *frame).collect();
        let judged: Vec<(TabId, Share)> = due
            .nap
            .iter()
            .map(|id| {
                let frame = frames.iter().find(|(tab, _)| tab == id).map(|(_, frame)| *frame);
                let share = match (frame, self.naps.out_of_sight_since(*id)) {
                    (Some(frame), Some(since)) => self.busy.share(&procs, frame, &hidden, since, now),
                    _ => Share::Unknown,
                };
                (*id, share)
            })
            .collect();
        for (id, share) in judged {
            if trace::on() {
                let said = match share {
                    Share::Of(share) => format!("{:.2}", share * 100.0),
                    Share::NotYet => "not-yet".into(),
                    Share::Unknown => "unknown".into(),
                };
                trace::note(&format!("tab-cpu\t{}\t{said}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
            }
            match share {
                Share::Of(share) if share >= naps::BUSY_SHARE => self.nap(id),
                Share::NotYet => self.naps.not_judged(id, now),
                _ => self.naps.quiet(id, now),
            }
        }
        self.busy.note(&procs, now);
        self.look_at_tabs_soon();
    }

    /// The tabs with a page, as the naps need to know them.
    fn pages(&self, ids: &[TabId]) -> Vec<naps::Page> {
        ids.iter()
            .filter_map(|id| {
                let tab = self.tabs.get(*id)?;
                Some(naps::Page { id: *id, in_use: tab.audible || self.mini.holds(*id), loading: tab.loading, ours: omnibox::is_internal(&tab.url) })
            })
            .collect()
    }

    /// The setting's time out of sight before a tab gives its page back;
    /// none while tab sleep is off.
    fn sleep_limit(&self) -> Option<Duration> {
        self.settings.sleep_tabs.then(|| Duration::from_secs(u64::from(self.settings.discard_after_minutes) * 60))
    }

    /// Something changed that may let a tab out of sight nap or sleep, or
    /// keep it awake: look at them at the next turn of the loop.
    fn look_at_tabs_soon(&mut self) {
        self.sleep_check_at = Some(Instant::now());
    }

    /// The pointer came onto a napping tab's tile, or Ctrl went down for a
    /// change of tabs: wake its page now, so that it is awake by the click
    /// or the key (D-086); resuming takes the engine milliseconds, the hand
    /// takes longer. Should it stay out of sight, it naps again.
    fn wake_ahead(&mut self, id: TabId, why: &str) {
        if self.tabs.active() == Some(id) || !self.naps.wake(id, Instant::now()) {
            return;
        }
        if let Some(ui) = &self.ui {
            ui.host.wake(id);
        }
        if trace::on() {
            trace::note(&format!("tab-woken\t{}\t{why}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
        }
        self.look_at_tabs_soon();
    }

    /// Ctrl went down, in a page or in the browser: Ctrl+Tab or
    /// Ctrl+Shift+Tab (Ctrl+PgDn, Ctrl+PgUp) may follow, or Ctrl+W, after
    /// which a neighbour comes to the front (D-086).
    fn ctrl_down(&mut self) {
        let next = self.tabs.neighbour(true);
        let before = self.tabs.neighbour(false);
        for id in [next, before].into_iter().flatten() {
            self.wake_ahead(id, "ctrl");
        }
    }

    /// A page says it keeps a line open to its site, or may show
    /// notifications (D-086): it does not nap out of sight until it loads
    /// another page. `why` is for the trace.
    fn keep_awake(&mut self, id: TabId, why: &str) {
        if self.naps.keep_awake(id) && trace::on() {
            trace::note(&format!("tab-live\t{}\t{why}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
        }
    }

    // ----- suggestions -----

    /// The address bar holds `typed` now: show what history knows at once,
    /// and ask the search engine for the rest.
    fn query(&mut self, typed: String) {
        let floats = self.ui.as_ref().is_some_and(|ui| ui.shell.dock_floats());
        if !floats {
            return;
        }
        self.typed_now = typed;
        self.show_suggestions(&[]);
        if let Some(url) = skanpro_core::suggest::engine_url(&self.settings.search_engine, &self.typed_now) {
            self.asker.ask(&self.typed_now, url);
        }
    }

    fn show_suggestions(&mut self, searches: &[String]) {
        let visits = skanpro_core::suggest::visits(&self.history, &self.typed_now, 2);
        self.suggestions = skanpro_core::suggest::rows(&self.typed_now, visits, searches);
        let engine = omnibox::engine(&self.settings.search_engine).name;
        let search_with = self.i18n.tf("address.search_with", &[("engine", engine)]);
        let rows = self
            .suggestions
            .iter()
            .map(|row| match row {
                skanpro_core::suggest::Row::Visit { title, url } => {
                    let shown = omnibox::editable(url);
                    let shown = shown.strip_prefix("www.").unwrap_or(&shown).trim_end_matches('/').to_string();
                    if title.trim().is_empty() {
                        SuggestRow { main: shown, detail: String::new(), page: true }
                    } else {
                        SuggestRow { main: title.clone(), detail: shown, page: true }
                    }
                }
                skanpro_core::suggest::Row::Search(q) => SuggestRow { main: q.clone(), detail: search_with.clone(), page: false },
            })
            .collect();
        if trace::on() {
            trace::note(&format!("suggestions\t{}\t{}", self.typed_now.chars().count(), self.suggestions.len()));
        }
        if let Some(ui) = &mut self.ui {
            ui.shell.set_suggestions(rows);
        }
    }

    // ----- drawing -----

    fn paint(&mut self, force: bool) {
        let Some(ui) = &mut self.ui else { return };
        let repainted = if ui.shell.needs_paint() { ui.shell.paint() } else { (false, false) };
        // The panel closes in many ways (a press beside it, on the shield
        // button, a change of tab, the keyboard going elsewhere): said once.
        let panel_open = ui.shell.panel_open();
        if std::mem::replace(&mut self.panel_was_open, panel_open) && !panel_open {
            trace::note("panel\tclosed");
        }
        if repainted.0 && platform::caption_buttons() {
            // What was drawn is what the frame's hit test goes by.
            platform::set_frame_map(&ui.window, ui.shell.frame_map());
        }
        if repainted.0 && trace::on() {
            let parts: serde_json::Map<String, Value> =
                ui.shell.top_parts().into_iter().map(|(name, r)| (name, json!([r.x, r.y, r.w, r.h]))).collect();
            let top = json!({ "scale": ui.window.scale_factor(), "height": ui.shell.top_height(), "parts": parts }).to_string();
            if top != self.traced.0 {
                trace::note(&format!("top\t{top}"));
                self.traced.0 = top;
            }
        }
        let url = self.tabs.active_tab().map_or("", |t| t.url.as_str());
        let (r, g, b) = if self.fullscreen.is_some() { (0, 0, 0) } else { page_background(&self.grounds, url) };
        let fill = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
        ui.presenter.present(&ui.shell, repainted, fill, force);
        if let Some(overlay) = &mut ui.overlay {
            if repainted.1 || force {
                overlay.present(ui.shell.dock_pixels());
            }
        }
        if let Some(overlay) = &mut ui.panel_overlay {
            let fresh = ui.shell.take_panel_fresh();
            match ui.shell.panel_rect() {
                Some(r) => {
                    if fresh || force {
                        let scale = ui.window.scale_factor() as f32;
                        let px = ui.shell.panel_pixels();
                        overlay.place((r.x * scale).round() as i32, (r.y * scale).round() as i32, px.width(), px.height());
                        overlay.present(px);
                    }
                    overlay.set_visible(true);
                }
                None => overlay.set_visible(false),
            }
        }
        if let Some(overlay) = &mut ui.keys_overlay {
            let fresh = ui.shell.take_keys_fresh();
            match ui.shell.keys_rect() {
                Some(r) => {
                    if fresh || force {
                        let scale = ui.window.scale_factor() as f32;
                        let px = ui.shell.keys_pixels();
                        overlay.place((r.x * scale).round() as i32, (r.y * scale).round() as i32, px.width(), px.height());
                        overlay.present(px);
                    }
                    overlay.set_visible(true);
                }
                None => overlay.set_visible(false),
            }
        }
        if let Some(overlay) = &mut ui.suggest_overlay {
            let fresh = ui.shell.take_suggest_fresh();
            match ui.shell.suggest_rect() {
                Some(r) => {
                    if fresh || force {
                        let scale = ui.window.scale_factor() as f32;
                        let px = ui.shell.suggest_pixels();
                        overlay.place((r.x * scale).round() as i32, (r.y * scale).round() as i32, px.width(), px.height());
                        overlay.present(px);
                    }
                    overlay.set_visible(true);
                }
                None => overlay.set_visible(false),
            }
        }
    }

    /// Put the dock's window where the dock is: along the bottom of the
    /// window, over the page, and only while the bars are shown.
    fn place_overlay(&mut self) {
        let Some(ui) = &mut self.ui else { return };
        let Some(overlay) = &mut ui.overlay else { return };
        let size = ui.window.inner_size();
        let dock = ui.shell.dock_pixels();
        let shown = ui.shell.dock_height() > 0.0;
        if shown {
            overlay.place(0, size.height as i32 - dock.height() as i32, dock.width(), dock.height());
        }
        overlay.set_visible(shown);
    }

    /// The colour the top bar's ground takes from the page in front
    /// (D-092): only a web page's, only while the tab shows the site that
    /// told it, and not under a theme from the store (whose own colours are
    /// the point of it) or with the setting off.
    fn band(&self) -> Option<Rgba> {
        if !self.settings.top_follows_page || self.store_theme().is_some() {
            return None;
        }
        let tab = self.tabs.active_tab()?;
        if !is_web(&tab.url) {
            return None;
        }
        let (site, colour) = self.tops.get(&tab.id)?;
        (omnibox::host(&tab.url).as_deref() == Some(site.as_str())).then_some(*colour)
    }

    /// Bring the shell up to date with the tabs.
    fn sync(&mut self) {
        let zoom = self.tabs.active().and_then(|id| self.zoom_badge(id));
        let video_button = self.video_button_wanted();
        let band = self.band();
        let Some(ui) = &mut self.ui else { return };
        ui.shell.set_video_button(video_button);
        let views: Vec<TabView> = self
            .tabs
            .tabs()
            .iter()
            .map(|t| TabView {
                id: t.id,
                label: label(&self.i18n, t),
                url: t.url.clone(),
                loading: t.loading,
                asleep: t.asleep,
                audible: t.audible,
            })
            .collect();
        ui.shell.set_tabs(&views, self.tabs.active());
        // A tile that is new in the dock gets the icon its tab already had.
        for (id, icon) in &self.icons {
            ui.shell.set_icon(*id, Some(icon.clone()));
        }
        let active = self.tabs.active_tab();
        ui.shell.set_page(active.map_or_else(PageState::default, |t| PageState {
            url: t.url.clone(),
            loading: t.loading,
            can_back: t.can_go_back,
            can_forward: t.can_go_forward,
            blocked: t.blocked,
            shield_on: self.shield.active_on(&t.url),
            zoom,
            band,
            pinned: self.pins.find(&t.url).is_some(),
            can_pin: self.pins.can_pin(&t.url),
        }));
        let app = if self.incognito { format!("SKANPro ({})", self.i18n.t("window.incognito")) } else { "SKANPro".to_string() };
        let title = match active {
            Some(t) if !is_new_tab(&t.url) => format!("{} - {app}", label(&self.i18n, t)),
            _ => app,
        };
        if title != self.title {
            ui.window.set_title(&title);
            self.title = title;
        }
        if ui.shell.panel_open() {
            let info = self.shield_info();
            if let Some(ui) = &mut self.ui {
                ui.shell.update_panel(info);
            }
        }
        self.refresh_add_pill();
        self.video_follow_tab();
        if trace::on() {
            let tabs = format!("tabs\t{}\tactive\t{}", self.tabs.len(), self.tabs.active_index().map_or(-1, |i| i as i64));
            if tabs != self.traced.1 {
                trace::note(&tabs);
                self.traced.1 = tabs;
            }
        }
        self.trace_dock();
    }

    /// Something worth remembering changed: save soon.
    fn touch(&mut self) {
        if self.save_at.is_none() {
            self.save_at = Some(Instant::now() + SAVE_DELAY);
        }
    }

    fn save(&mut self) {
        self.save_at = None;
        if self.incognito {
            return;
        }
        let session = Session {
            tabs: self.tabs.tabs().iter().map(|t| SessionTab { url: t.url.clone(), title: t.title.clone() }).collect(),
            active: self.tabs.active_index().unwrap_or(0),
            window: self.geometry,
        };
        // What is written is made here; the writing, which waits for the
        // disk, is done by the writer's thread (D-142).
        let began = Instant::now();
        self.writer.write(self.dirs.session(), session.bytes());
        // What fell out of the history goes into its archive before the
        // history is written without it (D-146).
        if let Some(lines) = self.history.take_retired() {
            self.writer.append(self.dirs.history_archive(), lines);
        }
        if let Some(bytes) = self.history.to_save() {
            self.writer.write(self.dirs.history(), bytes);
        }
        if let Some(bytes) = self.site_icons.to_save() {
            self.writer.write(self.dirs.site_icons(), bytes);
        }
        if let Some(bytes) = self.downloads.to_save() {
            self.writer.write(self.dirs.downloads(), bytes);
        }
        if trace::on() {
            trace::note(&format!("save-handed\t{:.2}", began.elapsed().as_secs_f64() * 1000.0));
        }
    }

    fn quit(&mut self, el: &ActiveEventLoop) {
        self.shut();
        el.exit();
    }

    /// The window goes, and what was open is written down. Then SKANPro
    /// waits for the engine to end, out of sight (D-140): closing SKANPro
    /// ends everything of it, and a SKANPro started right after gets an
    /// engine of its own instead of the one still winding down (Windows'
    /// Task Manager then names that one "WebView2 Manager", not SKANPro).
    fn shut(&mut self) {
        let Some(ui) = &self.ui else { return };
        // Whoever starts SKANPro from now on gets a new one.
        platform::stop_listening();
        ui.window.set_visible(false);
        let engine = ui.host.engine_pid();
        self.save();
        self.save_zoom();
        self.save_pins();
        self.shield.stop();
        // The views close, and with the last one the engine winds down.
        self.ui = None;
        if let Some(pid) = engine {
            let began = Instant::now();
            let ended = platform::wait_for_engine(pid, ENGINE_END_WAIT);
            trace::note(&format!("engine-ended\t{}\t{:.0}", if ended { "yes" } else { "not yet" }, began.elapsed().as_secs_f64() * 1000.0));
        }
        // The files handed to the writer were written meanwhile; what is
        // left is waited for here.
        if !self.writer.flush(ENGINE_END_WAIT) {
            eprintln!("skanpro: the last files were not written in time");
        }
        // Nothing is left to do: nothing may keep the process now.
        crate::ending::reached(crate::ending::SHUT);
        crate::ending::watch(ENDING_WAIT);
    }

    // ----- tabs -----

    fn ensure_view(&mut self, id: TabId) {
        if self.ui.as_ref().is_none_or(|ui| ui.host.has(id)) {
            return;
        }
        let Some(url) = self.tabs.get(id).map(|tab| tab.url.clone()) else { return };
        let zoom = self.zoom_for_new_view(id, &url);
        let post = self.first_post.take_if(|(tab, _)| *tab == id).map(|(_, post)| post);
        let Some(ui) = &mut self.ui else { return };
        let Some(tab) = self.tabs.get_mut(id) else { return };
        tab.asleep = false;
        tab.loading = true;
        let began = Instant::now();
        if let Err(e) = ui.host.create(id, &tab.url, page_background(&self.grounds, &tab.url), zoom, post) {
            tab.loading = false;
            eprintln!("skanpro: could not open a page view: {e}");
        }
        // The first one takes the engine's start-up with it.
        trace::note(&format!("view-created\t{:.1}", began.elapsed().as_secs_f64() * 1000.0));
    }

    // ----- the dock stepping aside (D-070) -----

    /// The page wants its bottom: the floating dock goes down below the
    /// window's edge and leaves a handle. Not over the new tab page, where
    /// nothing lies under it, nor while a page fills the screen.
    fn tuck_dock(&mut self, why: &str) {
        if !self.settings.dock_tuck || self.fullscreen.is_some() || self.tabs.active_tab().is_none_or(|t| is_new_tab(&t.url)) {
            return;
        }
        let Some(ui) = &mut self.ui else { return };
        if ui.shell.dock_held() {
            // A tab is being dragged, or a button held on the dock: it
            // stays (D-162).
            trace::note(&format!("dock-tuck\theld\t{why}"));
            return;
        }
        self.dock_peek = false;
        self.retuck_at = None;
        if ui.shell.dock_floats() && !ui.shell.dock_tucked() {
            ui.shell.set_dock_tucked(true);
            trace::note(&format!("dock-tuck\ttucked\t{why}"));
        }
    }

    /// The dock comes back and stays.
    fn show_dock(&mut self, why: &str) {
        self.dock_peek = false;
        self.retuck_at = None;
        let Some(ui) = &mut self.ui else { return };
        if ui.shell.dock_tucked() {
            ui.shell.set_dock_tucked(false);
            trace::note(&format!("dock-tuck\tshown\t{why}"));
        }
    }

    /// The pointer came to the window's bottom edge or onto the handle: the
    /// dock comes up for a look, and goes down again soon after the pointer
    /// has gone elsewhere.
    fn peek_dock(&mut self, why: &str) {
        let Some(ui) = &mut self.ui else { return };
        if !ui.shell.dock_tucked() {
            return;
        }
        ui.shell.set_dock_tucked(false);
        self.dock_peek = true;
        self.retuck_at = Some(Instant::now() + PEEK_STAYS);
        trace::note(&format!("dock-tuck\tpeek\t{why}"));
    }

    /// Put the active tab on screen and the keyboard where it belongs.
    fn show_active(&mut self) {
        let Some(id) = self.tabs.active() else { return };
        if self.fullscreen.is_some_and(|tab| tab != id) {
            self.end_fullscreen();
        }
        // A new tab's view is made first (90 ms on the test machine, the
        // window busy meanwhile): what is typed in that time waits for its
        // address bar, and so for its search box (D-130), instead of going
        // to the page left behind.
        if self.shown != Some(id) && self.tabs.get(id).is_some_and(|t| is_new_tab(&t.url)) {
            if let Some(ui) = &self.ui {
                ui.host.focus_shell();
                trace::note("newtab-hold");
            }
        }
        self.ensure_view(id);
        let from = self.shown.replace(id);
        if from != Some(id) {
            // In sight again: its time out of sight starts anew next time,
            // and the engine wakes a napping page by itself.
            let how = self.naps.shown(id).name();
            self.coming_back = Some((id, Instant::now(), how));
            // The one that went out of sight starts its time.
            self.look_at_tabs_soon();
        }
        if let Some(ui) = &mut self.ui {
            ui.host.show(id);
            // A page's window that was just made stands above the dock's.
            if let Some(overlay) = &ui.overlay {
                overlay.raise();
            }
            // Whatever was being typed belonged to the tab left behind, and
            // the panel spoke of its page.
            ui.shell.blur_address();
            if ui.shell.panel_open() {
                ui.shell.close_panel();
            }
        }
        if from != Some(id) {
            self.close_ext_popup("tab");
            self.passwords_tab_left();
        }
        self.sync();
        self.mini_on_switch(from, id);
        if from != Some(id) {
            self.show_dock("tab");
        }
        if self.tabs.get(id).is_some_and(|t| is_new_tab(&t.url)) {
            // The keyboard waits in the address bar until the page's own
            // search box can take it (D-130).
            self.focus_address();
            self.expect_new_tab_page(id);
        } else {
            self.give_keyboard();
        }
        self.touch();
    }

    fn activate(&mut self, id: TabId) {
        if self.tabs.active() != Some(id) && self.tabs.activate(id) {
            self.show_active();
        }
    }

    fn new_tab(&mut self) {
        self.tabs.open(&omnibox::internal_url("newtab"), "", Placement::End, true);
        self.show_active();
    }

    /// Another start of the program was asked to open these (addresses or
    /// things to search for) and has handed them over: a tab each, the last
    /// one in front. With nothing to open it only wanted the window, which
    /// it has brought forward itself.
    fn open_from_outside(&mut self, open: Vec<String>) {
        trace::note(&format!("handed\t{}", open.len()));
        if self.ui.is_none() {
            // Before there is a window: they open with it.
            self.args.open.extend(open);
            return;
        }
        let before = self.tabs.tabs().len();
        for input in open {
            if let Some(target) = omnibox::resolve(&input, &self.settings.search_engine) {
                self.tabs.open(&target.into_url(), "", Placement::End, true);
            }
        }
        if self.tabs.tabs().len() != before {
            self.show_active();
        }
    }

    /// A tab's page fills the screen (a video, usually), or none does.
    fn set_fullscreen(&mut self, tab: Option<TabId>) {
        if self.fullscreen == tab {
            return;
        }
        self.fullscreen = tab;
        trace::note(if tab.is_some() { "fullscreen\ton" } else { "fullscreen\toff" });
        let Some(ui) = &mut self.ui else { return };
        let on = tab.is_some();
        ui.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        ui.shell.set_hidden(on);
        ui.host.set_insets(ui.shell.top_height(), ui.shell.page_bottom());
        self.place_overlay();
        self.paint(true);
    }

    /// The browser takes the screen back. The page is told, so that it
    /// does not go on drawing as if it still had it.
    fn end_fullscreen(&mut self) {
        if let (Some(tab), Some(ui)) = (self.fullscreen, &self.ui) {
            ui.host.eval(tab, "if (document.fullscreenElement) document.exitFullscreen();");
        }
        self.set_fullscreen(None);
    }

    /// Show one of the browser's own pages, reusing its tab if it is open.
    fn open_internal(&mut self, page: &str) {
        if !INTERNAL_PAGES.contains(&page) {
            return;
        }
        match self.tabs.tabs().iter().find(|t| omnibox::internal_page(&t.url) == Some(page)).map(|t| t.id) {
            Some(id) => self.activate(id),
            None => {
                self.tabs.open(&omnibox::internal_url(page), "", Placement::End, true);
                self.show_active();
            }
        }
    }

    fn close_tab(&mut self, el: &ActiveEventLoop, id: TabId) {
        if self.tabs.len() == 1 && self.tabs.get(id).is_some() {
            // Closing the last tab closes the browser, which remembers that
            // tab like any other.
            self.quit(el);
            return;
        }
        self.drop_tab(id);
    }

    /// Close a tab that is not the last one.
    fn drop_tab(&mut self, id: TabId) {
        if self.tabs.len() < 2 {
            return;
        }
        let Some(outcome) = self.tabs.close(id) else { return };
        self.icons.remove(&id);
        self.tops.remove(&id);
        self.mini.gone(id);
        self.passwords_tab_gone(id);
        self.video_page_gone(id);
        self.left_pages.remove(&id);
        self.pages_kept.remove(&id);
        // Its page's menu goes with it (the engine has let go of it).
        if self.menu.as_ref().and_then(|menu| menu.page_tab()) == Some(id) {
            self.close_panel();
        }
        if self.shown == Some(id) {
            self.shown = None;
        }
        if let Some(ui) = &mut self.ui {
            ui.host.destroy(id);
        }
        self.zoom.gone(id);
        self.feedback_tab_gone();
        if outcome.now_active.is_some() {
            self.show_active();
        } else {
            self.sync();
            self.touch();
        }
    }

    fn load(&mut self, id: TabId, url: &str) {
        self.ensure_view(id);
        let Some(ui) = &mut self.ui else { return };
        let Some(tab) = self.tabs.get_mut(id) else { return };
        tab.set_off(url);
        ui.host.load(id, url);
        self.sync();
        self.touch();
    }

    /// Ask the engine where a tab really is and what it can do.
    fn refresh(&mut self, id: TabId) {
        let Some(ui) = &self.ui else { return };
        let url = ui.host.url(id);
        let (back, forward) = ui.host.nav_state(id);
        let Some(tab) = self.tabs.get_mut(id) else { return };
        tab.can_go_back = back;
        tab.can_go_forward = forward;
        if let Some(url) = url.filter(|u| *u != tab.url && !tab.is_on_its_way()) {
            // The page moved without loading a new document (a video site
            // going from one video to the next).
            tab.url = url;
            if is_web(&tab.url) && !self.incognito {
                self.history.record(&tab.url, &tab.title, now_secs());
            }
            self.touch();
        }
        self.sync();
    }

    // ----- the keyboard -----

    /// The address bar wants the keyboard: take it from the page. (A new
    /// tab's page that boots after this does not take it back: the person
    /// chose the bar.)
    fn take_keyboard(&mut self) {
        self.newtab.hand_over = None;
        let Some(ui) = &mut self.ui else { return };
        ui.host.focus_shell();
        ui.window.set_ime_allowed(true);
        trace::note("keyboard\tshell");
        self.place_ime();
    }

    /// Hand the keyboard to the page.
    fn give_keyboard(&mut self) {
        let Some(ui) = &mut self.ui else { return };
        ui.window.set_ime_allowed(false);
        if let Some(id) = self.tabs.active() {
            ui.host.focus(id);
        }
        trace::note("keyboard\tpage");
    }

    /// A key reached the browser: through the window (`shell`) or handed
    /// over by the page that has the keyboard (`page`). What was typed stays
    /// out of the trace.
    fn trace_key(&mut self, from: &str, what: std::fmt::Arguments) {
        if trace::on() {
            trace::note(&format!("key\t{from}\t{what}"));
        }
    }

    /// Note the address bar's state when it has changed: `on` with the
    /// number of characters in it, or `off`.
    fn trace_address(&mut self) {
        if !trace::on() {
            return;
        }
        let Some(ui) = &self.ui else { return };
        let now = if ui.shell.address_focused() {
            format!("address\ton\t{}", ui.shell.address_text().chars().count())
        } else {
            "address\toff".to_string()
        };
        if now != self.traced.2 {
            trace::note(&now);
            self.traced.2 = now;
        }
    }

    fn focus_address(&mut self) {
        if let Some(ui) = &mut self.ui {
            ui.shell.focus_address();
        }
        self.take_keyboard();
    }

    /// Tell the input method where the caret is.
    fn place_ime(&mut self) {
        let Some(ui) = &mut self.ui else { return };
        if let Some(r) = ui.shell.caret_rect() {
            ui.window.set_ime_cursor_area(LogicalPosition::new(r.x, r.y), LogicalSize::new(r.w, r.h));
        }
    }

    fn input(&mut self, input: Input) {
        if let Some(ui) = &mut self.ui {
            ui.shell.input(input, &mut self.clipboard);
        }
    }

    fn on_key(&mut self, el: &ActiveEventLoop, event: &KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }
        let m = self.mods;
        let mac = cfg!(target_os = "macos");
        let primary = if mac { m.super_key() } else { m.control_key() };
        let chord = Chord { primary, shift: m.shift_key(), alt: m.alt_key(), ctrl: m.control_key() };
        let key = key_of(event);
        // The address bar or the history panel's search box (D-170).
        let editing = self.ui.as_ref().is_some_and(|ui| ui.shell.typing());

        // A menu of ours is up: the arrows walk it, Enter picks, Escape
        // puts it away (D-089).
        if self.ui.as_ref().is_some_and(|ui| ui.shell.menu_open()) {
            if let Some(edit @ (EditKey::Up | EditKey::Down | EditKey::Enter | EditKey::Escape)) = edit_key(event, key, chord) {
                self.trace_key("shell", format_args!("menu {edit:?}"));
                self.input(Input::Key { key: edit, mods: Mods { shift: m.shift_key(), primary, word: false } });
                return;
            }
        }
        // A panel opened by a key (Ctrl+J, D-171) has the keyboard: Escape
        // puts it away and gives the keyboard back to the page.
        if !editing && key == Some(keys::Key::Escape) && self.ui.as_ref().is_some_and(|ui| ui.shell.panel_has_keyboard()) {
            self.trace_key("shell", format_args!("panel Escape"));
            self.input(Input::Key { key: EditKey::Escape, mods: Mods::default() });
            return;
        }
        if editing {
            if let Some(edit) = edit_key(event, key, chord) {
                let word = if mac { m.alt_key() } else { m.control_key() };
                self.trace_key("shell", format_args!("edit {edit:?}"));
                self.input(Input::Key { key: edit, mods: Mods { shift: m.shift_key(), primary, word } });
                return;
            }
        }
        if let Some(command) = key.and_then(|k| keys::command_for(k, chord)) {
            if !event.repeat {
                self.trace_key("shell", format_args!("command {command:?}"));
                self.run(el, command);
            }
            return;
        }
        if editing {
            // Ctrl or Command with a key is a shortcut we do not have, not
            // text. Ctrl+Alt is AltGr, which does type.
            let shortcut = (primary && !m.alt_key()) || (mac && m.control_key());
            let typed: String = event.text.as_deref().unwrap_or("").chars().filter(|c| !c.is_control()).collect();
            if !shortcut && !typed.is_empty() {
                self.trace_key("shell", format_args!("text {}", typed.chars().count()));
                self.input(Input::Text(typed));
            }
        } else if key == Some(keys::Key::Escape) {
            self.run(el, Command::Stop);
        }
    }

    fn run(&mut self, el: &ActiveEventLoop, command: Command) {
        let active = self.tabs.active();
        match command {
            Command::NewTab => self.new_tab(),
            Command::CloseTab => {
                if let Some(id) = active {
                    self.close_tab(el, id);
                }
            }
            Command::ReopenTab => {
                if let Some(closed) = self.tabs.pop_closed() {
                    self.tabs.open(&closed.url, &closed.title, Placement::Index(closed.index), true);
                    self.show_active();
                }
            }
            Command::NextTab | Command::PrevTab => {
                if let Some(id) = self.tabs.neighbour(command == Command::NextTab) {
                    self.activate(id);
                }
            }
            Command::SelectTab(n) => {
                if let Some(id) = self.tabs.nth(usize::from(n)) {
                    self.activate(id);
                }
            }
            Command::FocusAddress => self.focus_address(),
            Command::Reload | Command::Stop | Command::Back | Command::Forward | Command::DevTools => {
                let (Some(id), Some(ui)) = (active, &self.ui) else { return };
                match command {
                    Command::Reload => ui.host.reload(id),
                    Command::Stop => ui.host.stop(id),
                    Command::Back => ui.host.back(id),
                    Command::Forward => ui.host.forward(id),
                    _ => ui.host.devtools(id),
                }
            }
            Command::Settings => self.open_internal("settings"),
            Command::TaskManager => self.open_internal("tasks"),
            Command::History => self.history_flyout(),
            Command::Downloads => self.downloads_flyout(),
            Command::Feedback => self.open_feedback(),
            // The mini player arrives with its milestone.
            Command::MiniPlayer => {
                let Some(front) = self.tabs.active() else { return };
                let has_page = self.ui.as_ref().is_some_and(|ui| ui.host.has(front)) && self.tabs.get(front).is_some_and(|t| !omnibox::is_internal(&t.url));
                if !has_page {
                    trace::note("mini-ask\t-1\tnothing to ask");
                    return;
                }
                let ask = self.mini.toggle(front);
                self.ask_mini(front, ask);
            }
            Command::NewIncognito => self.open_incognito(),
            Command::ClearData => self.open_settings_at("privacy"),
            Command::Home => {
                if let Some(id) = active {
                    self.load(id, &omnibox::internal_url("newtab"));
                }
            }
            Command::Fullscreen => {
                if self.fullscreen.is_some() {
                    self.end_fullscreen();
                } else if let Some(id) = active {
                    self.set_fullscreen(Some(id));
                }
            }
            Command::MoveTabLeft | Command::MoveTabRight => {
                let (Some(id), Some(index)) = (active, active.and_then(|id| self.tabs.index_of(id))) else { return };
                let to = if command == Command::MoveTabLeft { index.checked_sub(1) } else { Some(index + 1).filter(|i| *i < self.tabs.len()) };
                if let Some(to) = to {
                    self.tabs.move_to(id, to);
                    self.sync();
                    self.touch();
                }
            }
            Command::Menu => self.show_menu(el, Menu::Main),
            Command::Search => self.focus_address(),
            Command::ZoomIn => self.zoom_asked(Some(true)),
            Command::ZoomOut => self.zoom_asked(Some(false)),
            Command::ZoomReset => self.zoom_asked(None),
            Command::Pin => self.toggle_pin(),
            Command::PinsBar => self.toggle_pins_bar(),
            Command::Quit => self.quit(el),
        }
    }

    // ----- what the shell asks for -----

    fn drain_actions(&mut self, el: &ActiveEventLoop) {
        loop {
            let actions = match &mut self.ui {
                Some(ui) => ui.shell.take_actions(),
                None => return,
            };
            if actions.is_empty() {
                return;
            }
            for action in actions {
                self.act(el, action);
            }
        }
    }

    fn act(&mut self, el: &ActiveEventLoop, action: UiAction) {
        match action {
            UiAction::Navigate(text) => {
                if let (Some(target), Some(id)) = (omnibox::resolve(&text, &self.settings.search_engine), self.tabs.active()) {
                    self.load(id, &target.into_url());
                }
                self.give_keyboard();
            }
            UiAction::Query(text) => self.query(text),
            UiAction::Pick(i) => {
                let target = self.suggestions.get(i).map(|row| row.target(&self.settings.search_engine));
                if let (Some(url), Some(id)) = (target, self.tabs.active()) {
                    trace::note(&format!("suggestion-picked\t{i}"));
                    self.load(id, &url);
                }
                self.suggestions.clear();
                self.give_keyboard();
            }
            UiAction::Typed(text) => {
                if let (Some(completion), Some(ui)) = (self.history.complete(&text), &mut self.ui) {
                    ui.shell.offer_completion(&completion.text);
                }
            }
            UiAction::Back => self.run(el, Command::Back),
            UiAction::Forward => self.run(el, Command::Forward),
            UiAction::Reload => self.run(el, Command::Reload),
            UiAction::Stop => self.run(el, Command::Stop),
            UiAction::ActivateTab(id) => self.activate(id),
            UiAction::HoverTab(id) => self.wake_ahead(id, "hover"),
            UiAction::CloseTab(id) => self.close_tab(el, id),
            UiAction::NewTab => self.new_tab(),
            UiAction::MoveTab(id, index) => {
                self.tabs.move_to(id, index);
                self.sync();
                self.touch();
            }
            UiAction::DockDrag(drag) => {
                let (what, id) = match drag {
                    DockDrag::Start(id) => ("start", id),
                    DockDrag::Drop(id) => ("drop", id),
                };
                trace::note(&format!("dock-drag\t{what}\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
            }
            // Where this system's menus are not written yet, the menu
            // button opens the settings.
            UiAction::MainMenu if !platform::has_menus() && !self.own_menus() => self.open_internal("settings"),
            UiAction::MainMenu => self.show_menu(el, Menu::Main),
            UiAction::ShieldMenu if self.ui.as_ref().is_some_and(|ui| ui.shell.dock_floats()) => {
                let info = self.shield_info();
                if let Some(ui) = &mut self.ui {
                    ui.shell.open_panel(info);
                }
                self.trace_panel();
            }
            UiAction::ShieldMenu => self.show_menu(el, Menu::Shield),
            UiAction::Panel(part) => self.shield_panel_part(part),
            UiAction::DownloadsButton => self.downloads_button(),
            UiAction::Update => self.apply_update(el),
            UiAction::Downloads(part) => self.downloads_part(part),
            UiAction::ExtensionsButton => self.extensions_button(),
            UiAction::AddExtension => self.add_extension_pressed(),
            UiAction::Extensions(part) => self.extensions_part(part),
            UiAction::VideoButton => self.video_button(),
            UiAction::Video(part) => self.video_part(part),
            UiAction::History { part, middle } => self.history_part(part, middle),
            UiAction::HistoryQuery(query) => self.history_query(query),
            UiAction::TabMenu(id) => self.show_menu(el, Menu::Tab(id)),
            UiAction::MenuPick(row) => self.menu_picked(el, row),
            UiAction::CloseWindow => self.quit(el),
            UiAction::FocusAddress => self.take_keyboard(),
            UiAction::FocusPage => self.give_keyboard(),
            UiAction::DockPeek => self.peek_dock("handle"),
            UiAction::Keys(part) => self.on_keys(part),
            UiAction::ZoomReset => self.zoom_asked(None),
            UiAction::ZoomStep(up) => self.zoom_asked(Some(up)),
            UiAction::PinToggle => self.toggle_pin(),
            UiAction::PinOpen { index, middle } => {
                // As a link opens: the middle button, or Ctrl held (Command
                // on a Mac), puts it in a new tab behind this one.
                let held = if cfg!(target_os = "macos") { self.mods.super_key() } else { self.mods.control_key() };
                self.open_pin(index, middle || held);
            }
            UiAction::PinMenu { index, x, y } => self.pin_menu(index, x, y),
            UiAction::PinsMore { x, y } => self.pins_more_menu(x, y),
            UiAction::Minimize | UiAction::ToggleMaximize | UiAction::DragWindow => {
                let Some(ui) = &self.ui else { return };
                match action {
                    UiAction::Minimize => ui.window.set_minimized(true),
                    UiAction::ToggleMaximize => ui.window.set_maximized(!ui.window.is_maximized()),
                    _ => {
                        let _ = ui.window.drag_window();
                    }
                }
            }
        }
    }

    /// For the trace: where the dock's tabs have come to rest, in the
    /// window's logical pixels and in the tabs' order; and `moving`, once,
    /// from the moment they have somewhere else to go. Whoever reads this to
    /// point at a tab must know both: a place that is gone the next moment
    /// is no use, and neither is one that has stopped being true unsaid.
    /// The window is on `screen` now: a frame is one of its refreshes, kept
    /// between 50 Hz (some remote sessions say 1) and 500 Hz.
    fn screen_seen(&mut self, screen: Option<winit::monitor::MonitorHandle>) {
        if let Some(hz) = screen.as_ref().and_then(|m| m.refresh_rate_millihertz()) {
            self.frame = Duration::from_secs_f64(1000.0 / f64::from(hz.clamp(50_000, 500_000)));
        }
        self.screen = screen;
    }

    /// When the frame made now will be on the screen, when the next one is
    /// due, and whether the screen's own timing said so (D-085).
    ///
    /// A frame begun just after a refresh is handed over well before the
    /// next one, so every refresh gets exactly one new frame and motion
    /// moves by whole refreshes. A timer drifts against the screen instead:
    /// now and then a refresh shows the same frame twice, or a frame is
    /// never shown. The compositor speaks for the main screen only, so on
    /// a screen with another rate, and with `--frame-timer`, the timer as
    /// before.
    fn frame_times(&self, now: Instant) -> (Instant, Instant, bool) {
        if !self.args.frame_timer {
            if let Some((blank, period)) = platform::refresh() {
                if period.abs_diff(self.frame) * 50 <= self.frame {
                    let shown = next_blank(blank, period, now);
                    return (shown, shown + AFTER_BLANK, true);
                }
            }
        }
        (now, now + self.frame, false)
    }

    /// One `beat` line a frame, while tracing: how it was paced ("blank" or
    /// "timer"), how many refreshes after the frame before it it was handed
    /// over ("-" for the first of a run of motion), how long painting took
    /// and how long a refresh is, both in microseconds. A smooth run is all
    /// 1s; a 0 is a frame no one saw, a 2 a refresh that showed the frame
    /// before once more.
    fn trace_frame(&mut self, paced: bool, first: bool, paint: Duration) {
        let pace = if paced { "blank" } else { "timer" };
        let Some((blank, period)) = platform::refresh() else {
            trace::note(&format!("beat\t{pace}\t-\t{}\t-", paint.as_micros()));
            return;
        };
        let Some(this) = next_blank(blank, period, Instant::now()).checked_sub(period) else { return };
        let gap = match self.frame_blank.filter(|_| !first) {
            Some(before) => format!("{}", (this.saturating_duration_since(before).as_secs_f64() / period.as_secs_f64()).round() as u64),
            None => "-".to_string(),
        };
        self.frame_blank = Some(this);
        trace::note(&format!("beat\t{pace}\t{gap}\t{}\t{}", paint.as_micros(), period.as_micros()));
    }

    fn trace_dock(&mut self) {
        if !trace::on() {
            return;
        }
        let Some(ui) = &self.ui else { return };
        // Where the tiles are, in the tabs' order: once they are at rest,
        // or, while one is held in a drag, once the others are (D-162: the
        // places it can be let go in, with every tile at its held width).
        let kind = if ui.shell.tabs_at_rest() {
            "dock"
        } else if ui.shell.tabs_held_at_rest() {
            "dock-held"
        } else {
            if self.traced.3 != "moving" {
                trace::note("dock\tmoving");
                self.traced.3 = "moving".to_string();
            }
            return;
        };
        // (The held tile itself follows the pointer: null.)
        let held = ui.shell.dock_dragged();
        let tiles: Vec<Value> = self
            .tabs
            .tabs()
            .iter()
            .filter_map(|tab| ui.shell.tab_rect(tab.id).map(|r| (tab.id, r)))
            .map(|(id, r)| if Some(id) == held { Value::Null } else { json!([r.x.round(), r.y.round(), r.w.round(), r.h.round()]) })
            .collect();
        let dock = format!("{kind}\t{}", Value::from(tiles));
        if dock != self.traced.3 {
            trace::note(&dock);
            self.traced.3 = dock;
        }
    }

    // ----- the menus -----

    /// Put one of the menus on the screen and do what is picked in it. The
    /// system has the pointer and the keyboard until the menu is gone, and
    /// hands out everything else meanwhile (the web engine's work among
    /// it): this returns when the menu has closed.
    fn show_menu(&mut self, el: &ActiveEventLoop, which: Menu) {
        let own = self.own_menus();
        if !own && !platform::has_menus() {
            return;
        }
        let (name, entries) = match which {
            Menu::Main => {
                // The video panel shows over the page, where the shell has
                // panels (D-120).
                let video = self.own_menus().then(|| self.tabs.active_tab().is_some_and(|tab| is_web(&tab.url)));
                ("main".to_string(), menus::main(&self.i18n, self.tabs.has_closed(), self.mini_line(), self.extensions.is_some(), video, self.pin_lines()))
            }
            Menu::Tab(id) => {
                // (The trace names the tab by its place in the dock.)
                let Some(index) = self.tabs.index_of(id) else { return };
                (format!("tab {index}"), menus::tab(&self.i18n, id, self.tabs.len() > 1))
            }
            Menu::Shield => {
                let page = self.tabs.active_tab();
                // A site can be paused where Shield is at work at all.
                let site = page
                    .filter(|tab| self.settings.shield.enabled && is_web(&tab.url))
                    .and_then(|tab| omnibox::host(&tab.url))
                    .map(|host| shield::site_of(&host));
                let paused = page.is_some_and(|tab| !self.shield.active_on(&tab.url));
                ("shield".to_string(), menus::shield(&self.i18n, site.as_deref(), paused, page.map_or(0, |tab| tab.blocked)))
            }
        };
        let Some(ui) = &self.ui else { return };
        let (place, button) = match which {
            Menu::Tab(id) => {
                let Some(tile) = ui.shell.tab_rect(id) else { return };
                (MenuPlace::Above { left: tile.x, bottom: tile.y - MENU_GAP }, None)
            }
            Menu::Main | Menu::Shield => {
                let button = ui.shell.menu_anchor(which == Menu::Shield);
                (MenuPlace::Below { right: button.right(), top: button.bottom() + MENU_GAP }, Some((button.x, button.y, button.w, button.h)))
            }
        };
        if own {
            // Drawn by the shell, bouncing (D-089).
            let anchor = match place {
                MenuPlace::Below { right, top } => MenuAnchor::Below { right, top },
                MenuPlace::Above { left, bottom } => MenuAnchor::Above { left, bottom },
                MenuPlace::At { left, top } => MenuAnchor::Point { x: left, y: top },
            };
            let button = match which {
                Menu::Main => Some(MenuButton::Main),
                Menu::Shield => Some(MenuButton::Shield),
                Menu::Tab(_) => None,
            };
            self.open_own_menu(name, entries, anchor, button, None);
            return;
        }
        let lines: Vec<MenuLine<'_>> = entries
            .iter()
            .map(|entry| match entry {
                Entry::Line { label, keys, enabled, .. } => MenuLine::Pick { text: label, keys, enabled: *enabled },
                Entry::Words(text) => MenuLine::Words(text),
                Entry::Rule => MenuLine::Rule,
            })
            .collect();
        if trace::on() {
            trace::note(&format!("menu\t{name}\t{}", menus::outline(&entries)));
        }
        let picked = platform::popup_menu(&ui.window, &lines, place, button);
        if trace::on() {
            trace::note(&format!("menu-closed\t{}", picked.map_or(-1, |line| line as i64)));
        }
        if let Some(Entry::Line { pick, enabled: true, .. }) = picked.and_then(|line| entries.get(line)) {
            self.pick(el, pick.clone());
        }
    }

    fn pick(&mut self, el: &ActiveEventLoop, pick: Pick) {
        match pick {
            Pick::Run(command) => self.run(el, command),
            Pick::Reload(id) => {
                if self.ui.as_ref().is_some_and(|ui| ui.host.has(id)) {
                    if let Some(ui) = &self.ui {
                        ui.host.reload(id);
                    }
                } else if let Some(url) = self.tabs.get(id).map(|tab| tab.url.clone()) {
                    // A tab that sleeps has no page to load again: it wakes.
                    self.load(id, &url);
                }
            }
            Pick::Duplicate(id) => {
                let Some((tab, index)) = self.tabs.get(id).zip(self.tabs.index_of(id)) else { return };
                let (url, title) = (tab.url.clone(), tab.title.clone());
                self.tabs.open(&url, &title, Placement::Index(index + 1), true);
                self.show_active();
            }
            Pick::Close(id) => self.close_tab(el, id),
            Pick::CloseOthers(id) => {
                if self.tabs.get(id).is_none() {
                    return;
                }
                self.activate(id);
                let others: Vec<TabId> = self.tabs.tabs().iter().map(|tab| tab.id).filter(|other| *other != id).collect();
                for other in others {
                    self.close_tab(el, other);
                }
            }
            Pick::Pause(site, pause) => self.set_paused(&site, pause),
            Pick::OpenShield => self.open_shield(),
            Pick::OpenExtensions => self.open_internal("extensions"),
            Pick::OpenPasswords => self.open_internal("passwords"),
            Pick::DownloadVideo => self.video_button(),
            Pick::OpenLink { url, incognito } => {
                if !is_web(&url) {
                    return;
                }
                if incognito && !self.incognito {
                    self.open_incognito_at(Some(&url));
                } else if let Some(from) = self.tabs.active() {
                    // Behind the page, as a middle click opens it.
                    let new = self.tabs.open_from(from, &url, "", true);
                    self.ensure_view(new);
                    self.sync();
                    self.touch();
                }
            }
            Pick::SearchText(words) => {
                let words: String = words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(1000).collect();
                if words.is_empty() {
                    return;
                }
                let url = omnibox::search_url(&self.settings.search_engine, &words);
                match self.tabs.active() {
                    Some(from) => self.tabs.open_from(from, &url, "", false),
                    None => self.tabs.open(&url, "", Placement::End, true),
                };
                self.show_active();
            }
            // A page's menu does these itself (`ownmenu.rs`).
            Pick::GoTo(_) | Pick::Unpin(_) | Pick::OpenPins => self.pick_pin_line(pick),
            Pick::SearchImage | Pick::Engine(_) | Pick::Open(_) | Pick::Up => {}
        }
    }

    /// The site in front where SKANFkinAD can be paused, and whether it is.
    fn shield_site(&self) -> Option<(String, bool)> {
        let page = self.tabs.active_tab()?;
        let site = Some(page).filter(|tab| self.settings.shield.enabled && is_web(&tab.url)).and_then(|tab| omnibox::host(&tab.url)).map(|host| shield::site_of(&host))?;
        Some((site, !self.shield.active_on(&page.url)))
    }

    /// What SKANFkinAD's panel says about the page in front, and its
    /// settings (D-102), worded as on the settings page.
    fn shield_info(&self) -> ShieldInfo {
        let t = &self.i18n;
        let group = |n: u64| {
            let digits = n.to_string();
            let sep = if t.lang() == "vi" { "." } else { "," };
            let mut out = String::new();
            for (i, c) in digits.chars().enumerate() {
                if i > 0 && (digits.len() - i).is_multiple_of(3) {
                    out.push_str(sep);
                }
                out.push(c);
            }
            out
        };
        let site = self.shield_site();
        let on = site.as_ref().is_some_and(|(_, paused)| !paused);
        let blocked = self.tabs.active_tab().map_or(0, |tab| tab.blocked);
        let (blocked, state) = match &site {
            _ if !self.settings.shield.enabled => (t.t("panel.off_title").to_string(), t.t("panel.everywhere_off").to_string()),
            Some((_, false)) => (t.tf("panel.blocked", &[("n", &group(u64::from(blocked)))]), t.t("panel.on").to_string()),
            Some((_, true)) => (t.t("panel.off_title").to_string(), t.t("panel.off").to_string()),
            None => (t.tf("panel.blocked", &[("n", "0")]), String::new()),
        };
        let words = |key: &str| {
            let said = t.t(key);
            if said == key { String::new() } else { said.to_string() }
        };
        let switch = |id: &str, key: &str, on: bool| {
            let (mut hint, mut on_words, mut off_words) = (words(&format!("{key}.hint")), words(&format!("{key}.on")), words(&format!("{key}.off")));
            // A hint that says "On: ... Off: ..." in one sentence (D-101).
            if on_words.is_empty() && off_words.is_empty() {
                if let Some((what, on, off)) = skanpro_core::i18n::split_on_off(&hint, t.t("settings.info.on"), t.t("settings.info.off")) {
                    (hint, on_words, off_words) = (what, on, off);
                }
            }
            ShieldSwitch { id: id.to_string(), name: t.t(key).to_string(), on, hint, on_words, off_words }
        };
        let s = &self.settings.shield;
        // While the blocker is off, only its own switch (as on the page).
        let mut switches = vec![switch("enabled", "settings.shield.enabled", s.enabled)];
        let mut lists = Vec::new();
        let mut refresh = None;
        if s.enabled {
            switches.push(switch("youtube_guard", "settings.shield.youtube", s.youtube_guard));
            // Any other switch of Shield's that has words shows as well, so
            // that one added later (answering cookie boxes) is not missed.
            if let Ok(Value::Object(fields)) = serde_json::to_value(s) {
                for (field, value) in fields {
                    let key = format!("settings.shield.{field}");
                    if let (Value::Bool(on), false) = (value, matches!(field.as_str(), "enabled" | "youtube_guard" | "diagnostics")) {
                        if t.t(&key) != key {
                            switches.push(switch(&field, &key, on));
                        }
                    }
                }
            }
            lists = catalog::GROUPS.iter().map(|g| switch(&format!("group:{}", g.id), &format!("settings.shield.group.{}", g.id), catalog::group_on(g.id, &s.lists))).collect();
            let checked = self.shield.checked(s);
            let state = if self.shield_refreshing {
                t.t("settings.shield.updating").to_string()
            } else if self.shield_refresh_failed {
                t.t("panel.check_failed").to_string()
            } else if checked > 0 {
                t.tf("panel.checked", &[("when", &self.ago(checked))])
            } else {
                t.t("panel.never_checked").to_string()
            };
            refresh = Some(ShieldRefresh {
                name: t.t("settings.shield.refresh").to_string(),
                state,
                button: t.t("panel.update").to_string(),
                busy: self.shield_refreshing,
                hint: t.t("settings.shield.refresh.hint").to_string(),
            });
        }
        ShieldInfo {
            title: "SKANFkinAD".to_string(),
            site: site.map(|(site, _)| site),
            blocked,
            total: t.tf("panel.total", &[("n", &group(self.shield.total()))]),
            on,
            state,
            settings: t.t("panel.settings").to_string(),
            log: t.t("panel.log").to_string(),
            switches,
            lists_title: t.t("settings.shield.lists").to_string(),
            lists,
            refresh,
            more: t.t("panel.more").to_string(),
            on_word: t.t("settings.info.on").to_string(),
            off_word: t.t("settings.info.off").to_string(),
            log_switch: switch("diagnostics", "settings.shield.diagnostics", s.diagnostics),
            log_empty: t.t("settings.shield.log.empty").to_string(),
            log_clear: t.t("settings.shield.log.clear").to_string(),
        }
    }

    /// How long ago `at` (Unix seconds) was, in words: "5 minutes ago".
    fn ago(&self, at: u64) -> String {
        let t = &self.i18n;
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let secs = now.saturating_sub(at);
        match secs {
            0..=59 => t.t("panel.ago.now").to_string(),
            60..=3599 => t.tf("panel.ago.minutes", &[("n", &(secs / 60).to_string())]),
            3600..=86_399 => t.tf("panel.ago.hours", &[("n", &(secs / 3600).to_string())]),
            _ => t.tf("panel.ago.days", &[("n", &(secs / 86_400).to_string())]),
        }
    }

    /// The newest lines of SKANFkinAD's log, for its panel.
    fn shield_log_lines(&self) -> Vec<ShieldLogLine> {
        const SHOWN: usize = 12;
        self.shield
            .recent_log(SHOWN)
            .into_iter()
            .map(|entry| {
                let key = format!("shield.log.{}", entry.kind);
                let kind = self.i18n.t(&key);
                let kind = if kind == key { entry.kind.clone() } else { kind.to_string() };
                let what = if entry.host.is_empty() { kind } else { format!("{kind} ({})", entry.host) };
                ShieldLogLine { what, when: self.ago(entry.at) }
            })
            .collect()
    }

    /// A press in SKANFkinAD's panel. Another face or an info dot the
    /// panel has shown by itself; the rest changes what it says.
    fn shield_panel_part(&mut self, part: PanelPart) {
        trace::note(&format!("panel-picked\t{}", format!("{part:?}").to_lowercase()));
        match part {
            PanelPart::Toggle => {
                if let Some((site, paused)) = self.shield_site() {
                    self.set_paused(&site, !paused);
                }
            }
            PanelPart::Switch(i) => {
                if let Some(s) = self.shield_info().switch_at(i).cloned() {
                    self.shield_switch(&s.id, !s.on);
                }
            }
            PanelPart::Refresh => self.refresh_shield(),
            PanelPart::Log => {
                let lines = self.shield_log_lines();
                if let Some(ui) = &mut self.ui {
                    ui.shell.set_panel_log(lines);
                }
            }
            PanelPart::ClearLog => {
                self.shield.clear_log();
                if let Some(ui) = &mut self.ui {
                    ui.shell.set_panel_log(Vec::new());
                }
                self.boot_pages();
            }
            PanelPart::More => {
                self.close_panel();
                self.open_shield();
                return;
            }
            PanelPart::Settings | PanelPart::Back | PanelPart::Info(_) | PanelPart::RefreshInfo => {}
        }
        let info = self.shield_info();
        if let Some(ui) = &mut self.ui {
            ui.shell.update_panel(info);
        }
        self.trace_panel();
    }

    /// One of SKANFkinAD's settings, from its panel: as on the settings
    /// page, which shows the change at once.
    fn shield_switch(&mut self, id: &str, on: bool) {
        match id.strip_prefix("group:") {
            Some(group) => self.set_shield_group(group, on),
            // One of Shield's own fields (`Settings::set` refuses others).
            None => self.change_setting(&format!("shield.{id}"), Value::Bool(on)),
        }
    }

    /// A group of filter lists on or off.
    fn set_shield_group(&mut self, group: &str, on: bool) {
        if catalog::GROUPS.iter().any(|g| g.id == group) {
            let before = self.settings.clone();
            self.settings.shield.lists.insert(group.to_string(), on);
            self.settings_changed(&before);
        }
        self.boot_pages();
    }

    /// Look for newer filter lists now; the panel says so until they come.
    fn refresh_shield(&mut self) {
        self.shield_refreshing = true;
        self.shield_refresh_failed = false;
        self.shield.refresh();
    }

    fn close_panel(&mut self) {
        if let Some(ui) = &mut self.ui {
            if ui.shell.panel_open() {
                ui.shell.close_panel();
                // The panel's own window goes now, not at the next paint:
                // before whatever the press opens (an extension's window)
                // takes the keyboard.
                if let Some(overlay) = &mut ui.panel_overlay {
                    overlay.set_visible(false);
                }
            }
        }
    }

    /// For the trace: the panel is open, what it says and where its parts
    /// are (window coordinates, logical pixels).
    fn trace_panel(&self) {
        if !trace::on() {
            return;
        }
        let Some(ui) = &self.ui else { return };
        if !ui.shell.panel_open() {
            return;
        }
        let info = self.shield_info();
        let parts: serde_json::Map<String, Value> = ui.shell.panel_parts().into_iter().map(|(name, r)| (name, json!([r.x, r.y, r.w, r.h]))).collect();
        let (view, explain) = ui.shell.shield_view().unwrap_or((PanelView::Main, None));
        // Every setting in the panel, by its place (the parts `switch(i)`).
        let switches: Vec<Value> = (0..).map_while(|i| info.switch_at(i)).map(|s| json!([s.id, s.on])).collect();
        let explain = explain.map(|part| format!("{part:?}").to_lowercase());
        let said = json!({ "site": info.site, "blocked": info.blocked, "on": info.on, "state": info.state, "view": format!("{view:?}").to_lowercase(), "explain": explain, "switches": switches, "refresh": info.refresh.map(|r| r.state), "parts": parts });
        trace::note(&format!("panel\topen\t{said}"));
    }

    /// The settings, at Shield's part of them.
    fn open_shield(&mut self) {
        self.open_settings_at("shield");
    }

    /// A new incognito window: SKANPro started once more, on its own (D-074).
    /// Inside one, the keys open another tab of it.
    fn open_incognito(&mut self) {
        self.open_incognito_at(None);
    }

    /// The same, showing `url` (a web address) instead of a new tab page.
    fn open_incognito_at(&mut self, url: Option<&str>) {
        if self.incognito {
            match url {
                Some(url) => {
                    self.tabs.open(url, "", Placement::AfterActive, true);
                    self.show_active();
                }
                None => self.new_tab(),
            }
            return;
        }
        let started = std::env::current_exe().and_then(|exe| {
            let mut command = std::process::Command::new(exe);
            command.arg("--incognito").arg("--data-dir").arg(&self.dirs.root);
            // (Never taken for an option: it begins with http.)
            if let Some(url) = url.filter(|url| is_web(url)) {
                command.arg(url);
            }
            command.spawn()
        });
        match started {
            Ok(_) => trace::note("incognito\tstarted"),
            Err(e) => eprintln!("skanpro: could not open an incognito window: {e}"),
        }
    }

    /// The settings, at one of their parts (`settings#privacy`): in the tab
    /// that already shows them, or a new one.
    fn open_settings_at(&mut self, part: &'static str) {
        match self.tabs.tabs().iter().find(|tab| omnibox::internal_page(&tab.url) == Some("settings")).map(|tab| tab.id) {
            Some(id) => {
                self.activate(id);
                if let Some(ui) = &self.ui {
                    ui.host.eval(id, &format!("location.hash = '{part}';"));
                }
            }
            None => {
                self.tabs.open(&format!("{}#{part}", omnibox::internal_url("settings")), "", Placement::End, true);
                self.show_active();
            }
        }
    }

    // ----- what the pages report -----

    fn on_web(&mut self, el: &ActiveEventLoop, id: TabId, event: WebEvent) {
        if self.tabs.get(id).is_none() {
            // The tab closed while this was on its way.
            if let (WebEvent::Popup { key, .. }, Some(ui)) = (&event, &mut self.ui) {
                ui.host.discard(*key);
            }
            if let (WebEvent::Menu(menu), Some(ui)) = (&event, &self.ui) {
                ui.host.finish_menu(id, menu.serial, None);
            }
            return;
        }
        match event {
            WebEvent::Title(title) => {
                let Some(tab) = self.tabs.get_mut(id) else { return };
                let mut retitled = false;
                if !omnibox::is_internal(&tab.url) {
                    let title: String = title.trim().chars().take(300).collect();
                    retitled = title != tab.title && !tab.loading;
                    tab.title = title;
                    self.history.set_title(&tab.url, &tab.title);
                    self.touch();
                }
                // A tab out of sight that shows something in its title (a
                // timer counting down) must go on: it does not nap (D-086).
                if retitled && self.tabs.active() != Some(id) && self.naps.shows_in_title(id, Instant::now()) {
                    self.keep_awake(id, "title");
                }
                self.refresh(id);
            }
            WebEvent::LoadStarted(url) | WebEvent::LoadFinished(url) if url.is_empty() => {
                let _ = url;
            }
            WebEvent::LoadStarted(url) => {
                trace::note(&format!("load-started\t{url}"));
                if let Some(waited) = self.shield.waited() {
                    // The first page of this run was held back until Shield
                    // was ready.
                    trace::note(&format!("shield-waited\t{:.1}", waited.as_secs_f64() * 1000.0));
                }
                // What was known of the page left is set aside first: it
                // may come back whole (D-096).
                self.page_left(id);
                self.mini.gone(id);
                self.passwords_navigating(id);
                self.pin_link_page_started(id);
                // The new page comes at its site's size (D-090).
                self.zoom_page(id, &url);
                self.video_page_gone(id);
                if self.tabs.active() == Some(id) {
                    self.show_dock("load");
                }
                // A new page: whether it keeps a line open is its own say.
                self.naps.new_page(id);
                self.look_at_tabs_soon();
                let Some(tab) = self.tabs.get_mut(id) else { return };
                tab.page_started(url);
                if let Some(ui) = &self.ui {
                    ui.host.set_background(id, page_background(&self.grounds, &tab.url));
                }
                self.refresh(id);
                self.touch();
            }
            WebEvent::LoadFinished(url) => {
                trace::note(&format!("load-finished\t{url}"));
                // A page that loaded out of sight counts its time out of
                // sight from now: it has not been seen yet (D-086).
                self.naps.loaded(id, Instant::now());
                self.look_at_tabs_soon();
                let kept_out = self.ui.as_ref().and_then(|ui| ui.host.shield(id)).map(|view| view.blocked());
                let Some(tab) = self.tabs.get_mut(id) else { return };
                if tab.journey_ended(url) {
                    if is_web(&tab.url) && !self.incognito {
                        self.history.record(&tab.url, &tab.title, now_secs());
                    }
                } else if let Some(count) = kept_out {
                    // No page came of it (the address was a file to keep,
                    // say): the tab is on the page it was on, which was not
                    // visited again, and what was kept out of it still counts.
                    tab.blocked = count;
                }
                self.refresh(id);
                self.touch();
            }
            WebEvent::NewWindow { url, behind } => {
                let Some(opener) = self.tabs.get(id) else { return };
                let allowed = is_web(&url) || (omnibox::is_internal(&opener.url) && omnibox::is_internal(&url));
                if !allowed {
                    return;
                }
                // A tab in the background may not take the screen.
                let behind = behind || self.tabs.active() != Some(id);
                let new = self.tabs.open_from(id, &url, "", behind);
                if behind {
                    // It loads where it is, without waiting to be looked at.
                    self.ensure_view(new);
                    self.sync();
                    self.touch();
                } else {
                    self.show_active();
                }
            }
            WebEvent::Popup { key, url, behind } => {
                let Some(ui) = &mut self.ui else { return };
                if !ui.host.waiting(key) {
                    return;
                }
                // A tab in the background may not take the screen.
                let behind = behind || self.tabs.active() != Some(id);
                // Opened empty: the page that asked fills it in afterwards.
                let address = if is_web(&url) { url.as_str() } else { "about:blank" };
                let new = self.tabs.open_from(id, address, "", behind);
                ui.host.adopt(key, new);
                if let Some(tab) = self.tabs.get_mut(new) {
                    tab.loading = is_web(&url);
                }
                // Its first page started before it had a tab.
                if is_web(&url) {
                    self.zoom_page(new, &url);
                }
                // What its view said before it had a tab was not heard.
                self.refresh(new);
                if behind {
                    self.touch();
                } else {
                    self.show_active();
                }
            }
            WebEvent::Navigating(url) => {
                self.zoom_navigating(id, &url);
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.loading = true;
                }
                self.sync();
            }
            WebEvent::Zoom { factor, by_person } => self.zoom_said(id, factor, by_person),
            WebEvent::Command(command) => {
                if self.tabs.active() == Some(id) {
                    self.trace_key("page", format_args!("command {command:?}"));
                    self.run(el, command);
                }
            }
            WebEvent::Fullscreen(true) => {
                if self.tabs.active() == Some(id) {
                    self.set_fullscreen(Some(id));
                } else if let Some(ui) = &self.ui {
                    ui.host.eval(id, "if (document.fullscreenElement) document.exitFullscreen();");
                }
            }
            WebEvent::Fullscreen(false) => {
                if self.fullscreen == Some(id) {
                    self.set_fullscreen(None);
                }
            }
            WebEvent::Favicon(bytes) => {
                let icon = skanpro_ui::decode_icon(&bytes).map(Rc::new);
                if trace::on() {
                    let size = icon.as_ref().map_or("none".to_string(), |i| format!("{}x{}", i.width(), i.height()));
                    trace::note(&format!("favicon\t{}\t{size}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
                }
                match &icon {
                    Some(icon) => self.icons.insert(id, icon.clone()),
                    None => self.icons.remove(&id),
                };
                // Kept for the new tab page's tile of this site, and for the
                // pins of this very page (D-093).
                let url = self.tabs.get(id).map(|t| t.url.clone()).unwrap_or_default();
                let png = if self.incognito { None } else { icon.as_deref().and_then(skanpro_ui::icon_png) };
                if let (Some(site), Some(png)) = (skanpro_core::history::site_of(&url), &png) {
                    self.site_icons.set(&site, png, now_secs());
                    self.touch();
                }
                if let Some(png) = &png {
                    self.pin_saw_icon(&url, png);
                }
                if let Some(ui) = &mut self.ui {
                    ui.shell.set_icon(id, icon);
                }
            }
            WebEvent::Audible(on) => {
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.audible = on;
                }
                // In use until now: no nap for a while (D-086).
                self.naps.used(id, Instant::now());
                self.look_at_tabs_soon();
                if trace::on() {
                    trace::note(&format!("audible\t{}\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64), if on { "on" } else { "off" }));
                }
                self.sync();
            }
            WebEvent::Close => {
                // A page may close its own tab, but not the browser.
                if self.tabs.len() == 1 {
                    self.tabs.open(&omnibox::internal_url("newtab"), "", Placement::End, false);
                }
                self.close_tab(el, id);
            }
            WebEvent::Blocked => {
                let Some(count) = self.ui.as_ref().and_then(|ui| ui.host.shield(id)).map(|view| view.blocked()) else { return };
                if let Some(tab) = self.tabs.get_mut(id) {
                    tab.blocked = count;
                }
                if trace::on() {
                    trace::note(&format!("blocked\t{}\t{count}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
                }
                if self.count_save_at.is_none() {
                    self.count_save_at = Some(Instant::now() + COUNT_SAVE_DELAY);
                }
                self.sync();
            }
            WebEvent::Ipc { source, body } => self.on_message(el, id, &source, &body),
            WebEvent::Ctrl => self.ctrl_down(),
            WebEvent::Media { url, seen } => self.video_seen(id, url, seen),
            WebEvent::Menu(menu) => self.page_menu(id, *menu),
            WebEvent::Refused { url, status, said } => self.refused(id, url, status, said),
            WebEvent::Mini { ask, answer } => {
                trace::note(&format!("mini\t{}\t{}\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64), ask.word(), answer.word()));
                if let Some(next) = self.mini.answered(id, ask, &answer, self.tabs.active()) {
                    self.ask_mini(id, next);
                }
            }
        }
    }

    /// Shield's worker has news.
    fn on_shield(&mut self, news: News) {
        match news {
            News::Engine => {
                if let Some(built) = self.shield.adopt() {
                    trace::note(&format!("shield-ready\t{:.1}\t{}\t{}", built.millis, built.lists, built.missing));
                }
                if let Some(ui) = &self.ui {
                    ui.host.sweep_shield();
                }
            }
            News::Checked { changed, failed } => {
                trace::note(&format!("shield-checked\t{changed}\t{failed}"));
                self.shield.forget_checked();
                if std::mem::take(&mut self.shield_refreshing) {
                    self.shield_refresh_failed = failed > 0 && changed == 0;
                }
            }
        }
        // The settings page and SKANFkinAD's panel show how fresh the lists are.
        self.boot_pages();
        if self.ui.as_ref().is_some_and(|ui| ui.shell.shield_panel_open()) {
            let info = self.shield_info();
            if let Some(ui) = &mut self.ui {
                ui.shell.update_panel(info);
            }
            self.trace_panel();
        }
    }

    /// Pause Shield on a site, or end the pause. The site's open pages are
    /// loaded again, so that what is on screen matches.
    fn set_paused(&mut self, host: &str, paused: bool) {
        let site = shield::site_of(host);
        if site.is_empty() {
            return;
        }
        let before = self.settings.clone();
        self.settings.shield.allowlist.retain(|entry| shield::site_of(entry) != site);
        if paused {
            self.settings.shield.allowlist.push(site.clone());
        }
        if self.settings == before {
            return;
        }
        self.settings_changed(&before);
        let Some(ui) = &self.ui else { return };
        for tab in self.tabs.tabs() {
            let on_site = omnibox::host(&tab.url).is_some_and(|host| shield::site_of(&host) == site);
            if on_site && ui.host.has(tab.id) {
                ui.host.reload(tab.id);
            }
        }
    }

    /// A message from script in a page. Any page can send anything, so the
    /// first three kinds are only hints to look at what the engine itself
    /// says; the rest are honoured for the browser's own pages alone.
    fn on_message(&mut self, el: &ActiveEventLoop, id: TabId, source: &str, body: &str) {
        if body.len() > if omnibox::is_internal(source) { MAX_OUR_IPC } else { MAX_IPC } {
            return;
        }
        let Ok(message) = serde_json::from_str::<Value>(body) else { return };
        let text = |name: &str| message.get(name).and_then(Value::as_str);
        match text("t").unwrap_or("") {
            // The pointer went down inside the page: it has the keyboard now.
            "focus" => {
                trace::note("page-pressed");
                self.passwords_page_pressed(id);
                if self.tabs.active() == Some(id) {
                    if let Some(ui) = &mut self.ui {
                        ui.shell.blur_address();
                        ui.window.set_ime_allowed(false);
                    }
                }
            }
            "url" => self.refresh(id),
            // The page came back whole from the engine's back/forward cache
            // (page.js; WebKit's, as WebView2's stays off, D-097): what was
            // known of it comes back with it (D-096, `app/kept.rs`).
            "kept" => self.page_kept(id, source, message.get("n").and_then(Value::as_u64).unwrap_or(0), message.get("again").and_then(Value::as_bool).unwrap_or(false)),
            // A page's sign-in fields (keys.js): hints, checked there.
            "pw.here" | "pw.field" | "pw.move" | "pw.away" | "pw.user" | "pw.sent" | "pw.form" => self.on_password_message(id, source, &message),
            // The page in front has drawn itself after coming back into
            // sight (page.js): how long that took, frozen or not (D-075).
            "shown" if self.tabs.active() == Some(id) => {
                if let Some((_, at, how)) = self.coming_back.take_if(|(tab, ..)| *tab == id) {
                    let index = self.tabs.index_of(id).map_or(-1, |i| i as i64);
                    trace::note(&format!("tab-back\t{index}\t{:.0}\t{how}", at.elapsed().as_secs_f64() * 1000.0));
                }
            }
            // The page in front says the person reads on, types, scrolls
            // back or brought the pointer to the bottom edge (page.js): the
            // dock steps aside or comes back (D-070). A page that says so
            // without cause only moves the dock.
            "dock" if self.tabs.active() == Some(id) => match text("a").unwrap_or("") {
                "hide" => {
                    let why = text("why").filter(|w| matches!(*w, "scroll" | "type" | "field")).unwrap_or("page");
                    self.tuck_dock(why);
                }
                "show" => self.show_dock("scroll"),
                "peek" => self.peek_dock("edge"),
                _ => {}
            },
            // The colour at the top of the page (page.js), which the top
            // bar's ground takes (D-092). Any page can say anything here,
            // so only a plain #rrggbb is taken, and all it can do is tint
            // the ground; an empty one means the page has none to give.
            "top" => {
                let colour = text("c").and_then(page_colour);
                let site = omnibox::host(source).filter(|_| is_web(source));
                let before = self.tops.get(&id).cloned();
                match (site, colour) {
                    (Some(site), Some(colour)) => {
                        self.tops.insert(id, (site, colour));
                    }
                    _ => {
                        self.tops.remove(&id);
                    }
                }
                if self.tops.get(&id) != before.as_ref() && self.tabs.active() == Some(id) {
                    trace::note(&format!("band\t{}\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64), text("c").filter(|_| colour.is_some()).unwrap_or("-")));
                    self.sync();
                }
            }
            // A page with a video worth the mini player's button asks
            // whether to show it (the setting may change while it is open).
            "mini.button" => {
                if let Some(ui) = &self.ui {
                    ui.host.eval(id, &mini_button_answer(&self.settings));
                }
            }
            // The switch on a video (D-172), pressed by the person: videos
            // go up by themselves when their tab is left, or no longer. Only
            // with the key that page.js keeps from the page's own scripts,
            // from a web page, from the tab in front. The tab hears the
            // truth again either way.
            "mini.auto" => {
                let on = message.get("on").and_then(Value::as_bool);
                let ours = text("k").is_some_and(|k| !self.page_key.is_empty() && k == self.page_key);
                let front = self.tabs.active() == Some(id);
                match on {
                    Some(on) if ours && front && omnibox::is_web(source) && platform::has_mini_player() => {
                        trace::note(&format!("mini-auto\t{}", if on { "on" } else { "off" }));
                        self.change_setting("mini_on_tab_switch", json!(on));
                    }
                    _ => trace::note(&format!("mini-auto\trefused\t{}", if ours { "place" } else { "key" })),
                }
                if let Some(ui) = &self.ui {
                    ui.host.eval(id, &mini_button_answer(&self.settings));
                }
            }
            // A YouTube page names the video it shows: it gets the dislike
            // count. Only from YouTube itself and only a real video id.
            "dislikes" => {
                let from_youtube = omnibox::host(source).is_some_and(|h| h == "youtube.com" || h.ends_with(".youtube.com"));
                let Some(video) = text("id").filter(|v| crate::dislikes::is_video_id(v)) else { return };
                if !from_youtube || !self.settings.youtube_dislikes {
                    return;
                }
                trace::note(&format!("dislikes-asked\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
                if let Some(n) = self.dislikes.get(id, video) {
                    if let Some(ui) = &self.ui {
                        ui.host.eval(id, &crate::dislikes::script(video, n));
                    }
                }
            }
            // The icons the page names: its site's big one is looked for
            // when due (D-131).
            "icon" => self.page_icons(id, source, &message),
            // The count is beside the button in sight (for the tests: the
            // journal says so, with the tab and not the video).
            "dislikes.shown" => {
                let from_youtube = omnibox::host(source).is_some_and(|h| h == "youtube.com" || h.ends_with(".youtube.com"));
                if from_youtube {
                    trace::note(&format!("dislikes-shown\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64)));
                }
            }
            // The page plays a video, or its video's own download button was
            // pressed (page.js, D-120). Hints: the first only shows the top
            // bar's button, the second only opens its panel, and only for the
            // page in front.
            "video" => match text("a").unwrap_or("") {
                "seen" => self.video_told(id),
                "get" if self.tabs.active() == Some(id) => self.video_button(),
                _ => {}
            },
            // The page opened a line to its site that stays open, or may
            // show notifications (page.js): it must keep hearing what comes,
            // so it does not nap out of sight (D-086). A page that says so
            // without cause only keeps itself awake.
            "live" => {
                let why = text("why").filter(|w| matches!(*w, "socket" | "notify" | "upload")).unwrap_or("page");
                self.keep_awake(id, why);
            }
            // Shield's script in the page. Like everything a page says,
            // these are hints: Shield itself checks that they come from the
            // page the tab shows, and nothing in them is trusted.
            // A page's video went into the engine's window or left it, by the
            // page's own doing (page.js). A hint: only the page in front can
            // claim the window.
            "mini" => {
                let inside = message.get("on").and_then(Value::as_bool).unwrap_or(false);
                trace::note(&format!("mini-told\t{}\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64), if inside { "in" } else { "out" }));
                self.mini.told(id, inside, self.tabs.active());
            }
            // YouTube's notice of interruptions was kept out of sight (content.js).
            "shield.quiet" => trace::note("shield-quiet"),
            "shield.seen" | "shield.slip" | "shield.error" => {
                let Some(ui) = &self.ui else { return };
                let Some(view) = ui.host.shield(id) else { return };
                match text("t").unwrap_or("") {
                    "shield.seen" => {
                        let names = |key: &str| -> Vec<String> {
                            let list = message.get(key).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
                            list.iter().filter_map(Value::as_str).filter(|name| name.len() <= 200).take(MAX_NAMES).map(str::to_string).collect()
                        };
                        let (classes, ids) = (names("c"), names("i"));
                        let answer = self.shield.seen(view, source, &classes, &ids);
                        if trace::on() {
                            // How many names the page reported, and how much script went back.
                            trace::note(&format!("shield-seen\t{}\t{}\t{}", classes.len(), ids.len(), answer.as_ref().map_or(0, String::len)));
                        }
                        if let Some(script) = answer {
                            ui.host.eval(id, &script);
                        }
                        // The same names may be the marks of a cookie box
                        // (D-143).
                        if let Some((script, rules)) = self.shield.consent(view, source, &classes, &ids) {
                            trace::note(&format!("consent-engine\t{rules}\t{}", script.len()));
                            ui.host.eval(id, &script);
                        }
                    }
                    "shield.slip" => {
                        let what = text("what").unwrap_or("");
                        self.shield.slip(view, source, what);
                        trace::note(if what == "youtube-wait" { "shield-wait" } else { "shield-slip" });
                    }
                    _ => self.shield.page_error(view, source, text("what").unwrap_or("")),
                }
            }
            // The cookie-box engine in a page (D-143): a box in sight, or
            // answered. For the log and the journal only.
            "consent.found" | "consent.done" => {
                let Some(ui) = &self.ui else { return };
                let Some(view) = ui.host.shield(id) else { return };
                let done = text("t") == Some("consent.done");
                let ok = message.get("ok").and_then(Value::as_bool).unwrap_or(false);
                let cmp = text("cmp").unwrap_or("");
                self.shield.consent_said(view, source, cmp, done, ok);
                if trace::on() {
                    let cmp: String = cmp.chars().filter(|c| c.is_ascii_graphic()).take(60).collect();
                    trace::note(&format!("{}\t{cmp}\t{}", if done { "consent-done" } else { "consent-found" }, if done { if ok { "ok" } else { "failed" } } else { "" }));
                }
            }
            // A key the page in front had the first say on and left alone
            // (page.js). Only those keys count; on Linux every key comes
            // through "key" already.
            #[cfg(not(target_os = "linux"))]
            "pagekey" => {
                let held = |name: &str| message.get(name).and_then(Value::as_bool).unwrap_or(false);
                let chord = Chord { primary: held(if cfg!(target_os = "macos") { "meta" } else { "ctrl" }), shift: held("shift"), alt: false, ctrl: held("ctrl") };
                let command = text("code").and_then(keys::Key::from_code).and_then(|k| keys::command_for(k, chord)).filter(|c| c.page_first());
                if let (Some(command), true) = (command, self.tabs.active() == Some(id)) {
                    self.trace_key("page", format_args!("command {command:?}"));
                    self.run(el, command);
                }
            }
            #[cfg(target_os = "linux")]
            "key" => {
                let held = |name: &str| message.get(name).and_then(Value::as_bool).unwrap_or(false);
                let chord = Chord { primary: held("ctrl"), shift: held("shift"), alt: held("alt"), ctrl: held("ctrl") };
                let command = text("code").and_then(keys::Key::from_code).and_then(|k| keys::command_for(k, chord));
                match command {
                    // WebKitGTK reloads by itself.
                    Some(Command::Reload) | None => {}
                    Some(command) if self.tabs.active() == Some(id) => {
                        self.trace_key("page", format_args!("command {command:?}"));
                        self.run(el, command);
                    }
                    Some(_) => {}
                }
            }
            kind => {
                let _ = el;
                let ours = omnibox::is_internal(source)
                    && self.ui.as_ref().and_then(|ui| ui.host.url(id)).is_some_and(|u| omnibox::is_internal(&u));
                if !ours {
                    return;
                }
                match kind {
                    "page.hello" => {
                        if omnibox::internal_page(source) == Some("passwords") {
                            self.open_vault();
                        }
                        self.boot_page(id);
                        if is_new_tab(source) {
                            self.newtab_ready(id);
                        }
                        if omnibox::internal_page(source) == Some("downloads") {
                            self.look_for_missing();
                        }
                    }
                    "settings.set" => {
                        if let (Some(key), Some(value)) = (text("key"), message.get("value")) {
                            // The folder comes from the folder dialog; a
                            // page may only put it back to the default.
                            if key == "downloads.folder" && value.as_str() != Some("") {
                                return;
                            }
                            // A store theme comes from the store (D-082); a
                            // page may only take it away.
                            if key.starts_with("store_theme") && (key != "store_theme" || !value.is_null()) {
                                return;
                            }
                            self.change_setting(key, value.clone());
                        }
                    }
                    "downloads.pick" => self.pick_download_folder(),
                    // A pin taken away on the settings page (D-093).
                    "pins.remove" => {
                        if let Some(url) = text("url").filter(|url| url.len() <= 4096) {
                            self.unpin(url);
                        }
                    }
                    // A site's size, forgotten (D-090).
                    "zoom.forget" => {
                        if let Some(site) = text("site").filter(|site| site.len() <= 300) {
                            self.zoom_forget(site);
                        }
                    }
                    // The picture the person chose, made ready by the settings page.
                    "wallpaper.own" => {
                        if let Some(data) = text("data") {
                            self.take_own_wallpaper(data);
                        }
                    }
                    // The new tab page drew its picture, this wide (0: it could not).
                    "wallpaper.drawn" => trace::note(&format!("wallpaper-drawn\t{}", message.get("w").and_then(Value::as_u64).unwrap_or(0))),
                    "privacy.clear" => {
                        let kinds = message.get("kinds");
                        let flag = |k: &str| kinds.and_then(|v| v.get(k)).and_then(Value::as_bool).unwrap_or(false);
                        let what = platform::Clear { cookies: flag("cookies"), cache: flag("cache"), history: flag("history"), downloads: flag("downloads") };
                        let range = message.get("since").and_then(Value::as_u64).unwrap_or(0);
                        self.clear_browsing_data(what, range);
                    }
                    kind if kind.starts_with("downloads.") => self.downloads_page(id, kind, &message),
                    kind if kind.starts_with("ext.") => self.extensions_page(kind, &message),
                    kind if kind.starts_with("passwords.") => self.passwords_page(id, kind, &message),
                    kind if kind.starts_with("feedback.") => self.feedback_page(id, kind, &message),
                    // A group of filter lists on or off.
                    "shield.group" => {
                        let on = message.get("on").and_then(Value::as_bool);
                        match (text("id"), on) {
                            (Some(group), Some(on)) => {
                                let group = group.to_string();
                                self.set_shield_group(&group, on);
                            }
                            _ => self.boot_pages(),
                        }
                    }
                    "shield.update" => self.refresh_shield(),
                    "update.look" => self.look_for_update(),
                    "update.apply" => self.apply_update(el),
                    // The task manager page asks every two seconds while it is shown.
                    "tasks.ask" => {
                        let Some(ui) = &self.ui else { return };
                        let proxy = self.proxy.clone();
                        ui.host.processes(Box::new(move |procs| {
                            let _ = proxy.send_event(UserEvent::Tasks(id, procs));
                        }));
                    }
                    "shield.resume" => {
                        if let Some(host) = text("host") {
                            self.set_paused(host, false);
                        }
                        self.boot_pages();
                    }
                    "shield.log.clear" => {
                        self.shield.clear_log();
                        self.boot_pages();
                    }
                    // The history page asks for what matches its search box,
                    // or for the next visits further down.
                    "history.search" => {
                        let query: String = text("q").unwrap_or("").chars().take(200).collect();
                        let offset = message.get("offset").and_then(Value::as_u64).map_or(0, |n| (n as usize).min(10_000_000));
                        self.history_search(id, query, offset);
                    }
                    "history.remove" => {
                        if let Some(url) = text("url") {
                            self.history.remove(url);
                            let url = url.to_string();
                            self.edit_history_archive(move |visit| visit.url != url);
                            self.touch();
                        }
                    }
                    // A tile taken off the new tab page, or put back (Undo).
                    "newtab.hide" | "newtab.show" => {
                        if let Some(site) = text("site").filter(|s| s.len() <= 255) {
                            self.history.hide(site, kind == "newtab.hide");
                            self.touch();
                        }
                        self.boot_pages();
                    }
                    // The new tab page's search box (D-130).
                    kind if kind.starts_with("newtab.") => self.newtab_page(id, kind, &message),
                    _ => {}
                }
            }
        }
    }

    // ----- the mini player (D-063) -----

    fn ask_mini(&mut self, tab: TabId, ask: skanpro_core::mini::Ask) {
        trace::note(&format!("mini-ask\t{}\t{}", self.tabs.index_of(tab).map_or(-1, |i| i as i64), ask.word()));
        let asked = self.ui.as_ref().is_some_and(|ui| ui.host.mini(tab, ask));
        if !asked {
            self.mini.gone(tab);
        }
    }

    /// The tab in front changed from `from` to `to`: a video that plays
    /// with sound in the tab left goes up by itself, and one that went up
    /// by itself comes back when its tab does.
    fn mini_on_switch(&mut self, from: Option<TabId>, to: TabId) {
        if !platform::has_mini_player() {
            return;
        }
        let from = from.filter(|f| self.ui.as_ref().is_some_and(|ui| ui.host.has(*f)));
        let asks = self.mini.switched(from, to, self.settings.mini_on_tab_switch, |t| self.tabs.get(t).is_some_and(|tab| tab.audible));
        for (tab, ask) in asks {
            self.ask_mini(tab, ask);
        }
    }

    /// What the main menu's mini player line can do now.
    fn mini_line(&self) -> menus::MiniLine {
        let Some(front) = self.tabs.active() else { return menus::MiniLine::Unavailable };
        if self.mini.holds(front) {
            return menus::MiniLine::Back;
        }
        let web_page = self.tabs.get(front).is_some_and(|t| !omnibox::is_internal(&t.url) && !is_new_tab(&t.url));
        if platform::has_mini_player() && web_page && self.ui.as_ref().is_some_and(|ui| ui.host.has(front)) {
            menus::MiniLine::Open
        } else {
            menus::MiniLine::Unavailable
        }
    }

    // ----- the browser's own pages -----

    /// Hand the task manager page what was measured.
    fn show_tasks(&mut self, id: TabId, procs: &[crate::tasks::ProcessUse]) {
        let Some(ui) = &self.ui else { return };
        if !ui.host.url(id).is_some_and(|u| omnibox::internal_page(&u) == Some("tasks")) {
            return;
        }
        let lines: Vec<crate::tasks::TabLine> = self
            .tabs
            .tabs()
            .iter()
            .map(|tab| {
                crate::tasks::TabLine { frame: ui.host.frame_id(tab.id), title: label(&self.i18n, tab), asleep: !ui.host.has(tab.id) }
            })
            .collect();
        let data = crate::tasks::rows(procs, &lines, &mut self.sampler, Instant::now());
        trace::note(&format!("tasks\t{}\t{}", procs.len(), data["rows"].as_array().map_or(0, |r| r.iter().filter(|r| r["tabs"].as_array().is_some_and(|t| !t.is_empty())).count())));
        ui.host.eval(id, &format!("if (location.protocol === 'skanpro:') window.__skanproTasks && window.__skanproTasks({data});"));
    }

    /// The new tab page's tiles: the most visited sites, nothing pinned.
    fn sites(&self, theme: &Theme) -> Vec<Value> {
        self.history
            .top_sites(MAX_SITES)
            .into_iter()
            .map(|site| {
                let letter: String = site.host.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
                json!({
                    "name": site.host,
                    "url": site.url,
                    "title": site.title,
                    "letter": letter,
                    "tint": css(theme.tint_for(&site.host)),
                    "icon": if self.settings.sharp_site_icons { self.site_icons.data_url(&site.host) } else { self.site_icons.small_data_url(&site.host) },
                })
            })
            .collect()
    }

    /// Everything a page of ours needs to draw itself. `page`: which one.
    fn page_data(&self, shell: &Theme, page: &str) -> Value {
        let theme = &self.pages_theme(shell, page);
        // Text on the accent: dark on a light accent, white on a dark one.
        let a = theme.accent;
        let luma = 0.2126 * f32::from(a.0) + 0.7152 * f32::from(a.1) + 0.0722 * f32::from(a.2);
        json!({
            "lang": self.i18n.lang(),
            "strings": serde_json::from_str::<Value>(&self.i18n.json()).unwrap_or(Value::Null),
            "version": env!("CARGO_PKG_VERSION"),
            "theme": {
                "dark": theme.dark,
                "bg": css(theme.bg_top),
                "surface": css(theme.chip),
                "ink": css(theme.ink),
                "ink2": css(theme.ink2),
                "ink3": css(theme.ink3),
                "hairline": css(theme.hairline),
                "hover": css(theme.hover),
                "accent": css(a),
                "danger": css(theme.danger),
                "on_accent": if luma > 150.0 { "#101014" } else { "#FFFFFF" },
            },
            "settings": self.settings,
            "languages": LANGUAGES.iter().map(|(id, name)| json!({ "id": id, "name": name })).collect::<Vec<_>>(),
            "engines": omnibox::ENGINES.iter().map(|e| json!({ "id": e.id, "name": e.name })).collect::<Vec<_>>(),
            // Parts of the settings page that have nothing behind them yet stay hidden.
            "features": { "shield": true, "sleep": true, "mini": platform::has_mini_player(), "pick_folder": platform::has_file_dialogs(), "wallpaper": !self.incognito, "store_themes": self.has_store(), "extensions": self.has_store(), "dock_floats": self.ui.as_ref().is_some_and(|ui| ui.shell.dock_floats()), "video_button": self.ui.as_ref().is_some_and(|ui| ui.shell.dock_floats()) },
            "platform": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
            "downloads_folder": self.download_rule().folder().to_string_lossy(),
            "sites": if self.incognito || !self.settings.newtab_shortcuts { Vec::new() } else { self.sites(theme) },
            "incognito": self.incognito,
            "blocked": self.shield.total(),
            // Read from disk in part, so only for the page that shows it.
            "shield": if page == "settings" { self.shield.status(&self.settings.shield) } else { Value::Null },
            "history": if page == "history" { self.history_view(theme, "", 0) } else { Value::Null },
            "downloads": if page == "downloads" { self.downloads_view(theme, &self.downloads_query) } else { Value::Null },
            "update": self.update_view(),
            "extensions": if page == "extensions" { self.extensions_view() } else { Value::Null },
            "wallpaper": if matches!(page, "newtab" | "settings") { self.wallpaper_view() } else { Value::Null },
            "wallpaper_own": page == "settings" && self.has_own_wallpaper(),
            "passwords": if page == "passwords" { self.passwords_view(theme) } else { Value::Null },
            "zoom": if page == "settings" { self.zoom_view() } else { Value::Null },
            "pins": if page == "settings" { self.pins_view() } else { Value::Null },
            "feedback": if page == "feedback" { self.feedback_view() } else { Value::Null },
        })
    }

    /// What the history page shows: visits matching `query` (all when it
    /// is empty), newest first, `HISTORY_PAGE` of them from `offset`, and
    /// the icon of each site among them, once.
    fn history_view(&self, theme: &Theme, query: &str, offset: usize) -> Value {
        let found = self.history.recent(query, offset + HISTORY_PAGE + 1);
        // Further back is the archive's (D-146), which the page reaches
        // through "more".
        let more = found.len() > offset + HISTORY_PAGE || self.dirs.history_archive().exists();
        let visits: Vec<&skanpro_core::history::Visit> = found.into_iter().skip(offset).take(HISTORY_PAGE).collect();
        self.history_page(theme, query, offset, &visits, more)
    }

    /// What the history page is sent: `visits`, and the icon of each site
    /// among them, once.
    fn history_page(&self, theme: &Theme, query: &str, offset: usize, visits: &[&skanpro_core::history::Visit], more: bool) -> Value {
        let mut icons = serde_json::Map::new();
        let items: Vec<Value> = visits
            .iter()
            .map(|visit| {
                let site = skanpro_core::history::site_of(&visit.url).unwrap_or_default();
                if !icons.contains_key(&site) {
                    if let Some(icon) = self.site_icons.small_data_url(&site) {
                        icons.insert(site.clone(), Value::String(icon));
                    }
                }
                let letter: String = site.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
                json!({ "url": visit.url, "title": visit.title, "last": visit.last, "site": site, "letter": letter, "tint": css(theme.tint_for(&site)) })
            })
            .collect();
        json!({ "q": query, "offset": offset, "items": items, "more": more, "icons": icons })
    }

    fn boot_page(&self, id: TabId) {
        let Some(ui) = &self.ui else { return };
        let Some(url) = ui.host.url(id).filter(|u| omnibox::is_internal(u)) else { return };
        // The check inside the script keeps the data away from any other
        // document, should the tab move on before the script runs.
        let data = self.page_data(ui.shell.theme(), omnibox::internal_page(&url).unwrap_or(""));
        ui.host.eval(id, &format!("if (location.protocol === 'skanpro:') window.__skanproBoot({data});"));
    }

    fn boot_pages(&self) {
        let Some(ui) = &self.ui else { return };
        for id in ui.host.ids() {
            self.boot_page(id);
        }
    }

    fn change_setting(&mut self, key: &str, value: Value) {
        let before = self.settings.clone();
        if self.settings.set(key, value).is_ok() {
            // A theme colour chosen in the settings, the system's included,
            // takes the place of a store theme (D-082): one look at a time,
            // as in Chrome.
            if key == "accent" {
                let _ = self.settings.set("store_theme", Value::Null);
            }
            self.settings_changed(&before);
        }
        // Also after a refused change, so the control shows the truth again.
        self.boot_pages();
    }

    /// The settings are no longer what they were (`before`): keep them and
    /// act on them.
    fn settings_changed(&mut self, before: &Settings) {
        if self.settings == *before {
            return;
        }
        // An incognito window's changes last as long as the window.
        if !self.incognito {
            if let Err(e) = self.settings.save(&self.dirs.settings()) {
                eprintln!("skanpro: could not save the settings: {e}");
            }
        }
        self.apply_settings(before);
        // Tab sleep may be on or off now, or its time other.
        self.look_at_tabs_soon();
    }

    fn apply_settings(&mut self, before: &Settings) {
        if before.language != self.settings.language {
            self.i18n = I18n::new(&self.settings.language);
        }
        if before.store_theme.is_some() && self.settings.store_theme.is_none() {
            trace::note("theme-off");
            self.drop_theme_picture();
        }
        if before.wallpaper != self.settings.wallpaper || before.store_theme != self.settings.store_theme {
            self.apply_wallpaper();
        }
        if before.downloads.video_button != self.settings.downloads.video_button {
            self.video_button_setting();
        }
        if before.dock_tuck && !self.settings.dock_tuck {
            self.show_dock("setting");
        }
        self.follow_settings_changed(before);
        if before.mini_button != self.settings.mini_button || before.mini_on_tab_switch != self.settings.mini_on_tab_switch {
            // Pages that have asked already hear the new answer (D-100),
            // and their switches show the new state (D-172).
            if let Some(ui) = &self.ui {
                let script = mini_button_answer(&self.settings);
                for id in ui.host.ids() {
                    ui.host.eval(id, &script);
                }
            }
        }
        if before.shield != self.settings.shield {
            self.shield.apply(&self.settings.shield);
            if let Some(ui) = &self.ui {
                ui.host.sweep_shield();
            }
        }
        if before.zoom != self.settings.zoom {
            self.zoom_settings_changed();
        }
        let placeholder = self.placeholder();
        let Some(ui) = &mut self.ui else { return };
        ui.shell.set_placeholder(&placeholder);
        ui.shell.set_reduce_motion(self.settings.reduce_motion);
        ui.shell.set_pins_always(self.settings.pins_shown);
        if before.theme != self.settings.theme || before.accent != self.settings.accent || before.store_theme != self.settings.store_theme {
            ui.window.set_theme(window_theme(self.settings.theme));
            let dark = match self.settings.theme {
                ThemeMode::Dark => true,
                ThemeMode::Light => false,
                ThemeMode::System => ui.window.theme() == Some(WindowTheme::Dark),
            };
            self.set_dark(dark);
        }
        if before.downloads != self.settings.downloads {
            if let Some(ui) = &self.ui {
                ui.host.set_download_rule(self.download_rule());
            }
        }
        let Some(ui) = &mut self.ui else { return };
        if (before.dock_size, before.dock_compact) != (self.settings.dock_size, self.settings.dock_compact) {
            ui.shell.set_dock_metrics(DockMetrics::new(self.settings.dock_size, self.settings.dock_compact));
            ui.host.set_insets(ui.shell.top_height(), ui.shell.page_bottom());
            self.place_overlay();
        }
        self.sync();
        self.paint(true);
    }

    /// The accent colour: the one chosen in the settings, else the
    /// system's.
    fn accent(&self, dark: bool) -> Option<Rgba> {
        self.settings.accent_rgb().map(Rgba::hex).or_else(|| platform::accent(dark))
    }

    /// The store theme in use (D-082). An incognito window keeps SKANPro's
    /// own colours, so that it looks like what it is.
    fn store_theme(&self) -> Option<&StoreTheme> {
        self.settings.store_theme.as_ref().filter(|_| !self.incognito)
    }

    /// The shell's colours: a store theme's, else light or dark with the
    /// accent, and a shade of it when the person chose it (D-081).
    fn shell_theme(&self, dark: bool) -> Theme {
        if let Some(theme) = self.store_theme().and_then(|t| Theme::from_store(t, |dark| self.accent(dark))) {
            return theme;
        }
        Theme::made(dark, self.accent(dark), self.settings.accent_rgb().is_some())
    }

    /// Our pages' colours (`page`: which one): the shell's; under a store
    /// theme a shade of it, and the new tab page on the theme's colour for
    /// it.
    fn pages_theme(&self, shell: &Theme, page: &str) -> Theme {
        let pages = self.store_theme().and_then(|store| Theme::store_pages(store, |dark| self.accent(dark)).map(|pages| (store, pages)));
        match pages {
            Some((store, pages)) if page == "newtab" => Theme::store_new_tab(store, &pages),
            Some((_, pages)) => pages,
            None => shell.clone(),
        }
    }

    fn set_dark(&mut self, dark: bool) {
        let theme = self.shell_theme(dark);
        self.grounds = Grounds::of(&self.pages_theme(&theme, ""), &self.pages_theme(&theme, "newtab"));
        let Some(ui) = &mut self.ui else { return };
        ui.shell.set_theme(theme);
        for id in ui.host.ids() {
            if let Some(tab) = self.tabs.get(id).filter(|t| omnibox::is_internal(&t.url)) {
                ui.host.set_background(id, page_background(&self.grounds, &tab.url));
            }
        }
    }

    // ----- the window -----

    fn on_resize(&mut self) {
        let Some(ui) = &mut self.ui else { return };
        let scale = ui.window.scale_factor();
        let size = ui.window.inner_size().to_logical::<f32>(scale);
        if size.width < 1.0 || size.height < 1.0 {
            return;
        }
        self.scale = scale;
        ui.shell.resize(size.width, size.height, scale as f32);
        ui.shell.set_maximized(ui.window.is_maximized());
        ui.host.set_insets(ui.shell.top_height(), ui.shell.page_bottom());
        self.remember_geometry();
        self.place_overlay();
        self.place_ext_popup();
        // Painted here, not on the next turn of the loop: while the user
        // drags a window edge the loop does not turn.
        self.paint(true);
    }

    fn remember_geometry(&mut self) {
        let Some(ui) = &self.ui else { return };
        let maximized = ui.window.is_maximized();
        if ui.window.is_minimized() == Some(true) || ui.window.fullscreen().is_some() {
            return;
        }
        if maximized {
            if let Some(g) = &mut self.geometry {
                g.maximized = true;
            }
        } else {
            let size = ui.window.inner_size().to_logical::<u32>(ui.window.scale_factor());
            let old = self.geometry.unwrap_or_default();
            let position = ui.window.outer_position().map_or((old.x, old.y), |p| (p.x, p.y));
            self.geometry = Some(WindowGeometry { x: position.0, y: position.1, width: size.width, height: size.height, maximized: false });
        }
        self.touch();
    }

    /// The shell holds a press of a button that the system says is up: its
    /// release went to another window (a page's, which belong to the
    /// engine's process), or was lost with the mouse's capture. Without
    /// this, a tab dragged in the floating dock stayed stuck to the pointer
    /// after the button was let go (the owner, 2026-12-09; D-162). The
    /// button must have been up for a moment first; until then this says
    /// when to look again.
    fn release_if_lost(&mut self) -> Option<Instant> {
        let held = self.ui.as_ref().and_then(|ui| ui.shell.held_button());
        let Some(button) = held.filter(|&b| platform::button_down(b) == Some(false)) else {
            self.press_up_since = None;
            return None;
        };
        // Not at once: the release may be the next message in the queue.
        let now = Instant::now();
        let lost_at = *self.press_up_since.get_or_insert(now) + LOST_AFTER;
        if now < lost_at {
            return Some(lost_at);
        }
        self.press_up_since = None;
        trace::note(&format!("press-lost\t{button:?}"));
        self.input(Input::Up { button });
        None
    }

    /// The pointer on the part of our frame that the system counts as
    /// its own (the maximise button on Windows), where winit sees nothing.
    fn on_frame(&mut self, event: FrameEvent) {
        let Some(ui) = &mut self.ui else { return };
        match event {
            FrameEvent::Pointer(x, y) => {
                let scale = ui.window.scale_factor();
                self.frame_pointer = true;
                self.pointer = ((x / scale) as f32, (y / scale) as f32);
                self.input(Input::Move { x: self.pointer.0, y: self.pointer.1 });
            }
            FrameEvent::Leave => {
                // Old news if the pointer is back inside by now.
                if std::mem::take(&mut self.frame_pointer) {
                    ui.shell.cancel_press();
                    self.input(Input::Leave);
                }
            }
            FrameEvent::Press => self.input(Input::Down { button: Button::Left, clicks: 1, shift: false }),
            // A press on the bar's empty stretch, which Windows takes to move
            // the window: the shell never hears of it, but the panel closes
            // as it does for any press beside it.
            FrameEvent::Caption => {
                if ui.shell.panel_open() {
                    ui.shell.close_panel();
                    self.paint(false);
                }
            }
            FrameEvent::Release => self.input(Input::Up { button: Button::Left }),
        }
    }

    fn click_count(&mut self, button: Button) -> u8 {
        let now = Instant::now();
        let (x, y) = self.pointer;
        let count = match &self.click {
            Some(c) if c.button == button && now.duration_since(c.at) < DOUBLE_CLICK && (c.x - x).abs() < 4.0 && (c.y - y).abs() < 4.0 => {
                c.count % 3 + 1
            }
            _ => 1,
        };
        self.click = Some(Click { at: now, x, y, button, count });
        count
    }
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.ui.is_none() {
            if let Err(e) = self.open_window(el) {
                eprintln!("skanpro: could not open the window: {e}");
                el.exit();
            }
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Web(id, event) => self.on_web(el, id, event),
            UserEvent::Frame(event) => self.on_frame(event),
            UserEvent::MoreFonts => self.add_more_fonts(),
            UserEvent::Shield(news) => self.on_shield(news),
            UserEvent::Open(open) => self.open_from_outside(open),
            UserEvent::Tasks(tab, procs) => self.show_tasks(tab, &procs),
            UserEvent::DislikesFailed(why) => trace::note(&format!("dislikes-failed\t{}", why.replace(['\t', '\n'], " "))),
            UserEvent::Dislikes(tab, video, n) => {
                trace::note(&format!("dislikes-answer\t{n}"));
                self.dislikes.keep(&video, n);
                if let Some(ui) = &self.ui {
                    // The page checks that it still shows that video.
                    ui.host.eval(tab, &crate::dislikes::script(&video, n));
                }
            }
            UserEvent::Suggestions(typed, list) => {
                trace::note(&format!("suggest-answer\t{}", list.len()));
                if typed == self.typed_now && self.ui.as_ref().is_some_and(|ui| ui.shell.address_focused()) {
                    self.show_suggestions(&list);
                }
                self.newtab_answer(&typed, &list);
            }
            UserEvent::Download(news) => self.on_download(news),
            UserEvent::SavedAs(key, path) => self.saved_as(key, path),
            UserEvent::FolderPicked(path) => self.folder_picked(path),
            UserEvent::ExtPicked(path) => self.ext_picked(path),
            UserEvent::Cleared(ok) => self.cleared(ok),
            UserEvent::CookiesTrimmed(id, asked, account) => self.cookies_trimmed(id, asked, account),
            UserEvent::HistoryFound(id, found) => self.history_found(id, found),
            UserEvent::Missing(ids) => self.found_missing(ids),
            UserEvent::Update(news) => self.on_update(news),
            UserEvent::Wallpaper(news) => self.on_wallpaper(news),
            UserEvent::SiteIcon(site, png) => self.on_site_icon(site, png),
            UserEvent::Passwords(news) => self.on_passwords_news(news),
            UserEvent::Video(news) => self.on_video(news),
            UserEvent::Lens(tab, step) => self.lens_step(tab, *step),
            UserEvent::PinLink(tab, number, said) => self.pin_link_said(tab, number, said),
            UserEvent::Feedback(news) => self.on_feedback(*news),
            UserEvent::Extensions(news) => self.on_extensions(*news),
            UserEvent::Engine(number, answer) => self.on_engine(number, answer),
            UserEvent::Popup(number, event) => self.on_popup(number, event),
            UserEvent::Busy(procs) => self.judge(procs),
            UserEvent::Frozen(id, frozen) => {
                trace::note(&format!("tab-frozen\t{}\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64), if frozen { "yes" } else { "no" }));
                if self.naps.answered(id, frozen, Instant::now()) {
                    // It froze as it came back: it must not stay so.
                    if let Some(ui) = &self.ui {
                        ui.host.wake(id);
                    }
                }
                // Refused: asked again later, when what kept it awake
                // may be over.
                self.look_at_tabs_soon();
            }
        }
        self.trace_address();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(ui) = &mut self.ui else { return };
        // The dock's own window: only the pointer matters there, and its
        // places are the dock's places in the main window.
        // The same for the suggestions' window, which hangs from the
        // address bar.
        let from_dock = ui.overlay.as_ref().is_some_and(|o| o.id() == id);
        let from_suggestions = ui.suggest_overlay.as_ref().is_some_and(|o| o.id() == id);
        let from_panel = ui.panel_overlay.as_ref().is_some_and(|o| o.id() == id);
        let from_keys = ui.keys_overlay.as_ref().is_some_and(|o| o.id() == id);
        let origin = if from_dock {
            let scale = ui.window.scale_factor();
            Some((0.0, ui.window.inner_size().to_logical::<f32>(scale).height - ui.shell.dock_height()))
        } else if from_suggestions {
            ui.shell.suggest_rect().map(|r| (r.x, r.y)).or(Some((-1.0e4, -1.0e4)))
        } else if from_panel {
            ui.shell.panel_rect().map(|r| (r.x, r.y)).or(Some((-1.0e4, -1.0e4)))
        } else if from_keys {
            ui.shell.keys_rect().map(|r| (r.x, r.y)).or(Some((-1.0e4, -1.0e4)))
        } else {
            None
        };
        if origin.is_some() && !matches!(event, WindowEvent::CursorMoved { .. } | WindowEvent::CursorLeft { .. } | WindowEvent::MouseInput { .. } | WindowEvent::MouseWheel { .. }) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => self.quit(el),
            WindowEvent::RedrawRequested => self.paint(true),
            WindowEvent::Resized(_) => self.on_resize(),
            WindowEvent::ScaleFactorChanged { scale_factor, mut inner_size_writer } => {
                if !ui.window.is_maximized() && ui.window.fullscreen().is_none() {
                    if let Some(size) = platform::rescaled_size(&ui.window, self.scale, scale_factor) {
                        let _ = inner_size_writer.request_inner_size(size);
                    }
                }
                self.on_resize();
            }
            WindowEvent::Moved(_) => {
                let screen = ui.window.current_monitor();
                self.remember_geometry();
                if screen != self.screen {
                    self.screen_seen(screen);
                }
            }
            WindowEvent::ThemeChanged(theme) => {
                if self.settings.theme == ThemeMode::System {
                    self.set_dark(theme == WindowTheme::Dark);
                    self.boot_pages();
                }
            }
            WindowEvent::Focused(focused) => {
                trace::note(if focused { "window-focus\ton" } else { "window-focus\toff" });
                self.window_focused = focused;
                if focused {
                    // Windows gives the keyboard back to the window itself,
                    // not to the page that had it. A menu of ours keeps it
                    // while it is up, and so does a panel that has it.
                    if !ui.shell.typing() && !ui.shell.menu_open() && !ui.shell.panel_has_keyboard() {
                        self.give_keyboard();
                    }
                } else {
                    // Anything else that takes the keyboard (the page, another
                    // program) closes the panel, as it does an extension's.
                    if ui.shell.panel_open() {
                        ui.shell.close_panel();
                    }
                    if platform::focus_went_to_page(&ui.window) {
                        ui.shell.blur_address();
                    }
                }
                if focused {
                    // What was just saved in a browser followed comes over
                    // (D-113).
                    self.follow_focus();
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                let ctrl_was = self.mods.control_key();
                self.mods = mods.state();
                // Ctrl+Tab and the like may follow (D-086).
                if self.mods.control_key() && !ctrl_was {
                    self.ctrl_down();
                }
            }
            // winit also reports, as presses, the keys that were already
            // down when the window got the keyboard: the L of a Ctrl+L
            // pressed inside a page, a key held while switching windows.
            // Nobody typed those here.
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. } => self.on_key(el, &event),
            WindowEvent::Ime(Ime::Preedit(text, _)) => self.input(Input::Preedit(text)),
            WindowEvent::Ime(Ime::Commit(text)) => {
                self.input(Input::Preedit(String::new()));
                self.input(Input::Text(text));
            }
            WindowEvent::CursorMoved { position, .. } => {
                // A press whose release went elsewhere ends where the
                // pointer last was, before this move can drag on with it.
                self.release_if_lost();
                let Some(ui) = &mut self.ui else { return };
                let mut p = position.to_logical::<f32>(ui.window.scale_factor());
                let (ox, oy) = origin.unwrap_or((0.0, 0.0));
                p.x += ox;
                p.y += oy;
                self.pointer = (p.x, p.y);
                self.pointer_window = Some(id);
                self.frame_pointer = false;
                if from_dock && self.dock_peek {
                    // On the dock: it stays up while the pointer is there.
                    self.retuck_at = None;
                }
                ui.shell.input(Input::Move { x: p.x, y: p.y }, &mut self.clipboard);
                let cursor = ui.shell.cursor();
                if cursor != self.cursor {
                    self.cursor = cursor;
                    ui.window.set_cursor(match cursor {
                        CursorKind::Text => CursorIcon::Text,
                        CursorKind::Default => CursorIcon::Default,
                    });
                }
            }
            WindowEvent::CursorLeft { .. } => {
                // Windows says a window was left some time after the pointer
                // has moved on: from the dock's window onto the top bar, the
                // top bar's moves come first. Only the window the pointer
                // was last in can say it is gone (else the next click on
                // the top bar finds no part under the pointer). Nor when it
                // only went on to a part of our own frame.
                if from_dock && self.dock_peek {
                    self.retuck_at = Some(Instant::now() + PEEK_LEFT);
                }
                if self.pointer_window.is_some_and(|last| last != id) {
                    return;
                }
                if origin.is_some() || !platform::pointer_on_frame() {
                    self.input(Input::Leave);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => Button::Left,
                    MouseButton::Middle => Button::Middle,
                    MouseButton::Right => Button::Right,
                    MouseButton::Back | MouseButton::Forward => {
                        if state == ElementState::Pressed {
                            self.run(el, if button == MouseButton::Back { Command::Back } else { Command::Forward });
                        }
                        return;
                    }
                    MouseButton::Other(_) => return,
                };
                // The press comes from another window than the last move (the
                // pointer went from the dock's window back onto the top bar,
                // to a place the main window had heard of before, so winit
                // kept quiet about it): ask the system where it is.
                if state == ElementState::Pressed || self.pointer_window != Some(id) {
                    if let Some((x, y)) = platform::cursor_in(&ui.window) {
                        let scale = ui.window.scale_factor();
                        self.pointer = ((x / scale) as f32, (y / scale) as f32);
                        self.pointer_window = Some(id);
                        ui.shell.input(Input::Move { x: self.pointer.0, y: self.pointer.1 }, &mut self.clipboard);
                    }
                }
                if trace::on() {
                    let from = if from_dock { "dock" } else if from_suggestions { "suggest" } else if from_panel { "panel" } else { "main" };
                    let what = if state == ElementState::Pressed { "down" } else { "up" };
                    trace::note(&format!("shell-press\t{from}\t{button:?} {what}\t{:.0} {:.0}", self.pointer.0, self.pointer.1));
                }
                match state {
                    ElementState::Pressed => {
                        let clicks = self.click_count(button);
                        self.input(Input::Down { button, clicks, shift: self.mods.shift_key() });
                    }
                    ElementState::Released => self.input(Input::Up { button }),
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x * WHEEL_LINE, y * WHEEL_LINE),
                    MouseScrollDelta::PixelDelta(p) => {
                        let p = p.to_logical::<f32>(ui.window.scale_factor());
                        (p.x, p.y)
                    }
                };
                self.input(Input::Wheel { dx, dy });
            }
            _ => {}
        }
        self.trace_address();
    }

    /// Runs after every batch of events and at every deadline. Animation is
    /// driven from here: one tick and one repaint per frame while something
    /// moves, and no wake-ups at all while nothing does (except the caret's
    /// blink).
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        platform::pump();
        self.drain_actions(el);
        // Closing was asked for just now (D-147): nothing more is done, and
        // the loop must not wait for one more message before it ends. Asked
        // for here, the loop would wait next with nothing left to wake it
        // (Windows run 55: the process ended 2.4 s later, or only by the
        // watchdog).
        if el.exiting() {
            el.set_control_flow(ControlFlow::Poll);
            return;
        }
        self.menu_gone();
        self.trace_address();
        let now = Instant::now();
        let mut deadline = None;
        let lost_check = self.release_if_lost();
        if self.ui.is_some() && now >= self.next_frame {
            let (shown, next, paced) = self.frame_times(now);
            let dt = shown.saturating_duration_since(self.last_tick).as_secs_f32();
            self.last_tick = shown;
            self.next_frame = next;
            let first = !self.moving;
            if let Some(ui) = &mut self.ui {
                self.moving = ui.shell.tick(dt);
            }
            self.trace_dock();
            let painting = Instant::now();
            self.paint(false);
            self.place_ime();
            if trace::on() {
                self.trace_frame(paced, first, painting.elapsed());
            }
        }
        if let Some(ui) = &self.ui {
            deadline = if self.moving || ui.shell.needs_paint() || ui.shell.settling() {
                Some(self.next_frame)
            } else {
                ui.shell.idle_wake_seconds().map(|s| now + Duration::from_secs_f32(s))
            };
        }
        if let Some(at) = self.save_at {
            if now >= at {
                self.save();
            } else {
                deadline = Some(deadline.map_or(at, |d| d.min(at)));
            }
        }
        if let Some(at) = lost_check {
            deadline = Some(deadline.map_or(at, |d| d.min(at)));
        }
        if self.retuck_at.is_some() && self.ui.as_ref().is_some_and(|ui| ui.shell.dock_held()) {
            // Not from under a press: a moment after it is let go.
            self.retuck_at = Some(now + PEEK_LEFT);
        }
        if let Some(at) = self.retuck_at {
            if now >= at {
                self.retuck_at = None;
                if std::mem::take(&mut self.dock_peek) {
                    if let Some(ui) = &mut self.ui {
                        ui.shell.set_dock_tucked(true);
                        trace::note("dock-tuck\ttucked\tpeek over");
                    }
                    deadline = Some(self.next_frame);
                }
            } else {
                deadline = Some(deadline.map_or(at, |d| d.min(at)));
            }
        }
        if let Some(at) = self.ext_popup_deadline() {
            if now >= at {
                self.ext_popup_overdue();
            } else {
                deadline = Some(deadline.map_or(at, |d| d.min(at)));
            }
        }
        if self.ext_stray_deadline().is_some_and(|at| now >= at) {
            self.ext_stray_look();
        }
        if let Some(at) = self.ext_stray_deadline() {
            deadline = Some(deadline.map_or(at, |d| d.min(at)));
        }
        if self.sleep_check_at.is_some_and(|at| now >= at) {
            self.put_tabs_to_sleep(now);
        }
        if let Some(at) = self.sleep_check_at {
            deadline = Some(deadline.map_or(at, |d| d.min(at)));
        }
        if let Some(at) = self.count_save_at {
            if now >= at {
                self.count_save_at = None;
                if let Some((path, bytes)) = self.shield.to_save() {
                    self.writer.write(path, bytes);
                }
            } else {
                deadline = Some(deadline.map_or(at, |d| d.min(at)));
            }
        }
        if let Some(at) = self.zoom_save_at {
            if now >= at {
                self.save_zoom();
            } else {
                deadline = Some(deadline.map_or(at, |d| d.min(at)));
            }
        }
        if let Some(at) = self.pins_save_at {
            if now >= at {
                self.save_pins();
            } else {
                deadline = Some(deadline.map_or(at, |d| d.min(at)));
            }
        }
        if let Some(at) = self.pin_link_due() {
            if now >= at {
                self.pin_link_overdue();
            } else {
                deadline = Some(deadline.map_or(at, |d| d.min(at)));
            }
        }
        if self.follow_deadline().is_some_and(|at| now >= at) {
            self.follow_due();
        }
        if let Some(at) = self.follow_deadline() {
            deadline = Some(deadline.map_or(at, |d| d.min(at)));
        }
        if let Some(wait) = platform::idle_wait() {
            deadline = Some(deadline.map_or(now + wait, |d| d.min(now + wait)));
        }
        el.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }

    fn exiting(&mut self, _el: &ActiveEventLoop) {
        self.shut();
        crate::ending::reached(crate::ending::LOOP_EXITING);
    }
}

/// How long after a refresh the next frame is begun (D-085): past the
/// refresh for certain (the timer wakes a little late, never early), with
/// nearly the whole refresh left for painting.
const AFTER_BLANK: Duration = Duration::from_micros(500);

/// The first refresh after `now`, when the screen refreshes every `period`
/// from `blank` (which may lie before `now` or after it).
fn next_blank(blank: Instant, period: Duration, now: Instant) -> Instant {
    let step = period.as_nanos().max(1);
    let wait = if now >= blank {
        step - (now - blank).as_nanos() % step
    } else {
        match (blank - now).as_nanos() % step {
            0 => step,
            ahead => ahead,
        }
    };
    now + Duration::from_nanos(u64::try_from(wait).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use winit::keyboard::KeyCode;

    /// A page can send anything as its top colour (D-092): only `#rrggbb`.
    #[test]
    fn only_a_plain_colour_from_a_page_tints_the_top_bar() {
        use skanpro_ui::Rgba;
        assert_eq!(super::page_colour("#1e6b52"), Some(Rgba(0x1E, 0x6B, 0x52, 255)));
        assert_eq!(super::page_colour("#FFFFFF"), Some(Rgba(255, 255, 255, 255)));
        for bad in ["", "#", "#fff", "1e6b52", "#1e6b5", "#1e6b520", "#1e6b5g", "red", "rgb(1,2,3)", "#+1+2+3", "#１２３４５６"] {
            assert_eq!(super::page_colour(bad), None, "{bad}");
        }
    }

    /// Frames are begun on the screen's beat (D-085): the refresh after
    /// now, wherever on the beat the compositor's last word lies.
    #[test]
    fn the_next_refresh_is_on_the_screens_beat() {
        use std::time::{Duration, Instant};
        let ms = Duration::from_millis;
        let t0 = Instant::now();
        let period = ms(10);
        // A refresh told of before now, a few refreshes back.
        assert_eq!(super::next_blank(t0, period, t0 + ms(25)), t0 + ms(30));
        // Now is a refresh itself: the next one.
        assert_eq!(super::next_blank(t0, period, t0 + ms(30)), t0 + ms(40));
        assert_eq!(super::next_blank(t0, period, t0), t0 + ms(10));
        // A refresh told of ahead of now (the compositor's next).
        assert_eq!(super::next_blank(t0 + ms(50), period, t0 + ms(25)), t0 + ms(30));
        assert_eq!(super::next_blank(t0 + ms(50), period, t0 + ms(30)), t0 + ms(40));
        // Just after a refresh, the whole refresh is left.
        let just_after = t0 + ms(20) + super::AFTER_BLANK;
        assert_eq!(super::next_blank(t0, period, just_after), t0 + ms(30));
        // At 240 Hz, as at 60.
        let fast = Duration::from_nanos(4_166_667);
        let shown = super::next_blank(t0, fast, t0 + ms(9));
        assert_eq!(shown, t0 + fast * 3);
    }

    /// A tab of one of our own pages is called by the page's name in the
    /// person's language, never by the word in its address.
    #[test]
    fn every_page_of_ours_has_a_name_in_the_persons_language() {
        use skanpro_core::tabs::{Placement, TabStrip};
        for lang in ["vi", "en"] {
            let i18n = super::I18n::new(lang);
            let mut tabs = TabStrip::new();
            for page in super::INTERNAL_PAGES {
                let id = tabs.open(&super::omnibox::internal_url(page), "", Placement::End, true);
                let name = super::label(&i18n, tabs.get(id).unwrap());
                assert!(!name.trim().is_empty() && name != page, "{lang}: the page {page} is called '{name}'");
            }
        }
    }

    /// `key_of` relies on winit printing key codes as the W3C names.
    #[test]
    fn winit_key_codes_print_as_dom_code_names() {
        use crate::keys::Key;
        for (code, key) in [
            (KeyCode::KeyT, Key::Letter('T')),
            (KeyCode::Digit9, Key::Digit(9)),
            (KeyCode::ArrowLeft, Key::Left),
            (KeyCode::BracketRight, Key::BracketRight),
            (KeyCode::Comma, Key::Comma),
            (KeyCode::F12, Key::F12),
            (KeyCode::Tab, Key::Tab),
            (KeyCode::Escape, Key::Escape),
        ] {
            assert_eq!(Key::from_code(&format!("{code:?}")), Some(key));
        }
    }

    /// ... and on the named keys being called the same by meaning as by
    /// position.
    #[test]
    fn winit_named_keys_print_as_dom_code_names() {
        use crate::keys::Key;
        use winit::keyboard::NamedKey;
        for (named, key) in [
            (NamedKey::Tab, Key::Tab),
            (NamedKey::Escape, Key::Escape),
            (NamedKey::F4, Key::F4),
            (NamedKey::F5, Key::F5),
            (NamedKey::F6, Key::F6),
            (NamedKey::F12, Key::F12),
            (NamedKey::ArrowLeft, Key::Left),
            (NamedKey::ArrowRight, Key::Right),
        ] {
            assert_eq!(Key::from_code(&format!("{named:?}")), Some(key));
        }
    }
}
