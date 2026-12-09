//! A menu on the screen, by Windows' own means.

use super::hwnd_of;
use crate::platform::{MenuLine, MenuPlace};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, PeekMessageW, SetForegroundWindow, TrackPopupMenu, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, PM_NOREMOVE, PM_REMOVE,
    TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_TOPALIGN, WM_LBUTTONDOWN,
};
use winit::window::Window;

/// Show a menu and wait until a line is picked or the menu is dismissed:
/// the number of the picked line, counted from 0. Windows holds the
/// pointer and the keyboard meanwhile and goes on handing out everything
/// else (the web engine's work, painting), so nothing stands still.
///
/// `button` is the part of the window whose click opened the menu, in
/// logical pixels. A click on it closes the menu like any click beside a
/// menu does, and Windows then hands that click on to the window: without
/// care the button would open the menu again at once.
pub fn popup_menu(window: &Window, lines: &[MenuLine<'_>], place: MenuPlace, button: Option<(f32, f32, f32, f32)>) -> Option<usize> {
    let hwnd = hwnd_of(window)?;
    let scale = window.scale_factor();
    let pixels = |logical: f32| (f64::from(logical) * scale).round() as i32;
    // "&" marks a shortcut letter in a menu's text; ours have none.
    let plain = |text: &str| text.replace('&', "&&");
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (index, line) in lines.iter().enumerate() {
            // (0 is what Windows answers when nothing was picked.)
            let id = index + 1;
            let added = match line {
                MenuLine::Pick { text, keys, enabled } => {
                    let label = if keys.is_empty() { plain(text) } else { format!("{}\t{keys}", plain(text)) };
                    AppendMenuW(menu, if *enabled { MF_STRING } else { MF_STRING | MF_GRAYED }, id, &HSTRING::from(label))
                }
                MenuLine::Words(text) => AppendMenuW(menu, MF_STRING | MF_GRAYED, id, &HSTRING::from(plain(text))),
                MenuLine::Rule => AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()),
            };
            if added.is_err() {
                let _ = DestroyMenu(menu);
                return None;
            }
        }
        let (mut corner, align) = match place {
            MenuPlace::Below { right, top } => (POINT { x: pixels(right), y: pixels(top) }, TPM_RIGHTALIGN | TPM_TOPALIGN),
            MenuPlace::Above { left, bottom } => (POINT { x: pixels(left), y: pixels(bottom) }, TPM_LEFTALIGN | TPM_BOTTOMALIGN),
            MenuPlace::At { left, top } => (POINT { x: pixels(left), y: pixels(top) }, TPM_LEFTALIGN | TPM_TOPALIGN),
        };
        let _ = ClientToScreen(hwnd, &mut corner);
        // A menu closes when its window stops being the one in front; a
        // window that never was in front would keep its menu for ever.
        let _ = SetForegroundWindow(hwnd);
        let picked = TrackPopupMenu(menu, align | TPM_RETURNCMD | TPM_NONOTIFY, corner.x, corner.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        if let Some((x, y, w, h)) = button {
            swallow_click(hwnd, RECT { left: pixels(x), top: pixels(y), right: pixels(x + w), bottom: pixels(y + h) });
        }
        usize::try_from(picked.0).ok().and_then(|id| id.checked_sub(1))
    }
}

/// Take a click on `area` (in the window's pixels) out of the queue, if
/// one is waiting there.
unsafe fn swallow_click(hwnd: HWND, area: RECT) {
    let mut message = MSG::default();
    if !PeekMessageW(&mut message, Some(hwnd), WM_LBUTTONDOWN, WM_LBUTTONDOWN, PM_NOREMOVE).as_bool() {
        return;
    }
    // (Asking for a window's messages also finds those of the windows
    // inside it, which count their pixels from their own corner.)
    if message.hwnd != hwnd {
        return;
    }
    // The pointer's place is in the message: x in the low half, y in the high.
    let x = i32::from((message.lParam.0 & 0xFFFF) as u16 as i16);
    let y = i32::from(((message.lParam.0 >> 16) & 0xFFFF) as u16 as i16);
    if x >= area.left && x < area.right && y >= area.top && y < area.bottom {
        let _ = PeekMessageW(&mut message, Some(hwnd), WM_LBUTTONDOWN, WM_LBUTTONDOWN, PM_REMOVE);
    }
}
