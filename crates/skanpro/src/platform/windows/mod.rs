//! Windows (WebView2).

mod frame;

use crate::keys::{self, Chord, Key};
use crate::web::{Send, WebEvent};
use crate::UserEvent;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use skanpro_ui::{FrameMap, Rgba};
use std::cell::{OnceCell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Environment, ICoreWebView2_8, COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_PHYSICAL_KEY_STATUS,
};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, ContainsFullScreenElementChangedEventHandler, IsDocumentPlayingAudioChangedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, WindowCloseRequestedEventHandler,
};
use windows::core::{Interface, BOOL};
use windows::Win32::Foundation::{FILETIME, HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, SetWindowPos, ShowWindow, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOWMAXIMIZED};
use windows::UI::ViewManagement::{UIColorType, UISettings};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::EventLoopProxy;
use winit::window::{Window, WindowAttributes};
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
}

impl ViewState {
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

pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs
}

pub fn window_created(window: &Window, proxy: &EventLoopProxy<UserEvent>) {
    if let Some(hwnd) = hwnd_of(window) {
        frame::install(hwnd, proxy.clone());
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

pub fn webview_created(webview: &WebView, engine: &Engine, send: &Send, state: &Rc<ViewState>) {
    let _ = engine.environment.set(webview.environment());
    if let Err(e) = unsafe { hook(webview, send, state) } {
        eprintln!("skanpro: could not listen to the engine: {e}");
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
