//! One native webview per tab, all children of the main window.
//!
//! Engine callbacks never touch application state directly: they post a
//! `UserEvent` and the event loop handles it on its next turn. The few
//! decisions that must be answered on the spot (may this navigation go
//! ahead?) read a small per-tab `Shared` cell.

use crate::pages;
use crate::UserEvent;
use skanpro_core::{omnibox, TabId};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event_loop::EventLoopProxy;
use winit::window::Window;
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

#[derive(Debug)]
pub enum WebEvent {
    Title(String),
    LoadStarted(String),
    LoadFinished(String),
    /// The page asked for a new window (`window.open`, `target=_blank`).
    NewWindow(String),
    /// A message from page script. `source` is the URL it came from.
    Ipc { source: String, body: String },
}

/// How long after the browser's own Back or Forward a tab may land on one
/// of the browser's pages.
const HISTORY_GRACE: Duration = Duration::from_millis(1500);

#[derive(Default)]
struct Shared {
    /// The internal page the browser itself asked this tab to load.
    expected: RefCell<Option<String>>,
    /// When the browser last moved this tab through its history.
    history_move: Cell<Option<Instant>>,
    /// The page currently shown is an internal page.
    on_internal: Cell<bool>,
}

impl Shared {
    fn expect(&self, url: &str) {
        *self.expected.borrow_mut() = omnibox::internal_page(url).map(str::to_string);
    }

    /// Web pages must not send a tab to the browser's own pages: only the
    /// browser, or an internal page, may. The engines also ask about frames
    /// inside the page, so the permission is tied to the page that was asked
    /// for, not to "the next navigation".
    fn may_navigate(&self, url: &str) -> bool {
        let Some(page) = omnibox::internal_page(url) else { return true };
        if self.on_internal.get() {
            return true;
        }
        if self.expected.borrow_mut().take_if(|expected| expected.as_str() == page).is_some() {
            return true;
        }
        self.history_move.get().is_some_and(|at| at.elapsed() < HISTORY_GRACE)
    }
}

struct View {
    webview: WebView,
    shared: Rc<Shared>,
}

/// Runs in every top-level page before its own scripts. Reports what the
/// engine does not tell us natively. Everything it sends is treated as
/// untrusted by the receiver.
const PAGE_SCRIPT: &str = r#"(function () {
  'use strict';
  if (window.top !== window) return;
  var post = function (o) { try { window.ipc.postMessage(JSON.stringify(o)); } catch (e) {} };
  addEventListener('pointerdown', function () { post({ t: 'focus' }); }, true);
  var last = location.href;
  var moved = function () { if (location.href !== last) { last = location.href; post({ t: 'url', href: last }); } };
  ['pushState', 'replaceState'].forEach(function (name) {
    var original = history[name];
    history[name] = function () { var r = original.apply(this, arguments); moved(); return r; };
  });
  addEventListener('popstate', moved);
  addEventListener('hashchange', moved);
  var icon = function () {
    var el = document.querySelector('link[rel~="icon"]') || document.querySelector('link[rel="apple-touch-icon"]');
    post({ t: 'icon', href: el && el.href ? el.href : location.origin + '/favicon.ico' });
  };
  addEventListener('DOMContentLoaded', icon);
  addEventListener('load', icon);
})();"#;

/// WebKitGTK gives the application no hook for key presses that happen
/// inside a page, so on Linux (a development platform only) the page reports
/// shortcut-like presses itself. The shipping platforms use the engine's
/// native accelerator hook instead, which a page cannot fake.
#[cfg(target_os = "linux")]
const KEY_SCRIPT: &str = r#"(function () {
  if (window.top !== window) return;
  addEventListener('keydown', function (e) {
    if (!(e.ctrlKey || e.altKey || e.metaKey || /^F\d+$/.test(e.key))) return;
    try { window.ipc.postMessage(JSON.stringify({ t: 'key', code: e.code, ctrl: e.ctrlKey, shift: e.shiftKey, alt: e.altKey })); } catch (err) {}
  }, true);
})();"#;

