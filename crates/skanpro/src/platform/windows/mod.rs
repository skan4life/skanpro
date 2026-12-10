//! Windows (WebView2).

mod cookies;
mod extensions;
mod files;
mod frame;
mod install;
mod secrets;
mod menu;
mod overlay;
mod procs;
mod single;
mod workers;

pub use cookies::trim_cookies;
pub use extensions::{add_extension, close_engine_window, enable_extension, engine_windows, list_extensions, remove_extension, watch_popup};
pub use files::{clear_data, downloads_folder, has_file_dialogs, open_file, pick_file, pick_folder, save_as, show_in_folder};
pub use install::{
    add_shortcuts, default_install_folder, delete_when_gone, drives, profile_in_use, register_app, registered_folder, remove_shortcuts, set_registered_version,
    unregister_app,
};
pub use secrets::{delete_passkey, load_vault_key, open_hello_settings, passkeys, store_vault_key, verify, SystemKeys};
pub use menu::popup_menu;
pub use overlay::Overlay;
pub use procs::{main_frame_id, wait_for_engine, wait_for_exit};
pub use single::{claim_profile, listen, stop_listening};

use crate::keys::{self, Chord, Key};
use crate::platform::Asked;
use crate::trace;
use crate::waits::Waits;
use crate::web::{FrameHook, FrameScript, Judge, Send, WebEvent, WorkerHook};
use crate::UserEvent;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use skanpro_core::clicks::{self, MouseButton, Press};
use skanpro_core::omnibox;
use skanpro_shield::{Kind, Verdict};
use skanpro_ui::{FrameMap, Rgba};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Environment, ICoreWebView2Environment2, ICoreWebView2Profile4, ICoreWebView2_2, ICoreWebView2WebResourceRequestedEventArgs, ICoreWebView2WebResourceRequestedEventArgs2, ICoreWebView2_13, ICoreWebView2_15, ICoreWebView2_19, ICoreWebView2_22, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
    ICoreWebView2_8, ICoreWebView2AcceleratorKeyPressedEventArgs2, COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY,
    COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PHYSICAL_KEY_STATUS, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
    COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT,
};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2EnvironmentOptions, ICoreWebView2Frame2, ICoreWebView2NavigationCompletedEventArgs2, ICoreWebView2_4, ICoreWebView2ProcessFailedEventArgs2, COREWEBVIEW2_PROCESS_FAILED_KIND,
    COREWEBVIEW2_PROCESS_FAILED_REASON,
};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2ContextMenuItemCollection, ICoreWebView2ContextMenuRequestedEventArgs, ICoreWebView2Deferral, ICoreWebView2_11, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND,
    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU, COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND, COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO,
    COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE, COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT, COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO,
};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, CoreWebView2CustomSchemeRegistration, CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler, ContainsFullScreenElementChangedEventHandler,
    CapturePreviewCompletedHandler, ContentLoadingEventHandler, ContextMenuRequestedEventHandler, ExecuteScriptCompletedHandler, FaviconChangedEventHandler, FrameCreatedEventHandler, FrameDOMContentLoadedEventHandler, FrameNavigationStartingEventHandler, GetFaviconCompletedHandler, IsDocumentPlayingAudioChangedEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, ProcessFailedEventHandler, SetPermissionStateCompletedHandler, TrySuspendCompletedHandler, WebResourceRequestedEventHandler,
    WebResourceResponseReceivedEventHandler, WindowCloseRequestedEventHandler, ZoomFactorChangedEventHandler,
};
use windows::core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{FILETIME, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RCONTROL, VK_SHIFT};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowRect, KillTimer, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, MSG,
    SM_CXICON, SM_CXSMICON, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOWMAXIMIZED, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_POINTERDOWN,
};
use windows::UI::ViewManagement::{UIColorType, UISettings};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::EventLoopProxy;
use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
use winit::window::{Icon, Window, WindowAttributes};
use wry::{NewWindowFeatures, NewWindowResponse, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

/// All tabs share one WebView2 environment, hence one browser process.
pub struct Engine {
    /// Made by us on first use (`environment()`), not by wry: wry's cannot
    /// register the `skanpro` scheme or turn extensions on (D-079, D-080).
    environment: OnceCell<ICoreWebView2Environment>,
    /// The engine's profile folder.
    profile: PathBuf,
    /// An incognito window's engine: no extensions there.
    incognito: bool,
    /// Stops service workers that hang while starting.
    workers: Rc<workers::Watch>,
    /// How many views have been made.
    views: Cell<u32>,
    /// The engine's main process, once a view has said which it is (0
    /// until then): SKANPro waits for it to end when it closes (D-140).
    browser: Cell<u32>,
    /// The sites that may start sound by themselves, as origins.
    sound: Vec<String>,
    downloads: Rc<files::Downloads>,
    /// The language the engine's own words come in (`vi-VN`): SKANPro's,
    /// not Windows' (D-088). Set before the first view is made.
    language: RefCell<Option<String>>,
}

impl Engine {
    /// The engine's processes and SKANPro's own, measured (`tasks`).
    pub fn processes(&self, done: Box<dyn FnOnce(Vec<crate::tasks::ProcessUse>)>) {
        procs::processes(self.environment.get(), done);
    }

    pub fn new(profile: &Path, incognito: bool, worker_stopped: WorkerHook, sound: Vec<String>, downloads: Box<dyn Fn(crate::download::News)>) -> Self {
        Self {
            environment: OnceCell::new(),
            profile: profile.to_path_buf(),
            incognito,
            workers: workers::Watch::new(worker_stopped),
            views: Cell::new(0),
            browser: Cell::new(0),
            sound,
            downloads: files::Downloads::new(downloads),
            language: RefCell::new(None),
        }
    }

    /// The engine speaks `tag` (BCP 47) from its start on: its menus and
    /// dialogs, and the language sites are told is preferred.
    pub fn set_language(&self, tag: &str) {
        *self.language.borrow_mut() = Some(tag.to_string());
    }

    /// The environment every view of this window shares, made the first
    /// time a view needs it. None if the engine would not make one (wry
    /// then tries itself, and says why it cannot either).
    fn environment(&self) -> Option<ICoreWebView2Environment> {
        if let Some(environment) = self.environment.get() {
            return Some(environment.clone());
        }
        let began = Instant::now();
        let language = self.language.borrow().clone();
        match unsafe { create_environment(&self.profile, !self.incognito, language.as_deref()) } {
            Ok(environment) => {
                trace::note(&format!("engine-made	{:.0}	extensions {}", began.elapsed().as_secs_f64() * 1000.0, if self.incognito { "off" } else { "on" }));
                let _ = self.environment.set(environment.clone());
                Some(environment)
            }
            Err(e) => {
                eprintln!("skanpro: the engine could not be started: {e}");
                trace::note(&format!("engine-made	failed	{e}"));
                None
            }
        }
    }

    /// The engine's main process, once a view has been made.
    pub fn browser_pid(&self) -> Option<u32> {
        Some(self.browser.get()).filter(|pid| *pid != 0)
    }

    /// The engine's version (`143.0.3650.75`), once it runs.
    pub fn version(&self) -> Option<String> {
        let environment = self.environment.get()?;
        let mut version = PWSTR::null();
        unsafe { environment.BrowserVersionString(&mut version).ok()? };
        let version = take_pwstr(version);
        // ("143.0.3650.75 beta" on a test channel.)
        version.split_whitespace().next().map(str::to_string)
    }

    pub fn set_download_rule(&self, rule: crate::download::Rule) {
        self.downloads.set_rule(rule);
    }

    pub fn download_action(&self, key: u64, action: crate::download::Action) -> bool {
        self.downloads.act(key, action)
    }

    pub fn answer_download(&self, key: u64, path: Option<std::path::PathBuf>) {
        self.downloads.answer(key, path);
    }
}

/// An answer older than this belongs to a request that never reached us.
const GESTURE_MEMORY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct ViewState {
    /// Which of the views this is, counted from 1 in the order they were
    /// made: for the trace, where it says which view the engine told what.
    number: Cell<u32>,
    /// For each window a page has asked for and we have not answered yet:
    /// was there a click behind the request, and what did the click ask
    /// for? WebView2 turns its own pop-up blocker off inside an application
    /// and leaves the decision to it, and wry does not pass the engine's
    /// word on, so a handler of ours (which runs before wry asks us) notes
    /// it here.
    asked: RefCell<VecDeque<(Instant, Asked)>>,
    /// The engine's handle on the view, to register scripts with. Given up
    /// when the view closes.
    core: RefCell<Option<ICoreWebView2>>,
    /// Where the tab itself is going (the engine's number for that journey
    /// and the address without `#...`), from the moment it sets off until
    /// the document arrives or the journey ends without one. That document
    /// is the person's own choice: Shield never judges it.
    heading: RefCell<Option<(u64, String)>>,
    /// Where frames inside the page last set off for. Their documents are
    /// judged like anything else the page loads.
    frames: RefCell<VecDeque<String>>,
    /// The scripts handed to the engine that it has not confirmed yet, and
    /// what waits for which of them (`when_script_ready`).
    waits: RefCell<Waits<Held>>,
    /// Those scripts themselves, each with its site, until the engine has
    /// answered for them: a tab that sets off for a site meanwhile is sent
    /// its script once more (`send_after`).
    unanswered: RefCell<Vec<(String, HSTRING)>>,
    /// The engine's request for a right-click menu that SKANPro shows in
    /// its own way (D-089), by its number, until the menu closes: the
    /// engine waits on it.
    menu: RefCell<Option<(u64, ICoreWebView2ContextMenuRequestedEventArgs, ICoreWebView2Deferral)>>,
    /// When the person last pressed Ctrl+plus or Ctrl+minus in the page
    /// (D-090). The engine makes the page bigger or smaller for it, and
    /// says so, maybe after Ctrl is up again: that word is the person's.
    zoom_key: Cell<Option<Instant>>,
}

/// How long a zoom key pressed in a page vouches for the engine's next
/// word on the page's size.
const ZOOM_KEY_MEMORY: Duration = Duration::from_millis(1500);

/// Something that waits for a script: whose it is (for the trace), and how
/// it goes on.
struct Held {
    what: &'static str,
    then: Box<dyn FnOnce()>,
}

/// How many frame navigations are remembered. A page with more frames on
/// their way at once than this is rare, and all that is lost is that a
/// frame's document may pass unjudged while the tab itself is under way.
const FRAMES_REMEMBERED: usize = 32;

/// A script registered with a view. The engine names it a moment after it
/// was handed over.
pub struct ScriptId(Rc<Slot>);

#[derive(Default)]
struct Slot {
    name: RefCell<Option<String>>,
    /// Taken back before it had a name.
    unwanted: Cell<bool>,
}

fn without_fragment(url: &str) -> &str {
    url.split_once('#').map_or(url, |(before, _)| before)
}

/// Nothing is kept waiting longer than this for a script the engine has
/// not confirmed. The engine confirms within milliseconds; the limit is for
/// the day it does not, so that a page then loads late rather than never.
const SCRIPT_WAIT: Duration = Duration::from_millis(250);

/// Timers are a few milliseconds early as often as late: a wait that is
/// this close to the limit when its timer comes has reached it.
const TIMER_SLACK: Duration = Duration::from_millis(20);

thread_local! {
    /// The views with something waiting, for the timer that ends the wait.
    static WAITING: RefCell<Vec<Weak<ViewState>>> = const { RefCell::new(Vec::new()) };
}

/// Run `then` once the engine has confirmed the scripts handed to it for
/// `site` in this view: at once when none is on its way. `what` names the
/// one that waits, for the trace.
pub fn when_script_ready(state: &Rc<ViewState>, site: &str, what: &'static str, then: Box<dyn FnOnce()>) {
    // (Nothing of ours stays borrowed while `then` runs: it calls the engine.)
    let back = state.waits.borrow_mut().wait(site, Instant::now(), Held { what, then });
    if let Some(held) = back {
        return (held.then)();
    }
    if trace::on() {
        trace::note(&format!("held\t{what}\t{site}"));
    }
    WAITING.with(|views| views.borrow_mut().push(Rc::downgrade(state)));
    unsafe { SetTimer(None, 0, SCRIPT_WAIT.as_millis() as u32, Some(wait_over)) };
}

/// Wait right here, serving the engine's messages meanwhile, until it has
/// confirmed the scripts handed to it for `site` in this view. For a window
/// that a page opens: its script must be in place before the engine is
/// given the window, and it is given the window when the call that asked
/// for one returns.
pub fn await_script(state: &Rc<ViewState>, site: &str) {
    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    when_script_ready(state, site, "window", Box::new(move || flag.set(true)));
    let mut message = MSG::default();
    // (The limit of `when_script_ready` is a timer, which is a message
    // too: this never waits longer than that.)
    while !done.get() {
        unsafe {
            if matches!(GetMessageW(&mut message, None, 0, 0).0, 0 | -1) {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

/// The limit of a wait has passed (a timer of this thread, set by
/// `when_script_ready`; every wait has one).
unsafe extern "system" fn wait_over(_: HWND, _: u32, timer: usize, _: u32) {
    let _ = unsafe { KillTimer(None, timer) };
    let views = WAITING.with(|views| std::mem::take(&mut *views.borrow_mut()));
    let mut still: Vec<Weak<ViewState>> = Vec::new();
    for view in views {
        let Some(state) = view.upgrade() else { continue };
        let gone = state.waits.borrow_mut().overdue(Instant::now(), SCRIPT_WAIT.saturating_sub(TIMER_SLACK));
        state.let_go(gone, "late");
        // Younger waits stay, for the timers of their own.
        if state.waits.borrow().is_waiting() && !still.iter().any(|one| one.ptr_eq(&view)) {
            still.push(view);
        }
    }
    WAITING.with(|views| views.borrow_mut().extend(still));
}

impl ViewState {
    /// The engine has answered for a script of `site`, `began` after it
    /// was handed over.
    fn confirmed(&self, site: &str, began: Instant) {
        if trace::on() {
            trace::note(&format!("shield-script-ready\t{:.1}\t{site}", began.elapsed().as_secs_f64() * 1000.0));
        }
        self.answered(site);
        let gone = self.waits.borrow_mut().confirmed(site, Instant::now());
        self.let_go(gone, "ready");
    }

    /// The engine has answered for one script of `site` (or never will):
    /// that script need not be kept for sending after a tab any more.
    fn answered(&self, site: &str) {
        let mut unanswered = self.unanswered.borrow_mut();
        if let Some(at) = unanswered.iter().position(|(of, _)| of == site) {
            unanswered.remove(at);
        }
    }

    /// Let go what waited for a script. (Nothing of ours is borrowed here:
    /// what goes on calls the engine.)
    fn let_go(&self, gone: Vec<(Held, Duration)>, why: &str) {
        for (held, waited) in gone {
            if trace::on() {
                trace::note(&format!("released\t{}\t{why}\t{:.1}", held.what, waited.as_secs_f64() * 1000.0));
            }
            (held.then)();
        }
    }

    /// What stands behind the window the view's page asks for now.
    pub fn asked(&self) -> Asked {
        let mut asked = self.asked.borrow_mut();
        while let Some((at, answer)) = asked.pop_front() {
            if at.elapsed() < GESTURE_MEMORY {
                return answer;
            }
        }
        // Nothing noted means our handler is not there. Links must still
        // open then.
        Asked { by_user: true, behind: false }
    }
}

thread_local! {
    /// The last mouse button that went down over a page, and when. (One
    /// window per thread, as in `frame.rs`.)
    static PRESS: Cell<Option<(Instant, Press)>> = const { Cell::new(None) };
}

/// A mouse button went down over a page: `event` is the button's message,
/// as Windows names it to the window around the view (`frame.rs`). The
/// click itself goes to the engine's process, and the engine does not say
/// which button opened a window or what was held with it; this is the
/// system's own word on that, which no page can make up.
fn pressed(event: u32) {
    let button = match event {
        // (A finger or a pen that the engine takes as such, not as a mouse.)
        WM_LBUTTONDOWN | WM_POINTERDOWN => MouseButton::Left,
        WM_MBUTTONDOWN => MouseButton::Middle,
        _ => MouseButton::Other,
    };
    let held = held();
    PRESS.set(Some((Instant::now(), Press { button, primary: held.ctrl, shift: held.shift })));
    if trace::on() {
        trace::note(&format!("press\t{button:?}\t{}\t{}", held.ctrl, held.shift));
    }
}

/// Switches passed to the engine. wry's own defaults are replaced when this
/// is set, so the ones worth keeping are repeated here:
/// - msWebOOUI, msPdfOOUI: Edge's floating text and PDF toolbars.
/// - msSmartScreenProtection: a cloud lookup on every navigation
///   (DECISIONS.md, D-021).
///
/// Chromium's downloads in parts (ParallelDownloading) were measured and
/// are not asked for (D-087).
///
/// - BackForwardCache: the page left behind is kept whole and paused, so
///   Back and Forward show it at once, as in Edge and Chrome; WebView2 has
///   it off (D-201). `BackForwardCacheSize`: at most 2 pages a tab (Chrome
///   keeps 6), each for 10 minutes at most (the engine's own limit); the
///   engine lets them go when the machine is short of memory.
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --enable-features=BackForwardCache,BackForwardCacheSize:cache_size/2";

/// How long ago the system started this program. What happens before
/// `main` (loading the program and its libraries) counts as start-up too.
pub fn process_age() -> Option<Duration> {
    let (mut created, mut exited, mut kernel, mut user) = Default::default();
    // SAFETY: plain out-parameters; the pseudo-handle needs no closing.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user).ok()? };
    let now = unsafe { GetSystemTimePreciseAsFileTime() };
    // Both count 100 ns steps.
    let ticks = |time: FILETIME| u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime);
    Some(Duration::from_nanos(ticks(now).checked_sub(ticks(created))?.saturating_mul(100)))
}

pub fn init() {}

/// The process ends now, at once: everything is written by then, and
/// nothing a library might wait for as a process unwinds (its threads
/// stopped, its libraries told one by one) is to keep SKANPro alive
/// (`ending`, D-140).
pub fn end_now() -> ! {
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    // SAFETY: this process, ending itself.
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0)
}

pub fn pump() {}

pub fn idle_wait() -> Option<Duration> {
    None
}

fn hwnd_of(window: &Window) -> Option<HWND> {
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(HWND(handle.hwnd.get() as *mut _)),
        _ => None,
    }
}

/// The icon's number among the exe's resources (build.rs).
const APP_ICON: u16 = 1;

pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    // The icon compiled into the exe, in the two sizes this screen uses:
    // the small one for lists of windows, the large one for the taskbar and
    // the window switcher. The file holds a picture drawn for each size.
    let icon = |metric| {
        let side = unsafe { GetSystemMetrics(metric) }.max(16) as u32;
        Icon::from_resource(APP_ICON, Some(PhysicalSize::new(side, side))).ok()
    };
    attrs.with_window_icon(icon(SM_CXSMICON)).with_taskbar_icon(icon(SM_CXICON))
}

pub fn window_created(window: &Window, proxy: &EventLoopProxy<UserEvent>) {
    if let Some(hwnd) = hwnd_of(window) {
        frame::install(hwnd, proxy.clone());
        single::main_window(hwnd);
    }
}

/// Size and place a new window that is not on screen yet, whole on one
/// screen. `position` is where its corner was last time; without one it is
/// centred.
pub fn place(window: &Window, inner: LogicalSize<f64>, position: Option<PhysicalPosition<i32>>) {
    let Some(hwnd) = hwnd_of(window) else { return };
    unsafe {
        let monitor = match position {
            Some(p) => MonitorFromPoint(POINT { x: p.x + 80, y: p.y + 20 }, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY),
        };
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        let (mut dpi, mut dpi_y) = (96, 96);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y).is_err() {
            dpi = 96;
        }
        let scale = f64::from(dpi) / 96.0;
        // The usable screen, widened by the borders nobody sees.
        let border = frame::border(dpi);
        let work = info.rcWork;
        let (area_x, area_y) = (work.left - border, work.top);
        let (area_w, area_h) = (work.right - work.left + 2 * border, work.bottom - work.top + border);
        let (w, h) = frame::outer_size(((inner.width * scale).round() as i32, (inner.height * scale).round() as i32), dpi);
        let (w, h) = (w.min(area_w), h.min(area_h));
        let (x, y) = match position {
            Some(p) => (p.x.clamp(area_x, area_x + area_w - w), p.y.clamp(area_y, area_y + area_h - h)),
            None => (area_x + (area_w - w) / 2, area_y + (area_h - h) / 2),
        };
        // Landing on a screen with another scale makes Windows resize the
        // window on the way; asking once more settles it.
        for _ in 0..2 {
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            let mut now = RECT::default();
            if GetWindowRect(hwnd, &mut now).is_ok() && (now.left, now.top, now.right - now.left, now.bottom - now.top) == (x, y, w, h) {
                break;
            }
        }
    }
}

