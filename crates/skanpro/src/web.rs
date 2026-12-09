//! One native webview per tab, all children of the main window.
//!
//! Engine callbacks never touch application state directly: they post a
//! `UserEvent` and the event loop handles it on its next turn. The few
//! decisions that must be answered on the spot (may this navigation go
//! ahead? may this window open?) read a small per-view `Shared` cell.

use crate::download;
use crate::keys::Command;
use crate::pages;
use crate::platform;
use crate::shield::{Runtime, ViewShield};
use crate::trace;
use crate::UserEvent;
use skanpro_core::mini::Ask;
use skanpro_core::{omnibox, TabId};
use skanpro_shield::{host_of, Kind, Verdict};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::dpi::{LogicalPosition, LogicalSize};
use winit::event_loop::EventLoopProxy;
use winit::window::Window;
use wry::{NewWindowFeatures, NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

#[derive(Debug)]
pub enum WebEvent {
    Title(String),
    /// The tab set off for another page, at this address (nothing has
    /// arrived yet). Not every engine says so.
    #[cfg_attr(not(windows), allow(dead_code))]
    Navigating(String),
    /// The page's size changed (D-090). `by_person`: Ctrl was held, so the
    /// person zoomed (the wheel, the keys); otherwise SKANPro did, or the
    /// engine went back to the view's own size on a new page.
    #[cfg_attr(not(windows), allow(dead_code))]
    Zoom { factor: f64, by_person: bool },
    LoadStarted(String),
    LoadFinished(String),
    /// One of the browser's own pages links to another page in a new tab,
    /// or one of its links was clicked for a tab of its own. `behind`: the
    /// click asks for that tab to open behind the page.
    NewWindow { url: String, behind: bool },
    /// A web page opened a window (`window.open`, `target=_blank`, a link
    /// clicked for a tab of its own). Its view exists already (the engines
    /// want it at once, so that the two pages can talk to each other) and
    /// waits under `key` for a tab. `behind`: as above.
    Popup { key: u64, url: String, behind: bool },
    /// A message from page script. `source` is the URL it came from.
    Ipc { source: String, body: String },
    /// The page's answer to what the mini player asked of its video.
    Mini { ask: Ask, answer: skanpro_core::mini::Answer },
    /// A browser shortcut pressed while the page had the keyboard, as told
    /// by the engine (not by the page, which could make it up).
    #[cfg_attr(not(windows), allow(dead_code))]
    Command(Command),
    /// The page went into or out of fullscreen (a video, usually).
    #[cfg_attr(not(windows), allow(dead_code))]
    Fullscreen(bool),
    /// The page started or stopped making sound.
    #[cfg_attr(not(windows), allow(dead_code))]
    Audible(bool),
    /// The page closed itself (`window.close()`), which the engines allow
    /// for windows that scripts opened. Its view is already gone.
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Close,
    /// Shield kept something of this page from loading. How much is with
    /// the view (`TabHost::blocked`).
    #[cfg_attr(not(windows), allow(dead_code))]
    Blocked,
    /// The page's icon, as PNG bytes; empty when it has none.
    #[cfg_attr(not(windows), allow(dead_code))]
    Favicon(Vec<u8>),
    /// Ctrl went down on its own while the page had the keyboard, as told
    /// by the engine: Ctrl+Tab may follow (D-086).
    #[cfg_attr(not(windows), allow(dead_code))]
    Ctrl,
    /// The page (or a frame in it) fetched a video's playlist, manifest
    /// or file (D-120): where the engine tells of every request.
    #[cfg_attr(not(windows), allow(dead_code))]
    Media { url: String, seen: skanpro_media::Seen },
    /// The page was right-clicked: the engine waits while SKANPro shows its
    /// own menu (D-089), until `TabHost::finish_menu`.
    #[cfg_attr(not(windows), allow(dead_code))]
    Menu(Box<crate::menus::PageMenu>),
    /// The server answered the page with 400 or 431, which may mean that
    /// the cookies sent with it grew too big (D-145). `url` is the page's;
    /// `said`: the answer itself speaks of headers or cookies.
    #[cfg_attr(not(windows), allow(dead_code))]
    Refused { url: String, status: u16, said: bool },
}

/// What happens in an extension's window (D-079).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum PopupEvent {
    /// How big its page wants to be, in logical pixels.
    Size(f64, f64),
    /// Its page has loaded.
    Loaded,
    /// Its page closed itself, or Escape was pressed.
    Close,
    /// It lost the keyboard (it closes, as in Chrome).
    Blur,
    /// It wants this address in a tab of its own.
    Open(String),
}

/// An extension's window: its page, from the extension's own files, over
/// the page in front, under the extensions button. The app keeps it while
/// it is open; dropping it closes it.
pub struct Popup {
    webview: WebView,
}

impl Popup {
    pub fn set_bounds(&self, at: Rect) {
        let _ = self.webview.set_bounds(at);
    }

    /// Ask its page how big it wants to be, in case it cannot say so
    /// itself; the answer comes as `PopupEvent::Size`.
    pub fn measure(&self, proxy: &EventLoopProxy<UserEvent>, number: u64) {
        let proxy = proxy.clone();
        let _ = self.webview.evaluate_script_with_callback(MEASURE, move |said| {
            if let Some((w, h)) = popup_size(&said) {
                let _ = proxy.send_event(UserEvent::Popup(number, PopupEvent::Size(w, h)));
            }
        });
    }

    /// It is made hidden, and shown once it knows its size: then it gets
    /// the keyboard (its page is what the person works with now).
    pub fn show(&self) {
        let _ = self.webview.set_visible(true);
        let _ = self.webview.focus();
    }
}

/// Runs in an extension's window before its own scripts (`popup.js`).
const POPUP_SCRIPT: &str = include_str!("../../../assets/scripts/popup.js");