pub struct TabHost {
    window: Rc<Window>,
    proxy: EventLoopProxy<UserEvent>,
    context: WebContext,
    views: HashMap<TabId, View>,
    visible: Option<TabId>,
    /// Logical pixels kept free above and below the page for the shell.
    insets: (f32, f32),
    engine: crate::platform::Engine,
}

impl TabHost {
    pub fn new(window: Rc<Window>, proxy: EventLoopProxy<UserEvent>, profile: PathBuf) -> Self {
        Self {
            window,
            proxy,
            context: WebContext::new(Some(profile)),
            views: HashMap::new(),
            visible: None,
            insets: (0.0, 0.0),
            engine: crate::platform::Engine::default(),
        }
    }

    fn bounds(&self) -> Rect {
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        let (top, bottom) = (self.insets.0 as f64, self.insets.1 as f64);
        Rect {
            position: LogicalPosition::new(0.0, top).into(),
            size: LogicalSize::new(size.width.max(1.0), (size.height - top - bottom).max(1.0)).into(),
        }
    }

    /// Tell the host how much room the shell takes; the visible page fills the rest.
    pub fn set_insets(&mut self, top: f32, bottom: f32) {
        self.insets = (top, bottom);
        if let Some(view) = self.visible.and_then(|id| self.views.get(&id)) {
            let _ = view.webview.set_bounds(self.bounds());
        }
    }

    pub fn has(&self, id: TabId) -> bool {
        self.views.contains_key(&id)
    }

    /// Create the webview for a tab, hidden, and start loading `url`.
    /// `background` is what shows until the page paints (see
    /// `set_background`).
    pub fn create(&mut self, id: TabId, url: &str, background: (u8, u8, u8)) -> wry::Result<()> {
        let shared = Rc::new(Shared::default());
        shared.expect(url);
        let bounds = self.bounds();
        let send = {
            let proxy = self.proxy.clone();
            move |event: WebEvent| {
                let _ = proxy.send_event(UserEvent::Web(id, event));
            }
        };
        let (on_title, on_load, on_new, on_ipc) = (send.clone(), send.clone(), send.clone(), send);
        let (nav_shared, load_shared) = (shared.clone(), shared.clone());

        // WebKitGTK registers a scheme once for the whole context; the
        // other engines need it on every view.
        let scheme_known = self.context.is_custom_protocol_registered("skanpro");
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_url(url)
            .with_bounds(bounds)
            .with_visible(false)
            .with_focused(false)
            // wry's default lets any page start sound on its own. Keep the
            // engine's normal policy (sound needs a user gesture).
            .with_autoplay(false)
            .with_devtools(true)
            .with_hotkeys_zoom(true)
            .with_initialization_script(PAGE_SCRIPT)
            .with_ipc_handler(move |request| {
                let source = request.uri().to_string();
                on_ipc(WebEvent::Ipc { source, body: request.into_body() });
            })
            .with_document_title_changed_handler(move |title| on_title(WebEvent::Title(title)))
            .with_on_page_load_handler(move |event, url| {
                load_shared.on_internal.set(omnibox::is_internal(&url));
                on_load(match event {
                    PageLoadEvent::Started => WebEvent::LoadStarted(url),
                    PageLoadEvent::Finished => WebEvent::LoadFinished(url),
                });
            })
            .with_navigation_handler(move |url| nav_shared.may_navigate(&url))
            .with_new_window_req_handler(move |url, _features| {
                on_new(WebEvent::NewWindow(url));
                NewWindowResponse::Deny
            });
        let builder = if scheme_known {
            builder
        } else {
            builder.with_custom_protocol("skanpro".into(), |_id, request| pages::respond(&request))
        };
        #[cfg(target_os = "linux")]
        let builder = builder.with_initialization_script(KEY_SCRIPT);
        // On macOS wry can only set a background by making the view
        // transparent, which would break pages that rely on the default
        // white, so the default is kept there.
        let builder = if cfg!(target_os = "macos") {
            builder
        } else {
            builder.with_background_color((background.0, background.1, background.2, 255))
        };
        let builder = crate::platform::configure_webview(builder, &self.engine);
        let webview = builder.build_as_child(&*self.window)?;
        crate::platform::webview_created(&webview, &mut self.engine, id, &self.proxy);
        self.views.insert(id, View { webview, shared });
        Ok(())
    }