pub fn show(window: &Window, maximized: bool) {
    if maximized {
        if let Some(hwnd) = hwnd_of(window) {
            // Straight to maximised, without the smaller window showing first.
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWMAXIMIZED);
            }
        }
    }
    window.set_visible(true);
}

/// The content size to ask winit for when the window's scale changes, so
/// that the content keeps its size in logical pixels. winit's own answer
/// adds a title bar that our window does not have, and the window would
/// grow by that much with every change.
pub fn rescaled_size(window: &Window, from: f64, to: f64) -> Option<PhysicalSize<u32>> {
    let hwnd = hwnd_of(window)?;
    if from <= 0.0 || to <= 0.0 {
        return None;
    }
    // Still the size from before the change.
    let now = window.inner_size();
    let caption = frame::caption_height(hwnd, (to * 96.0).round() as u32);
    let width = (f64::from(now.width) * to / from).round() as u32;
    let height = (f64::from(now.height) * to / from).round() as i32 - caption;
    Some(PhysicalSize::new(width.max(1), height.max(1) as u32))
}

pub fn set_frame_map(window: &Window, map: FrameMap) {
    frame::set_map(map, window.scale_factor());
}

pub fn pointer_on_frame() -> bool {
    frame::pointer_on_frame()
}

/// Where the pointer is now, in the window's client pixels. (winit drops a
/// move to the place a window last heard of, so a window the pointer comes
/// back to from one of ours over the page may not say where it is.)
pub fn cursor_in(window: &Window) -> Option<(f64, f64)> {
    let hwnd = hwnd_of(window)?;
    let mut point = POINT::default();
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point).ok()?;
        windows::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut point).as_bool().then_some((f64::from(point.x), f64::from(point.y)))
    }
}

