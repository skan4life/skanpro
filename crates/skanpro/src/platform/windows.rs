//! Windows (WebView2).

use crate::UserEvent;
use skanpro_core::TabId;
use std::time::Duration;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment;
use winit::event_loop::EventLoopProxy;
use winit::window::{Window, WindowAttributes};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

/// All tabs share one WebView2 environment, hence one browser process.
#[derive(Default)]
pub struct Engine {
    environment: Option<ICoreWebView2Environment>,
}

/// Switches passed to the engine. wry's own defaults are replaced when this
/// is set, so the ones worth keeping are repeated here:
/// - msWebOOUI, msPdfOOUI: Edge's floating text and PDF toolbars.
/// - msSmartScreenProtection: a cloud lookup on every navigation
///   (DECISIONS.md, D-021).
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection";

pub fn init() {}

pub fn pump() {}

pub fn idle_wait() -> Option<Duration> {
    None
}

pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs
}

pub fn window_created(_window: &Window, _proxy: &EventLoopProxy<UserEvent>) {}

pub fn caption_buttons() -> bool {
    false
}

pub fn left_inset() -> f32 {
    8.0
}

pub fn configure_webview<'a>(builder: WebViewBuilder<'a>, engine: &Engine) -> WebViewBuilder<'a> {
    let builder = builder.with_https_scheme(true).with_additional_browser_args(BROWSER_ARGS);
    match &engine.environment {
        Some(env) => builder.with_environment(env.clone()),
        None => builder,
    }
}

pub fn webview_created(webview: &WebView, engine: &mut Engine, _id: TabId, _proxy: &EventLoopProxy<UserEvent>) {
    engine.environment.get_or_insert_with(|| webview.environment());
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
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let Ok(handle) = window.window_handle() else { return true };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else { return true };
    unsafe { GetForegroundWindow().0 as isize == handle.hwnd.get() }
}