/// The size an extension's page wants, measured from outside as the
/// window's own script does (for a page where that script cannot run).
const MEASURE: &str = "(function(){var h=document.documentElement,b=document.body;if(!h||!b)return null;var s=h.style,w0=s.getPropertyValue('width'),p=s.getPropertyPriority('width');s.setProperty('width','max-content','important');var r=h.getBoundingClientRect(),w=Math.ceil(r.width),hh=Math.ceil(Math.max(r.height,b.scrollHeight));if(w0)s.setProperty('width',w0,p);else s.removeProperty('width');return [w,hh];})()";

/// An extension's window is at most this big, and at least `POPUP_MIN`
/// each way, as in Chrome.
pub const POPUP_MAX: (f64, f64) = (800.0, 600.0);
pub const POPUP_MIN: f64 = 25.0;

/// The size an extension's page asked for, from its script's answer
/// (`[w, h]`), held within the bounds.
fn popup_size(said: &str) -> Option<(f64, f64)> {
    let size: Vec<f64> = serde_json::from_str(said).ok()?;
    match size[..] {
        [w, h] if w.is_finite() && h.is_finite() => Some((w.clamp(POPUP_MIN, POPUP_MAX.0), h.clamp(POPUP_MIN, POPUP_MAX.1))),
        _ => None,
    }
}

/// What an extension's window said through its script: only the two
/// things it may say, read as untrusted.
fn popup_message(body: &str) -> Option<PopupEvent> {
    if body.len() > 512 {
        return None;
    }
    let message: serde_json::Value = serde_json::from_str(body).ok()?;
    match message.get("kind")?.as_str()? {
        "popup.size" => {
            let size = serde_json::json!([message.get("w")?.as_f64()?, message.get("h")?.as_f64()?]);
            popup_size(&size.to_string()).map(|(w, h)| PopupEvent::Size(w, h))
        }
        "popup.close" => Some(PopupEvent::Close),
        _ => None,
    }
}

/// Sends an event to the tab a view belongs to.
pub type Send = Rc<dyn Fn(WebEvent)>;

/// May this address be asked for? By the page in the view, or, when a third
/// value is given, by a worker of the site at that address (workers belong
/// to no view).
pub type Judge = Box<dyn Fn(&str, Kind, Option<&str>) -> Verdict>;

/// Told of the frames inside a view's page, where the engine says so:
/// `starting`, that one is setting off for an address; `loaded`, that the
/// document at an address is there in one, and the answer is script to run
/// in that frame, if any.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct FrameHook {
    pub starting: Box<dyn Fn(&str)>,
    pub loaded: Box<FrameScript>,
}

/// Given a frame's address, the script to run in it, if any.
pub type FrameScript = dyn Fn(&str) -> Option<String>;

/// Told of a service worker that hung while starting and was stopped for
/// it: the address of its script, and for how long it had been starting.
pub type WorkerHook = Box<dyn Fn(&str, Duration)>;

/// How long after the browser's own Back or Forward a tab may land on one
/// of the browser's pages.
const HISTORY_GRACE: Duration = Duration::from_millis(1500);

#[derive(Default)]
struct Shared {
    /// The tab this view belongs to. A window opened by a page has none
    /// until the app adopts it; what it reports until then is dropped.
    tab: Cell<Option<TabId>>,
    /// The internal page the browser itself asked this view to load.
    expected: RefCell<Option<String>>,
    /// When the browser last moved this view through its history.
    history_move: Cell<Option<Instant>>,
    /// The page currently shown is an internal page.
    on_internal: Cell<bool>,
    /// What Shield has registered and counted for this view.
    shield: ViewShield<platform::ScriptId>,
    /// The video addresses told of since the page came (D-120), so that
    /// each is told once; YouTube's once in all.
    media: RefCell<Vec<String>>,
    platform: Rc<platform::ViewState>,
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
        let page = match omnibox::internal_page(url) {
            None => return true,
            // The new tab page has nothing on it that a stray click could
            // change, and going back to it has to work however the user
            // goes back (the engine's own Back does not ask us first).
            Some("newtab") | Some("") => return true,
            Some(page) => page,
        };
        if self.on_internal.get() {
            return true;
        }
        if self.expected.borrow_mut().take_if(|expected| expected.as_str() == page).is_some() {
            return true;
        }
        self.history_move.get().is_some_and(|at| at.elapsed() < HISTORY_GRACE)
    }

    /// The view, or a frame in its page, is setting off for `url`: Shield
    /// sees to it that the site's script is registered before the document
    /// arrives. `top`: the tab itself or a frame, where the engine says.
    fn heading_for(&self, shield: &Runtime, url: &str, top: Option<bool>) {
        // TODO(macOS pass): scripts per site through WKUserContentController.
        if cfg!(target_os = "macos") {
            return;
        }
        let add = |site: &str, source: &str| {
            let id = platform::add_script(&self.platform, site, source);
            if trace::on() {
                // Which site, how much script, and did the engine take it.
                trace::note(&format!("shield-script\t{}\t{site}\t{}\t{}", if top == Some(false) { "frame" } else { "tab" }, source.len(), id.is_some()));
            }
            id
        };
        shield.navigating(&self.shield, url, top, &add, &|id| platform::remove_script(&self.platform, id));
    }

    /// A video's address went by (D-120): told to the app once per page.
    /// Never one of the browser's own pages'.
    fn saw_media(&self, url: &str, seen: skanpro_media::Seen, send: &Send) {
        if self.on_internal.get() || url.len() > 4096 {
            return;
        }
        let key = if seen == skanpro_media::Seen::YouTube { "youtube" } else { url };
        let mut told = self.media.borrow_mut();
        if told.iter().any(|t| t == key) {
            return;
        }
        if told.len() >= 64 {
            told.remove(0);
        }
        told.push(key.to_string());
        drop(told);
        send(WebEvent::Media { url: url.to_string(), seen });
    }

    /// Take back the scripts Shield registered under settings or lists
    /// that are no longer the current ones.
    fn sweep(&self, shield: &Runtime) {
        shield.sweep(&self.shield, &|id| platform::remove_script(&self.platform, id));
    }
}