/// Whether a mouse button is down now, as the system knows it (D-162).
/// The shell asks while it holds a press whose release has not come: the
/// pages are windows of the engine's process, and a release can end up in
/// one of them instead of the dock's window that had the press, which
/// would leave a dragged tab stuck to the pointer. The physical state, so
/// the buttons swapped for a left hand count.
pub fn button_down(button: skanpro_ui::Button) -> Option<bool> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
    use windows::Win32::UI::WindowsAndMessaging::SM_SWAPBUTTON;
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let key = match (button, swapped) {
        (skanpro_ui::Button::Left, false) | (skanpro_ui::Button::Right, true) => VK_LBUTTON,
        (skanpro_ui::Button::Right, false) | (skanpro_ui::Button::Left, true) => VK_RBUTTON,
        (skanpro_ui::Button::Middle, _) => VK_MBUTTON,
    };
    Some(unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0)
}

pub fn has_menus() -> bool {
    true
}

/// The engine runs Chrome's extensions here (D-079).
pub fn has_extensions() -> bool {
    true
}

pub fn caption_buttons() -> bool {
    true
}

pub fn left_inset() -> f32 {
    8.0
}

/// The accent colour the user chose in Windows' settings, in the shade
/// Windows itself uses on a light or a dark surface.
pub fn accent(dark: bool) -> Option<Rgba> {
    let shade = if dark { UIColorType::AccentLight2 } else { UIColorType::AccentDark1 };
    let color = UISettings::new().ok()?.GetColorValue(shade).ok()?;
    Some(Rgba(color.R, color.G, color.B, 255))
}

/// A view of the installer's own (`setup.rs`): wry serves its page at
/// https://skanpro.localhost/ (the browser's views have the `skanpro` scheme
/// registered with the engine instead, D-080).
pub fn configure_setup_view(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    builder.with_https_scheme(true)
}

pub fn configure_webview<'a>(builder: WebViewBuilder<'a>, engine: &Engine, popup: Option<&NewWindowFeatures>) -> WebViewBuilder<'a> {
    let builder = builder.with_additional_browser_args(BROWSER_ARGS);
    // A window opened by a page must live where its opener lives, which is
    // the one environment all our views share anyway.
    let environment = match popup {
        Some(features) => Some(features.opener.environment.clone()),
        None => engine.environment(),
    };
    match environment {
        Some(environment) => builder.with_environment(environment),
        None => builder,
    }
}

/// The engine's environment: the profile in `profile`, our pages' scheme
/// registered, extensions on or off, its own words in `language` (Windows'
/// language when none is given, as wry would do).
unsafe fn create_environment(profile: &Path, extensions: bool, language: Option<&str>) -> Result<ICoreWebView2Environment, String> {
    unsafe {
        let options = CoreWebView2EnvironmentOptions::default();
        options.set_additional_browser_arguments(BROWSER_ARGS.to_string());
        options.set_are_browser_extensions_enabled(extensions);
        if let Some(language) = language.map(str::to_string).or_else(system_language) {
            options.set_language(language);
        }
        // Our pages get a scheme of their own, which the engine treats as a
        // secure origin with a host (`skanpro://localhost/`), and which no
        // extension may ask to run scripts in (they may only ask for http,
        // https and file pages). No other origin may load from it.
        let scheme = CoreWebView2CustomSchemeRegistration::new("skanpro".to_string());
        scheme.set_treat_as_secure(true);
        scheme.set_has_authority_component(true);
        options.set_scheme_registrations(vec![Some(scheme.into())]);
        let (tx, rx) = std::sync::mpsc::channel();
        let made = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, environment| {
            let _ = tx.send(result.and_then(|()| environment.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_POINTER))));
            Ok(())
        }));
        CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &HSTRING::from(profile), &ICoreWebView2EnvironmentOptions::from(options), &made).map_err(|e| e.message())?;
        match webview2_com::wait_with_pump(rx) {
            Ok(Ok(environment)) => Ok(environment),
            Ok(Err(e)) => Err(e.message()),
            Err(e) => Err(format!("{e:?}")),
        }
    }
}

/// The language of Windows' own words (`vi-VN`), which the engine uses for
/// its dialogs and sends to sites as the preferred one.
fn system_language() -> Option<String> {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES, MAX_LOCALE_NAME};
    let mut name = [0u16; MAX_LOCALE_NAME as usize];
    // SAFETY: plain calls with a buffer of the size Windows asks for.
    let len = unsafe { LCIDToLocaleName(u32::from(GetUserDefaultUILanguage()), Some(&mut name), LOCALE_ALLOW_NEUTRAL_NAMES) };
    // (The length counts the closing nul.)
    (len > 1).then(|| String::from_utf16_lossy(&name[..len as usize - 1]))
}

/// Our pages (`skanpro://localhost/...`) are answered from the program
/// (`pages.rs`), as wry answers its own protocols elsewhere.
unsafe fn serve_pages(webview: &WebView) -> windows::core::Result<()> {
    unsafe {
        let core = webview.controller().CoreWebView2()?;
        let ours = HSTRING::from("skanpro://*");
        match core.cast::<ICoreWebView2_22>() {
            Ok(core) => core.AddWebResourceRequestedFilterWithRequestSourceKinds(&ours, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL)?,
            Err(_) => core.AddWebResourceRequestedFilter(&ours, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
        }
        let environment = webview.environment();
        let mut token = 0i64;
        core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut uri = PWSTR::null();
                args.Request()?.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                if !uri.starts_with("skanpro:") {
                    return Ok(());
                }
                let Ok(request) = wry::http::Request::builder().uri(uri.as_str()).body(Vec::new()) else { return Ok(()) };
                let answer = crate::pages::respond(&request);
                let headers: String = answer.headers().iter().filter_map(|(name, value)| Some(format!("{}: {}\r\n", name.as_str(), value.to_str().ok()?))).collect();
                let body = answer.body();
                let stream = if body.is_empty() { None } else { SHCreateMemStream(Some(body)) };
                let reason = HSTRING::from(answer.status().canonical_reason().unwrap_or(""));
                let response = environment.CreateWebResourceResponse(stream.as_ref(), i32::from(answer.status().as_u16()), &reason, &HSTRING::from(headers))?;
                args.SetResponse(&response)
            })),
            &mut token,
        )
    }
}

