//! Linux (X11 + WebKitGTK). Not a deliverable: it exists so the shared code
//! can be run and tested in the cloud container (DECISIONS.md, D-016).

use crate::UserEvent;
use skanpro_core::TabId;
use std::time::Duration;
use winit::event_loop::EventLoopProxy;
use winit::window::{Window, WindowAttributes};
use wry::{WebView, WebViewBuilder};

#[derive(Default)]
pub struct Engine {}

pub fn init() {
    gtk::init().expect("GTK is required on Linux");
}

/// WebKitGTK lives on the GLib main loop, which winit does not run.
pub fn pump() {
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
}

/// How long the event loop may sleep at most (GLib needs regular turns).
pub fn idle_wait() -> Option<Duration> {
    Some(Duration::from_millis(5))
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

pub fn configure_webview<'a>(builder: WebViewBuilder<'a>, _engine: &Engine) -> WebViewBuilder<'a> {
    builder
}

pub fn webview_created(_webview: &WebView, _engine: &mut Engine, _id: TabId, _proxy: &EventLoopProxy<UserEvent>) {}

/// WebKitGTK's `stop_loading` is not reachable through wry; the page-side
/// call is good enough for a development platform.
pub fn stop(webview: &WebView) {
    let _ = webview.evaluate_script("window.stop()");
}

/// The window lost the keyboard. Under X11 that says little (keys go to
/// whichever part of the window the pointer is over), so the address bar is
/// only left when the page reports a click.
pub fn focus_went_to_page(_window: &Window) -> bool {
    false
}