struct View {
    /// Shared with journeys that wait for Shield's scripts (`View::load`).
    webview: Rc<WebView>,
    shared: Rc<Shared>,
    /// A window that a page opened: what will judge its requests once the
    /// engine has taken the window (`TabHost::adopt`).
    judge: Option<Judge>,
}

/// Is it the tab itself that moves when the engine asks about a journey?
/// Only WebView2 asks for the tab alone; the others ask for frames too and
/// do not say which it is.
const TOP: Option<bool> = if cfg!(windows) { Some(true) } else { None };

impl View {
    /// A journey that the browser itself starts, to the page at `url`. For
    /// a web page the site's script is handed to the engine first, and
    /// `go` is called when the engine has it: a script runs in the
    /// documents that start after that. `what` names the journey in the
    /// trace.
    fn set_off(&self, shield: &Runtime, url: &str, what: &'static str, go: impl FnOnce(&WebView) + 'static) {
        let site = if omnibox::is_web(url) { host_of(url) } else { None };
        let Some(site) = site else { return go(&self.webview) };
        self.shared.heading_for(shield, url, TOP);
        let webview = Rc::downgrade(&self.webview);
        platform::when_script_ready(
            &self.shared.platform,
            &site,
            what,
            Box::new(move || {
                if let Some(webview) = webview.upgrade() {
                    go(&webview);
                }
            }),
        );
    }

    /// Send the view to `url`.
    fn load(&self, shield: &Runtime, url: &str) {
        self.shared.expect(url);
        let to = url.to_string();
        self.set_off(shield, url, "tab", move |webview| {
            let _ = webview.load_url(&to);
        });
    }

    /// Send the view to `url` with a form the browser itself posts there.
    fn post(&self, shield: &Runtime, url: &str, post: Post) {
        self.shared.expect(url);
        let to = url.to_string();
        self.set_off(shield, url, "tab", move |webview| {
            if let Err(e) = platform::navigate_post(webview, &to, &post) {
                trace::note(&format!("post-failed\t{e}"));
            }
        });
    }

    /// Load the view's page again. The view may no longer hold the site's
    /// script (Shield was paused there until now, or its lists changed
    /// since the page came), and a script handed over once the page is on
    /// its way comes too late for the page's start.
    fn reload(&self, shield: &Runtime) {
        let url = self.webview.url().unwrap_or_default();
        self.set_off(shield, &url, "reload", |webview| {
            let _ = webview.reload();
        });
    }
}

/// Runs in every top-level page before its own scripts. Reports what the
/// engine does not tell us natively. Everything it sends is treated as
/// untrusted by the receiver.
const PAGE_SCRIPT: &str = include_str!("../../../assets/scripts/page.js");

/// Saved passwords in a page (D-110): where the sign-in field is, when a
/// sign-in is sent, and the filling in of the account the person picks in
/// the browser's own list. Top-level web pages only.
const KEYS_SCRIPT: &str = include_str!("../../../assets/scripts/keys.js");

/// The page script with the words of its own buttons put in (it has no
/// other way to the person's language). `labels` is a JSON object.
pub fn page_script(labels: &serde_json::Value) -> String {
    let mut script = PAGE_SCRIPT.replace("/*LABELS*/null", &labels.to_string());
    script.push('\n');
    script.push_str(KEYS_SCRIPT);
    script
}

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

/// A form the browser itself sends, as a tab's first page (D-091): what
/// it holds and how it is written. (Only WebView2 posts it: SKANPro's own
/// page menus, which send one, are Windows'.)
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Post {
    /// The `Content-Type` header, with the boundary of a multipart form.
    pub content_type: String,
    pub body: Vec<u8>,
}