pub fn webview_created(webview: &WebView, engine: &Engine, send: &Send, state: &Rc<ViewState>, on_frame: FrameHook) {
    let _ = engine.environment.set(webview.environment());
    engine.views.set(engine.views.get() + 1);
    if engine.browser.get() == 0 {
        let mut pid = 0u32;
        if unsafe { webview.controller().CoreWebView2().and_then(|core| core.BrowserProcessId(&mut pid)) }.is_ok() && pid != 0 {
            engine.browser.set(pid);
            // Whose child it is says whether Windows counts it as SKANPro's
            // (an engine left over by a SKANPro that has ended is nobody's).
            if trace::on() {
                trace::note(&format!("engine-process\t{pid}\t{}", procs::parent_of(pid).map_or(-1, i64::from)));
            }
        }
    }
    state.number.set(engine.views.get());
    if trace::on() {
        trace::note(&format!("view\t{}", state.number.get()));
    }
    // Once is enough: the engine keeps what it is told in the profile, and
    // the first view has not set off for its first page yet.
    if state.number.get() == 1 {
        if let Err(e) = unsafe { let_sound(webview, &engine.sound) } {
            eprintln!("skanpro: the engine could not be told which sites may start sound: {e}");
            trace::note("sound-from\t-\tnot told");
        }
    }
    if let Err(e) = unsafe { serve_pages(webview) } {
        eprintln!("skanpro: the browser's own pages cannot be shown: {e}");
    }
    if let Err(e) = unsafe { hook(webview, send, state) } {
        eprintln!("skanpro: could not listen to the engine: {e}");
    }
    if let Err(e) = unsafe { webview.controller().CoreWebView2().and_then(|core| engine.downloads.listen(&core)) } {
        eprintln!("skanpro: could not hear the view's downloads: {e}");
    }
    if let Err(e) = unsafe { follow(webview, state, on_frame) } {
        eprintln!("skanpro: Shield could not follow the view: {e}");
    }
    engine.workers.view_made(state);
}

/// From now on `judge` is asked about everything the view's page loads.
/// For a window that a page opened this must wait until the engine has
/// taken the window: the engine never calls what was set up before that.
pub fn watch_requests(webview: &WebView, state: &Rc<ViewState>, judge: Judge) {
    if let Err(e) = unsafe { guard(webview, state, judge) } {
        eprintln!("skanpro: Shield could not listen to the engine: {e}");
    }
}

/// Run `source`, the script for `site`, at the start of every document the
/// view loads, in all its frames: of every document that starts after the
/// engine has confirmed the script, that is (`when_script_ready`).
pub fn add_script(state: &Rc<ViewState>, site: &str, source: &str) -> Option<ScriptId> {
    // Nothing of ours stays borrowed while the engine is called.
    let core = state.core.borrow().clone()?;
    let slot = Rc::new(Slot::default());
    let (named, owner, view, began, of) = (slot.clone(), core.clone(), Rc::downgrade(state), Instant::now(), site.to_string());
    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, name| {
        if result.is_ok() {
            if named.unwanted.get() {
                let _ = unsafe { owner.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(name)) };
            } else {
                *named.name.borrow_mut() = Some(name);
            }
        }
        // Confirmed or refused: nothing waits for this one any longer.
        if let Some(view) = view.upgrade() {
            view.confirmed(&of, began);
        }
        Ok(())
    }));
    let source = HSTRING::from(source);
    state.waits.borrow_mut().handed(site);
    state.unanswered.borrow_mut().push((site.to_string(), source.clone()));
    if unsafe { core.AddScriptToExecuteOnDocumentCreated(&source, &handler) }.is_err() {
        // Refused on the spot: no answer will come.
        state.answered(site);
        let gone = state.waits.borrow_mut().confirmed(site, Instant::now());
        state.let_go(gone, "refused");
        return None;
    }
    Some(ScriptId(slot))
}

pub fn remove_script(state: &ViewState, id: ScriptId) {
    let name = id.0.name.borrow_mut().take();
    match name {
        Some(name) => {
            let core = state.core.borrow().clone();
            if let Some(core) = core {
                let _ = unsafe { core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(name)) };
            }
        }
        None => id.0.unwanted.set(true),
    }
}

/// The view is going away: let go of the engine, and of what waited for
/// it (a document held back has nowhere to load any more).
pub fn view_closing(engine: &Engine, state: &ViewState) {
    finish_menu(state, None, None);
    engine.workers.view_gone(state);
    state.core.borrow_mut().take();
    state.waits.borrow_mut().clear();
    state.unanswered.borrow_mut().clear();
}

/// Run `source`, the script for `site`, in the document the tab is on its
/// way to. The engine runs what it is given during a journey in the new
/// document, as that begins to load: later than a registered script would
/// run (the page's first script may have run), but the document does not
/// go without. The script itself sees to it that it acts once in a
/// document, should the registered one have been there after all.
fn send_after(core: &ICoreWebView2, site: &str, source: &HSTRING) {
    // (Only a trace wants to know how it went.)
    let answered = trace::on().then(|| {
        trace::note(&format!("shield-script-late\tsent\t{site}"));
        let (began, site) = (Instant::now(), site.to_string());
        ExecuteScriptCompletedHandler::create(Box::new(move |result, _| {
            let how = if result.is_ok() { "ran" } else { "failed" };
            trace::note(&format!("shield-script-late\t{how}\t{:.1}\t{site}", began.elapsed().as_secs_f64() * 1000.0));
            Ok(())
        }))
    });
    let _ = unsafe { core.ExecuteScript(source, answered.as_ref()) };
}

/// A frame's document on its way to the view waits here while the script
/// of its site is not confirmed. (`class`: whose document, for the trace.)
///
/// The tab's own document never waits. The engine confirms a script that
/// was handed over while the tab was under way only once the tab has
/// arrived, so that wait could only end at its limit; and the document
/// gets the script regardless (RESEARCH.md 9, DECISIONS.md D-051).
fn hold(view: &Rc<ViewState>, args: &ICoreWebView2WebResourceRequestedEventArgs, class: &'static str, uri: &str) {
    let Some(site) = skanpro_shield::host_of(uri) else { return };
    if !view.waits.borrow().awaited(&site) {
        return;
    }
    if let Ok(deferral) = unsafe { args.GetDeferral() } {
        when_script_ready(
            view,
            &site,
            class,
            Box::new(move || {
                let _ = unsafe { deferral.Complete() };
            }),
        );
    }
}

/// What a request is for, in Shield's words. `None`: a document.
fn kind_of(context: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> Option<Kind> {
    Some(match context {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => return None,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => Kind::Stylesheet,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => Kind::Image,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => Kind::Media,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => Kind::Font,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => Kind::Script,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE => Kind::Xhr,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => Kind::Websocket,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => Kind::Ping,
        _ => Kind::Other,
    })
}

/// Shield's part, the journeys: where the tab is going, and every frame
/// that sets off, which is told to `on_frame`.
unsafe fn follow(webview: &WebView, state: &Rc<ViewState>, on_frame: FrameHook) -> windows::core::Result<()> {
    let FrameHook { starting: on_frame, loaded } = on_frame;
    unsafe {
        let core = webview.controller().CoreWebView2()?;
        *state.core.borrow_mut() = Some(core.clone());
        let mut token = 0i64;

        // The tab sets off (again for every redirect on the way)...
        let starting = state.clone();
        core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |core, args| {
                let Some(args) = args else { return Ok(()) };
                let mut cancelled = BOOL::default();
                args.Cancel(&mut cancelled)?;
                if cancelled.as_bool() {
                    return Ok(());
                }
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                if trace::on() {
                    let mut redirected = BOOL::default();
                    let _ = args.IsRedirected(&mut redirected);
                    trace::note(&format!("nav-start\t{}\t{uri}\t{}", if redirected.as_bool() { "redirect" } else { "new" }, starting.number.get()));
                }
                let mut journey = 0u64;
                args.NavigationId(&mut journey)?;
                *starting.heading.borrow_mut() = Some((journey, without_fragment(&uri).to_string()));
                // The script for where the tab is going, when it was handed
                // to the engine only now (by the handler before this one, as
                // the journey began or turned) or is unanswered for another
                // reason: the engine passes on nothing while a tab is under
                // way, so the document will have started without it, unless
                // it lands in a part of the engine all of its own, which gets
                // every script on the spot (RESEARCH.md 9). We cannot tell
                // which it will be, so the script is sent after the tab too.
                if let (Some(core), Some(site)) = (core, skanpro_shield::host_of(&uri)) {
                    // (Nothing of ours stays borrowed while the engine is
                    // called. The newest first: it is the one that acts.)
                    let late: Vec<HSTRING> = starting.unanswered.borrow().iter().rev().filter(|(of, _)| *of == site).map(|(_, source)| source.clone()).collect();
                    for source in late {
                        send_after(&core, &site, &source);
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        // ... has arrived...
        let arrived = state.clone();
        core.add_ContentLoading(
            &ContentLoadingEventHandler::create(Box::new(move |_, _| {
                arrived.heading.borrow_mut().take();
                arrived.frames.borrow_mut().clear();
                Ok(())
            })),
            &mut token,
        )?;
        // ... or went nowhere: a jump inside the page, a download, a
        // journey given up. (One that a newer one has overtaken is not the
        // one remembered any more.)
        let ended = state.clone();
        core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut journey = 0u64;
                args.NavigationId(&mut journey)?;
                let mut heading = ended.heading.borrow_mut();
                if heading.as_ref().is_some_and(|(current, _)| *current == journey) {
                    heading.take();
                }
                Ok(())
            })),
            &mut token,
        )?;

        let framing = state.clone();
        core.add_FrameNavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut cancelled = BOOL::default();
                args.Cancel(&mut cancelled)?;
                if cancelled.as_bool() {
                    return Ok(());
                }
                let mut uri = PWSTR::null();
                args.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                if trace::on() {
                    trace::note(&format!("frame-start\t{uri}"));
                }
                {
                    let mut frames = framing.frames.borrow_mut();
                    if frames.len() >= FRAMES_REMEMBERED {
                        frames.pop_front();
                    }
                    frames.push_back(without_fragment(&uri).to_string());
                }
                on_frame(&uri);
                Ok(())
            })),
            &mut token,
        )?;

        // Each frame of the page itself, once its document is there, may
        // get script of its own: a cookie box that lives in a frame of its
        // own site is answered in there (D-148). Its address is the one it
        // last set off for.
        let loaded: Rc<FrameScript> = Rc::from(loaded);
        core.cast::<ICoreWebView2_4>()?.add_FrameCreated(
            &FrameCreatedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let Ok(frame) = args.Frame()?.cast::<ICoreWebView2Frame2>() else { return Ok(()) };
                let address = Rc::new(RefCell::new(String::new()));
                let mut token = 0i64;
                let heard = address.clone();
                frame.add_NavigationStarting(
                    &FrameNavigationStartingEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let mut uri = PWSTR::null();
                        args.Uri(&mut uri)?;
                        *heard.borrow_mut() = take_pwstr(uri);
                        Ok(())
                    })),
                    &mut token,
                )?;
                let asking = loaded.clone();
                frame.add_DOMContentLoaded(
                    &FrameDOMContentLoadedEventHandler::create(Box::new(move |frame, _| {
                        let Some(frame) = frame.and_then(|frame| frame.cast::<ICoreWebView2Frame2>().ok()) else { return Ok(()) };
                        // Nothing of ours stays borrowed while the app is asked.
                        let url = address.borrow().clone();
                        let Some(script) = asking(&url) else { return Ok(()) };
                        let began = Instant::now();
                        let ran = ExecuteScriptCompletedHandler::create(Box::new(move |result, _| {
                            if trace::on() {
                                trace::note(&format!("frame-script\t{}\t{:.1}", if result.is_ok() { "ran" } else { "failed" }, began.elapsed().as_secs_f64() * 1000.0));
                            }
                            Ok(())
                        }));
                        frame.ExecuteScript(&HSTRING::from(script), &ran)?;
                        Ok(())
                    })),
                    &mut token,
                )?;
                Ok(())
            })),
            &mut token,
        )?;
        Ok(())
    }
}

