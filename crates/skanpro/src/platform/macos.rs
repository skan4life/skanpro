//! macOS (WKWebView).

use crate::download::{Action, News, Rule, WryDownloads};
use crate::platform::{Asked, Clear, MenuLine, MenuPlace};
use crate::web::{FrameHook, Judge, Send, WorkerHook};
use std::path::{Path, PathBuf};
use crate::UserEvent;
use skanpro_ui::{FrameMap, Rgba};
use std::rc::Rc;
use std::time::Duration;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::EventLoopProxy;
use winit::platform::macos::WindowAttributesExtMacOS;
use winit::window::{Window, WindowAttributes};
use wry::{NewWindowFeatures, NewWindowResponse, WebView, WebViewBuilder, WebViewBuilderExtMacos, WebViewExtMacOS};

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
/// on WKWebView (D-063).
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
pub struct ViewState {}

/// A script registered with a view.
pub struct ScriptId(());

impl ViewState {
    /// TODO(macOS pass): WebKit on the Mac lets scripts open windows on
    /// their own unless `javaScriptCanOpenWindowsAutomatically` is turned
    /// off in the configuration; until that is done nothing here can tell
    /// a click from an advertisement. Nor is it known yet which button a
    /// click was made with and what was held (`NSEvent` tells), so every
    /// tab that a page asks for opens in front; and WebKit follows a plain
    /// link in place whichever button clicked it.
    pub fn asked(&self) -> Asked {
        Asked { by_user: true, behind: false }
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

/// TODO(macOS pass): SKANPro does not update itself on macOS yet (D-078),
/// so nothing starts with `--wait-for` there.
pub fn wait_for_exit(_pid: u32, _most: Duration) {}

/// TODO(macOS pass): one SKANPro per profile. The system itself keeps an
/// app to one copy and tells it what to open; that is not listened to yet.
pub fn claim_profile(_name: &str, _open: &[String]) -> bool {
    true
}

pub fn listen(_name: &str, _proxy: EventLoopProxy<UserEvent>) {}

pub fn stop_listening() {}

/// The process ends now, as an ordinary exit.
pub fn end_now() -> ! {
    std::process::exit(0)
}

pub fn init() {}

pub fn pump() {}

pub fn idle_wait() -> Option<Duration> {
    None
}

/// Keep the native traffic lights, drop the title bar: our top bar takes
/// its place.
pub fn window_attributes(attrs: WindowAttributes) -> WindowAttributes {
    attrs.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true)
}

pub fn window_created(_window: &Window, _proxy: &EventLoopProxy<UserEvent>) {}

/// Size and place a new window that is not on screen yet. `position` is
/// where its corner was last time; without one the system centres it.
pub fn place(window: &Window, inner: LogicalSize<f64>, position: Option<PhysicalPosition<i32>>) {
    let _ = window.request_inner_size(super::fit_to_monitor(window, inner));
    if let Some(position) = position {
        window.set_outer_position(position);
    }
}

pub fn show(window: &Window, maximized: bool) {
    window.set_maximized(maximized);
    window.set_visible(true);
}

/// The content size to ask for when the window's scale changes, if winit's
/// own answer needs correcting. Only Windows does.
pub fn rescaled_size(_window: &Window, _from: f64, _to: f64) -> Option<PhysicalSize<u32>> {
    None
}

/// TODO(macOS pass): `NSMenu`. Until then the menu button opens the
/// settings, and a tab and the shield have no menu.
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
    false
}

pub fn popup_menu(_window: &Window, _lines: &[MenuLine<'_>], _place: MenuPlace, _button: Option<(f32, f32, f32, f32)>) -> Option<usize> {
    None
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

/// Room for the traffic lights.
pub fn left_inset() -> f32 {
    78.0
}

/// The accent colour the user chose for the system, if it has one.
/// TODO(macOS pass): `NSColor.controlAccentColor`.
pub fn accent(_dark: bool) -> Option<Rgba> {
    None
}

/// A view of the installer's own (`setup.rs`): nothing to add here.
pub fn configure_setup_view(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    builder
}

pub fn configure_webview<'a>(builder: WebViewBuilder<'a>, engine: &Engine, popup: Option<&NewWindowFeatures>) -> WebViewBuilder<'a> {
    let builder = engine.downloads.configure(builder.with_back_forward_navigation_gestures(true));
    match popup {
        Some(features) => builder.with_webview_configuration(features.opener.target_configuration.clone()),
        None => builder,
    }
}

/// TODO(macOS pass): a page closing itself (`window.close()`, which
/// WebKit reports as `webViewDidClose`) does not reach us through wry, so
/// the tab of a sign-in window stays open after it is done.
///
/// TODO(macOS pass): Shield. WebKit takes the network rules as a compiled
/// `WKContentRuleList` and the page scripts as `WKUserScript`s; neither is
/// wired up yet, so nothing is blocked on the Mac.
pub fn webview_created(_webview: &WebView, _engine: &Engine, _send: &Send, _state: &Rc<ViewState>, _on_frame: FrameHook) {}

pub fn watch_requests(_webview: &WebView, _state: &Rc<ViewState>, _judge: Judge) {}

pub fn when_script_ready(_state: &Rc<ViewState>, _site: &str, _what: &'static str, then: Box<dyn FnOnce()>) {
    then();
}

pub fn await_script(_state: &Rc<ViewState>, _site: &str) {}

