//! Extensions in WebView2 (D-079): the profile's list, adding one from an
//! unpacked folder, turning one on or off, removing one; and the two
//! events an extension's window needs (it lost the keyboard, its page
//! asked to be closed).
//!
//! Every answer comes later, on the main thread. An answer that cannot
//! come (the engine refused the call itself) is given at once.

use crate::ext::{EngineExtension, EngineWindow};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2BrowserExtension, ICoreWebView2BrowserExtensionList, ICoreWebView2Profile7, ICoreWebView2_13};
use webview2_com::{
    take_pwstr, BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler, FocusChangedEventHandler, ProfileAddBrowserExtensionCompletedHandler,
    ProfileGetBrowserExtensionsCompletedHandler, WindowCloseRequestedEventHandler,
};
use windows::core::{Interface, BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::{E_ACCESSDENIED, ERROR_FILE_NOT_FOUND, ERROR_NOT_SUPPORTED, HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};
use wry::{WebView, WebViewExtWindows};

type Done<T> = Box<dyn FnOnce(Result<T, String>)>;

/// An answer that is given once, by whichever comes first: the engine's
/// handler, or the call's own failure.
struct Once<T>(Rc<RefCell<Option<Done<T>>>>);

impl<T> Clone for Once<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Once<T> {
    fn new(done: Done<T>) -> Self {
        Self(Rc::new(RefCell::new(Some(done))))
    }

    fn give(&self, answer: Result<T, String>) {
        let taken = self.0.borrow_mut().take();
        if let Some(done) = taken {
            done(answer);
        }
    }
}

/// What a refusal of the engine means, in words.
fn why(error: &windows::core::Error) -> String {
    let code = error.code();
    if code == ERROR_NOT_SUPPORTED.to_hresult() {
        "the engine has extensions turned off".into()
    } else if code == ERROR_FILE_NOT_FOUND.to_hresult() {
        "the engine found no manifest it can read".into()
    } else if code == E_ACCESSDENIED {
        "the engine refused a file whose name starts with _".into()
    } else {
        format!("the engine refused ({:#010x}: {})", code.0, error.message())
    }
}

fn profile(webview: &WebView) -> windows::core::Result<ICoreWebView2Profile7> {
    unsafe { webview.controller().CoreWebView2()?.cast::<ICoreWebView2_13>()?.Profile()?.cast::<ICoreWebView2Profile7>() }
}

fn read(extension: &ICoreWebView2BrowserExtension) -> windows::core::Result<EngineExtension> {
    unsafe {
        let (mut id, mut name, mut on) = (PWSTR::null(), PWSTR::null(), BOOL::default());
        extension.Id(&mut id)?;
        let id = take_pwstr(id);
        extension.Name(&mut name)?;
        let name = take_pwstr(name);
        extension.IsEnabled(&mut on)?;
        Ok(EngineExtension { id, name, enabled: on.as_bool() })
    }
}

/// The engine's own extensions, each with its handle.
fn list_raw(webview: &WebView, done: Done<Vec<(EngineExtension, ICoreWebView2BrowserExtension)>>) {
    let answer = Once::new(done);
    let in_handler = answer.clone();
    let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list: Option<ICoreWebView2BrowserExtensionList>| {
        let read_all = || -> windows::core::Result<Vec<_>> {
            let Some(list) = list else { return Ok(Vec::new()) };
            let mut count = 0u32;
            unsafe { list.Count(&mut count)? };
            (0..count)
                .map(|i| {
                    let extension = unsafe { list.GetValueAtIndex(i)? };
                    Ok((read(&extension)?, extension))
                })
                .collect()
        };
        in_handler.give(result.and_then(|()| read_all()).map_err(|e| why(&e)));
        Ok(())
    }));
    if let Err(e) = profile(webview).and_then(|p| unsafe { p.GetBrowserExtensions(&handler) }) {
        answer.give(Err(why(&e)));
    }
}

pub fn list_extensions(webview: &WebView, done: Done<Vec<EngineExtension>>) {
    list_raw(webview, Box::new(move |list| done(list.map(|l| l.into_iter().map(|(e, _)| e).collect()))));
}

/// Adds the extension unpacked in `folder` to the engine's profile; the
/// answer is the id the engine gave it.
pub fn add_extension(webview: &WebView, folder: &Path, done: Done<EngineExtension>) {
    let answer = Once::new(done);
    let in_handler = answer.clone();
    let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, extension: Option<ICoreWebView2BrowserExtension>| {
        let added = result.and_then(|()| extension.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_POINTER))).and_then(|e| read(&e));
        in_handler.give(added.map_err(|e| why(&e)));
        Ok(())
    }));
    let path = HSTRING::from(folder);
    if let Err(e) = profile(webview).and_then(|p| unsafe { p.AddBrowserExtension(&path, &handler) }) {
        answer.give(Err(why(&e)));
    }
}

