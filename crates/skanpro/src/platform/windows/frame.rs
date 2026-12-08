//! Our own window frame (DECISIONS.md, D-023).
//!
//! The window keeps the styles of an ordinary window, so the system still
//! gives it a shadow, rounded corners, snapping and its animations. What we
//! take over is two answers: how much of the window is ours to draw (all of
//! it down from the top edge: no title bar), and what each point of it is
//! (the empty part of the shell's top bar moves the window, as a title bar
//! would).
//!
//! winit knows nothing of this and goes on believing in a title bar when it
//! turns a content size into a window size. Everything that sets a size
//! therefore goes through `outer_size()` or `caption_height()` here.
//!
//! One window per thread: the state lives in a thread-local.

use crate::trace;
use crate::{FrameEvent, UserEvent};
use skanpro_ui::{FrameMap, Region};
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, DefWindowProcW, GetClientRect, GetWindowLongW, GetWindowRect, IsZoomed, SetWindowLongPtrW, SetWindowPos, GWLP_WNDPROC,
    GWL_EXSTYLE, GWL_STYLE, HTCAPTION, HTCLIENT, HTMAXBUTTON, HTTOP, HTTOPLEFT, HTTOPRIGHT, NCCALCSIZE_PARAMS, SC_KEYMENU, SM_CXPADDEDBORDER,
    SM_CXSIZEFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ENTERSIZEMOVE,
    WM_EXITSIZEMOVE, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK, WM_NCLBUTTONDOWN,
    WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCRBUTTONDOWN, WM_NCMOUSEMOVE, WM_PARENTNOTIFY, WM_POINTERDOWN, WM_RBUTTONDOWN, WM_SYSCOMMAND, WM_XBUTTONDOWN, WNDPROC,
    WS_THICKFRAME,
};
use winit::event_loop::EventLoopProxy;

/// Sent by the theme engine when it wants to paint a classic title bar.
const WM_NCUAHDRAWCAPTION: u32 = 0x00AE;
const WM_NCUAHDRAWFRAME: u32 = 0x00AF;
/// The strip along the top edge that resizes the window, in logical pixels.
/// It is as tall as the gap above the top bar's buttons.
const TOP_GRIP: f64 = 6.0;
const CORNER_GRIP: f64 = 16.0;
/// How much of the screen edge a maximised window leaves to a taskbar that
/// hides itself, so that the pointer can still wake it.
const TASKBAR_SLIVER: i32 = 2;

struct State {
    /// The window procedure we stand in front of (winit's).
    previous: Cell<isize>,
    proxy: RefCell<Option<EventLoopProxy<UserEvent>>>,
    map: RefCell<FrameMap>,
    scale: Cell<f64>,
    /// The pointer is over our maximise button, which the system counts as
    /// frame (that is what brings up the snap layouts).
    over_maximize: Cell<bool>,
}

thread_local! {
    static STATE: State = const {
        State {
            previous: Cell::new(0),
            proxy: RefCell::new(None),
            map: RefCell::new(FrameMap { height: 0.0, client: Vec::new(), maximize: None }),
            scale: Cell::new(1.0),
            over_maximize: Cell::new(false),
        }
    };
}

/// Take over the frame of a window that winit has just created.
pub fn install(hwnd: HWND, proxy: EventLoopProxy<UserEvent>) {
    STATE.with(|s| {
        if s.previous.get() != 0 {
            return;
        }
        *s.proxy.borrow_mut() = Some(proxy);
        let ours: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT = procedure;
        // SAFETY: `hwnd` is a live window of this thread and `procedure`
        // forwards everything it does not handle to the procedure it replaces.
        s.previous.set(unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, ours as usize as isize) });
    });
    // Have the frame worked out again, this time by us.
    unsafe {
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// What the shell's top bar looks like now, for the hit test.
pub fn set_map(map: FrameMap, scale: f64) {
    STATE.with(|s| {
        *s.map.borrow_mut() = map;
        s.scale.set(scale.max(0.1));
    });
}

/// The pointer is over a part of our frame that winit believes is outside
/// the window.
pub fn pointer_on_frame() -> bool {
    STATE.try_with(|s| s.over_maximize.get()).unwrap_or(false)
}

/// Thickness of the border the system keeps at the sides and the bottom of
/// a window (almost all of it is invisible; it is where the window is
/// grabbed to resize it).
pub fn border(dpi: u32) -> i32 {
    unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) }
}