/// How a view starts life.
enum Start<'a> {
    /// A tab of ours: load this address, or post this form to it. The
    /// colour shows until it paints; the page comes at this size (D-090).
    Address { url: &'a str, background: (u8, u8, u8), zoom: f64, post: Option<Post> },
    /// A window a page asked for: the engine fills it.
    Popup(&'a NewWindowFeatures),
}

/// Windows opened by pages that the app has not picked up yet. More than
/// this many at once is a page misbehaving.
const MAX_PARKED: usize = 8;

/// Everything it takes to make a view. Shared with the engine callbacks,
/// because a page that opens a window needs its view made on the spot.
struct Maker {
    window: Rc<Window>,
    proxy: EventLoopProxy<UserEvent>,
    context: RefCell<WebContext>,
    engine: platform::Engine,
    shield: Rc<Runtime>,
    /// Views made for `window.open`, waiting for a tab.
    parked: RefCell<Vec<(u64, View)>>,
    next_key: Cell<u64>,
    /// `page_script`, filled in.
    page_script: String,
    incognito: bool,
}

impl Maker {
    fn make(self: &Rc<Self>, tab: Option<TabId>, start: Start, bounds: Rect) -> Result<View, String> {
        let shared = Rc::new(Shared { tab: Cell::new(tab), ..Shared::default() });
        let send: Send = {
            let (proxy, shared) = (self.proxy.clone(), shared.clone());
            Rc::new(move |event| {
                if let Some(id) = shared.tab.get() {
                    let _ = proxy.send_event(UserEvent::Web(id, event));
                }
            })
        };
        let (on_title, on_load, on_ipc) = (send.clone(), send.clone(), send.clone());
        let (nav_shared, load_shared) = (shared.clone(), shared.clone());
        let nav_shield = self.shield.clone();

        // The context is busy only if a page opens a window while another
        // view is being made; that window is then refused.
        let mut context = self.context.try_borrow_mut().map_err(|_| "another view is being made".to_string())?;
        // WebKitGTK registers a scheme once for the whole context; the
        // other engines need it on every view.
        let scheme_known = context.is_custom_protocol_registered("skanpro");
        let builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_bounds(bounds)
            .with_visible(false)
            .with_focused(false)
            // wry's default lets any page start sound on its own. Keep the
            // engine's normal policy (sound needs a user gesture); the
            // sites that are let are named to the engine (`SOUND_SITES`).
            .with_autoplay(false)
            .with_devtools(true)
            .with_hotkeys_zoom(true)
            .with_incognito(self.incognito)
            .with_initialization_script(&self.page_script)
            .with_ipc_handler(move |request| {
                let source = request.uri().to_string();
                on_ipc(WebEvent::Ipc { source, body: request.into_body() });
            })
            .with_document_title_changed_handler(move |title| on_title(WebEvent::Title(title)))
            .with_on_page_load_handler(move |event, url| {
                load_shared.on_internal.set(omnibox::is_internal(&url));
                on_load(match event {
                    PageLoadEvent::Started => {
                        load_shared.shield.committed(&url);
                        load_shared.media.borrow_mut().clear();
                        WebEvent::LoadStarted(url)
                    }
                    PageLoadEvent::Finished => WebEvent::LoadFinished(url),
                });
            })
            .with_navigation_handler(move |url| {
                let allowed = nav_shared.may_navigate(&url);
                if allowed {
                    nav_shared.heading_for(&nav_shield, &url, TOP);
                }
                allowed
            })
            .with_new_window_req_handler({
                let (maker, opener, send) = (Rc::downgrade(self), shared.clone(), send.clone());
                move |url, features| {
                    let asked = opener.platform.asked();
                    // No click behind it: an advertisement, not a link.
                    if !asked.by_user {
                        return NewWindowResponse::Deny;
                    }
                    if opener.on_internal.get() {
                        // Our own pages need no tie between the two tabs.
                        send(WebEvent::NewWindow { url, behind: asked.behind });
                        return NewWindowResponse::Deny;
                    }
                    match maker.upgrade() {
                        Some(maker) => maker.popup(&opener, &send, url, &features, asked.behind),
                        None => NewWindowResponse::Deny,
                    }
                }
            });
        // On Windows the engine itself knows the scheme and the platform
        // answers it (D-080); wry would serve it at an https address.
        let builder = if scheme_known || cfg!(windows) {
            builder
        } else {
            builder.with_custom_protocol("skanpro".into(), |_id, request| pages::respond(&request))
        };
        #[cfg(target_os = "linux")]
        let builder = builder.with_initialization_script(KEY_SCRIPT);
        let builder = match start {
            Start::Address { url, background, .. } => {
                // A web page is sent for once the view is there
                // (`View::load`); the browser's own pages need no script.
                let builder = if omnibox::is_web(url) {
                    builder
                } else {
                    shared.expect(url);
                    builder.with_url(url)
                };
                // On macOS wry can only set a background by making the view
                // transparent, which would break pages that rely on the
                // default white, so the default is kept there.
                if cfg!(target_os = "macos") {
                    builder
                } else {
                    builder.with_background_color((background.0, background.1, background.2, 255))
                }
            }
            Start::Popup(_) => builder,
        };
        let popup = match start {
            Start::Popup(features) => Some(features),
            Start::Address { .. } => None,
        };
        let builder = platform::configure_webview(builder, &self.engine, popup);
        let webview = Rc::new(builder.build_as_child(&*self.window).map_err(|e| e.to_string())?);
        drop(context);
        let judge: Judge = Box::new({
            let (shield, shared, send) = (self.shield.clone(), shared.clone(), send.clone());
            move |url, kind, worker_of| {
                if let Some(site) = worker_of {
                    return shield.worker_request(url, site, kind);
                }
                let verdict = shield.request(&shared.shield, url, kind);
                if verdict != Verdict::Allow {
                    // For whoever reads up afterwards why a page went wrong.
                    if trace::on() {
                        trace::note(&format!("kept-out\t{}\t{url}", if verdict == Verdict::Block { "blocked" } else { "replaced" }));
                    }
                    if shared.shield.tell() {
                        send(WebEvent::Blocked);
                    }
                } else if let Some(seen) = skanpro_media::classify(url, kind == Kind::Media) {
                    shared.saw_media(url, seen, &send);
                }
                verdict
            }
        });
        let on_frame = FrameHook {
            starting: Box::new({
                let (shield, shared) = (self.shield.clone(), shared.clone());
                move |url| shared.heading_for(&shield, url, Some(false))
            }),
            // A cookie box in a frame of its own (D-148).
            loaded: Box::new({
                let (shield, shared) = (self.shield.clone(), shared.clone());
                move |url| {
                    let script = shield.frame_consent(&shared.shield, url)?;
                    if trace::on() {
                        trace::note(&format!("consent-frame\t{}\t{}", host_of(url).unwrap_or_default(), script.len()));
                    }
                    Some(script)
                }
            }),
        };
        platform::webview_created(&webview, &self.engine, &send, &shared.platform, on_frame);
        let mut view = View { webview, shared, judge: None };
        match start {
            Start::Address { url, zoom, post, .. } => {
                // Before the first page sets off: it comes at its size.
                if (zoom - 1.0).abs() >= 0.005 {
                    let _ = view.webview.zoom(zoom);
                }
                platform::watch_requests(&view.webview, &view.shared.platform, judge);
                match post {
                    Some(post) if url.starts_with("https://") => view.post(&self.shield, url, post),
                    _ if omnibox::is_web(url) => view.load(&self.shield, url),
                    _ => {}
                }
            }
            Start::Popup(_) => view.judge = Some(judge),
        }
        Ok(view)
    }

    /// A web page wants a window. Called from inside the engine. `behind`:
    /// the click behind it asks for a tab behind the page.
    fn popup(self: &Rc<Self>, opener: &Shared, send: &Send, url: String, features: &NewWindowFeatures, behind: bool) -> NewWindowResponse {
        // A blank window is one the script fills in afterwards (sign-in
        // windows are opened that way).
        let blank = url.is_empty() || url == "about:blank";
        if opener.tab.get().is_none() || !(blank || omnibox::is_web(&url)) || self.parked.borrow().len() >= MAX_PARKED {
            return NewWindowResponse::Deny;
        }
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        let bounds = Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: LogicalSize::new(size.width.max(1.0), size.height.max(1.0)).into(),
        };
        let view = match self.make(None, Start::Popup(features), bounds) {
            Ok(view) => view,
            Err(e) => {
                eprintln!("skanpro: could not open a window for a page: {e}");
                return NewWindowResponse::Deny;
            }
        };
        // The engine sends the window on its way as soon as it has it,
        // which is when this call returns: the script for the first page
        // goes in before that, and has to be confirmed before that.
        if let Some(site) = host_of(&url).filter(|_| omnibox::is_web(&url)) {
            view.shared.heading_for(&self.shield, &url, TOP);
            platform::await_script(&view.shared.platform, &site);
        }
        let response = platform::popup_response(&view.webview);
        let key = self.next_key.get();
        self.next_key.set(key + 1);
        self.parked.borrow_mut().push((key, view));
        send(WebEvent::Popup { key, url, behind });
        response
    }
}

