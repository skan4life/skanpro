//! Linux (X11 + WebKitGTK). Not a deliverable: it exists so the shared code
//! can be run and tested in the cloud container (DECISIONS.md, D-016).

use crate::platform::{Asked, MenuLine, MenuPlace};
use crate::trace;
use crate::download::{Action, News, Rule, WryDownloads};
use crate::platform::Clear;
use crate::web::{FrameHook, Judge, Send, WebEvent, WorkerHook};
use std::path::{Path, PathBuf};
use crate::UserEvent;
use gtk::gdk::ModifierType;
use gtk::glib::Propagation;
use gtk::prelude::WidgetExt;
use skanpro_core::clicks::{self, MouseButton, Press};
use skanpro_ui::{FrameMap, Rgba};
use std::cell::{Cell, OnceCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::EventLoopProxy;
use winit::window::{Window, WindowAttributes};
use webkit2gtk::{UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserScript, UserScriptInjectionTime, WebViewExt};
use wry::{NewWindowFeatures, NewWindowResponse, WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

pub struct Engine {
    downloads: Rc<WryDownloads>,
}

impl Engine {
    /// (Only WebView2 has service workers that need stopping, and only
    /// WebView2 can let single sites start sound by themselves: this
    /// engine has one answer for every site, which is no.)
    pub fn new(_profile: &std::path::Path, _incognito: bool, _worker_stopped: WorkerHook, _sound: Vec<String>, downloads: Box<dyn Fn(News)>) -> Self {
        Self { downloads: WryDownloads::new(downloads) }
    }

    /// The system's engine takes the system's language for its own words.
    pub fn set_language(&self, _tag: &str) {}

    pub fn set_download_rule(&self, rule: Rule) {
        self.downloads.set_rule(rule);
    }

    /// wry can neither pause nor cancel a download.
    pub fn download_action(&self, _key: u64, _action: Action) -> bool {
        false
    }

    /// (Never asked: `has_file_dialogs` is false.)
    pub fn answer_download(&self, _key: u64, _path: Option<PathBuf>) {}

    /// This engine does not say which of its processes serves which page:
    /// SKANPro's own process alone, where the system says what it costs.
    pub fn processes(&self, done: Box<dyn FnOnce(Vec<crate::tasks::ProcessUse>)>) {
        done(crate::tasks::own_process().into_iter().collect());
    }

    /// The engine's processes here are SKANPro's own children and end
    /// with it: none to wait for.
    pub fn browser_pid(&self) -> Option<u32> {
        None
    }

    /// (Only asked where extensions run.)
    pub fn version(&self) -> Option<String> {
        None
    }
}

/// The engine's picture-in-picture window, asked for by the browser: not
/// on WebKitGTK (D-063).
pub fn has_mini_player() -> bool {
    false
}

/// Run a script as a click in the page would (D-063). This engine cannot
/// open its video window that way: the answer is that it has none.
pub fn run_as_clicked(_webview: &WebView, _expression: &str, done: Box<dyn FnOnce(Result<String, String>)>) {
    done(Ok("unsupported".to_string()));
}

/// (Only WebView2 names the processes of a page.)
pub fn main_frame_id(_webview: &WebView) -> Option<u32> {
    None
}

#[derive(Default)]
pub struct ViewState {
    /// Where the view's scripts are registered.
    scripts: OnceCell<UserContentManager>,
    /// The last mouse button that went down over the view's page, and
    /// when: GTK says so before the page hears of the click.
    press: Cell<Option<(Instant, Press)>>,
}

/// A script registered with a view.
pub struct ScriptId(UserScript);

impl ViewState {
    /// What stands behind the window the view's page asks for now.
    /// WebKitGTK only reports windows that a click opened; the others it
    /// refuses itself. (What is held on the keyboard without a click is
    /// not looked up here: a link followed with Ctrl+Enter opens in front.)
    pub fn asked(&self) -> Asked {
        let press = self.press.get().map(|(at, press)| (press, at.elapsed()));
        Asked { by_user: true, behind: clicks::opens_behind(press, false, false) }
    }
}

/// How long ago the system started this program, where it says.
pub fn process_age() -> Option<Duration> {
    None
}

/// The engine here has no main process of its own to wait for when
/// SKANPro closes (D-140): it lives in SKANPro's.
pub fn wait_for_engine(_pid: u32, _most: Duration) -> bool {
    true
}

/// Waits, at most `most`, for the process `pid` to end (D-078). One that
/// has ended but whose parent has not yet heard of it counts as ended.
pub fn wait_for_exit(pid: u32, most: Duration) {
    let start = std::time::Instant::now();
    let alive = || std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|stat| !stat.rsplit_once(')').is_some_and(|(_, rest)| rest.trim_start().starts_with('Z')));
    while alive() && start.elapsed() < most {
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// One SKANPro per profile is only kept on Windows so far (`instance.rs`):
/// here every start is the first.
pub fn claim_profile(_name: &str, _open: &[String]) -> bool {
    true
}

pub fn listen(_name: &str, _proxy: EventLoopProxy<UserEvent>) {}

pub fn stop_listening() {}

/// The process ends now, as an ordinary exit.
pub fn end_now() -> ! {
    std::process::exit(0)
}

pub fn init() {
    gtk::init().expect("GTK is required on Linux");
}

/// WebKitGTK lives on the GLib main loop, which winit does not run.
pub fn pump() {
    while gtk::events_pending() {
        gtk::main_iteration_do(false);
    }
}

/// How long the event loop may sleep at most (GLib needs regular turns).
pub fn idle_wait() -> Option<Duration> {
    Some(Duration::from_millis(5))
}

pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs
}

pub fn window_created(_window: &Window, _proxy: &EventLoopProxy<UserEvent>) {}

thread_local! {
    /// Where `place()` was asked to put the window.
    static PLACE: Cell<Option<PhysicalPosition<i32>>> = const { Cell::new(None) };
}

/// Size and place a new window that is not on screen yet. `position` is
/// where its corner was last time; without one the window manager decides.
pub fn place(window: &Window, inner: LogicalSize<f64>, position: Option<PhysicalPosition<i32>>) {
    let _ = window.request_inner_size(super::fit_to_monitor(window, inner));
    PLACE.set(position);
}

pub fn show(window: &Window, maximized: bool) {
    window.set_visible(true);
    // A window manager places a window when it appears, wherever it was
    // put before; it only listens afterwards.
    if let Some(position) = PLACE.take() {
        window.set_outer_position(position);
    }
    window.set_maximized(maximized);
}

/// The content size to ask for when the window's scale changes, if winit's
/// own answer needs correcting. Only Windows does.
pub fn rescaled_size(_window: &Window, _from: f64, _to: f64) -> Option<PhysicalSize<u32>> {
    None
}

/// This system's engine does not run Chrome's extensions (D-079: WebView2
/// only, for now).
pub fn has_extensions() -> bool {
    false
}

pub fn list_extensions(_webview: &WebView, done: Box<dyn FnOnce(Result<Vec<crate::ext::EngineExtension>, String>)>) {
    done(Ok(Vec::new()));
}

pub fn add_extension(_webview: &WebView, _folder: &Path, done: Box<dyn FnOnce(Result<crate::ext::EngineExtension, String>)>) {
    done(Err("this system's engine does not run extensions".into()));
}

pub fn remove_extension(_webview: &WebView, _id: &str, done: Box<dyn FnOnce(Result<(), String>)>) {
    done(Ok(()));
}

pub fn enable_extension(_webview: &WebView, _id: &str, _on: bool, done: Box<dyn FnOnce(Result<(), String>)>) {
    done(Err("this system's engine does not run extensions".into()));
}

pub fn watch_popup(_webview: &WebView, _blur: Box<dyn Fn()>, _close: Box<dyn Fn()>) {}

/// The engine's own windows (only asked where extensions run).
pub fn engine_windows(_webview: &WebView) -> Vec<crate::ext::EngineWindow> {
    Vec::new()
}

pub fn close_engine_window(_handle: isize) {}

pub fn has_menus() -> bool {
    true
}

/// A menu on the screen: GTK's, at the place asked for. Returns when the
/// menu has closed, as the other systems' menus do; GTK's own loop runs
/// meanwhile, which is the one the pages live on.
pub fn popup_menu(window: &Window, lines: &[MenuLine<'_>], place: MenuPlace, _button: Option<(f32, f32, f32, f32)>) -> Option<usize> {
    use gtk::gdk::{Gravity, Rectangle, Screen};
    use gtk::prelude::{GtkMenuExt, GtkMenuItemExt, MenuShellExt};
    let menu = gtk::Menu::new();
    let picked = Rc::new(Cell::new(None));
    for (index, line) in lines.iter().enumerate() {
        match line {
            MenuLine::Pick { text, keys, enabled } => {
                let label = if keys.is_empty() { text.to_string() } else { format!("{text}    {keys}") };
                let item = gtk::MenuItem::with_label(&label);
                item.set_sensitive(*enabled);
                let picked = picked.clone();
                item.connect_activate(move |_| picked.set(Some(index)));
                menu.append(&item);
            }
            MenuLine::Words(text) => {
                let item = gtk::MenuItem::with_label(text);
                item.set_sensitive(false);
                menu.append(&item);
            }
            MenuLine::Rule => menu.append(&gtk::SeparatorMenuItem::new()),
        }
    }
    menu.show_all();
    let origin = window.inner_position().ok()?;
    let scale = window.scale_factor();
    let at = |x: f32, y: f32| Rectangle::new(origin.x + (f64::from(x) * scale) as i32, origin.y + (f64::from(y) * scale) as i32, 1, 1);
    let (point, corner) = match place {
        MenuPlace::Below { right, top } => (at(right, top), Gravity::NorthEast),
        MenuPlace::Above { left, bottom } => (at(left, bottom), Gravity::SouthWest),
        MenuPlace::At { left, top } => (at(left, top), Gravity::NorthWest),
    };
    let root = Screen::default()?.root_window()?;
    menu.popup_at_rect(&root, &point, Gravity::NorthWest, corner, None);
    // (A menu that could not take the pointer is never shown.)
    while menu.is_mapped() {
        gtk::main_iteration();
    }
    // What a picked line says can come after the menu has gone.
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    picked.get()
}

pub fn set_frame_map(_window: &Window, _map: FrameMap) {}

/// (Only Windows has windows of ours over the page, D-064.)
pub fn cursor_in(_window: &Window) -> Option<(f64, f64)> {
    None
}

pub fn pointer_on_frame() -> bool {
    false
}

/// Whether a mouse button is down now, as the system knows it (D-162):
/// only Windows needs asking, and answers.
pub fn button_down(_button: skanpro_ui::Button) -> Option<bool> {
    None
}

pub fn caption_buttons() -> bool {
    false
}

pub fn left_inset() -> f32 {
    8.0
}

/// The accent colour the user chose for the system, if it has one.
pub fn accent(_dark: bool) -> Option<Rgba> {
    None
}

/// A view of the installer's own (`setup.rs`): nothing to add here.
pub fn configure_setup_view(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    builder
}

pub fn configure_webview<'a>(builder: WebViewBuilder<'a>, engine: &Engine, popup: Option<&NewWindowFeatures>) -> WebViewBuilder<'a> {
    let builder = engine.downloads.configure(builder);
    match popup {
        Some(features) => builder.with_related_view(features.opener.webview.clone()),
        None => builder,
    }
}

/// WebKitGTK does not show the application what a page loads, so Shield
/// blocks no requests here: only what it does inside pages can be tried
/// out on Linux.
pub fn webview_created(webview: &WebView, _engine: &Engine, send: &Send, state: &Rc<ViewState>, _on_frame: FrameHook) {
    // Every view is made hidden, and wry 0.58 hides only half of it on X11:
    // the page's own widget, not the window it made around it, which then
    // lies over the browser, black, and takes the clicks. (It hides the
    // view before it has noted down that window.) Nobody saw it while every
    // view was shown as soon as it was made; a tab that opens behind the
    // page is not. Hidden once more, now that wry knows the window.
    let _ = webview.set_visible(false);
    if let Some(manager) = webview.webview().user_content_manager() {
        let _ = state.scripts.set(manager);
    }
    // wry destroys the view when its page calls `window.close()`.
    let send = send.clone();
    webview.webview().connect_destroy(move |_| send(WebEvent::Close));
    // Which button a click is made with, and what is held with it.
    let view = state.clone();
    webview.webview().connect_button_press_event(move |_, event| {
        let held = event.state();
        let button = match event.button() {
            1 => MouseButton::Left,
            2 => MouseButton::Middle,
            _ => MouseButton::Other,
        };
        let press = Press { button, primary: held.contains(ModifierType::CONTROL_MASK), shift: held.contains(ModifierType::SHIFT_MASK) };
        view.press.set(Some((Instant::now(), press)));
        if trace::on() {
            trace::note(&format!("press\t{button:?}\t{}\t{}", press.primary, press.shift));
        }
        Propagation::Proceed
    });
}

/// WebKitGTK does not show us what a page loads.
pub fn watch_requests(_webview: &WebView, _state: &Rc<ViewState>, _judge: Judge) {}

/// Run `then` once the scripts handed to the engine for `site` are in
/// place, which here they are as soon as they are handed over.
pub fn when_script_ready(_state: &Rc<ViewState>, _site: &str, _what: &'static str, then: Box<dyn FnOnce()>) {
    then();
}

pub fn await_script(_state: &Rc<ViewState>, _site: &str) {}

/// Run `source`, the script for `site`, at the start of every document the
/// view loads from now on, in all its frames.
pub fn add_script(state: &ViewState, _site: &str, source: &str) -> Option<ScriptId> {
    let script = UserScript::new(source, UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start, &[], &[]);
    state.scripts.get()?.add_script(&script);
    Some(ScriptId(script))
}

pub fn remove_script(state: &ViewState, id: ScriptId) {
    if let Some(manager) = state.scripts.get() {
        manager.remove_script(&id.0);
    }
}

pub fn view_closing(_engine: &Engine, _state: &ViewState) {}

/// (Only WebView2 hands its right-click menu over, D-089.)
pub fn finish_menu(_state: &ViewState, _serial: Option<u64>, _command: Option<i32>) {}

/// The engine's own right-click menus stay (D-089 is Windows' for now).
pub fn take_page_menus(_on: bool) {}

/// (Only WebView2's menu asks for a picture of the page, D-089.)
pub fn capture(_webview: &WebView, done: Box<dyn FnOnce(Vec<u8>)>) {
    done(Vec::new());
}

/// Hand a view made for `window.open` to the engine.
pub fn popup_response(webview: &WebView) -> NewWindowResponse {
    NewWindowResponse::Create { webview: webview.webview() }
}

/// WebKitGTK's `stop_loading` is not reachable through wry; the page-side
/// call is good enough for a development platform.
pub fn stop(webview: &WebView) {
    let _ = webview.evaluate_script("window.stop()");
}

/// The window lost the keyboard. Under X11 that says little (keys go to
/// whichever part of the window the pointer is over), so the address bar is
/// only left when the page reports a click.
pub fn focus_went_to_page(_window: &Window) -> bool {
    false
}

/// Only used where the dock floats (Windows): here the shell's surface
/// covers the whole window.
pub fn fill_below(_window: &Window, _top: u32, _colour: u32) {}

/// When the screen refreshes, where the system says (Windows): here a
/// timer at the screen's rate paces the frames.
pub fn refresh() -> Option<(Instant, Duration)> {
    None
}

/// The dock floats over the page only on Windows so far; here it keeps its
/// strip under the page, and there is never an overlay window.
pub enum Overlay {}

impl Overlay {
    pub fn new(_el: &winit::event_loop::ActiveEventLoop, _parent: &Window) -> Option<Self> {
        None
    }
    pub fn id(&self) -> winit::window::WindowId {
        match *self {}
    }
    pub fn place(&mut self, _x: i32, _y: i32, _width: u32, _height: u32) {
        match *self {}
    }
    pub fn set_visible(&mut self, _on: bool) {
        match *self {}
    }
    pub fn raise(&self) {
        match *self {}
    }
    pub fn present(&mut self, _pixels: &skanpro_ui::Pixmap) {
        match *self {}
    }
}

/// (Only WebView2 can be asked to keep a hidden page small.)
pub fn set_in_front(_webview: &WebView, _front: bool) {}

/// A form the browser posts itself (D-091). Only SKANPro's own page menus
/// send one (Google Lens), and those are Windows' (D-089); here the address
/// is only opened.
pub fn navigate_post(webview: &WebView, url: &str, _post: &crate::web::Post) -> Result<(), String> {
    webview.load_url(url).map_err(|e| e.to_string())
}

/// (For development: WebKitGTK through wry clears everything or nothing,
/// so only "all time" clears.)
pub fn clear_data(webview: &WebView, what: Clear, since: u64, done: Box<dyn FnOnce(bool)>) {
    // WebKitGTK through wry clears everything or nothing: a time range
    // cannot be honoured, and the page hears that it was not done.
    let ok = !(what.cookies || what.cache) || (since == 0 && webview.clear_all_browsing_data().is_ok());
    done(ok);
}

pub fn has_file_dialogs() -> bool {
    false
}

/// The engine's cookies for addresses (D-120): not asked of this engine
/// yet, so video downloads go without them here.
pub fn cookies(_webview: &WebView, _urls: Vec<String>, done: crate::platform::CookiesDone) {
    done(Vec::new())
}

/// Freezing a hidden page (D-075): WebKitGTK has no such call; the page goes on as it is.
/// The engine here does not say how the server answered a page, so no
/// page is ever reported refused and nothing is trimmed (D-145).
#[allow(dead_code)]
pub fn trim_cookies(_webview: &WebView, _url: &str, _step: skanpro_core::cookie_fix::Step, _said: bool, done: Box<dyn FnOnce(Option<skanpro_core::cookie_fix::Trimmed>)>) {
    done(None);
}

pub fn freeze(_webview: &WebView, done: Box<dyn FnOnce(bool)>) {
    done(false);
}

/// (Nothing is ever frozen here, so nothing wakes.)
pub fn resume(_webview: &WebView) {}

/// The system's Downloads folder.
pub fn downloads_folder() -> PathBuf {
    skanpro_core::paths::downloads_dir()
}

pub fn pick_folder(_window: &Window, _start: &Path, done: Box<dyn FnOnce(Option<PathBuf>) + std::marker::Send>) {
    done(None);
}

/// No file dialog here yet; only the extensions page asks for one (D-180),
/// and this engine runs no extensions.
pub fn pick_file(_window: &Window, _start: &Path, _what: &str, _patterns: &str, done: Box<dyn FnOnce(Option<PathBuf>) + std::marker::Send>) {
    done(None);
}

pub fn save_as(_window: &Window, _suggested: &Path, done: Box<dyn FnOnce(Option<PathBuf>) + std::marker::Send>) {
    done(None);
}

pub fn open_file(path: &Path) {
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

pub fn show_in_folder(path: &Path) {
    if let Some(dir) = path.parent() {
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

// ----- saved passwords (D-110) -----
// Linux is where SKANPro is developed, not shipped: the vault's key lies in
// a file only its owner may read, which is enough to work on the rest.

pub fn load_vault_key(file: &Path) -> Option<[u8; 32]> {
    std::fs::read(file).ok()?.try_into().ok()
}

pub fn store_vault_key(file: &Path, key: &[u8; 32]) -> Result<(), String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(file).map_err(|e| e.to_string())?;
    f.write_all(key).map_err(|e| e.to_string())
}

/// Other browsers' keys on Linux: `v10` needs none; the desktop's keyring
/// (for `v11`) is not asked.
pub struct SystemKeys;

impl skanpro_core::import::Keys for SystemKeys {
    fn unprotect(&self, _blob: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn safe_storage(&self, _service: &str, _account: &str) -> Option<Vec<u8>> {
        None
    }
}

pub fn verify(_window: &Window, _message: &str, done: Box<dyn FnOnce(super::Verified) + std::marker::Send>) {
    done(super::Verified::Unavailable);
}

pub fn passkeys() -> Option<Vec<super::Passkey>> {
    None
}

pub fn delete_passkey(_id: &str) -> bool {
    false
}

/// (Windows Hello is Windows'.)
pub fn open_hello_settings() {}