/// The window size that gives a content area of `inner` physical pixels.
pub fn outer_size(inner: (i32, i32), dpi: u32) -> (i32, i32) {
    let border = border(dpi);
    (inner.0 + 2 * border, inner.1 + border)
}

/// The height of the title bar that winit adds to a content size and that
/// our window does not have.
pub fn caption_height(hwnd: HWND, dpi: u32) -> i32 {
    let mut rect = RECT::default();
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let ex_style = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        if AdjustWindowRectExForDpi(&mut rect, style, false, ex_style, dpi).is_err() {
            return 0;
        }
    }
    // winit puts all of the system's top frame above the content; we put
    // none of it there.
    (-rect.top).max(0)
}

fn has_frame(hwnd: HWND) -> bool {
    // Fullscreen takes the frame styles away.
    unsafe { GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0 }
}

fn post(state: &State, event: FrameEvent) {
    if let Some(proxy) = &*state.proxy.borrow() {
        let _ = proxy.send_event(UserEvent::Frame(event));
    }
}

/// The point a mouse message carries, turned into client coordinates.
unsafe fn client_point(hwnd: HWND, lparam: LPARAM) -> Option<POINT> {
    let mut point = POINT { x: i32::from(lparam.0 as u16 as i16), y: i32::from((lparam.0 >> 16) as u16 as i16) };
    unsafe { ScreenToClient(hwnd, &mut point).as_bool().then_some(point) }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if trace::on() {
            journal(hwnd, msg, wparam, lparam);
        }
        match handle(hwnd, msg, wparam, lparam) {
            Some(result) => result,
            None => forward(hwnd, msg, wparam, lparam),
        }
    }
}

/// What the frame went through, for the trace: a move or a resize by the
/// frame from start to end, and the system commands the window was sent.
unsafe fn journal(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
    match msg {
        WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
            let mut r = RECT::default();
            let _ = unsafe { GetWindowRect(hwnd, &mut r) };
            let state = if msg == WM_ENTERSIZEMOVE { "on" } else { "off" };
            trace::note(&format!("frame\tsize-move\t{state}\t{} {} {} {}", r.left, r.top, r.right - r.left, r.bottom - r.top));
        }
        WM_SYSCOMMAND => trace::note(&format!("frame\tsyscommand\t{:#x}\t{}", wparam.0, lparam.0)),
        _ => {}
    }
}

unsafe fn forward(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let previous = STATE.try_with(|s| s.previous.get()).unwrap_or(0);
    if previous == 0 {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: `previous` is what SetWindowLongPtrW returned for GWLP_WNDPROC.
    unsafe { CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(previous), hwnd, msg, wparam, lparam) }
}

unsafe fn handle(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    let on_maximize = wparam.0 == HTMAXBUTTON as usize;
    unsafe {
        match msg {
            WM_NCCALCSIZE if wparam.0 != 0 => Some(client_area(hwnd, wparam, lparam)),
            WM_NCHITTEST => Some(LRESULT(hit_test(hwnd, wparam, lparam) as isize)),
            // -1: do not repaint the frame. The system has none of ours to
            // paint, and must not put a title bar of its own there.
            WM_NCACTIVATE => Some(forward(hwnd, msg, wparam, LPARAM(-1))),
            WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME => Some(LRESULT(0)),
            // Alt (or F10) on its own would put the window into the mode
            // where keys walk a menu bar. There is none: the next key press
            // would vanish into a menu nobody sees. With a key, as in
            // Alt+Space for the window's own menu, it goes on.
            WM_SYSCOMMAND if wparam.0 & 0xFFF0 == SC_KEYMENU as usize && lparam.0 == 0 => Some(LRESULT(0)),
            WM_NCMOUSEMOVE => {
                let _ = STATE.try_with(|s| {
                    if on_maximize {
                        if !s.over_maximize.replace(true) {
                            // Be told when the pointer leaves the frame.
                            let mut track = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE | TME_NONCLIENT,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            let _ = TrackMouseEvent(&mut track);
                        }
                        if let Some(point) = client_point(hwnd, lparam) {
                            post(s, FrameEvent::Pointer(f64::from(point.x), f64::from(point.y)));
                        }
                    } else if s.over_maximize.replace(false) {
                        post(s, FrameEvent::Leave);
                    }
                });
                None
            }
            WM_NCMOUSELEAVE => {
                let _ = STATE.try_with(|s| {
                    if s.over_maximize.replace(false) {
                        post(s, FrameEvent::Leave);
                    }
                });
                None
            }
            // Our maximise button: the shell presses it, not the system
            // (which would draw a button of its own while it is held).
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if on_maximize => {
                let _ = STATE.try_with(|s| post(s, FrameEvent::Press));
                Some(LRESULT(0))
            }
            WM_NCLBUTTONUP if on_maximize => {
                let _ = STATE.try_with(|s| post(s, FrameEvent::Release));
                Some(LRESULT(0))
            }
            // Anywhere else on the frame: Windows does what it does there;
            // the app hears of the press.
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
                let _ = STATE.try_with(|s| post(s, FrameEvent::Caption));
                None
            }
            // A mouse button went down in a window inside ours, which is a
            // page's view: Windows tells the windows around the one that
            // was clicked. (It tells of windows made and closed the same
            // way; those are not presses.)
            WM_PARENTNOTIFY => {
                let event = (wparam.0 & 0xFFFF) as u32;
                if matches!(event, WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN | WM_XBUTTONDOWN | WM_POINTERDOWN) {
                    super::pressed(event);
                }
                None
            }
            _ => None,
        }
    }
}