/// The sites that may start sound by themselves: on YouTube the video is
/// what a person came for. Everywhere else a page has to wait for a click
/// before it plays aloud, which is the engine's own rule; the engine's own
/// exceptions to it are not ready in time when it has just started, and
/// YouTube's video then stood still (DECISIONS.md, D-058).
pub const SOUND_SITES: [&str; 3] = ["https://www.youtube.com", "https://m.youtube.com", "https://music.youtube.com"];

pub struct TabHost {
    maker: Rc<Maker>,
    views: HashMap<TabId, View>,
    visible: Option<TabId>,
    /// Logical pixels kept free above and below the page for the shell.
    insets: (f32, f32),
}

impl TabHost {
    /// `sound_from`: sites that may start sound by themselves beside
    /// `SOUND_SITES` (the command line names them, for tests).
    /// `incognito`: the engine keeps nothing of the pages (InPrivate).
    pub fn new(window: Rc<Window>, proxy: EventLoopProxy<UserEvent>, profile: PathBuf, incognito: bool, shield: Rc<Runtime>, sound_from: &[String], page_script: String) -> Self {
        let log = shield.clone();
        let sound = SOUND_SITES.iter().map(|site| site.to_string()).chain(sound_from.iter().cloned()).collect();
        let to_app = proxy.clone();
        let downloads: Box<dyn Fn(download::News)> = Box::new(move |news| {
            let _ = to_app.send_event(UserEvent::Download(news));
        });
        Self {
            maker: Rc::new(Maker {
                window,
                proxy,
                engine: platform::Engine::new(&profile, incognito, Box::new(move |script, waited| log.worker_stopped(script, waited)), sound, downloads),
                context: RefCell::new(WebContext::new(Some(profile))),
                shield,
                parked: RefCell::new(Vec::new()),
                next_key: Cell::new(0),
                page_script,
                incognito,
            }),
            views: HashMap::new(),
            visible: None,
            insets: (0.0, 0.0),
        }
    }

    fn bounds(&self) -> Rect {
        let window = &self.maker.window;
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        let (top, bottom) = (self.insets.0 as f64, self.insets.1 as f64);
        Rect {
            position: LogicalPosition::new(0.0, top).into(),
            size: LogicalSize::new(size.width.max(1.0), (size.height - top - bottom).max(1.0)).into(),
        }
    }

    /// Where the pages begin, from the window's top, in logical pixels.
    pub fn page_top(&self) -> f32 {
        self.insets.0
    }

    /// How big a page is shown, in logical pixels.
    pub fn page_size(&self) -> (u32, u32) {
        let window = &self.maker.window;
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        let height = size.height - f64::from(self.insets.0) - f64::from(self.insets.1);
        (size.width.max(1.0).round() as u32, height.max(1.0).round() as u32)
    }

    /// Tell the host how much room the shell takes; the visible page fills the rest.
    pub fn set_insets(&mut self, top: f32, bottom: f32) {
        self.insets = (top, bottom);
        if let Some(view) = self.visible.and_then(|id| self.views.get(&id)) {
            let _ = view.webview.set_bounds(self.bounds());
        }
    }

    /// The engine's main process, where it is one of its own (Windows).
    pub fn engine_pid(&self) -> Option<u32> {
        self.maker.engine.browser_pid()
    }

    /// The engine's version, once it runs.
    pub fn engine_version(&self) -> Option<String> {
        self.maker.engine.version()
    }

    /// The engine's processes, measured, for the task manager page.
    pub fn processes(&self, done: Box<dyn FnOnce(Vec<crate::tasks::ProcessUse>)>) {
        self.maker.engine.processes(done);
    }

    /// Where downloads go from now on.
    pub fn set_download_rule(&self, rule: download::Rule) {
        self.maker.engine.set_download_rule(rule);
    }

    /// The engine's own words in `tag` (BCP 47); before the first view.
    pub fn set_language(&self, tag: &str) {
        self.maker.engine.set_language(tag);
    }