/// Finds the extension `id` and does `act` with it.
fn with_extension(webview: &WebView, id: &str, act: Box<dyn FnOnce(Result<ICoreWebView2BrowserExtension, String>)>) {
    let id = id.to_string();
    list_raw(
        webview,
        Box::new(move |list| {
            act(list.and_then(|list| list.into_iter().find(|(e, _)| e.id == id).map(|(_, handle)| handle).ok_or_else(|| "the engine does not have it".to_string())));
        }),
    );
}

pub fn remove_extension(webview: &WebView, id: &str, done: Done<()>) {
    with_extension(
        webview,
        id,
        Box::new(move |found| {
            let answer = Once::new(done);
            let extension = match found {
                Ok(extension) => extension,
                Err(why) => return answer.give(Err(why)),
            };
            let in_handler = answer.clone();
            let handler = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |result| {
                in_handler.give(result.map_err(|e| why(&e)));
                Ok(())
            }));
            if let Err(e) = unsafe { extension.Remove(&handler) } {
                answer.give(Err(why(&e)));
            }
        }),
    );
}

pub fn enable_extension(webview: &WebView, id: &str, on: bool, done: Done<()>) {
    with_extension(
        webview,
        id,
        Box::new(move |found| {
            let answer = Once::new(done);
            let extension = match found {
                Ok(extension) => extension,
                Err(why) => return answer.give(Err(why)),
            };
            let in_handler = answer.clone();
            let handler = BrowserExtensionEnableCompletedHandler::create(Box::new(move |result| {
                in_handler.give(result.map_err(|e| why(&e)));
                Ok(())
            }));
            if let Err(e) = unsafe { extension.Enable(on, &handler) } {
                answer.give(Err(why(&e)));
            }
        }),
    );
}

/// An extension's window: `blur` when it loses the keyboard (it closes,
/// as in Chrome), `close` when its page asks to be closed.
pub fn watch_popup(webview: &WebView, blur: Box<dyn Fn()>, close: Box<dyn Fn()>) {
    let mut token = 0i64;
    let controller = webview.controller();
    let result = unsafe {
        controller.add_LostFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                blur();
                Ok(())
            })),
            &mut token,
        )
    }
    .and_then(|()| unsafe {
        controller.CoreWebView2()?.add_WindowCloseRequested(
            &WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
                close();
                Ok(())
            })),
            &mut token,
        )
    });
    if let Err(e) = result {
        eprintln!("skanpro: an extension's window cannot be watched: {e}");
    }
}

/// The engine's own windows on the screen: shown, not inside another
/// window, of the engine's browser process. A page an extension opens with
/// no tab to open it from (the one it names for its removal) gets such a
/// window from the engine, outside SKANPro (run 29).
pub fn engine_windows(webview: &WebView) -> Vec<EngineWindow> {
    struct Found {
        pid: u32,
        list: Vec<EngineWindow>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: `lparam` is the `Found` below, alive for the whole call.
        let found = unsafe { &mut *(lparam.0 as *mut Found) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid == found.pid && unsafe { IsWindowVisible(hwnd) }.as_bool() {
            let (mut class, mut title) = ([0u16; 128], [0u16; 256]);
            let class_len = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
            let title_len = unsafe { GetWindowTextW(hwnd, &mut title) }.max(0) as usize;
            found.list.push(EngineWindow {
                handle: hwnd.0 as isize,
                class: String::from_utf16_lossy(&class[..class_len]),
                title: String::from_utf16_lossy(&title[..title_len]),
            });
        }
        BOOL(1)
    }
    let pid = unsafe {
        webview.controller().CoreWebView2().and_then(|core| {
            let mut pid = 0u32;
            core.BrowserProcessId(&mut pid).map(|()| pid)
        })
    };
    let Ok(pid) = pid else { return Vec::new() };
    let mut found = Found { pid, list: Vec::new() };
    // SAFETY: the callback only reads windows and writes into `found`.
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut Found as isize)) };
    found.list
}

/// Asks one of the engine's windows to close, as its close button would.
pub fn close_engine_window(handle: isize) {
    // SAFETY: a message to a window by its handle; a stale handle is refused.
    let _ = unsafe { PostMessageW(Some(HWND(handle as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
}
