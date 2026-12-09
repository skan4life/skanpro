//! A window of the shell's own that floats over the page: the dock.
//!
//! The pages are child windows of the main window, and nothing the main
//! window paints can show above them. So the dock lives in one more child
//! window, stacked above the pages, and is layered: it is handed finished
//! pixels with their alpha (`UpdateLayeredWindow`), so the page shows
//! around and through the pill, its edges are smooth, it casts a shadow,
//! and a click on a see-through pixel goes on to the page underneath.
//! Windows has done layered child windows since Windows 8; the manifest
//! says the exe is made for Windows 10 and later, which is what they need.
//!
//! The window comes from winit, so its mouse events arrive like the main
//! window's, under its own `WindowId`.

use super::hwnd_of;
use raw_window_handle::HasWindowHandle;
use skanpro_ui::Pixmap;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, UpdateLayeredWindow, GWL_EXSTYLE, HWND_TOP, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, ULW_ALPHA, WS_EX_LAYERED, WS_EX_NOACTIVATE,
};
use winit::dpi::PhysicalSize;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

/// The pixels the window shows, kept between frames: a memory DC with a
/// 32-bit top-down DIB selected into it.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    width: u32,
    height: u32,
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Surface {
    fn new(width: u32, height: u32) -> Option<Self> {
        unsafe {
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            ReleaseDC(None, screen);
            if dc.is_invalid() {
                return None;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    // Negative: the first row is the top one, as in a pixmap.
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap.into());
            Some(Self { dc, bitmap, old, bits: bits.cast(), width, height })
        }
    }
}

pub struct Overlay {
    window: Window,
    hwnd: HWND,
    surface: Option<Surface>,
    visible: bool,
}

impl Overlay {
    /// A hidden child window of `parent`, ready to be placed and painted.
    pub fn new(el: &ActiveEventLoop, parent: &Window) -> Option<Self> {
        let handle = parent.window_handle().ok()?.as_raw();
        let attrs = Window::default_attributes().with_decorations(false).with_visible(false).with_inner_size(PhysicalSize::new(1, 1)).with_title("SKANPro dock");
        // SAFETY: the parent is the main window, which outlives this one
        // (the app drops the overlay before the window).
        let attrs = unsafe { attrs.with_parent_window(Some(handle)) };
        let window = el.create_window(attrs).ok()?;
        let hwnd = hwnd_of(&window)?;
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | (WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0) as isize);
        }
        Some(Self { window, hwnd, surface: None, visible: false })
    }

    pub fn id(&self) -> WindowId {
        self.window.id()
    }

    /// Where the window stands, in physical pixels of the main window's
    /// client area, and how big it is.
    pub fn place(&mut self, x: i32, y: i32, width: u32, height: u32) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOP), x, y, width as i32, height as i32, SWP_NOACTIVATE);
        }
    }

    pub fn set_visible(&mut self, on: bool) {
        if on == self.visible {
            return;
        }
        self.visible = on;
        if !on {
            // A hidden window keeps no copy of its pixels: the next
            // present makes one again (the system keeps what it shows).
            self.surface = None;
        }
        let flag = if on { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | flag);
        }
    }

    /// Put the window back above the pages (a new page's window lands on
    /// top of it).
    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Show these pixels (premultiplied RGBA, the window's size).
    pub fn present(&mut self, pixels: &Pixmap) {
        let (w, h) = (pixels.width(), pixels.height());
        if self.surface.as_ref().is_none_or(|s| (s.width, s.height) != (w, h)) {
            self.surface = None;
            self.surface = Surface::new(w, h);
        }
        let Some(surface) = &self.surface else { return };
        // SAFETY: the DIB holds exactly w * h * 4 bytes.
        let out = unsafe { std::slice::from_raw_parts_mut(surface.bits, (w * h * 4) as usize) };
        for (d, s) in out.chunks_exact_mut(4).zip(pixels.data().chunks_exact(4)) {
            // Premultiplied RGBA to premultiplied BGRA.
            d[0] = s[2];
            d[1] = s[1];
            d[2] = s[0];
            d[3] = s[3];
        }
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe {
            let screen = GetDC(None);
            let _ = UpdateLayeredWindow(
                self.hwnd,
                Some(screen),
                None,
                Some(&SIZE { cx: w as i32, cy: h as i32 }),
                Some(surface.dc),
                Some(&POINT { x: 0, y: 0 }),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            ReleaseDC(None, screen);
        }
    }
}
