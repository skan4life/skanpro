//! Everything that differs between operating systems, behind one interface:
//!
//! - `init()` once at startup, `pump()` and `idle_wait()` for the event loop
//! - `window_attributes()` / `window_created()` for the window frame
//! - `caption_buttons()` / `left_inset()` describe the frame to the shell
//! - `Engine`, `configure_webview()`, `webview_created()` for engine setup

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
