//! One SKANPro per profile, Windows' part of it (`instance.rs` has the rest).
//!
//! The profile's name is taken as a mutex: whoever creates it is the one
//! SKANPro of that profile, for as long as it runs. That one listens on a
//! window nobody sees, which bears the same name. A later start finds the
//! window, hands it what it was asked to open (`WM_COPYDATA`), brings the
//! browser's window to the front and leaves.

use crate::instance;
use crate::UserEvent;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WAIT_ABANDONED, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, FindWindowExW, IsIconic, RegisterClassW, SendMessageTimeoutW, SetForegroundWindow, ShowWindow,
    HWND_MESSAGE, SMTO_ABORTIFHUNG, SW_RESTORE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COPYDATA, WNDCLASSW,
};
use winit::event_loop::EventLoopProxy;

/// The kind of window that listens.
const LISTENER: PCWSTR = w!("SKANPro.Listener");
/// How long a start looks for the listener of a SKANPro that holds the
/// profile and does not listen: one that is on its way up, or on its way
/// out. After that it starts as if it were alone.
const FIND_WAIT: Duration = Duration::from_secs(5);
/// How long the running SKANPro may take to accept what it is handed, in
/// milliseconds.
const ANSWER_WAIT: u32 = 5000;
/// Its answer while it has no window to bring forward yet.
const TAKEN: isize = 1;

struct State {
    proxy: RefCell<Option<EventLoopProxy<UserEvent>>>,
    listener: Cell<isize>,
    /// The window the person sees.
    main: Cell<isize>,
}

thread_local! {
    static STATE: State = const { State { proxy: RefCell::new(None), listener: Cell::new(0), main: Cell::new(0) } };
}

/// Is this the SKANPro of the profile called `name`? If another one is, it
/// is handed `open` and comes to the front, and the answer is no: this
/// start has nothing left to do.
pub fn claim_profile(name: &str, open: &[String]) -> bool {
    // (Both live until the end: nothing is freed between the call that
    // makes the mutex and the question whether it was there already.)
    let (mutex_name, title) = (HSTRING::from(format!("Local\\{name}")), HSTRING::from(name));
    // SAFETY: plain calls. The handle is never closed: holding it until
    // the program ends is what keeps the profile ours.
    unsafe {
        // Without a mutex there is no telling: start.
        let Ok(mutex) = CreateMutexW(None, true, &mutex_name) else { return true };
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        let until = Instant::now() + FIND_WAIT;
        loop {
            if let Ok(listener) = FindWindowExW(Some(HWND_MESSAGE), None, LISTENER, &title) {
                // Refused or not answered: better two browsers than none.
                return !hand_over(listener, open);
            }
            // The profile is ours as soon as the other one is gone.
            let waited = WaitForSingleObject(mutex, 50);
            if waited == WAIT_OBJECT_0 || waited == WAIT_ABANDONED || Instant::now() >= until {
                return true;
            }
        }
    }
}

/// Give the running SKANPro what this start was asked to open, and the
/// front of the screen.
unsafe fn hand_over(listener: HWND, open: &[String]) -> bool {
    let bytes = instance::pack(open);
    let data = COPYDATASTRUCT { dwData: instance::MARK, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut _ };
    let mut answer = 0usize;
    // SAFETY: `data` and `bytes` outlive the call, which returns when the
    // other side has answered or the wait is over.
    let delivered = unsafe {
        SendMessageTimeoutW(listener, WM_COPYDATA, WPARAM(0), LPARAM(&data as *const COPYDATASTRUCT as isize), SMTO_ABORTIFHUNG, ANSWER_WAIT, Some(&mut answer))
    };
    if delivered.0 == 0 || answer == 0 {
        return false;
    }
    // Its answer is its window, once it has one. Windows lets the program
    // that the person has just started put a window in front, and that is
    // this one.
    if answer as isize != TAKEN {
        let window = HWND(answer as *mut _);
        unsafe {
            if IsIconic(window).as_bool() {
                let _ = ShowWindow(window, SW_RESTORE);
            }
            let _ = SetForegroundWindow(window);
        }
    }
    true
}

/// From now on a later start on this profile finds this one: what it was
/// asked to open arrives as `UserEvent::Open`.
pub fn listen(name: &str, proxy: EventLoopProxy<UserEvent>) {
    STATE.with(|s| *s.proxy.borrow_mut() = Some(proxy));
    // SAFETY: an ordinary window of this thread, whose procedure is below.
    let made = unsafe {
        GetModuleHandleW(None).and_then(|module| {
            let class = WNDCLASSW { lpfnWndProc: Some(receive), hInstance: module.into(), lpszClassName: LISTENER, ..Default::default() };
            RegisterClassW(&class);
            // A window for messages only: never shown, in no list of windows.
            CreateWindowExW(WINDOW_EX_STYLE(0), LISTENER, &HSTRING::from(name), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(module.into()), None)
        })
    };
    match made {
        Ok(listener) => STATE.with(|s| s.listener.set(listener.0 as isize)),
        Err(e) => eprintln!("skanpro: a second start will not find this one: {e}"),
    }
}

/// The window the person sees, for a later start to bring forward.
pub fn main_window(window: HWND) {
    STATE.with(|s| s.main.set(window.0 as isize));
}

/// This SKANPro is closing: nothing is to be handed to it any more. (A
/// start that comes now waits until this one is gone.)
pub fn stop_listening() {
    STATE.with(|s| {
        s.proxy.borrow_mut().take();
        let listener = s.listener.replace(0);
        if listener != 0 {
            // SAFETY: our own window, on its own thread.
            unsafe {
                let _ = DestroyWindow(HWND(listener as *mut _));
            }
        }
    });
}

/// The listener's procedure.
unsafe extern "system" fn receive(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message != WM_COPYDATA {
        return unsafe { DefWindowProcW(window, message, wparam, lparam) };
    }
    // Any program may send this. Only what `instance::pack` makes is taken.
    let data = lparam.0 as *const COPYDATASTRUCT;
    if data.is_null() {
        return LRESULT(0);
    }
    // SAFETY: for this message Windows hands over a COPYDATASTRUCT whose
    // `lpData` points at `cbData` readable bytes until we return.
    let open = unsafe {
        let data = &*data;
        let bytes = if data.cbData == 0 || data.lpData.is_null() { &[][..] } else { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
        if data.dwData == instance::MARK { instance::unpack(bytes) } else { None }
    };
    let Some(open) = open else { return LRESULT(0) };
    STATE
        .try_with(|s| {
            let proxy = s.proxy.borrow();
            match proxy.as_ref().map(|proxy| proxy.send_event(UserEvent::Open(open))) {
                // The answer: our window, or that there is none yet.
                Some(Ok(())) => LRESULT(if s.main.get() == 0 { TAKEN } else { s.main.get() }),
                _ => LRESULT(0),
            }
        })
        .unwrap_or(LRESULT(0))
}