/// WM_NCCALCSIZE: which part of the window is ours to draw.
unsafe fn client_area(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        // SAFETY: with wparam TRUE, lparam points to NCCALCSIZE_PARAMS.
        let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
        let top = params.rgrc[0].top;
        // The system takes its borders at the sides and at the bottom ...
        let result = DefWindowProcW(hwnd, WM_NCCALCSIZE, wparam, lparam);
        if !has_frame(hwnd) {
            return result;
        }
        // ... and nothing at the top.
        params.rgrc[0].top = top;
        if IsZoomed(hwnd).as_bool() {
            // A maximised window hangs over every edge of the screen by the
            // border's thickness, the top edge too.
            params.rgrc[0].top += border(GetDpiForWindow(hwnd));
            leave_room_for_hidden_taskbar(hwnd, &mut params.rgrc[0]);
        }
        result
    }
}

/// A taskbar set to hide itself comes back when the pointer touches its
/// screen edge, which a maximised window with our frame would cover.
unsafe fn leave_room_for_hidden_taskbar(hwnd: HWND, client: &mut RECT) {
    unsafe {
        let mut bar = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, ..Default::default() };
        if SHAppBarMessage(ABM_GETSTATE, &mut bar) as u32 & ABS_AUTOHIDE == 0 {
            return;
        }
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            return;
        }
        let hidden_at = |edge: u32| {
            let mut bar =
                APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, uEdge: edge, rc: info.rcMonitor, ..Default::default() };
            SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut bar) != 0
        };
        if hidden_at(ABE_TOP) {
            client.top += TASKBAR_SLIVER;
        }
        if hidden_at(ABE_BOTTOM) {
            client.bottom -= TASKBAR_SLIVER;
        }
        if hidden_at(ABE_LEFT) {
            client.left += TASKBAR_SLIVER;
        }
        if hidden_at(ABE_RIGHT) {
            client.right -= TASKBAR_SLIVER;
        }
    }
}

/// WM_NCHITTEST: what the point under the pointer is.
unsafe fn hit_test(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> u32 {
    unsafe {
        // The borders the system kept are the system's to judge.
        let system = DefWindowProcW(hwnd, WM_NCHITTEST, wparam, lparam).0 as u32;
        if system != HTCLIENT {
            return system;
        }
        // Fullscreen: no frame, nothing to grab.
        if !has_frame(hwnd) {
            return HTCLIENT;
        }
        let Some(point) = client_point(hwnd, lparam) else { return HTCLIENT };
        let mut client = RECT::default();
        if GetClientRect(hwnd, &mut client).is_err() {
            return HTCLIENT;
        }
        let sizable = !IsZoomed(hwnd).as_bool();
        STATE
            .try_with(|s| {
                let scale = s.scale.get();
                let (x, y) = (f64::from(point.x) / scale, f64::from(point.y) / scale);
                // The top edge resizes the window, as a title bar's would.
                if sizable && y < TOP_GRIP {
                    let width = f64::from(client.right) / scale;
                    return if x < CORNER_GRIP {
                        HTTOPLEFT
                    } else if x >= width - CORNER_GRIP {
                        HTTOPRIGHT
                    } else {
                        HTTOP
                    };
                }
                match s.map.borrow().region_at(x as f32, y as f32) {
                    Region::Client => HTCLIENT,
                    Region::Caption => HTCAPTION,
                    Region::Maximize => HTMAXBUTTON,
                }
            })
            .unwrap_or(HTCLIENT)
    }
}