    /// Pause, go on with or cancel a download; false when that cannot be.
    pub fn download_action(&self, key: u64, action: download::Action) -> bool {
        self.maker.engine.download_action(key, action)
    }

    /// Where the file the engine asked about goes (`None`: nowhere).
    pub fn answer_download(&self, key: u64, path: Option<PathBuf>) {
        self.maker.engine.answer_download(key, path);
    }

    /// Clear what the engine keeps of the pages (all views share it).
    /// `done` runs on this thread, with whether it worked.
    pub fn clear_data(&self, what: platform::Clear, since: u64, done: Box<dyn FnOnce(bool)>) {
        match self.views.values().next() {
            Some(view) => platform::clear_data(&view.webview, what, since, done),
            None => done(false),
        }
    }

    /// The id the engine's process list gives the tab's page.
    pub fn frame_id(&self, id: TabId) -> Option<u32> {
        self.views.get(&id).and_then(|view| platform::main_frame_id(&view.webview))
    }

    pub fn has(&self, id: TabId) -> bool {
        self.views.contains_key(&id)
    }

    /// Create the webview for a tab, hidden, and start loading `url`, or
    /// posting `post` to it (D-091). `background` is what shows until the
    /// page paints (see `set_background`); `zoom`: the size the page comes
    /// at (D-090).
    pub fn create(&mut self, id: TabId, url: &str, background: (u8, u8, u8), zoom: f64, post: Option<Post>) -> Result<(), String> {
        let view = self.maker.make(Some(id), Start::Address { url, background, zoom, post }, self.bounds())?;
        // Born hidden: the engine may keep it small until it is shown.
        platform::set_in_front(&view.webview, false);
        self.views.insert(id, view);
        Ok(())
    }

    fn unpark(&self, key: u64) -> Option<View> {
        let mut parked = self.maker.parked.borrow_mut();
        let at = parked.iter().position(|(k, _)| *k == key)?;
        Some(parked.swap_remove(at).1)
    }

    /// A window that a page opened is still waiting for a tab.
    pub fn waiting(&self, key: u64) -> bool {
        self.maker.parked.borrow().iter().any(|(k, _)| *k == key)
    }

    /// Give a window that a page opened its tab. By now the engine has
    /// taken the window, and what it loads can be watched.
    pub fn adopt(&mut self, key: u64, id: TabId) {
        if let Some(mut view) = self.unpark(key) {
            view.shared.tab.set(Some(id));
            if let Some(judge) = view.judge.take() {
                platform::watch_requests(&view.webview, &view.shared.platform, judge);
            }
            self.views.insert(id, view);
        }
    }

    /// Nobody wants the window that a page opened.
    pub fn discard(&mut self, key: u64) {
        if let Some(view) = self.unpark(key) {
            platform::view_closing(&self.maker.engine, &view.shared.platform);
        }
    }