/// Shield's part, the requests: every one the page makes passes `judge`.
unsafe fn guard(webview: &WebView, state: &Rc<ViewState>, judge: Judge) -> windows::core::Result<()> {
    unsafe {
        let core = webview.controller().CoreWebView2()?;
        let mut token = 0i64;
        // Everything: what the page asks for, its frames and its own
        // workers included, and what the workers ask for that a site keeps
        // behind its pages. (Older engines only show what the page itself
        // asks for.) Every view asks for the workers' requests, not one
        // view for them all as the engine's makers advise: the engine tells
        // one view of each request, the view whose page set the worker to
        // work, whichever view first met that worker (measured on WebView2
        // 158, RESEARCH.md 9.2). A view made for a window that a page
        // opened is told of none, whatever it asks for.
        let everything = HSTRING::from("*");
        match core.cast::<ICoreWebView2_22>() {
            Ok(core) => core.AddWebResourceRequestedFilterWithRequestSourceKinds(
                &everything,
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
            )?,
            Err(_) => core.AddWebResourceRequestedFilter(&everything, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
        }
        let environment = webview.environment();
        let view = state.clone();
        core.add_WebResourceRequested(
            &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let request = args.Request()?;
                let mut uri = PWSTR::null();
                request.Uri(&mut uri)?;
                let uri = take_pwstr(uri);
                // Not from the web. The browser's own pages are not
                // either: wry serves them from this same event.
                if !omnibox::is_web(&uri) {
                    return Ok(());
                }
                let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                args.ResourceContext(&mut context)?;
                let mut source = COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT;
                if let Ok(args) = args.cast::<ICoreWebView2WebResourceRequestedEventArgs2>() {
                    let mut kinds = COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS::default();
                    if args.RequestedSourceKind(&mut kinds).is_ok() {
                        source = kinds;
                    }
                }
                // A document on its way: whose, when it is let through.
                let mut document = None;
                let verdict = if source != COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT {
                    // A worker belongs to a site, not to a tab. The engine
                    // tells the view whose page set it to work (its makers
                    // say that more than one view may be told). Judged by
                    // where the request says it comes from.
                    let mut referrer = PWSTR::null();
                    let from = match request.Headers().and_then(|headers| headers.GetHeader(&HSTRING::from("Referer"), &mut referrer)) {
                        Ok(()) => take_pwstr(referrer),
                        Err(_) => String::new(),
                    };
                    let verdict = judge(&uri, kind_of(context).unwrap_or(Kind::Other), Some(&from));
                    if trace::on() {
                        // Which kind of worker, what for, and what became of it.
                        let fate = if verdict == Verdict::Allow { "let through" } else { "kept out" };
                        trace::note(&format!("worker-request\t{}\t{}\t{fate}\t{uri}\t{from}\t{}", source.0, context.0, view.number.get()));
                    }
                    verdict
                } else {
                    let kind = match kind_of(context) {
                        Some(kind) => kind,
                        None => {
                            // A document: the tab's own, or a frame's?
                            let heading = view.heading.borrow().as_ref().map(|(_, to)| to == without_fragment(&uri));
                            let class = if heading == Some(true) {
                                "tab"
                            } else if view.frames.borrow().iter().any(|frame| frame == without_fragment(&uri)) {
                                "frame"
                            } else if heading.is_some() {
                                // Under way, and nobody announced this
                                // address as a frame's: a stop on the tab's
                                // own way there.
                                "tab-hop"
                            } else {
                                "frame-hop"
                            };
                            if trace::on() {
                                trace::note(&format!("doc-request\t{class}\t{uri}"));
                            }
                            if class.starts_with("tab") {
                                // The person's own choice: never judged,
                                // and never kept waiting (`hold`).
                                return Ok(());
                            }
                            document = Some(class);
                            Kind::Subdocument
                        }
                    };
                    judge(&uri, kind, None)
                };
                match verdict {
                    Verdict::Allow => {
                        if let Some(class) = document {
                            hold(&view, &args, class, &uri);
                        }
                    }
                    Verdict::Block => {
                        let response = environment.CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked"), &HSTRING::new())?;
                        args.SetResponse(&response)?;
                    }
                    Verdict::Replace { mime, body } => {
                        let stream = if body.is_empty() { None } else { SHCreateMemStream(Some(&body)) };
                        let headers = HSTRING::from(format!("Content-Type: {mime}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store"));
                        let response = environment.CreateWebResourceResponse(stream.as_ref(), 200, &HSTRING::from("OK"), &headers)?;
                        args.SetResponse(&response)?;
                    }
                }
                Ok(())
            })),
            &mut token,
        )?;
        Ok(())
    }
}

/// Tell the engine the sites that may start sound by themselves: its own
/// switch for one site ("Media autoplay: allow" in Edge's settings), which
/// leaves every other site to its usual rule.
unsafe fn let_sound(webview: &WebView, sites: &[String]) -> windows::core::Result<()> {
    unsafe {
        let profile: ICoreWebView2Profile4 = webview.controller().CoreWebView2()?.cast::<ICoreWebView2_13>()?.Profile()?.cast()?;
        for site in sites {
            let named = site.clone();
            let handler = SetPermissionStateCompletedHandler::create(Box::new(move |result| {
                if trace::on() {
                    trace::note(&format!("sound-from\t{named}\t{}", if result.is_ok() { "yes" } else { "refused" }));
                }
                Ok(())
            }));
            profile.SetPermissionState(COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY, &HSTRING::from(site.as_str()), COREWEBVIEW2_PERMISSION_STATE_ALLOW, &handler)?;
        }
        Ok(())
    }
}

/// The modifier keys as they are right now.
fn held() -> Chord {
    let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(key.0)) } < 0;
    let ctrl = down(VK_CONTROL);
    Chord { primary: ctrl, ctrl, shift: down(VK_SHIFT), alt: down(VK_MENU) }
}