pub fn add_script(_state: &ViewState, _site: &str, _source: &str) -> Option<ScriptId> {
    None
}

pub fn remove_script(_state: &ViewState, _id: ScriptId) {}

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
    NewWindowResponse::Create { webview: webview.webview().into_super() }
}

/// TODO(macOS pass): call `-[WKWebView stopLoading]` natively.
pub fn stop(webview: &WebView) {
    let _ = webview.evaluate_script("window.stop()");
}

/// On macOS the window only loses the keyboard to another window or app;
/// a page taking it inside the window is reported by the page itself.
pub fn focus_went_to_page(_window: &Window) -> bool {
    false
}

/// Only used where the dock floats (Windows): here the shell's surface
/// covers the whole window.
pub fn fill_below(_window: &Window, _top: u32, _colour: u32) {}

/// When the screen refreshes, where the system says (Windows): here a
/// timer at the screen's rate paces the frames.
pub fn refresh() -> Option<(std::time::Instant, Duration)> {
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

/// Clear what WebKit keeps of the pages since `since` (Unix seconds; 0:
/// all time). The store is the one all views share. The type names are
/// WebKit's constants, whose values are their own names.
pub fn clear_data(webview: &WebView, what: Clear, since: u64, done: Box<dyn FnOnce(bool)>) {
    use objc2_foundation::{NSDate, NSSet, NSString};
    let mut kinds: Vec<&str> = Vec::new();
    if what.cookies {
        kinds.extend([
            "WKWebsiteDataTypeCookies",
            "WKWebsiteDataTypeLocalStorage",
            "WKWebsiteDataTypeSessionStorage",
            "WKWebsiteDataTypeIndexedDBDatabases",
            "WKWebsiteDataTypeWebSQLDatabases",
            "WKWebsiteDataTypeServiceWorkerRegistrations",
            "WKWebsiteDataTypeOfflineWebApplicationCache",
        ]);
    }
    if what.cache {
        kinds.extend(["WKWebsiteDataTypeDiskCache", "WKWebsiteDataTypeMemoryCache", "WKWebsiteDataTypeFetchCache"]);
    }
    if kinds.is_empty() {
        done(true);
        return;
    }
    let names: Vec<objc2::rc::Retained<NSString>> = kinds.iter().map(|k| NSString::from_str(k)).collect();
    let refs: Vec<&NSString> = names.iter().map(|n| &**n).collect();
    let types = NSSet::from_slice(&refs);
    let done = std::cell::Cell::new(Some(done));
    let block = block2::RcBlock::new(move || {
        if let Some(done) = done.take() {
            done(true);
        }
    });
    unsafe {
        let date = NSDate::dateWithTimeIntervalSince1970(since as f64);
        let store = webview.webview().configuration().websiteDataStore();
        store.removeDataOfTypes_modifiedSince_completionHandler(&types, &date, &block);
    }
}

/// TODO(macOS pass): `NSOpenPanel` as a sheet on the window.
pub fn has_file_dialogs() -> bool {
    false
}

/// The engine's cookies for addresses (D-120): not asked of this engine
/// yet, so video downloads go without them here.
pub fn cookies(_webview: &WebView, _urls: Vec<String>, done: crate::platform::CookiesDone) {
    done(Vec::new())
}

/// Freezing a hidden page (D-075): WKWebView has no such call; the page goes on as it is.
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

/// The system's Downloads folder (`~/Downloads` on every Mac).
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
    let _ = std::process::Command::new("/usr/bin/open").arg(path).spawn();
}

/// Finder, with the file selected.
pub fn show_in_folder(path: &Path) {
    let _ = std::process::Command::new("/usr/bin/open").arg("-R").arg(path).spawn();
}

// ----- saved passwords (D-110) -----

/// The keychain's entry for the vault's key: one per profile folder.
fn keychain_account(file: &Path) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(file.as_os_str().as_encoded_bytes());
    digest.iter().take(12).map(|b| format!("{b:02x}")).collect()
}

const KEYCHAIN_SERVICE: &str = "SKANPro Safe Storage";

/// The vault's key, from the keychain (which only this user's programs
/// may read, and which may ask the person first).
pub fn load_vault_key(file: &Path) -> Option<[u8; 32]> {
    security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, &keychain_account(file)).ok()?.try_into().ok()
}

pub fn store_vault_key(file: &Path, key: &[u8; 32]) -> Result<(), String> {
    security_framework::passwords::set_generic_password(KEYCHAIN_SERVICE, &keychain_account(file), key).map_err(|e| e.to_string())
}

/// What other browsers' keys need on macOS: their entries in the keychain.
pub struct SystemKeys;

impl skanpro_core::import::Keys for SystemKeys {
    fn unprotect(&self, _blob: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn safe_storage(&self, service: &str, account: &str) -> Option<Vec<u8>> {
        security_framework::passwords::get_generic_password(service, account).ok()
    }
}

/// Touch ID or the login password are not asked for yet on macOS.
pub fn verify(_window: &Window, _message: &str, done: Box<dyn FnOnce(super::Verified) + std::marker::Send>) {
    done(super::Verified::Unavailable);
}

/// macOS keeps its passkeys in iCloud Keychain, which no program lists.
pub fn passkeys() -> Option<Vec<super::Passkey>> {
    None
}

pub fn delete_passkey(_id: &str) -> bool {
    false
}

/// (Windows Hello is Windows'.)
pub fn open_hello_settings() {}
