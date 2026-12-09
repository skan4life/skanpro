//! Puts the shell's pixels on the window.
//!
//! v1 uses softbuffer: opaque pixels, no GPU context (a GPU surface would
//! cost tens of megabytes just to exist). Only the two bands the shell owns
//! are ever copied; the middle of the window belongs to the webview.
//!
//! Where the dock floats in a window of its own (Windows), the surface is
//! only the top band: a surface the size of the window would keep a picture
//! of the middle that nobody sees (8 MB for a full-HD window), and the
//! system paints the middle in one colour until a page covers it.

use skanpro_ui::{Pixmap, Shell};
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::window::Window;

pub struct Presenter {
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    window: Rc<Window>,
    /// The surface's size: the window's, or the top band's.
    size: (u32, u32),
}

fn blit(buf: &mut [u32], width: usize, y0: usize, rows: usize, src: &Pixmap) {
    let sw = src.width() as usize;
    let cols = sw.min(width);
    let data = src.data();
    for row in 0..rows.min(src.height() as usize) {
        let dst = &mut buf[(y0 + row) * width..(y0 + row) * width + cols];
        let line = &data[row * sw * 4..(row * sw + cols) * 4];
        for (d, px) in dst.iter_mut().zip(line.chunks_exact(4)) {
            // The bands are opaque, so premultiplied RGBA is plain RGB.
            *d = (px[0] as u32) << 16 | (px[1] as u32) << 8 | px[2] as u32;
        }
    }
}

impl Presenter {
    pub fn new(window: Rc<Window>) -> Result<Self, softbuffer::SoftBufferError> {
        let context = softbuffer::Context::new(window.clone())?;
        let surface = softbuffer::Surface::new(&context, window.clone())?;
        Ok(Self { surface, window, size: (0, 0) })
    }

    /// Copy the repainted bands to the window. `fill` (0x00RRGGBB) is what
    /// shows between the bands until a webview covers it.
    pub fn present(&mut self, shell: &Shell, repainted: (bool, bool), fill: u32, force: bool) {
        let size = self.window.inner_size();
        let (w, h) = (size.width as usize, size.height as usize);
        let top_h = if shell.top_height() > 0.0 { (shell.top_pixels().height() as usize).min(h) } else { 0 };
        // A dock that floats has a window of its own, and the surface is
        // then the top band alone (at least a row: a surface is never
        // empty).
        let bands_only = shell.dock_floats();
        let surface_h = if bands_only { (top_h as u32).max(1) } else { size.height };
        let (Some(nw), Some(nh)) = (NonZeroU32::new(size.width), NonZeroU32::new(surface_h.min(size.height))) else { return };
        let resized = (size.width, nh.get()) != self.size;
        if resized {
            if self.surface.resize(nw, nh).is_err() {
                return;
            }
            self.size = (size.width, nh.get());
        }
        let Ok(mut buf) = self.surface.buffer_mut() else { return };
        // age 1 means "this buffer still holds the previous frame".
        let full = force || resized || buf.age() != 1;
        if !full && !repainted.0 && !repainted.1 {
            return;
        }
        let dock_h = if shell.dock_height() > 0.0 && !shell.dock_floats() { (shell.dock_pixels().height() as usize).min(h - top_h) } else { 0 };
        if full && !bands_only {
            buf[top_h * w..(h - dock_h) * w].fill(fill);
        }
        let mut damage = Vec::with_capacity(2);
        let mut band = |y: usize, rows: usize| {
            if let Some(rh) = NonZeroU32::new(rows as u32) {
                damage.push(softbuffer::Rect { x: 0, y: y as u32, width: nw, height: rh });
            }
        };
        if full || repainted.0 {
            blit(&mut buf, w, 0, top_h, shell.top_pixels());
            band(0, top_h);
        }
        if full || repainted.1 {
            blit(&mut buf, w, h - dock_h, dock_h, shell.dock_pixels());
            band(h - dock_h, dock_h);
        }
        let _ = if full { buf.present() } else { buf.present_with_damage(&damage) };
        if full && bands_only {
            crate::platform::fill_below(&self.window, top_h as u32, fill);
        }
    }
}