/// The engine's names for a failed process, as words for the trace.
fn failed_kind(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> String {
    match kind.0 {
        0 => "browser".into(),
        1 => "render".into(),
        2 => "render-unresponsive".into(),
        3 => "frame-render".into(),
        4 => "utility".into(),
        5 => "sandbox-helper".into(),
        6 => "gpu".into(),
        7 => "ppapi-plugin".into(),
        8 => "ppapi-broker".into(),
        9 => "unknown".into(),
        n => format!("kind {n}"),
    }
}
fn failed_reason(reason: COREWEBVIEW2_PROCESS_FAILED_REASON) -> String {
    match reason.0 {
        0 => "unexpected".into(),
        1 => "unresponsive".into(),
        2 => "terminated".into(),
        3 => "crashed".into(),
        4 => "launch-failed".into(),
        5 => "out-of-memory".into(),
        6 => "profile-deleted".into(),
        n => format!("reason {n}"),
    }
}

/// What wry does not report: shortcuts pressed inside a page, the start of
/// a navigation, who asked for a new window, fullscreen, sound, and a page
/// closing itself.
unsafe fn hook(webview: &WebView, send: &Send, state: &Rc<ViewState>) -> windows::core::Result<()> {
    unsafe {
        let controller = webview.controller();
        let core = controller.CoreWebView2()?;
        let mut token = 0i64;

        let on_key = send.clone();
        let keyed = state.clone();
        controller.add_AcceleratorKeyPressed(
            &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                args.KeyEventKind(&mut kind)?;
                if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                    return Ok(());
                }
                let mut key = 0u32;
                args.VirtualKey(&mut key)?;
                // Ctrl on its own: a change of tabs may follow (D-086). The
                // page has it too.
                if [VK_CONTROL, VK_LCONTROL, VK_RCONTROL].iter().any(|vk| u32::from(vk.0) == key) {
                    let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                    args.PhysicalKeyStatus(&mut status)?;
                    if !status.WasKeyDown.as_bool() {
                        on_key(WebEvent::Ctrl);
                    }
                    return Ok(());
                }
                let Some(command) = Key::from_virtual_key(key).and_then(|key| keys::command_for(key, held())) else {
                    return Ok(());
                };
                // The engine's own, and the page's first (page.js reports
                // the press when the page leaves it alone).
                if command.engine_does_it() || command.page_first() {
                    if matches!(command, keys::Command::ZoomIn | keys::Command::ZoomOut) {
                        keyed.zoom_key.set(Some(Instant::now()));
                    }
                    // A key the page has first is the page's, and then ours:
                    // never the engine's as well. The engine's own Ctrl+0
                    // went back to the size SKANPro last put (a site's),
                    // and said so a moment after SKANPro had put the
                    // default (run 43). The page still gets the key.
                    if command.page_first() {
                        if let Ok(args) = args.cast::<ICoreWebView2AcceleratorKeyPressedEventArgs2>() {
                            args.SetIsBrowserAcceleratorKeyEnabled(false)?;
                        }
                    }
                    return Ok(());
                }
                // Ours, held down or not; but a held key acts once.
                args.SetHandled(true)?;
                let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                args.PhysicalKeyStatus(&mut status)?;
                if !status.WasKeyDown.as_bool() {
                    on_key(WebEvent::Command(command));
                }
                Ok(())
            })),
            &mut token,
        )?;

        // A page the server turned away in a way that may mean that the
        // cookies sent with it grew too big (D-145).
        let on_refused = send.clone();
        core.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |core, args| {
                let (Some(core), Some(args)) = (core, args) else { return Ok(()) };
                let Ok(args) = args.cast::<ICoreWebView2NavigationCompletedEventArgs2>() else { return Ok(()) };
                let mut status = 0i32;
                args.HttpStatusCode(&mut status)?;
                if !u16::try_from(status).is_ok_and(skanpro_core::cookie_fix::may_be_too_big) {
                    return Ok(());
                }
                let mut uri = PWSTR::null();
                core.Source(&mut uri)?;
                let (url, status) = (take_pwstr(uri), status as u16);
                // 431 says it itself; a 400 may, in the server's page.
                if status == 431 {
                    on_refused(WebEvent::Refused { url, status, said: true });
                    return Ok(());
                }
                let telling = on_refused.clone();
                let read = ExecuteScriptCompletedHandler::create(Box::new(move |result, text| {
                    let said = result.is_ok() && skanpro_core::cookie_fix::speaks_of_headers(&text);
                    telling(WebEvent::Refused { url, status, said });
                    Ok(())
                }));
                core.ExecuteScript(&HSTRING::from("(document.title + ' ' + (document.body ? document.body.innerText.slice(0, 600) : ''))"), &read)?;
                Ok(())
            })),
            &mut token,
        )?;

        // wry reports a page load once its first bytes are in; the dock
        // should show the tab working from the click on. Where it goes
        // tells whether a size the person made goes with it (D-090).
        let on_start = send.clone();
        core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut cancelled = BOOL::default();
                args.Cancel(&mut cancelled)?;
                if !cancelled.as_bool() {
                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    on_start(WebEvent::Navigating(take_pwstr(uri)));
                }
                Ok(())
            })),
            &mut token,
        )?;

        // The page's size changed (D-090): by SKANPro, by the engine going
        // back to the view's own size on a new page, or by the person
        // (Ctrl+wheel, Ctrl+plus, Ctrl+minus), who holds Ctrl for it or has
        // just pressed one of those keys.
        let on_zoom = send.clone();
        let zoomed = state.clone();
        controller.add_ZoomFactorChanged(
            &ZoomFactorChangedEventHandler::create(Box::new(move |controller, _| {
                let Some(controller) = controller else { return Ok(()) };
                let mut factor = 1.0f64;
                controller.ZoomFactor(&mut factor)?;
                let keyed = zoomed.zoom_key.take().is_some_and(|at| at.elapsed() < ZOOM_KEY_MEMORY);
                let by_person = keyed || GetAsyncKeyState(i32::from(VK_CONTROL.0)) < 0;
                on_zoom(WebEvent::Zoom { factor, by_person });
                Ok(())
            })),
            &mut token,
        )?;

        // For the trace only, as every response passes through here: what
        // came back for a document (a tab's or a frame's) that was not a
        // plain answer, and for every form a document sent (D-091).
        if trace::on() {
            if let Ok(core) = core.cast::<ICoreWebView2_2>() {
                core.add_WebResourceResponseReceived(
                    &WebResourceResponseReceivedEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let read = |get: &dyn Fn(*mut PWSTR) -> windows::core::Result<()>| -> String {
                            let mut value = PWSTR::null();
                            match get(&mut value) {
                                Ok(()) => take_pwstr(value).chars().filter(|c| !c.is_control()).collect(),
                                Err(_) => String::new(),
                            }
                        };
                        let request = args.Request()?;
                        let method = read(&|v| request.Method(v));
                        let dest = request.Headers().map(|h| read(&|v| h.GetHeader(&HSTRING::from("Sec-Fetch-Dest"), v))).unwrap_or_default();
                        let response = args.Response()?;
                        let mut status = 0i32;
                        response.StatusCode(&mut status)?;
                        let document = dest == "document" || dest == "iframe";
                        if (method == "POST" && (document || dest.is_empty())) || (document && status >= 300) {
                            let to = if (300..400).contains(&status) {
                                response.Headers().map(|h| read(&|v| h.GetHeader(&HSTRING::from("Location"), v))).unwrap_or_default()
                            } else {
                                String::new()
                            };
                            trace::note(&format!("doc-response\t{method}\t{status}\t{dest}\t{}\t{to}", read(&|v| request.Uri(v))));
                        }
                        Ok(())
                    })),
                    &mut token,
                )?;
            }
        }

        let asking = state.clone();
        core.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut by_user = BOOL::default();
                args.IsUserInitiated(&mut by_user)?;
                // In front, or behind the page: by the click that asked, or
                // by the keys held now when no click did.
                let (press, now) = (PRESS.get().map(|(at, press)| (press, at.elapsed())), held());
                let asked = Asked { by_user: by_user.as_bool(), behind: clicks::opens_behind(press, now.ctrl, now.shift) };
                if trace::on() {
                    let ago = press.map_or(-1.0, |(_, ago)| ago.as_secs_f64() * 1000.0);
                    trace::note(&format!("window-asked\t{}\t{}\t{ago:.0}", if asked.by_user { "clicked" } else { "unasked" }, if asked.behind { "behind" } else { "in front" }));
                }
                asking.asked.borrow_mut().push_back((Instant::now(), asked));
                Ok(())
            })),
            &mut token,
        )?;

        let on_fullscreen = send.clone();
        core.add_ContainsFullScreenElementChanged(
            &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |core, _| {
                let Some(core) = core else { return Ok(()) };
                let mut full = BOOL::default();
                core.ContainsFullScreenElement(&mut full)?;
                on_fullscreen(WebEvent::Fullscreen(full.as_bool()));
                Ok(())
            })),
            &mut token,
        )?;

        // The page's right-click menu is SKANPro's own (D-089): the engine
        // says what it would show and waits while ours is open.
        if let Ok(core) = core.cast::<ICoreWebView2_11>() {
            let on_menu = send.clone();
            let pending = Rc::downgrade(state);
            core.add_ContextMenuRequested(
                &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    // Where the shell cannot show menus over the page, the
                    // engine shows its own.
                    if !OWN_MENUS.load(std::sync::atomic::Ordering::Relaxed) {
                        return Ok(());
                    }
                    let Some(state) = pending.upgrade() else { return Ok(()) };
                    let mut menu = read_menu(&args)?;
                    args.SetHandled(true)?;
                    let deferral = args.GetDeferral()?;
                    // Numbered, so that the close of a menu shown before
                    // never ends this one (D-089).
                    menu.serial = MENUS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    // One still open on this page is over.
                    if let Some((_, _, older)) = state.menu.replace(Some((menu.serial, args, deferral))) {
                        let _ = older.Complete();
                    }
                    on_menu(WebEvent::Menu(Box::new(menu)));
                    Ok(())
                })),
                &mut token,
            )?;
        }

        // wry takes the view off the screen when its page calls
        // `window.close()`; the tab has to follow.
        let on_close = send.clone();
        core.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                on_close(WebEvent::Close);
                Ok(())
            })),
            &mut token,
        )?;

        // For the trace: a process of the engine that failed, and why. When
        // its browser process goes, every view is dead and every call to
        // the engine fails (run 32 lost one so, with nothing to say why).
        core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                args.ProcessFailedKind(&mut kind)?;
                let (mut reason, mut code, mut what) = (COREWEBVIEW2_PROCESS_FAILED_REASON::default(), 0i32, String::new());
                if let Ok(more) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                    let _ = more.Reason(&mut reason);
                    let _ = more.ExitCode(&mut code);
                    let mut text = PWSTR::null();
                    if more.ProcessDescription(&mut text).is_ok() {
                        what = take_pwstr(text);
                    }
                }
                trace::note(&format!("engine-failed\t{}\t{}\t{code:#x}\t{what}", failed_kind(kind), failed_reason(reason)));
                Ok(())
            })),
            &mut token,
        )?;

        if let Ok(core) = core.cast::<ICoreWebView2_8>() {
            let on_sound = send.clone();
            core.add_IsDocumentPlayingAudioChanged(
                &IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |core, _| {
                    let Some(core) = core else { return Ok(()) };
                    let mut playing = BOOL::default();
                    core.cast::<ICoreWebView2_8>()?.IsDocumentPlayingAudio(&mut playing)?;
                    on_sound(WebEvent::Audible(playing.as_bool()));
                    Ok(())
                })),
                &mut token,
            )?;
        }

        if let Ok(core) = core.cast::<ICoreWebView2_15>() {
            let on_icon = send.clone();
            core.add_FaviconChanged(
                &FaviconChangedEventHandler::create(Box::new(move |core, _| {
                    let Some(core) = core else { return Ok(()) };
                    let on_icon = on_icon.clone();
                    core.cast::<ICoreWebView2_15>()?.GetFavicon(
                        COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                        &GetFaviconCompletedHandler::create(Box::new(move |result, stream| {
                            let bytes = match (result.is_ok(), stream) {
                                (true, Some(stream)) => read_all(&stream, 512 * 1024),
                                _ => Vec::new(),
                            };
                            on_icon(WebEvent::Favicon(bytes));
                            Ok(())
                        })),
                    )
                })),
                &mut token,
            )?;
        }
        Ok(())
    }
}

