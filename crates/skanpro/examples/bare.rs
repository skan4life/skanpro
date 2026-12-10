//! The engine (WebView2) in a window, with nothing of SKANPro's: no shell,
//! no Shield, no script of ours. Only for measuring
//! (`tools/ci/measure-youtube.ps1`): what the engine itself takes for a
//! page, beside what SKANPro takes for the same page. Some of what SKANPro
//! gives the engine can be added one part at a time, to see what each part
//! costs:
//!
//! ```text
//! bare --data-dir <folder> --size <width>x<height> --port <n>
//!      [--extensions] [--script <file>] [--filter | --filter-pages] <address>
//! ```
//!
//! - `--extensions`: the engine runs extensions (SKANPro's environment,
//!   D-079), with none added.
//! - `--script`: a script at the start of every document, as SKANPro's page
//!   script is given (`assets/scripts/page.js`).
//! - `--filter`: the engine asks the program about every request, as it
//!   asks SKANPro for Shield; the answer here is always "go on".
//! - `--filter-pages`: the same for the requests of the page and its frames
//!   only, not its workers' (`tools/ci/measure-load.ps1`).
//!
//! The engine gets the switches SKANPro gives it (`BROWSER_ARGS` in
//! `platform/windows/mod.rs`) but the back/forward cache (D-201), which
//! stays as the engine has it (off) so that `bare` is the engine as it
//! comes; `measure-load.ps1`'s `bare+x` adds it. And a port to be measured
//! through.

#[cfg(windows)]
fn main() {
    if let Err(e) = windows_only::main() {
        eprintln!("bare: {e}");
        std::process::exit(2);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("bare: Windows only (it measures WebView2)");
}

#[cfg(windows)]
mod windows_only {
    use std::path::PathBuf;

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_22, COREWEBVIEW2_WEB_RESOURCE_CONTEXT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
        COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT,
    };
    use webview2_com::{take_pwstr, WebResourceRequestedEventHandler};
    use windows::core::{Interface, HSTRING, PWSTR};
    use winit::application::ApplicationHandler;
    use winit::dpi::PhysicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::window::{Window, WindowId};
    use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

    struct Options {
        size: (u32, u32),
        port: u16,
        extensions: bool,
        script: Option<String>,
        filter: bool,
        /// The workers' requests too, or the page's alone.
        workers: bool,
        address: String,
    }

    fn options() -> Result<(Options, PathBuf), String> {
        let mut args = std::env::args().skip(1);
        let (mut data, mut size, mut port) = (None, (1000, 640), 0u16);
        let (mut extensions, mut script, mut filter, mut address) = (false, None, false, None);
        let mut workers = true;
        while let Some(arg) = args.next() {
            let mut value = |what: &str| args.next().ok_or(format!("{arg} needs {what}"));
            match arg.as_str() {
                "--data-dir" => data = Some(PathBuf::from(value("a folder")?)),
                "--size" => {
                    let text = value("WIDTHxHEIGHT")?;
                    let (w, h) = text.split_once('x').ok_or("--size needs WIDTHxHEIGHT")?;
                    size = (w.parse().map_err(|_| "--size: width")?, h.parse().map_err(|_| "--size: height")?);
                }
                "--port" => port = value("a number")?.parse().map_err(|_| "--port needs a number")?,
                "--extensions" => extensions = true,
                "--script" => {
                    let file = value("a file")?;
                    script = Some(std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?);
                }
                "--filter" => filter = true,
                "--filter-pages" => {
                    filter = true;
                    workers = false;
                }
                _ if arg.starts_with("--") => return Err(format!("unknown switch {arg}")),
                _ => address = Some(arg),
            }
        }
        let data = data.ok_or("--data-dir is needed")?;
        let address = address.ok_or("an address is needed")?;
        Ok((Options { size, port, extensions, script, filter, workers, address }, data))
    }

    struct Bare {
        options: Options,
        context: WebContext,
        window: Option<Window>,
        view: Option<WebView>,
        failed: Option<String>,
    }

    impl ApplicationHandler for Bare {
        fn resumed(&mut self, el: &ActiveEventLoop) {
            if self.window.is_some() {
                return;
            }
            match self.open(el) {
                Ok((window, view)) => {
                    self.window = Some(window);
                    self.view = Some(view);
                }
                Err(e) => {
                    self.failed = Some(e);
                    el.exit();
                }
            }
        }

        fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
            if let WindowEvent::CloseRequested = event {
                self.view = None;
                el.exit();
            }
        }
    }

    impl Bare {
        fn open(&mut self, el: &ActiveEventLoop) -> Result<(Window, WebView), String> {
            let (width, height) = self.options.size;
            let attrs = Window::default_attributes().with_title("bare").with_inner_size(PhysicalSize::new(width, height));
            let window = el.create_window(attrs).map_err(|e| e.to_string())?;
            let mut arguments = String::from("--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection");
            if self.options.port != 0 {
                arguments.push_str(&format!(" --remote-debugging-port={}", self.options.port));
            }
            let mut builder = WebViewBuilder::new_with_web_context(&mut self.context)
                .with_autoplay(false)
                .with_additional_browser_args(&arguments)
                .with_browser_extensions_enabled(self.options.extensions)
                .with_url(&self.options.address);
            if let Some(script) = &self.options.script {
                builder = builder.with_initialization_script(script);
            }
            let view = builder.build(&window).map_err(|e| e.to_string())?;
            if self.options.filter {
                // SAFETY: plain calls on the view's own engine, on its thread.
                unsafe { listen(&view, self.options.workers) }.map_err(|e| format!("the filter: {e}"))?;
            }
            Ok((window, view))
        }
    }

    /// Every request goes past the program, as it goes past Shield, which
    /// reads its address and kind (`guard` in platform/windows/mod.rs).
    unsafe fn listen(view: &WebView, workers: bool) -> windows::core::Result<()> {
        unsafe {
            let core = view.controller().CoreWebView2()?;
            let everything = HSTRING::from("*");
            let kinds = if workers { COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL } else { COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_DOCUMENT };
            match core.cast::<ICoreWebView2_22>() {
                Ok(core) => core.AddWebResourceRequestedFilterWithRequestSourceKinds(&everything, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, kinds)?,
                Err(_) => core.AddWebResourceRequestedFilter(&everything, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?,
            }
            let mut token = 0i64;
            core.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(|_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut uri = PWSTR::null();
                    args.Request()?.Uri(&mut uri)?;
                    let _ = take_pwstr(uri);
                    let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                    args.ResourceContext(&mut context)?;
                    Ok(())
                })),
                &mut token,
            )
        }
    }

    pub fn main() -> Result<(), String> {
        let (options, data) = options()?;
        let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
        let mut bare = Bare { options, context: WebContext::new(Some(data)), window: None, view: None, failed: None };
        event_loop.run_app(&mut bare).map_err(|e| e.to_string())?;
        bare.failed.map_or(Ok(()), Err)
    }
}