    pub fn destroy(&mut self, id: TabId) {
        if self.visible == Some(id) {
            self.visible = None;
        }
        if let Some(view) = self.views.remove(&id) {
            // Whatever the engine says while the view goes away is not news.
            view.shared.tab.set(None);
            platform::view_closing(&self.maker.engine, &view.shared.platform);
        }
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
            platform::set_in_front(&view.webview, true);
        }
        if let Some(old) = self.visible.replace(id).and_then(|old| self.views.get(&old)) {
            let _ = old.webview.set_visible(false);
            platform::set_in_front(&old.webview, false);
        }
    }

    /// What a tab's page shows now, as a PNG in its view's pixels; empty
    /// when it cannot be had (D-089).
    /// Drop the cookies of a tab's page that `step` calls for (D-145).
    pub fn trim_cookies(&self, id: TabId, url: &str, step: skanpro_core::cookie_fix::Step, said: bool, done: Box<dyn FnOnce(Option<skanpro_core::cookie_fix::Trimmed>)>) {
        match self.views.get(&id) {
            Some(view) => platform::trim_cookies(&view.webview, url, step, said, done),
            None => done(None),
        }
    }

    pub fn capture(&self, id: TabId, done: Box<dyn FnOnce(Vec<u8>)>) {
        match self.views.get(&id) {
            Some(view) => platform::capture(&view.webview, done),
            None => done(Vec::new()),
        }
    }

    /// Run `expression` in a tab's page and hear what it gives back (as
    /// JSON) through `then`; an error or no page gives "null".
    pub fn ask_page(&self, id: TabId, expression: &str, then: impl Fn(String) + std::marker::Send + Sync + 'static) {
        match self.views.get(&id) {
            Some(view) => {
                let then = std::sync::Arc::new(then);
                let answer = then.clone();
                if view.webview.evaluate_script_with_callback(expression, move |said| answer(said)).is_err() {
                    then("null".into());
                }
            }
            None => then("null".into()),
        }
    }

    /// The page's right-click menu number `serial` has closed: the engine
    /// does `command`, one of its own lines, or nothing (D-089).
    pub fn finish_menu(&self, id: TabId, serial: u64, command: Option<i32>) {
        if let Some(view) = self.views.get(&id) {
            platform::finish_menu(&view.shared.platform, Some(serial), command);
        }
    }

    /// Freeze the page of a tab that is not shown (D-075); `done` says
    /// whether the engine did. It wakes by itself when shown.
    pub fn freeze(&self, id: TabId, done: Box<dyn FnOnce(bool)>) {
        match self.views.get(&id) {
            Some(view) if self.visible != Some(id) => platform::freeze(&view.webview, done),
            _ => done(false),
        }
    }

    /// Wake a tab's frozen page: ahead of its being shown (D-086), or one
    /// that froze just as it was shown. Nothing happens to a page awake.
    /// Waking asks the engine for its normal memory again; a page still out
    /// of sight keeps small, as every page out of sight does (D-066).
    pub fn wake(&self, id: TabId) {
        if let Some(view) = self.views.get(&id) {
            platform::resume(&view.webview);
            platform::set_in_front(&view.webview, self.visible == Some(id));
        }
    }

    pub fn load(&self, id: TabId, url: &str) {
        if let Some(view) = self.views.get(&id) {
            view.load(&self.maker.shield, url);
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
        // On X11 the keyboard also has to be asked for from the window
        // manager. Elsewhere winit's `focus_window` would do too much: it
        // pulls the whole window in front of whatever the person is using
        // (on Windows by faking a press of Alt first), and this runs for
        // windows in the background too, when a tab closes or a page opens.
        #[cfg(target_os = "linux")]
        self.maker.window.focus_window();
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
            view.reload(&self.maker.shield);
        }
    }

    pub fn stop(&self, id: TabId) {
        if let Some(view) = self.views.get(&id) {
            platform::stop(&view.webview);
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

    /// Ask the video of a tab's page into the mini player's window or out
    /// of it, as a click in the page would (D-063). The answer comes back
    /// as `WebEvent::Mini`. False: the tab has no page to ask.
    pub fn mini(&self, id: TabId, ask: Ask) -> bool {
        let Some(view) = self.views.get(&id) else { return false };
        let proxy = self.maker.proxy.clone();
        platform::run_as_clicked(
            &view.webview,
            &mini_expression(ask),
            Box::new(move |said| {
                let answer = match said {
                    Ok(word) => skanpro_core::mini::Answer::from_word(&word),
                    Err(why) => skanpro_core::mini::Answer::Refused(why.chars().take(100).collect()),
                };
                let _ = proxy.send_event(UserEvent::Web(id, WebEvent::Mini { ask, answer }));
            }),
        );
        true
    }

    /// Show the tab's page at `factor` (1.0 is 100 %). It becomes the
    /// view's own size, which the engine keeps from page to page (D-090).
    pub fn set_zoom(&self, id: TabId, factor: f64) {
        if let Some(view) = self.views.get(&id) {
            if let Err(e) = view.webview.zoom(factor) {
                eprintln!("skanpro: the page's size could not be set: {e}");
            }
        }
    }

    pub fn eval(&self, id: TabId, js: &str) {
        if let Some(view) = self.views.get(&id) {
            let _ = view.webview.evaluate_script(js);
        }
    }

    /// Run `js` in a tab's page and hand its value, as JSON, to `done`
    /// (D-120). `None` when the tab has no page, or the page gave nothing.
    /// Never for one of the browser's own pages.
    pub fn look_in_page(&self, id: TabId, js: &str, done: Box<dyn FnOnce(Option<String>) + std::marker::Send>) {
        let Some(view) = self.views.get(&id).filter(|view| !view.shared.on_internal.get()) else { return done(None) };
        let done = std::sync::Arc::new(std::sync::Mutex::new(Some(done)));
        let answer_to = done.clone();
        let asked = view.webview.evaluate_script_with_callback(js, move |said| {
            if let Some(done) = answer_to.lock().ok().and_then(|mut d| d.take()) {
                done((!said.is_empty() && said != "null").then_some(said));
            }
        });
        if asked.is_err() {
            if let Some(done) = done.lock().ok().and_then(|mut d| d.take()) {
                done(None);
            }
        }
    }

    /// The engine's cookies for each of `urls` (D-120): what a request to
    /// it from the page would carry, `name=value; ...`.
    pub fn cookies(&self, id: TabId, urls: Vec<String>, done: platform::CookiesDone) {
        match self.views.get(&id) {
            Some(view) if !urls.is_empty() => platform::cookies(&view.webview, urls, done),
            _ => done(Vec::new()),
        }
    }

    /// What Shield keeps for a tab's view.
    pub fn shield(&self, id: TabId) -> Option<&ViewShield<platform::ScriptId>> {
        self.views.get(&id).map(|view| &view.shared.shield)
    }

    /// Open an extension's window (`url`, one of its own pages) at `at`.
    /// `front` names the tab in front for the extension (`popup.js`). What
    /// happens in it comes as `UserEvent::Popup(number, ..)`.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn open_popup(&self, number: u64, extension: &str, url: &str, front: &serde_json::Value, at: Rect) -> Result<Popup, String> {
        let maker = &self.maker;
        let own = format!("chrome-extension://{extension}/");
        if !url.starts_with(&own) {
            return Err("not a page of the extension's own".into());
        }
        let tell: Rc<dyn Fn(PopupEvent)> = {
            let proxy = maker.proxy.clone();
            Rc::new(move |event| {
                let _ = proxy.send_event(UserEvent::Popup(number, event));
            })
        };
        let script = POPUP_SCRIPT.replace("/*FRONT*/null", &front.to_string());
        let mut context = maker.context.try_borrow_mut().map_err(|_| "another view is being made".to_string())?;
        let builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_bounds(at)
            .with_visible(false)
            .with_focused(false)
            .with_autoplay(false)
            .with_devtools(true)
            .with_initialization_script(&script)
            .with_ipc_handler({
                let (own, tell) = (own.clone(), tell.clone());
                move |request| {
                    if request.uri().to_string().starts_with(&own) {
                        if let Some(event) = popup_message(request.body()) {
                            tell(event);
                        }
                    }
                }
            })
            .with_navigation_handler({
                let (own, tell) = (own.clone(), tell.clone());
                move |url| {
                    if url.starts_with(&own) {
                        return true;
                    }
                    // A link in the window: Chrome would take the window
                    // there; a tab of its own is where a page belongs.
                    if omnibox::is_web(&url) {
                        tell(PopupEvent::Open(url));
                    }
                    false
                }
            })
            .with_new_window_req_handler({
                let tell = tell.clone();
                move |url, _features| {
                    if omnibox::is_web(&url) || url.starts_with("chrome-extension://") {
                        tell(PopupEvent::Open(url));
                    }
                    NewWindowResponse::Deny
                }
            })
            .with_on_page_load_handler({
                let tell = tell.clone();
                move |event, _url| {
                    if let PageLoadEvent::Finished = event {
                        tell(PopupEvent::Loaded);
                    }
                }
            })
            .with_url(url);
        let builder = platform::configure_webview(builder, &maker.engine, None);
        let webview = builder.build_as_child(&*maker.window).map_err(|e| e.to_string())?;
        drop(context);
        let (blur, close) = (tell.clone(), tell);
        platform::watch_popup(&webview, Box::new(move || blur(PopupEvent::Blur)), Box::new(move || close(PopupEvent::Close)));
        Ok(Popup { webview })
    }

    /// A view to ask the engine about extensions through (all views share
    /// one profile): the one in front, or any.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn any_view(&self) -> Option<&WebView> {
        self.visible.and_then(|id| self.views.get(&id)).or_else(|| self.views.values().next()).map(|view| &*view.webview)
    }

    /// Shield's settings or lists changed: what the views have registered
    /// is out of date. Pages already loaded keep what they got.
    pub fn sweep_shield(&self) {
        for view in self.views.values() {
            view.shared.sweep(&self.maker.shield);
        }
        for (_, view) in self.maker.parked.borrow().iter() {
            view.shared.sweep(&self.maker.shield);
        }
    }
}