/// What the engine would put in a page's right-click menu, and what the
/// menu is about (D-089).
unsafe fn read_menu(args: &ICoreWebView2ContextMenuRequestedEventArgs) -> windows::core::Result<crate::menus::PageMenu> {
    use crate::menus::{PageMenu, Target};
    unsafe {
        let target = args.ContextMenuTarget()?;
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
        target.Kind(&mut kind)?;
        let text = |has: &dyn Fn(*mut BOOL) -> windows::core::Result<()>, get: &dyn Fn(*mut PWSTR) -> windows::core::Result<()>| -> Option<String> {
            let mut yes = BOOL::default();
            has(&mut yes).ok()?;
            if !yes.as_bool() {
                return None;
            }
            let mut value = PWSTR::null();
            get(&mut value).ok()?;
            Some(take_pwstr(value)).filter(|v| !v.is_empty())
        };
        let link = text(&|v| target.HasLinkUri(v), &|v| target.LinkUri(v)).filter(|url| url.starts_with("https://") || url.starts_with("http://"));
        let source = text(&|v| target.HasSourceUri(v), &|v| target.SourceUri(v));
        if trace::on() {
            // What the engine says the menu is about: the schemes of the
            // addresses only, never the addresses.
            let mut has = BOOL::default();
            let said = match target.HasSourceUri(&mut has) {
                Ok(()) if has.as_bool() => "has-source",
                Ok(()) => "no-source",
                Err(_) => "source-unknown",
            };
            let scheme = |url: &Option<String>| -> String {
                url.as_deref().and_then(|u| u.split_once(':')).map_or("-".to_string(), |(s, _)| s.chars().filter(char::is_ascii_alphanumeric).take(12).collect())
            };
            trace::note(&format!("page-menu-target\t{}\tlink {}\tsource {} ({said})", kind.0, scheme(&link), scheme(&source)));
        }
        let selection = text(&|v| target.HasSelection(v), &|v| target.SelectionText(v));
        let mut editable = BOOL::default();
        target.IsEditable(&mut editable)?;
        let mut at = POINT::default();
        args.Location(&mut at)?;
        Ok(PageMenu {
            target: match kind {
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE => Target::Image,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO => Target::Video,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO => Target::Audio,
                COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT => Target::Selection,
                _ => Target::Page,
            },
            link,
            source,
            selection,
            editable: editable.as_bool(),
            // (In the view's pixels; the app makes them logical.)
            at: (at.x as f32, at.y as f32),
            items: read_items(&args.MenuItems()?, 0)?,
            serial: 0,
        })
    }
}

/// The lines of an engine's menu, submenus within (not deeper than three).
unsafe fn read_items(items: &ICoreWebView2ContextMenuItemCollection, depth: u32) -> windows::core::Result<Vec<crate::menus::EngineItem>> {
    use crate::menus::{EngineItem, ItemKind};
    unsafe {
        let mut count = 0u32;
        items.Count(&mut count)?;
        let mut out = Vec::with_capacity(count as usize);
        for index in 0..count {
            let item = items.GetValueAtIndex(index)?;
            let string = |get: &dyn Fn(*mut PWSTR) -> windows::core::Result<()>| -> String {
                let mut value = PWSTR::null();
                match get(&mut value) {
                    Ok(()) => take_pwstr(value),
                    Err(_) => String::new(),
                }
            };
            let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND::default();
            item.Kind(&mut kind)?;
            let (mut id, mut enabled, mut checked) = (0i32, BOOL::default(), BOOL::default());
            item.CommandId(&mut id)?;
            let _ = item.IsEnabled(&mut enabled);
            let _ = item.IsChecked(&mut checked);
            let kind = match kind {
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR => ItemKind::Separator,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU if depth < 3 => ItemKind::Submenu(read_items(&item.Children()?, depth + 1)?),
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU => ItemKind::Submenu(Vec::new()),
                _ => ItemKind::Command,
            };
            out.push(EngineItem {
                id,
                name: string(&|v| item.Name(v)),
                label: string(&|v| item.Label(v)),
                keys: string(&|v| item.ShortcutKeyDescription(v)),
                enabled: enabled.as_bool(),
                checked: checked.as_bool(),
                kind,
            });
        }
        Ok(out)
    }
}

/// How many right-click menus the engine has asked for, in all views.
static MENUS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The shell shows the pages' right-click menus (D-089).
static OWN_MENUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// From now on the shell shows the pages' right-click menus (`true`), or
/// the engine does.
pub fn take_page_menus(on: bool) {
    OWN_MENUS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The page's right-click menu number `serial` has closed: the engine does
/// `command`, one of its own lines, or nothing (D-089). `None` for `serial`:
/// whichever is open (the view is going).
pub fn finish_menu(state: &ViewState, serial: Option<u64>, command: Option<i32>) {
    let taken = {
        let mut menu = state.menu.borrow_mut();
        match (serial, menu.as_ref()) {
            (Some(serial), Some((open, _, _))) if *open != serial => None,
            _ => menu.take(),
        }
    };
    let Some((_, args, deferral)) = taken else { return };
    unsafe {
        if let Some(command) = command {
            let _ = args.SetSelectedCommandId(command);
        }
        let _ = deferral.Complete();
    }
}

/// What the page shows now, as a PNG in the view's own pixels (for a
/// video's frame to Google Lens, D-089); empty when the engine would not.
pub fn capture(webview: &WebView, done: Box<dyn FnOnce(Vec<u8>)>) {
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::Win32::System::Com::STREAM_SEEK_SET;
    let done = Rc::new(RefCell::new(Some(done)));
    let fail = done.clone();
    let asked = (|| unsafe {
        let core = webview.controller().CoreWebView2()?;
        let stream = SHCreateMemStream(None).ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_OUTOFMEMORY))?;
        let kept = stream.clone();
        core.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &CapturePreviewCompletedHandler::create(Box::new(move |result| {
                let bytes = match result {
                    Ok(()) => {
                        let _ = kept.Seek(0, STREAM_SEEK_SET, None);
                        read_all(&kept, 64 * 1024 * 1024)
                    }
                    Err(_) => Vec::new(),
                };
                if let Some(done) = done.borrow_mut().take() {
                    done(bytes);
                }
                Ok(())
            })),
        )
    })();
    if asked.is_err() {
        if let Some(done) = fail.borrow_mut().take() {
            done(Vec::new());
        }
    }
}

/// Everything a stream holds, up to `limit` bytes (more is no icon).
unsafe fn read_all(stream: &windows::Win32::System::Com::IStream, limit: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        let mut read = 0u32;
        let hr = unsafe { stream.Read(chunk.as_mut_ptr().cast(), chunk.len() as u32, Some(&mut read)) };
        if hr.is_err() || read == 0 {
            break;
        }
        out.extend_from_slice(&chunk[..read as usize]);
        if out.len() > limit {
            return Vec::new();
        }
    }
    out
}

/// A page in front gets all the memory it wants; one behind is asked to
/// keep small (`MemoryUsageTargetLevel`: the engine frees caches and lets
/// the system page out what it can, and takes it back when the page is
/// shown).
pub fn set_in_front(webview: &WebView, front: bool) {
    let level = if front { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW };
    unsafe {
        if let Ok(core) = webview.controller().CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_19>()) {
            let _ = core.SetMemoryUsageTargetLevel(level);
        }
    }
}

/// Post a form to `url` as the tab's next page, as the browser itself
/// (D-091): Chrome's own menu sends a picture to Google Lens this way. No
/// page is behind it, so no page's origin goes with it, and the answer is
/// the first page in the tab's history.
pub fn navigate_post(webview: &WebView, url: &str, post: &crate::web::Post) -> Result<(), String> {
    unsafe {
        let run = || -> windows::core::Result<()> {
            let core: ICoreWebView2_2 = webview.controller().CoreWebView2()?.cast()?;
            let environment: ICoreWebView2Environment2 = core.Environment()?.cast()?;
            let body = SHCreateMemStream(Some(&post.body)).ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_OUTOFMEMORY))?;
            let headers = HSTRING::from(format!("Content-Type: {}", post.content_type));
            let request = environment.CreateWebResourceRequest(&HSTRING::from(url), &HSTRING::from("POST"), &body, &headers)?;
            core.NavigateWithWebResourceRequest(&request)
        };
        run().map_err(|e| e.to_string())
    }
}

