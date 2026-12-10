//! Everything that differs between operating systems, behind one interface:
//!
//! - `init()` once at startup, `pump()` and `idle_wait()` for the event loop
//! - `window_attributes()`, `window_created()`, `place()`, `show()` bring the
//!   window up; `set_frame_map()` and `pointer_on_frame()` serve a frame we
//!   draw ourselves
//! - `caption_buttons()`, `left_inset()`, `accent()` describe the system to
//!   the shell
//! - `Engine` (one per browser), `ViewState` (one per view),
//!   `configure_webview()`, `configure_setup_view()`, `webview_created()`, `popup_response()`, `stop()`,
//!   `view_closing()` for the web engine; `ViewState::asked()` says what
//!   stands behind a page's request for a window (`Asked`)
//! - `add_script()`, `remove_script()` and `ScriptId` for what Shield runs
//!   inside pages, `when_scripts_ready()` and `await_scripts()` for what
//!   must not start before those scripts are in place, `watch_requests()`
//!   for what pages load
//! - `popup_menu()` puts a menu on the screen and says what was picked;
//!   `has_menus()` says whether this system's has been written yet
//! - downloads (`Engine::set_download_rule()`, `download_action()`,
//!   `answer_download()`), `clear_data()`, the file dialogs
//!   (`pick_folder()`, `pick_file()`, `save_as()`, `has_file_dialogs()`), `open_file()`
//!   and `show_in_folder()`
//! - installing (D-078): `drives()`, `default_install_folder()`, the
//!   shortcuts (`add_shortcuts()`, `remove_shortcuts()`), the entry in the
//!   system's list of apps (`register_app()`, `registered_folder()`,
//!   `set_registered_version()`, `unregister_app()`), `profile_in_use()`,
//!   `delete_when_gone()`, and `wait_for_exit()` for updates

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

/// How far the system's clock is ahead of UTC now, in seconds: the
/// history panel's days and times (D-170).
pub fn utc_offset() -> i64 {
    #[cfg(windows)]
    {
        use ::windows::Win32::Foundation::SYSTEMTIME;
        use ::windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
        let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
        let read = |t: SYSTEMTIME| (i64::from(t.wYear), u32::from(t.wMonth), u32::from(t.wDay), u32::from(t.wHour), u32::from(t.wMinute), u32::from(t.wSecond));
        skanpro_core::clock::offset_between(read(local), read(utc))
    }
    #[cfg(unix)]
    {
        // SAFETY: `time` with a null pointer only returns the time;
        // `localtime_r` writes into the `tm` given and nothing else.
        unsafe {
            let now = libc::time(std::ptr::null_mut());
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&now, &mut tm).is_null() {
                0
            } else {
                // (`c_long`: 64 bits on every system SKANPro runs on.)
                tm.tm_gmtoff
            }
        }
    }
}

/// Told the engine's cookies, as `(address, "name=value; ...")` (D-120).
pub type CookiesDone = Box<dyn FnOnce(Vec<(String, String)>)>;

/// A drive SKANPro can be installed on (`setup.rs`).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Drive {
    /// `C`, `D`, ...
    pub letter: String,
    /// The name the person gave it, if any.
    pub label: String,
    /// Free and whole, in bytes.
    pub free: u64,
    pub total: u64,
    /// The drive Windows is on.
    pub system: bool,
    /// One that is plugged in (a USB stick).
    pub removable: bool,
}

/// Installing is Windows' only so far: elsewhere a folder is all there is.
#[cfg(not(windows))]
mod install {
    use super::Drive;
    use std::path::{Path, PathBuf};

    pub fn drives() -> Vec<Drive> {
        Vec::new()
    }

    pub fn default_install_folder() -> PathBuf {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        home.join(".local").join("lib").join("skanpro")
    }

    pub fn add_shortcuts(_program: &Path, _desktop: bool) -> Result<(), String> {
        Ok(())
    }

    pub fn remove_shortcuts(_dir: &Path) {}

    pub fn register_app(_dir: &Path, _program: &Path, _version: &str, _size_kb: u32) -> Result<(), String> {
        Ok(())
    }

    pub fn registered_folder() -> Option<PathBuf> {
        None
    }

    pub fn unregister_app(_dir: &Path) {}

    pub fn set_registered_version(_dir: &Path, _version: &str) {}

    pub fn profile_in_use(_name: &str) -> bool {
        false
    }

    pub fn delete_when_gone(folder: &Path) {
        // Unix lets a running program's file be deleted.
        let _ = std::fs::remove_dir_all(folder);
    }
}
#[cfg(not(windows))]
pub use install::*;

/// What came of asking the person to show it is them before a saved
/// password is shown or given out (D-110).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Verified {
    Yes,
    /// They cancelled, or it was not them.
    No,
    /// The system has nothing to ask with (Windows Hello not set up).
    Unavailable,
}

/// A passkey the system keeps for a site (Windows Hello's own, or a
/// passkey manager's that plugs into Windows).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Passkey {
    /// The credential's id, as hex: what `delete_passkey` takes back.
    pub id: String,
    /// The site: `google.com`.
    pub site: String,
    /// The account on it: its name, and the name it shows.
    pub user: String,
    pub display: String,
    /// It may be deleted (the system says so per passkey).
    pub removable: bool,
}

/// What stands behind a page's request for a window, as the system tells
/// it (never the page).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// The person did something for it. A window nobody clicked for is an
    /// advertisement, not a link.
    pub by_user: bool,
    /// The click asks for a tab behind the page in front: the middle
    /// button, or Ctrl with a click (`skanpro_core::clicks`).
    pub behind: bool,
}

/// What to clear of what the engine keeps of the pages
/// (`clear_data`). The browser's own history and downloads lists are the
/// app's to clear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clear {
    /// Cookies and everything else sites store.
    pub cookies: bool,
    /// Pictures and files kept to load pages faster.
    pub cache: bool,
    /// The engine's own note of visited pages.
    pub history: bool,
    pub downloads: bool,
}

/// A line of a menu, as the system is to show it.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub enum MenuLine<'a> {
    /// A line to pick; `keys` names the shortcut that does the same.
    Pick { text: &'a str, keys: &'a str, enabled: bool },
    /// A line that only says something.
    Words(&'a str),
    Rule,
}

/// Where a menu hangs, in the window's own logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuPlace {
    /// Under a button of the top bar: the menu's top right corner here.
    Below { right: f32, top: f32 },
    /// Over a tab in the dock: the menu's bottom left corner here.
    Above { left: f32, bottom: f32 },
    /// Where something was right-clicked: the menu's top left corner here.
    At { left: f32, top: f32 },
}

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
