//! Spike: one window, one software-drawn band, one child webview.
use std::num::NonZeroU32;
use std::rc::Rc;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};
use wry::{Rect, WebView, WebViewBuilder};

#[derive(Default)]
struct App {
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    webview: Option<WebView>,
}

impl App {
    fn layout(&self) {
        let (Some(w), Some(wv)) = (&self.window, &self.webview) else { return };
        let size = w.inner_size().to_logical::<f64>(w.scale_factor());
        let _ = wv.set_bounds(Rect {
            position: LogicalPosition::new(0.0, 40.0).into(),
            size: LogicalSize::new(size.width, (size.height - 104.0).max(1.0)).into(),
        });
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Rc::new(
            el.create_window(Window::default_attributes().with_title("SKANPro").with_inner_size(LogicalSize::new(1100.0, 720.0)))
                .expect("window"),
        );
        let context = softbuffer::Context::new(window.clone()).expect("context");
        self.surface = Some(softbuffer::Surface::new(&context, window.clone()).expect("surface"));
        let url = std::env::args().skip(1).filter(|a| a.contains("://")).last().unwrap_or_else(|| "https://example.com".into());
        self.webview = Some(WebViewBuilder::new().with_url(url).build_as_child(&window).expect("webview"));
        self.window = Some(window);
        self.layout();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(_) => {
                self.layout();
                if let Some(w) = &self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                let (Some(w), Some(s)) = (&self.window, &mut self.surface) else { return };
                let size = w.inner_size();
                let (Some(nw), Some(nh)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height)) else { return };
                s.resize(nw, nh).expect("resize");
                let mut buf = s.buffer_mut().expect("buffer");
                buf.fill(0x00F3_F1EC);
                buf.present().expect("present");
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        #[cfg(target_os = "linux")]
        {
            while gtk::events_pending() {
                gtk::main_iteration_do(false);
            }
            el.set_control_flow(ControlFlow::wait_duration(std::time::Duration::from_millis(8)));
        }
        #[cfg(not(target_os = "linux"))]
        el.set_control_flow(ControlFlow::Wait);
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    gtk::init().expect("gtk");
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = App::default();
    event_loop.run_app(&mut app).expect("run");
}