/// Freeze the page of a view that is not shown (D-075, RESEARCH 11): the
/// engine pauses its timers and animations, keeps its CPU down and lets the
/// system reuse its memory. The page is not reloaded: it wakes by itself
/// when shown. Best effort: the engine refuses a page that plays sound,
/// shares the screen or holds a Web Lock. `done` says whether it froze.
pub fn freeze(webview: &WebView, done: Box<dyn FnOnce(bool)>) {
    let done = Rc::new(RefCell::new(Some(done)));
    let answer_to = done.clone();
    let handler = TrySuspendCompletedHandler::create(Box::new(move |result, frozen| {
        if let Some(done) = answer_to.borrow_mut().take() {
            done(result.is_ok() && frozen);
        }
        Ok(())
    }));
    let asked = unsafe { webview.controller().CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_3>()).and_then(|core| core.TrySuspend(&handler)) };
    if asked.is_err() {
        if let Some(done) = done.borrow_mut().take() {
            done(false);
        }
    }
}

/// The engine's cookies for each of `urls` (D-120), as a `Cookie` header
/// to that address would carry them (`name=value; ...`), asked one after
/// another and told to `done` on this thread. An address whose cookies
/// cannot be had is left out.
pub fn cookies(webview: &WebView, urls: Vec<String>, done: crate::platform::CookiesDone) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_2;
    let manager = unsafe { webview.controller().CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_2>()).and_then(|core| core.CookieManager()) };
    match manager {
        Ok(manager) => next_cookies(manager, urls, Vec::new(), done),
        Err(_) => done(Vec::new()),
    }
}

type CookiesLeft = (Vec<String>, Vec<(String, String)>, crate::platform::CookiesDone);

fn next_cookies(
    manager: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CookieManager,
    mut left: Vec<String>,
    got: Vec<(String, String)>,
    done: crate::platform::CookiesDone,
) {
    let Some(url) = left.pop() else { return done(got) };
    let state: Rc<RefCell<Option<CookiesLeft>>> = Rc::new(RefCell::new(Some((left, got, done))));
    let (later, again, asked_for) = (state.clone(), manager.clone(), url.clone());
    let handler = webview2_com::GetCookiesCompletedHandler::create(Box::new(move |result, list| {
        let Some((left, mut got, done)) = later.borrow_mut().take() else { return Ok(()) };
        if let (Ok(()), Some(list)) = (result, list) {
            let header = unsafe { cookie_header(&list) };
            if !header.is_empty() {
                got.push((asked_for, header));
            }
        }
        next_cookies(again, left, got, done);
        Ok(())
    }));
    let uri = HSTRING::from(url.as_str());
    if unsafe { manager.GetCookies(&uri, &handler) }.is_err() {
        if let Some((left, got, done)) = state.borrow_mut().take() {
            next_cookies(manager, left, got, done);
        }
    }
}

/// A cookie list as a `Cookie` header carries it.
unsafe fn cookie_header(list: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CookieList) -> String {
    let mut count = 0u32;
    if unsafe { list.Count(&mut count) }.is_err() {
        return String::new();
    }
    let mut parts = Vec::new();
    for i in 0..count.min(300) {
        let Ok(cookie) = (unsafe { list.GetValueAtIndex(i) }) else { continue };
        let (mut name, mut value) = (PWSTR::null(), PWSTR::null());
        let named = unsafe { cookie.Name(&mut name) }.is_ok();
        let valued = unsafe { cookie.Value(&mut value) }.is_ok();
        let (name, value) = (take_pwstr(name), take_pwstr(value));
        if named && valued && !name.is_empty() {
            parts.push(format!("{name}={value}"));
        }
    }
    parts.join("; ")
}

/// Wake a page that `freeze` froze while it is still out of sight (D-086),
/// so that it is awake by the time it is shown. The engine sets its memory
/// target to normal again: `set_in_front` says what it should be.
pub fn resume(webview: &WebView) {
    unsafe {
        if let Ok(core) = webview.controller().CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_3>()) {
            let _ = core.Resume();
        }
    }
}

/// WebView2 opens its picture-in-picture window for a script that runs
/// as a click would (D-063, RESEARCH 9.9).
pub fn has_mini_player() -> bool {
    true
}

/// Run a script in the view's page as a click would: through the DevTools
/// protocol, with `userGesture`, its promise awaited and its value
/// returned. `done` gets the value as text, or why there is none; it runs
/// on this thread, once.
pub fn run_as_clicked(webview: &WebView, expression: &str, done: Box<dyn FnOnce(Result<String, String>)>) {
    let done = Rc::new(RefCell::new(Some(done)));
    let params = serde_json::json!({ "expression": expression, "userGesture": true, "awaitPromise": true, "returnByValue": true }).to_string();
    let answer_to = done.clone();
    let handler = webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, answer| {
        if let Some(done) = answer_to.borrow_mut().take() {
            done(match result {
                Ok(()) => crate::web::devtools_answer(&answer),
                Err(e) => Err(e.message().to_string()),
            });
        }
        Ok(())
    }));
    let asked = unsafe {
        webview
            .controller()
            .CoreWebView2()
            .and_then(|core| core.CallDevToolsProtocolMethod(&HSTRING::from("Runtime.evaluate"), &HSTRING::from(params), &handler))
    };
    if let Err(e) = asked {
        if let Some(done) = done.borrow_mut().take() {
            done(Err(e.message().to_string()));
        }
    }
}

/// Hand a view made for `window.open` to the engine.
pub fn popup_response(webview: &WebView) -> NewWindowResponse {
    NewWindowResponse::Create { webview: webview.webview() }
}

pub fn stop(webview: &WebView) {
    unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            let _ = core.Stop();
        }
    }
}

/// The window lost the keyboard: to a page inside it (then it is still the
/// foreground window), or to another program?
pub fn focus_went_to_page(window: &Window) -> bool {
    match hwnd_of(window) {
        Some(hwnd) => unsafe { GetForegroundWindow() == hwnd },
        None => true,
    }
}

/// Paint the window from `top` (pixels) down in one colour (0x00RRGGBB):
/// what shows where no page covers the window yet. The system paints it,
/// so the shell keeps no picture of that part (`present.rs`).
pub fn fill_below(window: &Window, top: u32, colour: u32) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, GetDC, ReleaseDC};
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
    let Some(hwnd) = hwnd_of(window) else { return };
    let mut area = RECT::default();
    // SAFETY: plain calls on our own window; the brush and the window's
    // drawing context are given back before returning.
    unsafe {
        if GetClientRect(hwnd, &mut area).is_err() {
            return;
        }
        area.top = top.min(i32::MAX as u32) as i32;
        if area.top >= area.bottom {
            return;
        }
        let dc = GetDC(Some(hwnd));
        if dc.is_invalid() {
            return;
        }
        // (COLORREF is 0x00BBGGRR.)
        let brush = CreateSolidBrush(COLORREF((colour & 0xFF) << 16 | (colour & 0xFF00) | (colour >> 16 & 0xFF)));
        FillRect(dc, &area, brush);
        let _ = DeleteObject(brush.into());
        ReleaseDC(Some(hwnd), dc);
    }
}

/// A moment the screen refreshed at (the last one, or now and then the next)
/// and how often it refreshes, as the system's compositor (DWM) counts: the
/// shell makes its frames just after a refresh, so that each one is shown at
/// the next (`app.rs`, D-085). None where the compositor does not say (then
/// a timer paces the frames, as before).
pub fn refresh() -> Option<(Instant, Duration)> {
    use windows::Win32::Graphics::Dwm::{DwmGetCompositionTimingInfo, DWM_TIMING_INFO};
    use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
    let mut info = DWM_TIMING_INFO { cbSize: std::mem::size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let (mut now, mut frequency) = (0i64, 0i64);
    // SAFETY: out-parameters only; the timing is the whole desktop's (a
    // window may not be named since Windows 8.1).
    unsafe {
        DwmGetCompositionTimingInfo(HWND::default(), &mut info).ok()?;
        QueryPerformanceCounter(&mut now).ok()?;
        QueryPerformanceFrequency(&mut frequency).ok()?;
    }
    let at = Instant::now();
    // (The struct is packed: its fields are read by value.)
    let (counted, vblank, rate) = ({ info.qpcRefreshPeriod }, { info.qpcVBlank }, { info.rateRefresh });
    if frequency <= 0 || now <= 0 || vblank == 0 {
        return None;
    }
    let ticks = |n: u64| Duration::from_secs_f64(n as f64 / frequency as f64);
    // As Chromium reads it (ui/gl/vsync_provider_win.cc): the period in
    // counter ticks is exact, but some drivers report nonsense there (a
    // 29 microsecond one was seen), so the nominal rate checks it.
    let nominal = (rate.uiNumerator > 0 && rate.uiDenominator > 0)
        .then(|| Duration::from_secs_f64(f64::from(rate.uiDenominator) / f64::from(rate.uiNumerator)));
    let mut period = ticks(counted);
    if period < Duration::from_millis(1) || nominal.is_some_and(|n| period < n / 2) {
        period = nominal?;
    }
    let now = now as u64;
    let blank = if vblank <= now { at.checked_sub(ticks(now - vblank))? } else { at + ticks(vblank - now) };
    Some((blank, period))
}
