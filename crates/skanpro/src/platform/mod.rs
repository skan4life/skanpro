//! Everything that differs between operating systems, behind one interface:
//!
//! - `init()` once at startup, `pump()` and `idle_wait()` for the event loop
//! - `window_attributes()`, `window_created()`, `place()`, `show()` bring the
//!   window up; `set_frame_map()` and `pointer_on_frame()` serve a frame we
//!   draw ourselves
//! - `caption_buttons()`, `left_inset()`, `accent()` describe the system to
//!   the shell
//! - `Engine` (one per browser), `ViewState` (one per view),
//!   `configure_webview()`, `webview_created()`, `popup_response()`, `stop()`,
//!   `view_closing()` for the web engine
//! - `add_script()`, `remove_script()` and `ScriptId` for what Shield runs
//!   inside pages, `when_scripts_ready()` and `await_scripts()` for what
//!   must not start before those scripts are in place, `watch_requests()`
//!   for what pages load

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

/// A window size that leaves the window whole on the screen it is on. A
/// laptop screen is smaller than our default window.
#[cfg(not(windows))]
fn fit_to_monitor(window: &winit::window::Window, inner: winit::dpi::LogicalSize<f64>) -> winit::dpi::LogicalSize<f64> {
    let Some(monitor) = window.current_monitor().or_else(|| window.primary_monitor()) else { return inner };
    let screen = monitor.size().to_logical::<f64>(monitor.scale_factor());
    if screen.width < 200.0 || screen.height < 200.0 {
        return inner;
    }
    // Room for a menu bar, a dock or a panel, whichever this system has.
    winit::dpi::LogicalSize::new(inner.width.min(screen.width - 40.0), inner.height.min(screen.height - 110.0))
}
