//! Linux (X11 + WebKitGTK). Not a deliverable: it exists so the shared code
//! can be run and tested in the cloud container (DECISIONS.md, D-016).

use crate::web::{Send, WebEvent};
use crate::UserEvent;
use gtk::prelude::WidgetExt;
use skanpro_ui::{FrameMap, Rgba};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::EventLoopProxy;
use winit::window::{Window, WindowAttributes};
use wry::{NewWindowFeatures, NewWindowResponse, WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

#[derive(Default)]
pub struct Engine {}

#[derive(Default)]
pub struct ViewState {}

impl ViewState {
    /// WebKitGTK only reports windows that a click opened; the others it
    /// refuses itself.
    pub fn user_gesture(&self) -> bool {
        true
    }
}

/// How long ago the system started this program, where it says.
pub fn process_age() -> Option<Duration> {
    None
}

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

thread_local! {
    /// Where `place()` was asked to put the window.
    static PLACE: Cell<Option<PhysicalPosition<i32>>> = const { Cell::new(None) };
}

/// Size and place a new window that is not on screen yet. `position` is
/// where its corner was last time; without one the window manager decides.
pub fn place(window: &Window, inner: LogicalSize<f64>, position: Option<PhysicalPosition<i32>>) {
    let _ = window.request_inner_size(super::fit_to_monitor(window, inner));
    PLACE.set(position);
}

pub fn show(window: &Window, maximized: bool) {
    window.set_visible(true);
    // A window manager places a window when it appears, wherever it was
    // put before; it only listens afterwards.
    if let Some(position) = PLACE.take() {
        window.set_outer_position(position);
    }
    window.set_maximized(maximized);
}

/// The content size to ask for when the window's scale changes, if winit's
/// own answer needs correcting. Only Windows does.
pub fn rescaled_size(_window: &Window, _from: f64, _to: f64) -> Option<PhysicalSize<u32>> {
    None
}

pub fn set_frame_map(_window: &Window, _map: FrameMap) {}

pub fn pointer_on_frame() -> bool {
    false
}

pub fn caption_buttons() -> bool {
    false
}

pub fn left_inset() -> f32 {
    8.0
}

/// The accent colour the user chose for the system, if it has one.
pub fn accent(_dark: bool) -> Option<Rgba> {
    None
}

pub fn configure_webview<'a>(builder: WebViewBuilder<'a>, _engine: &Engine, popup: Option<&NewWindowFeatures>) -> WebViewBuilder<'a> {
    match popup {
        Some(features) => builder.with_related_view(features.opener.webview.clone()),
        None => builder,
    }
}

pub fn webview_created(webview: &WebView, _engine: &Engine, send: &Send, _state: &Rc<ViewState>) {
    // wry destroys the view when its page calls `window.close()`.
    let send = send.clone();
    webview.webview().connect_destroy(move |_| send(WebEvent::Close));
}

/// Hand a view made for `window.open` to the engine.
pub fn popup_response(webview: &WebView) -> NewWindowResponse {
    NewWindowResponse::Create { webview: webview.webview() }
}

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