/// The mini player's script (D-063), run in a page only when the browser
/// asks something of its video.
const MINI_SCRIPT: &str = include_str!("../../../assets/scripts/mini.js");

/// The script for one ask: the mini player's script, handed the ask's word.
fn mini_expression(ask: Ask) -> String {
    // The script opens with a line comment: the closing bracket goes on a
    // line of its own.
    format!("({MINI_SCRIPT}\n)({:?})", ask.word())
}

/// The page's answer out of what the engine's DevTools protocol says of a
/// script it ran (`Runtime.evaluate`): the word, or why there is none.
#[allow(dead_code)]
pub fn devtools_answer(json: &str) -> Result<String, String> {
    let report: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("the engine's report reads as nothing: {e}"))?;
    if let Some(details) = report.get("exceptionDetails") {
        let why = details.pointer("/exception/description").or_else(|| details.get("text"));
        return Err(why.and_then(|why| why.as_str()).unwrap_or("the script threw").to_string());
    }
    match report.pointer("/result/value") {
        Some(serde_json::Value::String(word)) => Ok(word.clone()),
        _ => Err(format!("not a word: {}", report.pointer("/result/type").and_then(|kind| kind.as_str()).unwrap_or("nothing"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_extension_s_window_says_only_its_size_and_that_it_closes() {
        assert_eq!(popup_message(r#"{"kind":"popup.size","w":340,"h":180.5}"#), Some(PopupEvent::Size(340.0, 180.5)));
        // Held within Chrome's bounds.
        assert_eq!(popup_message(r#"{"kind":"popup.size","w":5000,"h":3}"#), Some(PopupEvent::Size(800.0, 25.0)));
        assert_eq!(popup_message(r#"{"kind":"popup.close"}"#), Some(PopupEvent::Close));
        for nothing in [r#"{"kind":"popup.size","w":"wide","h":1}"#, r#"{"kind":"open","url":"https://example.com"}"#, "[]", "not json", r#"{"kind":"popup.size"}"#] {
            assert_eq!(popup_message(nothing), None, "{nothing}");
        }
        assert_eq!(popup_message(&format!(r#"{{"kind":"popup.close","pad":"{}"}}"#, "x".repeat(600))), None, "too long");
        assert_eq!(popup_size("[320,240]"), Some((320.0, 240.0)));
        assert_eq!(popup_size("null"), None);
        assert_eq!(popup_size("[1]"), None);
    }

    #[test]
    fn the_extension_window_script_is_handed_the_tab_in_front() {
        assert_eq!(POPUP_SCRIPT.matches("/*FRONT*/null").count(), 1, "one place for it");
        let front = serde_json::json!({ "url": "https://example.com/a?b=\"c\"" });
        let script = POPUP_SCRIPT.replace("/*FRONT*/null", &front.to_string());
        assert!(script.contains(r#"var FRONT = {"url":"https://example.com/a?b=\"c\""};"#));
    }

    #[test]
    fn the_mini_player_script_is_handed_the_ask() {
        let script = mini_expression(Ask::Auto);
        assert!(script.starts_with("(// The mini player"), "{}", &script[..40.min(script.len())]);
        assert!(script.ends_with("\n)(\"auto\")"), "{}", &script[script.len().saturating_sub(40)..]);
        assert!(mini_expression(Ask::Close).ends_with(")(\"close\")"));
    }

    #[test]
    fn the_engine_s_report_of_a_script_gives_the_page_s_word() {
        assert_eq!(devtools_answer(r#"{"result":{"type":"string","value":"opened"}}"#), Ok("opened".to_string()));
        // The page threw: no word, and why.
        let threw = r#"{"result":{"type":"object","subtype":"error","className":"TypeError","description":"TypeError: x is not a function"},"exceptionDetails":{"exceptionId":1,"text":"Uncaught","lineNumber":0,"columnNumber":0,"exception":{"type":"object","description":"TypeError: x is not a function"}}}"#;
        assert_eq!(devtools_answer(threw), Err("TypeError: x is not a function".to_string()));
        // Something else than a word (a page can make its script return anything).
        assert!(devtools_answer(r#"{"result":{"type":"number","value":3}}"#).is_err());
        assert!(devtools_answer("not json").is_err());
    }
}