    pub fn destroy(&mut self, id: TabId) {
        if self.visible == Some(id) {
            self.visible = None;
        }
        self.views.remove(&id);
    }

    /// Show one tab's page and hide the one shown before.
    pub fn show(&mut self, id: TabId) {
        if self.visible == Some(id) {
            return;
        }
        let bounds = self.bounds();
        if let Some(view) = self.views.get(&id) {
            let _ = view.webview.set_bounds(bounds);
            let _ = view.webview.set_visible(true);
        }
        if let Some(old) = self.visible.replace(id).and_then(|old| self.views.get(&old)) {
            let _ = old.webview.set_visible(false);
        }
    }

    pub fn load(&self, id: TabId, url: &str) {
        if let Some(view) = self.views.get(&id) {
            view.shared.expect(url);
            let _ = view.webview.load_url(url);
        }
    }

    /// Give the keyboard to a tab's page.
    pub fn focus(&self, id: TabId) {
        if let Some(view) = self.views.get(&id) {
            let _ = view.webview.focus();
        }
    }

    /// Take the keyboard back for the shell (the address bar).
    pub fn focus_shell(&self) {
        if let Some(view) = self.visible.and_then(|id| self.views.get(&id)) {
            let _ = view.webview.focus_parent();
        }
        self.window.focus_window();
    }

    /// The colour behind a page that paints no background of its own. Web
    /// pages expect white; the browser's own pages use the chrome colour so
    /// a new tab never flashes white in the dark theme.
    pub fn set_background(&self, id: TabId, rgb: (u8, u8, u8)) {
        if cfg!(target_os = "macos") {
            return;
        }
        if let Some(view) = self.views.get(&id) {
            let _ = view.webview.set_background_color((rgb.0, rgb.1, rgb.2, 255));
        }
    }

    /// The address the engine says the tab is showing. Unlike anything a
    /// page reports about itself, this can be trusted.
    pub fn url(&self, id: TabId) -> Option<String> {
        self.views.get(&id).and_then(|v| v.webview.url().ok()).filter(|u| !u.is_empty())
    }

    /// `(can go back, can go forward)`.
    pub fn nav_state(&self, id: TabId) -> (bool, bool) {
        match self.views.get(&id) {
            Some(v) => (v.webview.can_go_back().unwrap_or(false), v.webview.can_go_forward().unwrap_or(false)),
            None => (false, false),
        }
    }

    pub fn back(&self, id: TabId) {
        if let Some(view) = self.views.get(&id) {
            // Going back may land on one of the browser's own pages.
            view.shared.history_move.set(Some(Instant::now()));
            let _ = view.webview.go_back();
        }
    }

    pub fn forward(&self, id: TabId) {
        if let Some(view) = self.views.get(&id) {
            view.shared.history_move.set(Some(Instant::now()));
            let _ = view.webview.go_forward();
        }
    }

    pub fn reload(&self, id: TabId) {
        if let Some(view) = self.views.get(&id) {
            let _ = view.webview.reload();
        }
    }

    pub fn stop(&self, id: TabId) {
        if let Some(view) = self.views.get(&id) {
            crate::platform::stop(&view.webview);
        }
    }

    pub fn devtools(&self, id: TabId) {
        if let Some(view) = self.views.get(&id) {
            if view.webview.is_devtools_open() {
                view.webview.close_devtools();
            } else {
                view.webview.open_devtools();
            }
        }
    }

    pub fn ids(&self) -> Vec<TabId> {
        self.views.keys().copied().collect()
    }

    pub fn eval(&self, id: TabId, js: &str) {
        if let Some(view) = self.views.get(&id) {
            let _ = view.webview.evaluate_script(js);
        }
    }

}
