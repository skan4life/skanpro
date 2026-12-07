//! macOS (WKWebView).

use crate::UserEvent;
use skanpro_core::TabId;
use std::time::Duration;
use winit::event_loop::EventLoopProxy;
use winit::platform::macos::WindowAttributesExtMacOS;
use winit::window::{Window, WindowAttributes};
use wry::{WebView, WebViewBuilder};

#[derive(Default)]
pub struct Engine {}

pub fn init() {}

pub fn pump() {}

pub fn idle_wait() -> Option<Duration> {
    None
}

/// Keep the native traffic lights, drop the title bar: our top bar takes
/// its place.
pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true)
}

pub fn window_created(_window: &Window, _proxy: &EventLoopProxy<UserEvent>) {}

pub fn caption_buttons() -> bool {
    false
}

/// Room for the traffic lights.
pub fn left_inset() -> f32 {
    78.0
}

pub fn configure_webview<'a>(builder: WebViewBuilder<'a>, _engine: &Engine) -> WebViewBuilder<'a> {
    builder.with_back_forward_navigation_gestures(true)
}

pub fn webview_created(_webview: &WebView, _engine: &mut Engine, _id: TabId, _proxy: &EventLoopProxy<UserEvent>) {}

/// TODO(macOS pass): call `-[WKWebView stopLoading]` natively.
pub fn stop(webview: &WebView) {
    let _ = webview.evaluate_script("window.stop()");
}

/// On macOS the window only loses the keyboard to another window or app;
/// a page taking it inside the window is reported by the page itself.
pub fn focus_went_to_page(_window: &Window) -> bool {
    false
}
