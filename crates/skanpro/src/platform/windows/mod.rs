//! Windows (WebView2).

mod frame;
mod single;

pub use single::{claim_profile, listen, stop_listening};

use crate::keys::{self, Chord, Key};
use crate::trace;
use crate::web::{FrameHook, Judge, Send, WebEvent};
use crate::UserEvent;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use skanpro_core::omnibox;
use skanpro_shield::{Kind, Verdict};
use skanpro_ui::{FrameMap, Rgba};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Environment, ICoreWebView2WebResourceRequestedEventArgs, ICoreWebView2WebResourceRequestedEventArgs2, ICoreWebView2_22, ICoreWebView2_8, COREWEBVIEW2_KEY_EVENT_KIND,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PHYSICAL_KEY_STATUS, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_EVENT_SOURCE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
    COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT,
};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, AddScriptToExecuteOnDocumentCreatedCompletedHandler, ContainsFullScreenElementChangedEventHandler,
    ContentLoadingEventHandler, IsDocumentPlayingAudioChangedEventHandler, NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, WebResourceRequestedEventHandler, WindowCloseRequestedEventHandler,
};
use windows::core::{Interface, BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::{FILETIME, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowRect, KillTimer, SetTimer, SetWindowPos, ShowWindow, TranslateMessage, MSG,
    SM_CXICON, SM_CXSMICON, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOWMAXIMIZED,
};
use windows::UI::ViewManagement::{UIColorType, UISettings};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::EventLoopProxy;
use winit::platform::windows::{IconExtWindows, WindowAttributesExtWindows};
use winit::window::{Icon, Window, WindowAttributes};
use wry::{NewWindowFeatures, NewWindowResponse, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

/// All tabs share one WebView2 environment, hence one browser process.
#[derive(Default)]
pub struct Engine {
    environment: OnceCell<ICoreWebView2Environment>,
}

/// An answer older than this belongs to a request that never reached us.
const GESTURE_MEMORY: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct ViewState {
    /// For each window a page has asked for and we have not answered yet:
    /// was there a click behind the request? WebView2 turns its own pop-up
    /// blocker off inside an application and leaves the decision to it, and
    /// wry does not pass this flag on, so a handler of ours (which runs
    /// before wry asks us) notes it here.
    gestures: RefCell<VecDeque<(Instant, bool)>>,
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
    /// Scripts handed to the engine that it has not confirmed yet. A script
    /// runs in the documents that start after the engine has confirmed it,
    /// and may miss one that was already on its way.
    unconfirmed: Cell<u32>,
    /// What waits for that confirmation (`when_scripts_ready`), and since
    /// when.
    waiting: RefCell<Vec<Box<dyn FnOnce()>>>,
    waiting_since: Cell<Option<Instant>>,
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

thread_local! {
    /// The views with something waiting, for the timer that ends the wait.
    static WAITING: RefCell<Vec<Weak<ViewState>>> = const { RefCell::new(Vec::new()) };
}

/// Run `then` once the engine has confirmed every script handed to it for
/// this view: at once when none is on its way. `what` names the one that
/// waits, for the trace.
pub fn when_scripts_ready(state: &Rc<ViewState>, what: &str, then: Box<dyn FnOnce()>) {
    if state.unconfirmed.get() == 0 {
        return then();
    }
    if trace::on() {
        trace::note(&format!("held\t{what}"));
    }
    let first = {
        let mut waiting = state.waiting.borrow_mut();
        waiting.push(then);
        waiting.len() == 1
    };
    if first {
        state.waiting_since.set(Some(Instant::now()));
        WAITING.with(|views| views.borrow_mut().push(Rc::downgrade(state)));
        unsafe { SetTimer(None, 0, SCRIPT_WAIT.as_millis() as u32, Some(wait_over)) };
    }
}

/// Wait right here, serving the engine's messages meanwhile, until it has
/// confirmed the scripts handed to it for this view. For a window that a
/// page opens: its scripts must be in place before the engine is given the
/// window, and it is given the window when the call that asked for one
/// returns.
pub fn await_scripts(state: &Rc<ViewState>) {
    let done = Rc::new(Cell::new(false));
    let flag = done.clone();
    when_scripts_ready(state, "window", Box::new(move || flag.set(true)));
    let mut message = MSG::default();
    // (The limit of `when_scripts_ready` is a timer, which is a message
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
/// `when_scripts_ready`).
unsafe extern "system" fn wait_over(_: HWND, _: u32, timer: usize, _: u32) {
    let _ = unsafe { KillTimer(None, timer) };
    let views = WAITING.with(|views| std::mem::take(&mut *views.borrow_mut()));
    for view in views {
        let Some(state) = view.upgrade() else { continue };
        match state.waiting_since.get() {
            // (Timers are a few milliseconds early as often as late.)
            Some(since) if since.elapsed() + Duration::from_millis(20) >= SCRIPT_WAIT => {
                // Whatever the engine still owes us, nothing waits for it
                // any more.
                state.unconfirmed.set(0);
                state.release("late");
            }
            // A later wait, which has a timer of its own.
            Some(_) => WAITING.with(|views| views.borrow_mut().push(view)),
            None => {}
        }
    }
}

impl ViewState {
    /// The engine has confirmed a script, `began` after it was handed over.
    fn confirmed(&self, began: Instant) {
        if trace::on() {
            trace::note(&format!("shield-script-ready\t{:.1}", began.elapsed().as_secs_f64() * 1000.0));
        }
        let left = self.unconfirmed.get().saturating_sub(1);
        self.unconfirmed.set(left);
        if left == 0 {
            self.release("ready");
        }
    }

    /// Let everything go that waits for scripts.
    fn release(&self, why: &str) {
        // Nothing of ours stays borrowed while the engine is called.
        let waiting = std::mem::take(&mut *self.waiting.borrow_mut());
        let since = self.waiting_since.take();
        if waiting.is_empty() {
            return;
        }
        if trace::on() {
            let waited = since.map_or(0.0, |at| at.elapsed().as_secs_f64() * 1000.0);
            trace::note(&format!("released\t{}\t{why}\t{waited:.1}", waiting.len()));
        }
        for go in waiting {
            go();
        }
    }

    /// Did the user ask for the window now being requested?
    pub fn user_gesture(&self) -> bool {
        let mut gestures = self.gestures.borrow_mut();
        while let Some((at, by_user)) = gestures.pop_front() {
            if at.elapsed() < GESTURE_MEMORY {
                return by_user;
            }
        }
        // Nothing noted means our handler is not there. Links must still
        // open then.
        true
    }
}

/// Switches passed to the engine. wry's own defaults are replaced when this
/// is set, so the ones worth keeping are repeated here:
/// - msWebOOUI, msPdfOOUI: Edge's floating text and PDF toolbars.
/// - msSmartScreenProtection: a cloud lookup on every navigation
///   (DECISIONS.md, D-021).
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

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

pub fn configure_webview<'a>(builder: WebViewBuilder<'a>, engine: &Engine, popup: Option<&NewWindowFeatures>) -> WebViewBuilder<'a> {
    let builder = builder.with_https_scheme(true).with_additional_browser_args(BROWSER_ARGS);
    // A window opened by a page must live where its opener lives, which is
    // the one environment all our views share anyway.
    match popup.map(|features| &features.opener.environment).or(engine.environment.get()) {
        Some(environment) => builder.with_environment(environment.clone()),
        None => builder,
    }
}

pub fn webview_created(webview: &WebView, engine: &Engine, send: &Send, state: &Rc<ViewState>, on_frame: FrameHook) {
    let _ = engine.environment.set(webview.environment());
    if let Err(e) = unsafe { hook(webview, send, state) } {
        eprintln!("skanpro: could not listen to the engine: {e}");
    }
    if let Err(e) = unsafe { follow(webview, state, on_frame) } {
        eprintln!("skanpro: Shield could not follow the view: {e}");
    }
}

/// From now on `judge` is asked about everything the view's page loads.
/// For a window that a page opened this must wait until the engine has
/// taken the window: the engine never calls what was set up before that.
pub fn watch_requests(webview: &WebView, state: &Rc<ViewState>, judge: Judge) {
    if let Err(e) = unsafe { guard(webview, state, judge) } {
        eprintln!("skanpro: Shield could not listen to the engine: {e}");
    }
}

/// Run `source` at the start of every document the view loads, in all its
/// frames: of every document that starts after the engine has confirmed
/// the script, that is (`when_scripts_ready`).
pub fn add_script(state: &Rc<ViewState>, source: &str) -> Option<ScriptId> {
    // Nothing of ours stays borrowed while the engine is called.
    let core = state.core.borrow().clone()?;
    let slot = Rc::new(Slot::default());
    let (named, owner, view, began) = (slot.clone(), core.clone(), Rc::downgrade(state), Instant::now());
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
            view.confirmed(began);
        }
        Ok(())
    }));
    state.unconfirmed.set(state.unconfirmed.get() + 1);
    if unsafe { core.AddScriptToExecuteOnDocumentCreated(&HSTRING::from(source), &handler) }.is_err() {
        state.unconfirmed.set(state.unconfirmed.get().saturating_sub(1));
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
pub fn view_closing(state: &ViewState) {
    state.core.borrow_mut().take();
    state.unconfirmed.set(0);
    state.waiting_since.take();
    let waiting = std::mem::take(&mut *state.waiting.borrow_mut());
    drop(waiting);
}

/// A document on its way to the view waits here while a script it must
/// start with is not confirmed. (`class`: whose document, for the trace.)
fn hold(view: &Rc<ViewState>, args: &ICoreWebView2WebResourceRequestedEventArgs, class: &str) {
    if view.unconfirmed.get() == 0 {
        return;
    }
    if let Ok(deferral) = unsafe { args.GetDeferral() } {
        when_scripts_ready(
            view,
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
    unsafe {
        let core = webview.controller().CoreWebView2()?;
        *state.core.borrow_mut() = Some(core.clone());
        let mut token = 0i64;

        // The tab sets off (again for every redirect on the way)...
        let starting = state.clone();
        core.add_NavigationStarting(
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
                    let mut redirected = BOOL::default();
                    let _ = args.IsRedirected(&mut redirected);
                    trace::note(&format!("nav-start\t{}\t{uri}", if redirected.as_bool() { "redirect" } else { "new" }));
                }
                let mut journey = 0u64;
                args.NavigationId(&mut journey)?;
                *starting.heading.borrow_mut() = Some((journey, without_fragment(&uri).to_string()));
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
        Ok(())
    }
}

/// Shield's part, the requests: every one the page makes passes `judge`.
unsafe fn guard(webview: &WebView, state: &Rc<ViewState>, judge: Judge) -> windows::core::Result<()> {
    unsafe {
        let core = webview.controller().CoreWebView2()?;
        let mut token = 0i64;
        // Everything, from the page and from the workers it starts. (Older
        // engines only show what the page itself asks for.)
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
                // Not from the web, or one of the browser's own pages
                // (which wry serves from this same event).
                if !omnibox::is_web(&uri) || omnibox::is_internal(&uri) {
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
                    // A worker belongs to a site, not to a tab: the engine
                    // tells every view about its requests. Judged by where
                    // the request says it comes from.
                    let mut referrer = PWSTR::null();
                    let from = match request.Headers().and_then(|headers| headers.GetHeader(&HSTRING::from("Referer"), &mut referrer)) {
                        Ok(()) => take_pwstr(referrer),
                        Err(_) => String::new(),
                    };
                    let verdict = judge(&uri, kind_of(context).unwrap_or(Kind::Other), Some(&from));
                    if trace::on() {
                        // Which kind of worker, what for, and what became of it.
                        let fate = if verdict == Verdict::Allow { "let through" } else { "kept out" };
                        trace::note(&format!("worker-request\t{}\t{}\t{fate}\t{uri}\t{from}", source.0, context.0));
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
                            document = Some(class);
                            if class.starts_with("tab") {
                                hold(&view, &args, class);
                                return Ok(());
                            }
                            Kind::Subdocument
                        }
                    };
                    judge(&uri, kind, None)
                };
                match verdict {
                    Verdict::Allow => {
                        if let Some(class) = document {
                            hold(&view, &args, class);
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

/// The modifier keys as they are right now.
fn held() -> Chord {
    let down = |key: VIRTUAL_KEY| unsafe { GetKeyState(i32::from(key.0)) } < 0;
    let ctrl = down(VK_CONTROL);
    Chord { primary: ctrl, ctrl, shift: down(VK_SHIFT), alt: down(VK_MENU) }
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
                let Some(command) = Key::from_virtual_key(key).and_then(|key| keys::command_for(key, held())) else {
                    return Ok(());
                };
                if command.engine_does_it() {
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

        // wry reports a page load once its first bytes are in; the dock
        // should show the tab working from the click on.
        let on_start = send.clone();
        core.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut cancelled = BOOL::default();
                args.Cancel(&mut cancelled)?;
                if !cancelled.as_bool() {
                    on_start(WebEvent::Navigating);
                }
                Ok(())
            })),
            &mut token,
        )?;

        let gestures = state.clone();
        core.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut by_user = BOOL::default();
                args.IsUserInitiated(&mut by_user)?;
                gestures.gestures.borrow_mut().push_back((Instant::now(), by_user.as_bool()));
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
        Ok(())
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
