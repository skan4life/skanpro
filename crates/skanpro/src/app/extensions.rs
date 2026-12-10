//! The window's side of extensions (D-079): the puzzle button and its
//! panel, the offer on an extension's page in a store, the question before
//! one is added, the engine's list kept in step with SKANPro's, the
//! extensions page, an extension's window under the button, newer
//! versions going in, and the person's own extensions from a folder or a
//! file (D-180).

use super::*;
use crate::ext::manifest::{self, Warning};
use crate::ext::store::{Store, Stores};
use crate::ext::{self, EngineAnswer, EngineExtension, Installed, News, Order, Registry, Staged, Waiting, Worker};
use crate::web::{PopupEvent, POPUP_MAX, POPUP_MIN};
use skanpro_ui::{AddPill, ExtInfo, ExtPart, ExtRow, PillState};
use std::path::{Path, PathBuf};

/// An extension's window that has not said how big it is by then is shown
/// at `POPUP_FALLBACK`.
const POPUP_WAIT: Duration = Duration::from_millis(1500);
const POPUP_FALLBACK: (f64, f64) = (360.0, 480.0);
/// The engine's version, for the stores, when it does not say.
const ENGINE_GUESS: &str = "143.0.0.0";
/// Where "find more" goes.
const STORE_HOME: &str = "https://chromewebstore.google.com/";
/// Where "find themes" goes (D-082).
const STORE_THEMES: &str = "https://chromewebstore.google.com/category/themes";
/// After a removal, how long and how often to look for a window of the
/// engine's own that the extension's page for its removal came in.
const STRAY_WATCH: Duration = Duration::from_secs(8);
const STRAY_EVERY: Duration = Duration::from_millis(150);

/// What was asked of the engine, waiting for its answer.
enum Call {
    /// Its list, at the start: SKANPro's is made to agree with it.
    Start,
    /// Adding an extension: a new one (the person said yes), or a newer
    /// version of one.
    Add { staged: Box<Staged>, new: bool },
    /// Adding one again that the engine no longer had.
    Again { id: String },
    Enable { id: String, on: bool },
    Remove { id: String },
    /// Taking away one that SKANPro does not know of.
    Drop { id: String },
}

/// A removal under way: the engine opens the page the extension named for
/// it (`chrome.runtime.setUninstallURL`) in a window of its own, outside
/// SKANPro (run 29). That window is closed and the page opened in a tab, as
/// Chrome opens it.
struct Stray {
    id: String,
    /// The engine's windows before the removal.
    before: Vec<isize>,
    /// The page, as the engine's preferences hold it (none if they were
    /// not written yet: the engine's window then stays).
    url: Option<String>,
    until: Instant,
    next: Instant,
}

/// One of the person's own that just went in (D-180).
struct OwnDone {
    id: String,
    name: String,
    /// Loaded again, rather than new.
    again: bool,
}

/// The extension window open now.
struct Open {
    number: u64,
    id: String,
    /// Shown, at the size its page asked for (or the fallback).
    shown: bool,
    /// When it is shown even without a size.
    show_by: Instant,
}

pub(super) struct Extensions {
    registry: Registry,
    stores: Stores,
    worker: Option<Worker>,
    calls: HashMap<u64, Call>,
    next: u64,
    /// The engine has said what it has.
    ready: bool,
    /// It could not say: this engine has no extensions (too old a
    /// WebView2), so there is no button, offer or page for them.
    broken: bool,
    /// Fetched and unpacked: the panel asks the person.
    asking: Option<Staged>,
    /// Being fetched for adding, how far along (bytes, and the size).
    fetching: HashMap<String, (u64, Option<u64>)>,
    /// The last try to add one failed: which, and why.
    failed: Option<(String, String)>,
    /// Newer versions that go in by themselves once the engine is ready.
    updates: Vec<Staged>,
    /// Each extension's icon, for the panel.
    icons: HashMap<String, Option<Rc<skanpro_ui::Pixmap>>>,
    /// And for the extensions page, by version: read and made into a PNG
    /// once, not each time the page is shown again.
    page_icons: std::cell::RefCell<HashMap<String, (String, Option<String>)>>,
    /// The size each extension's window last had.
    sizes: HashMap<String, (f64, f64)>,
    open: Option<Open>,
    /// A look for newer versions is under way (the page says so).
    looking: bool,
    /// What the trace last said of the offer.
    traced_pill: String,
    /// The engine's profile, where it keeps its preferences.
    profile: PathBuf,
    stray: Option<Stray>,
    /// The person's own extensions (D-180): the one being copied now, from
    /// where.
    own_busy: Option<PathBuf>,
    /// The last one that could not go in: from where, and why.
    own_failed: Option<(PathBuf, String)>,
    /// How many went in, and the last one: the page says so each time the
    /// count moves, and brings its card into sight.
    own_done: (u64, Option<OwnDone>),
    /// Copied before the engine said what it has: added once it has.
    own_waiting: Vec<Staged>,
    /// Where the last dialog found one, for the next dialog to start.
    own_dir: Option<PathBuf>,
}

/// Extensions in this window: never in an incognito one, and only where
/// the engine runs them.
pub(super) fn start(args: &Args, incognito: bool, dirs: &DataDirs) -> Option<Extensions> {
    if incognito || !platform::has_extensions() {
        return None;
    }
    Some(Extensions {
        registry: Registry::load(dirs.root.join(ext::FOLDER)),
        stores: Stores::with_local(args.extension_store.as_deref()),
        worker: None,
        calls: HashMap::new(),
        next: 1,
        ready: false,
        broken: false,
        asking: None,
        fetching: HashMap::new(),
        failed: None,
        updates: Vec::new(),
        icons: HashMap::new(),
        page_icons: Default::default(),
        sizes: HashMap::new(),
        open: None,
        looking: false,
        traced_pill: String::new(),
        profile: dirs.webview().join("EBWebView").join("Default"),
        stray: None,
        own_busy: None,
        own_failed: None,
        own_done: (0, None),
        own_waiting: Vec::new(),
        own_dir: None,
    })
}

/// What an extension may do, in the person's words, one sentence each.
pub(super) fn warning_words(i18n: &I18n, warnings: &[Warning]) -> Vec<String> {
    warnings
        .iter()
        .map(|warning| match warning {
            Warning::Sites(sites) => {
                let shown = sites.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                if sites.len() > 3 {
                    i18n.tf("ext.perm.sites_more", &[("sites", &shown), ("n", &(sites.len() - 3).to_string())])
                } else {
                    i18n.tf("ext.perm.sites", &[("sites", &shown)])
                }
            }
            other => i18n.t(match other {
                Warning::AllSites => "ext.perm.all_sites",
                Warning::History => "ext.perm.history",
                Warning::Tabs => "ext.perm.tabs",
                Warning::Downloads => "ext.perm.downloads",
                Warning::ClipboardRead => "ext.perm.clipboard_read",
                Warning::ClipboardWrite => "ext.perm.clipboard_write",
                Warning::Notifications => "ext.perm.notifications",
                Warning::Location => "ext.perm.location",
                Warning::Native => "ext.perm.native",
                Warning::Management => "ext.perm.management",
                Warning::Privacy => "ext.perm.privacy",
                Warning::Block => "ext.perm.block",
                Warning::Debugger => "ext.perm.debugger",
                Warning::TopSites => "ext.perm.top_sites",
                Warning::ContentSettings => "ext.perm.content_settings",
                Warning::Capture => "ext.perm.capture",
                Warning::Bookmarks => "ext.perm.bookmarks",
                Warning::Sites(_) => unreachable!(),
            })
            .to_string(),
        })
        .collect()
}

/// Why an extension could not be added, as a key of the person's words.
/// The reasons come in English from the worker and the engine.
pub(super) fn reason_key(why: &str) -> &'static str {
    let why = why.to_lowercase();
    if why.contains("connection") || why.contains("in time") || why.starts_with("fetching") {
        "ext.why.network"
    } else if why.contains("larger than") {
        "ext.why.too_big"
    } else if why.contains("store") {
        "ext.why.store"
    } else if why.contains("engine") {
        "ext.why.engine"
    } else {
        "ext.why.package"
    }
}

/// Why an extension of the person's own could not go in (D-180), as a key
/// of the person's words. The reasons come in English from `ext::own`, the
/// manifest's reader and the engine.
pub(super) fn own_reason_key(why: &str) -> &'static str {
    let why = why.to_lowercase();
    if why.contains("manifest v2") {
        "ext.own.why.mv2"
    } else if why.contains("engine") {
        "ext.why.engine"
    } else if why.contains("not there") {
        "ext.own.why.gone"
    } else if why.starts_with("not an extension") {
        "ext.own.why.kind"
    } else if why.contains("no manifest.json") {
        "ext.own.why.no_manifest"
    } else if why.contains("manifest") || why.contains("no name") || why.contains("no version") {
        "ext.own.why.manifest"
    } else if why.contains("larger than") {
        "ext.why.too_big"
    } else if ["copying", "reading", "making", "putting", "writing"].iter().any(|w| why.starts_with(w)) {
        "ext.own.why.copy"
    } else {
        "ext.own.why.package"
    }
}

/// The manifest version an unpacked extension says it is written for.
fn manifest_version(folder: &Path) -> Option<u64> {
    let text = std::fs::read_to_string(folder.join("manifest.json")).ok()?;
    manifest::lenient_json(&text).ok()?.get("manifest_version")?.as_u64()
}

/// An extension's icon, from its folder.
fn read_icon(folder: &Path, icons: &[(u32, String)], px: u32) -> Option<skanpro_ui::Pixmap> {
    let file = manifest::icon_for(icons, px)?;
    let bytes = std::fs::read(folder.join(file)).ok()?;
    skanpro_ui::decode_icon(&bytes)
}

fn store_name(store: Store) -> &'static str {
    match store {
        Store::Chrome => "chrome",
        Store::Edge => "edge",
        Store::Local => "local",
        Store::Own => "own",
    }
}

impl App {
    /// The engine runs: the button comes, the worker starts, and the
    /// engine is asked what it has.
    pub(super) fn begin_extensions(&mut self) {
        let Some(ext) = &mut self.extensions else { return };
        let engine = self.ui.as_ref().and_then(|ui| ui.host.engine_version()).unwrap_or_else(|| ENGINE_GUESS.to_string());
        let setup = ext::Setup { dir: ext.registry.dir.clone(), stores: ext.stores.clone(), engine, lang: self.i18n.lang().to_string(), updates: !self.args.no_updates };
        let proxy = self.proxy.clone();
        ext.worker = Some(Worker::start(setup, move |news| {
            let _ = proxy.send_event(UserEvent::Extensions(Box::new(news)));
        }));
        if let Some(ui) = &mut self.ui {
            ui.shell.set_extensions_button(true);
        }
        self.engine_call(Call::Start);
        self.refresh_add_pill();
    }

    /// Ask the engine; its answer comes as `UserEvent::Engine`.
    fn engine_call(&mut self, call: Call) {
        let (Some(ext), Some(ui)) = (&mut self.extensions, &self.ui) else { return };
        let number = ext.next;
        ext.next += 1;
        let proxy = self.proxy.clone();
        let tell = move |answer: EngineAnswer| {
            let _ = proxy.send_event(UserEvent::Engine(number, answer));
        };
        let Some(view) = ui.host.any_view() else {
            ext.calls.insert(number, call);
            let why = "there is no page to reach the engine through".to_string();
            let answer = match ext.calls.get(&number) {
                Some(Call::Start) => EngineAnswer::List(Err(why)),
                Some(Call::Add { .. } | Call::Again { .. }) => EngineAnswer::Added(Err(why)),
                _ => EngineAnswer::Done(Err(why)),
            };
            tell(answer);
            return;
        };
        match &call {
            Call::Start => platform::list_extensions(view, Box::new(move |r| tell(EngineAnswer::List(r)))),
            Call::Add { staged, .. } => platform::add_extension(view, &staged.folder, Box::new(move |r| tell(EngineAnswer::Added(r)))),
            Call::Again { id } => match ext.registry.get(id).map(|e| ext.registry.folder(e)) {
                Some(folder) => platform::add_extension(view, &folder, Box::new(move |r| tell(EngineAnswer::Added(r)))),
                None => tell(EngineAnswer::Added(Err("not in the list".into()))),
            },
            Call::Enable { id, on } => platform::enable_extension(view, id, *on, Box::new(move |r| tell(EngineAnswer::Done(r)))),
            Call::Remove { id } | Call::Drop { id } => {
                let now = Instant::now();
                ext.stray = Some(Stray {
                    id: id.clone(),
                    before: platform::engine_windows(view).into_iter().map(|w| w.handle).collect(),
                    url: ext::uninstall_url(&ext.profile, id),
                    until: now + STRAY_WATCH,
                    next: now + STRAY_EVERY,
                });
                platform::remove_extension(view, id, Box::new(move |r| tell(EngineAnswer::Done(r))))
            }
        }
        ext.calls.insert(number, call);
    }

    /// The engine answered a call.
    pub(super) fn on_engine(&mut self, number: u64, answer: EngineAnswer) {
        let Some(ext) = &mut self.extensions else { return };
        let Some(call) = ext.calls.remove(&number) else { return };
        match (call, answer) {
            (Call::Start, EngineAnswer::List(Ok(list))) => self.engine_has(list),
            (Call::Start, EngineAnswer::List(Err(why))) => {
                trace::note(&format!("ext-engine\tfailed\t{why}"));
                ext.broken = true;
                if let Some(ui) = &mut self.ui {
                    ui.shell.set_extensions_button(false);
                }
                self.extensions_changed();
            }
            (Call::Add { staged, new }, EngineAnswer::Added(result)) => self.added(*staged, new, result),
            (Call::Again { id }, EngineAnswer::Added(result)) => match result {
                Ok(_) => trace::note(&format!("ext-again\t{id}")),
                Err(why) => trace::note(&format!("ext-again\t{id}\tfailed\t{why}")),
            },
            (Call::Enable { id, on }, EngineAnswer::Done(result)) => {
                match result {
                    Ok(()) => {
                        if let Some(e) = ext.registry.get_mut(&id) {
                            e.enabled = on;
                        }
                        ext.registry.save();
                        trace::note(&format!("ext-enabled\t{id}\t{on}"));
                    }
                    Err(why) => trace::note(&format!("ext-enabled\t{id}\tfailed\t{why}")),
                }
                self.extensions_changed();
            }
            (Call::Remove { id }, EngineAnswer::Done(result)) => {
                // Gone from the engine, or never there: gone from the list.
                if let Err(why) = &result {
                    trace::note(&format!("ext-removed\t{id}\tengine\t{why}"));
                }
                ext.registry.remove(&id);
                ext.registry.save();
                ext.icons.remove(&id);
                ext.page_icons.borrow_mut().remove(&id);
                trace::note(&format!("ext-removed\t{id}"));
                self.sweep_extensions();
                self.extensions_changed();
            }
            (Call::Drop { id }, EngineAnswer::Done(result)) => trace::note(&format!("ext-dropped\t{id}\t{}", if result.is_ok() { "ok" } else { "failed" })),
            _ => {}
        }
    }

    /// The engine's own list at the start: SKANPro's agrees with it. What
    /// the engine lost is added again from its folder; what SKANPro put
    /// there and no longer knows of (it has a folder of SKANPro's, as one
    /// added just before a crash has) is taken away; on and off are as the
    /// engine says. The engine's own (its PDF viewer and the like, listed
    /// even in a new profile) are left alone: they are not SKANPro's to
    /// remove, and the engine refuses anyway.
    fn engine_has(&mut self, list: Vec<EngineExtension>) {
        let Some(ext) = &mut self.extensions else { return };
        let mut again = Vec::new();
        let mut gone = Vec::new();
        for installed in &mut ext.registry.list {
            match list.iter().find(|e| e.id == installed.id) {
                Some(engine) => installed.enabled = engine.enabled,
                None if ext.registry.dir.join(&installed.folder).join("manifest.json").is_file() => again.push(installed.id.clone()),
                None => gone.push(installed.id.clone()),
            }
        }
        for id in &gone {
            ext.registry.remove(id);
        }
        let (unknown, other): (Vec<String>, Vec<String>) =
            list.iter().filter(|e| ext.registry.get(&e.id).is_none()).map(|e| e.id.clone()).partition(|id| ext.registry.dir.join(id).is_dir());
        ext.ready = true;
        ext.registry.save();
        trace::note(&format!("ext-engine\t{}\tagain {}\tunknown {}\tgone {}\tother {}", list.len(), again.len(), unknown.len(), gone.len(), other.len()));
        let updates = std::mem::take(&mut ext.updates);
        for id in again {
            self.engine_call(Call::Again { id });
        }
        for id in unknown {
            self.engine_call(Call::Drop { id });
        }
        for staged in updates {
            self.engine_call(Call::Add { staged: Box::new(staged), new: false });
        }
        let own = self.extensions.as_mut().map(|ext| std::mem::take(&mut ext.own_waiting)).unwrap_or_default();
        for staged in own {
            self.own_to_engine(staged);
        }
        self.sweep_extensions();
        self.extensions_changed();
    }

    /// Folders no longer in use go, away from the main thread (the engine
    /// may still hold some files of a version it just let go: those go at
    /// a later start).
    fn sweep_extensions(&self) {
        let Some(ext) = &self.extensions else { return };
        let copy = Registry { dir: ext.registry.dir.clone(), list: ext.registry.list.clone() };
        let _ = std::thread::Builder::new().name("skanpro-ext-sweep".into()).spawn(move || copy.sweep());
    }

    /// The engine took an extension in, or would not.
    fn added(&mut self, staged: Staged, new: bool, result: Result<EngineExtension, String>) {
        let Some(ext) = &mut self.extensions else { return };
        let result = result.and_then(|engine| {
            if engine.id == staged.id {
                Ok(engine)
            } else {
                Err(format!("the engine gave it another id ({})", engine.id))
            }
        });
        let own = staged.store == Store::Own;
        match result {
            Ok(_) => {
                let before = ext.registry.get(&staged.id).map(|e| e.enabled);
                let enabled = if new { true } else { before.unwrap_or(true) };
                ext.registry.put(Installed::from_staged(&staged, enabled));
                ext.registry.save();
                ext.icons.remove(&staged.id);
                if ext.failed.as_ref().is_some_and(|(id, _)| *id == staged.id) {
                    ext.failed = None;
                }
                trace::note(&format!("{}\t{}\t{}", if new { "ext-added" } else { "ext-updated" }, staged.id, staged.manifest.version));
                if own {
                    ext.own_failed = None;
                    ext.own_done = (ext.own_done.0 + 1, Some(OwnDone { id: staged.id.clone(), name: staged.manifest.name.clone(), again: !new }));
                }
                // Its window shows a page of the version that just went.
                if !new && ext.open.as_ref().is_some_and(|o| o.id == staged.id) {
                    self.close_ext_popup("a new version");
                }
                if !enabled {
                    // The engine turns a new version on.
                    self.engine_call(Call::Enable { id: staged.id.clone(), on: false });
                }
                self.sweep_extensions();
                // One of the person's own is added on the extensions page,
                // which shows it there: the panel would cover it.
                if new && !own {
                    let info = self.ext_list_info();
                    let opened = self.ui.as_mut().is_some_and(|ui| ui.shell.open_extensions(info));
                    if opened {
                        self.trace_ext_panel();
                    }
                }
            }
            Err(why) => {
                trace::note(&format!("ext-add-failed\t{}\t{why}", staged.id));
                // An engine that no longer runs extensions written for
                // Manifest V2 refuses one without saying why: the
                // developer is told.
                let why = if own && manifest_version(&staged.folder) == Some(2) { format!("{why}; manifest v2") } else { why };
                let folder = staged.folder.clone();
                let _ = std::thread::Builder::new().name("skanpro-ext-sweep".into()).spawn(move || std::fs::remove_dir_all(folder));
                if own {
                    ext.own_failed = Some((staged.source.clone().unwrap_or_default(), why));
                } else if new {
                    ext.failed = Some((staged.id.clone(), why));
                    self.show_ext_failed();
                } else if let Some(e) = ext.registry.get_mut(&staged.id) {
                    // A version that waited for the person and would not go in.
                    if e.waiting.as_ref().is_some_and(|w| w.folder == staged.folder_name) {
                        e.waiting = None;
                        ext.registry.save();
                    }
                }
            }
        }
        self.extensions_changed();
    }

    /// The worker has news.
    pub(super) fn on_extensions(&mut self, news: News) {
        let Some(ext) = &mut self.extensions else { return };
        match news {
            News::Fetching { id, done, size } => {
                if let Some(at) = ext.fetching.get_mut(&id) {
                    *at = (done, size);
                }
            }
            News::Ready(staged) => {
                ext.fetching.remove(&staged.id);
                if ext.registry.get(&staged.id).is_some() {
                    // Added another way meanwhile.
                    let _ = std::fs::remove_dir_all(&staged.folder);
                } else {
                    if let Some(old) = ext.asking.replace(staged) {
                        let _ = std::fs::remove_dir_all(&old.folder);
                    }
                    self.ask_about_staged();
                }
            }
            News::Update(staged) => {
                if ext.ready {
                    self.engine_call(Call::Add { staged: Box::new(staged), new: false });
                } else {
                    ext.updates.push(staged);
                }
            }
            News::Waiting(staged) => {
                if let Some(e) = ext.registry.get_mut(&staged.id) {
                    e.waiting = Some(Waiting { version: staged.manifest.version.clone(), warnings: staged.manifest.warnings.clone(), folder: staged.folder_name.clone() });
                    ext.registry.save();
                }
                self.extensions_changed();
            }
            News::Failed { id, why } => {
                if ext.fetching.remove(&id).is_some() {
                    ext.failed = Some((id, why));
                    self.show_ext_failed();
                }
            }
            News::Looked => {
                ext.looking = false;
                self.extensions_changed();
            }
            News::Own(staged) => {
                ext.own_busy = None;
                if let Some(dir) = staged.source.as_ref().and_then(|s| s.parent()) {
                    ext.own_dir = Some(dir.to_path_buf());
                }
                if staged.theme.is_some() {
                    // A theme of the person's own: used at once, as one from
                    // the store is once the person says yes (D-082).
                    self.use_store_theme(staged);
                } else if ext.ready {
                    self.own_to_engine(staged);
                } else {
                    ext.own_waiting.push(staged);
                }
                self.extensions_changed();
            }
            News::OwnFailed { source, why } => {
                ext.own_busy = None;
                ext.own_failed = Some((source, why));
                self.extensions_changed();
            }
        }
        self.refresh_add_pill();
    }

    // ----- the person's own (D-180) -----

    /// An extension of the person's own, copied: to the engine, as a new
    /// one or in place of the copy before.
    fn own_to_engine(&mut self, staged: Staged) {
        let Some(ext) = &self.extensions else { return };
        let new = ext.registry.get(&staged.id).is_none();
        self.engine_call(Call::Add { staged: Box::new(staged), new });
    }

    /// "Load unpacked" (`folder`) or "Add from a file" on the extensions
    /// page: the system's dialog, in developer mode only.
    fn pick_own(&mut self, folder: bool) {
        let (Some(ext), Some(ui)) = (&self.extensions, &self.ui) else { return };
        if ext.broken || !self.settings.ext_developer || ext.own_busy.is_some() {
            return;
        }
        let start = ext.own_dir.clone().unwrap_or_else(platform::downloads_folder);
        let proxy = self.proxy.clone();
        let done: Box<dyn FnOnce(Option<PathBuf>) + Send> = Box::new(move |path| {
            let _ = proxy.send_event(UserEvent::ExtPicked(path));
        });
        trace::note(&format!("ext-own-asked\t{}", if folder { "folder" } else { "file" }));
        if folder {
            platform::pick_folder(&ui.window, &start, done);
        } else {
            platform::pick_file(&ui.window, &start, self.i18n.t("ext.own.file_kind"), "*.crx;*.zip", done);
        }
    }

    /// The dialog's answer.
    pub(super) fn ext_picked(&mut self, path: Option<PathBuf>) {
        trace::note(&format!("ext-own-picked\t{}", path.as_ref().map_or_else(|| "-".to_string(), |p| p.display().to_string())));
        if let Some(path) = path {
            self.load_own(path);
        }
    }

    /// Copies the person's extension at `source` for the engine (the
    /// worker does it), new or again.
    fn load_own(&mut self, source: PathBuf) {
        let Some(ext) = &mut self.extensions else { return };
        let Some(worker) = &ext.worker else { return };
        ext.own_failed = None;
        ext.own_busy = Some(source.clone());
        worker.send(Order::Own { source });
        self.extensions_changed();
    }

    /// What the extensions page shows of the person's own.
    fn own_view(&self, ext: &Extensions) -> Value {
        let failed = ext.own_failed.as_ref().map(|(source, why)| {
            json!({
                "source": source.to_string_lossy(),
                "name": source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                "why": self.i18n.t(own_reason_key(why)),
                "detail": why,
            })
        });
        json!({
            "busy": ext.own_busy.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "failed": failed,
            "done": ext.own_done.0,
            "last": ext.own_done.1.as_ref().map(|d| d.name.as_str()),
            "id": ext.own_done.1.as_ref().map(|d| d.id.as_str()),
            "again": ext.own_done.1.as_ref().is_some_and(|d| d.again),
        })
    }

    /// Something about the extensions changed: the panel and the pages
    /// show it.
    fn extensions_changed(&mut self) {
        if matches!(self.ui.as_ref().and_then(|ui| ui.shell.extensions_open()), Some(ExtInfo::List { .. })) {
            let info = self.ext_list_info();
            if let Some(ui) = &mut self.ui {
                ui.shell.update_extensions(info);
            }
        }
        let pages: Vec<TabId> = self.tabs.tabs().iter().filter(|t| omnibox::internal_page(&t.url) == Some("extensions")).map(|t| t.id).collect();
        for id in pages {
            self.boot_page(id);
        }
        self.refresh_add_pill();
    }

    // ----- the offer on a store's page -----

    fn add_pill(&self) -> Option<AddPill> {
        let ext = self.extensions.as_ref().filter(|ext| !ext.broken)?;
        let url = self.tabs.active_tab()?.url.as_str();
        let (_, id) = ext.stores.listing(url)?;
        let say = |key: &str| self.i18n.t(key).to_string();
        Some(if self.settings.store_theme.as_ref().is_some_and(|t| t.id == id) {
            AddPill { label: say("theme.pill.on"), state: PillState::Done }
        } else if ext.registry.get(&id).is_some() {
            AddPill { label: say("ext.pill.added"), state: PillState::Done }
        } else if let Some((done, size)) = ext.fetching.get(&id) {
            let fraction = size.filter(|s| *s > 0).map(|s| (*done as f32 / s as f32).min(1.0));
            AddPill { label: say("ext.pill.fetching"), state: PillState::Busy(fraction) }
        } else if ext.failed.as_ref().is_some_and(|(failed, _)| *failed == id) {
            AddPill { label: say("ext.pill.retry"), state: PillState::Retry }
        } else {
            AddPill { label: say("ext.pill.add"), state: PillState::Offer }
        })
    }

    /// The offer says what is true now for the page in front.
    pub(super) fn refresh_add_pill(&mut self) {
        if self.extensions.is_none() {
            return;
        }
        let pill = self.add_pill();
        if trace::on() {
            let said = pill.as_ref().map_or("none".to_string(), |p| format!("{:?}", p.state).to_lowercase());
            if let Some(ext) = &mut self.extensions {
                if said != ext.traced_pill {
                    trace::note(&format!("ext-pill\t{said}"));
                    ext.traced_pill = said;
                }
            }
        }
        if let Some(ui) = &mut self.ui {
            ui.shell.set_add_pill(pill);
        }
    }

    /// "Add to SKANPro" was pressed.
    pub(super) fn add_extension_pressed(&mut self) {
        let Some(ext) = &mut self.extensions else { return };
        let Some((store, id)) = self.tabs.active_tab().and_then(|t| ext.stores.listing(&t.url)) else { return };
        trace::note(&format!("ext-pressed\t{id}"));
        if self.settings.store_theme.as_ref().is_some_and(|t| t.id == id) {
            // The theme in use: where to change or undo it.
            return self.open_internal("settings");
        }
        if ext.registry.get(&id).is_some() {
            return self.extensions_button();
        }
        if ext.asking.as_ref().is_some_and(|s| s.id == id) {
            return self.ask_about_staged();
        }
        if ext.fetching.contains_key(&id) {
            return;
        }
        let Some(worker) = &ext.worker else { return };
        ext.failed = None;
        ext.fetching.insert(id.clone(), (0, None));
        worker.send(Order::Fetch { store, id });
        self.refresh_add_pill();
    }

    // ----- the panel -----

    fn ext_icon(&mut self, id: &str) -> Option<Rc<skanpro_ui::Pixmap>> {
        let ext = self.extensions.as_mut()?;
        if let Some(icon) = ext.icons.get(id) {
            return icon.clone();
        }
        let installed = ext.registry.get(id)?;
        let icon = read_icon(&ext.registry.folder(installed), &installed.icons, 32).map(Rc::new);
        ext.icons.insert(id.to_string(), icon.clone());
        icon
    }

    fn ext_list_info(&mut self) -> ExtInfo {
        let ids: Vec<String> = self.extensions.as_ref().map(|ext| ext.registry.list.iter().map(|e| e.id.clone()).collect()).unwrap_or_default();
        let mut rows = Vec::new();
        for id in ids {
            let icon = self.ext_icon(&id);
            let Some(e) = self.extensions.as_ref().and_then(|ext| ext.registry.get(&id)) else { continue };
            rows.push(ExtRow { id: e.id.clone(), name: e.name.clone(), note: if e.enabled { String::new() } else { self.i18n.t("ext.off").to_string() }, icon, on: e.enabled });
        }
        let say = |key: &str| self.i18n.t(key).to_string();
        ExtInfo::List { title: say("ext.title"), rows, empty: say("ext.empty"), manage: say("ext.manage"), store: say("ext.find_more") }
    }

    fn ext_ask_info(&self, staged: &Staged) -> ExtInfo {
        let m = &staged.manifest;
        let say = |key: &str| self.i18n.t(key).to_string();
        if let Some(theme) = &staged.theme {
            // A theme (D-082): what changes, and where to undo it.
            let mut lines = vec![say("theme.ask.bars"), say("theme.ask.pages")];
            if theme.picture.is_some() {
                lines.push(say("theme.ask.picture"));
            }
            return ExtInfo::Ask {
                icon: skanpro_ui::decode_icon(&theme.preview).map(Rc::new),
                title: self.i18n.tf("theme.ask.title", &[("name", &m.name)]),
                intro: say("theme.ask.intro"),
                lines,
                note: say("theme.ask.undo"),
                cancel: say("ext.ask.cancel"),
                confirm: say("theme.ask.use"),
            };
        }
        let lines = warning_words(&self.i18n, &m.warnings);
        let icon = read_icon(&staged.folder, &m.icons, 48).map(Rc::new);
        ExtInfo::Ask {
            icon,
            title: self.i18n.tf("ext.ask.title", &[("name", &m.name)]),
            intro: say(if lines.is_empty() { "ext.ask.nothing" } else { "ext.ask.can" }),
            lines,
            note: if m.partly { say("ext.ask.partly") } else { String::new() },
            cancel: say("ext.ask.cancel"),
            confirm: say("ext.ask.add"),
        }
    }

    /// The panel asks the person about the extension just fetched.
    fn ask_about_staged(&mut self) {
        let Some(staged) = self.extensions.as_ref().and_then(|ext| ext.asking.clone()) else { return };
        self.close_ext_popup("panel");
        let info = self.ext_ask_info(&staged);
        let opened = self.ui.as_mut().is_some_and(|ui| ui.shell.open_extensions(info));
        if opened {
            self.trace_ext_panel();
        }
    }

    fn show_ext_failed(&mut self) {
        let Some((_, why)) = self.extensions.as_ref().and_then(|ext| ext.failed.clone()) else { return };
        let info = ExtInfo::Failed { title: self.i18n.t("ext.failed.title").to_string(), why: self.i18n.t(reason_key(&why)).to_string(), close: self.i18n.t("ext.failed.close").to_string() };
        self.close_ext_popup("panel");
        let opened = self.ui.as_mut().is_some_and(|ui| ui.shell.open_extensions(info));
        if opened {
            self.trace_ext_panel();
        }
    }

    /// The puzzle button: the question again if one is waiting, else the
    /// list; the extensions page where no panel can open.
    pub(super) fn extensions_button(&mut self) {
        let Some(ext) = &self.extensions else { return };
        let info = match ext.asking.clone() {
            Some(staged) => self.ext_ask_info(&staged),
            None => self.ext_list_info(),
        };
        self.close_ext_popup("panel");
        let opened = self.ui.as_mut().is_some_and(|ui| ui.shell.open_extensions(info));
        if opened {
            self.trace_ext_panel();
        } else {
            self.open_internal("extensions");
        }
    }

    fn trace_ext_panel(&self) {
        if !trace::on() {
            return;
        }
        let Some(ui) = &self.ui else { return };
        let Some(info) = ui.shell.extensions_open() else { return };
        let theme = self.extensions.as_ref().and_then(|ext| ext.asking.as_ref()).is_some_and(|s| s.theme.is_some());
        let (face, rows) = match info {
            ExtInfo::List { rows, .. } => ("list", rows.len()),
            ExtInfo::Ask { lines, .. } if theme => ("theme", lines.len()),
            ExtInfo::Ask { lines, .. } => ("ask", lines.len()),
            ExtInfo::Failed { .. } => ("failed", 0),
        };
        let parts: serde_json::Map<String, Value> = ui.shell.panel_parts().into_iter().map(|(name, r)| (name, json!([r.x, r.y, r.w, r.h]))).collect();
        trace::note(&format!("ext-panel\topen\t{}", json!({ "face": face, "rows": rows, "parts": parts })));
    }

    /// A part of the panel was pressed.
    pub(super) fn extensions_part(&mut self, part: ExtPart) {
        trace::note(&format!("ext-picked\t{}", format!("{part:?}").to_lowercase()));
        let Some(ext) = &mut self.extensions else { return };
        // What the press is about, taken while the list is at hand.
        let row = match part {
            ExtPart::Row(i) => ext.registry.list.get(i).map(|e| e.id.clone()),
            _ => None,
        };
        let staged = if matches!(part, ExtPart::Confirm | ExtPart::Cancel) { ext.asking.take() } else { None };
        let ready = ext.ready;
        self.close_panel();
        match part {
            ExtPart::Row(_) => {
                if let Some(id) = row {
                    self.open_extension(&id);
                }
            }
            ExtPart::Manage => self.open_internal("extensions"),
            ExtPart::Store => self.open_address(STORE_HOME),
            ExtPart::Confirm => {
                let Some(staged) = staged else { return };
                if staged.theme.is_some() {
                    self.use_store_theme(staged);
                } else if ready {
                    self.engine_call(Call::Add { staged: Box::new(staged), new: true });
                } else {
                    // The engine has not answered yet: it would refuse.
                    let _ = std::fs::remove_dir_all(&staged.folder);
                    if let Some(ext) = &mut self.extensions {
                        ext.failed = Some((staged.id.clone(), "the engine is not ready".into()));
                    }
                    self.show_ext_failed();
                }
            }
            ExtPart::Cancel => {
                if let Some(staged) = staged {
                    let _ = std::fs::remove_dir_all(&staged.folder);
                }
            }
            ExtPart::Close => {}
        }
        self.refresh_add_pill();
    }

    /// The person said yes to a theme from the store (D-082): its colours
    /// in place of the ones before (also a colour chosen in the settings:
    /// one look at a time, as in Chrome), its picture on the new tab page
    /// if it has one. Nothing of it goes to the engine; its package's
    /// folder goes once the picture is kept.
    fn use_store_theme(&mut self, staged: Staged) {
        let Some(found) = staged.theme else { return };
        let mut theme = found.theme;
        theme.id = staged.id.clone();
        theme.name = staged.manifest.name.clone();
        theme.version = staged.manifest.version.clone();
        let before = self.settings.clone();
        let taken = serde_json::to_value(&theme).map_err(|e| e.to_string()).and_then(|value| self.settings.set("store_theme", value));
        if let Err(why) = taken.and_then(|()| self.settings.store_theme.is_some().then_some(()).ok_or_else(|| "its colours cannot be used".to_string())) {
            trace::note(&format!("theme-refused\t{}\t{why}", staged.id));
            self.settings = before;
            let _ = std::fs::remove_dir_all(&staged.folder);
            return;
        }
        let _ = self.settings.set("accent", json!(""));
        if found.picture.is_some() {
            let _ = self.settings.set("wallpaper", json!("theme"));
        }
        trace::note(&format!("theme-on\t{}\t{}\t{}\t{}", theme.id, theme.toolbar, theme.frame, if found.picture.is_some() { "picture" } else { "plain" }));
        self.keep_theme_picture(found.picture.map(|path| staged.folder.join(path)), staged.folder);
        self.settings_changed(&before);
        self.boot_pages();
    }

    /// Things can be added from the stores in this window (Windows, not
    /// incognito, an engine that runs extensions): also themes.
    pub(super) fn has_store(&self) -> bool {
        self.extensions.as_ref().is_some_and(|ext| !ext.broken)
    }

    /// A tab of its own for an address, in front.
    fn open_address(&mut self, url: &str) {
        self.tabs.open(url, "", Placement::AfterActive, true);
        self.show_active();
    }

    /// An extension's own window, or else its settings, or else the
    /// extensions page.
    fn open_extension(&mut self, id: &str) {
        let Some(e) = self.extensions.as_ref().and_then(|ext| ext.registry.get(id)) else { return };
        match (&e.popup, &e.options) {
            (Some(_), _) if e.enabled => self.open_ext_popup(id),
            (_, Some(options)) if e.enabled => {
                let url = e.page(options);
                self.open_address(&url);
            }
            _ => self.open_internal("extensions"),
        }
    }

    // ----- an extension's window -----

    /// Where an extension's window goes for a size: under the puzzle
    /// button, its right edge where the panels' is, and inside the window.
    fn popup_rect(&self, (w, h): (f64, f64)) -> Option<wry::Rect> {
        let ui = self.ui.as_ref()?;
        let button = ui.shell.extensions_button()?;
        let size = ui.window.inner_size().to_logical::<f64>(ui.window.scale_factor());
        let top = f64::from(ui.shell.top_height()) + 4.0;
        let w = w.clamp(POPUP_MIN, POPUP_MAX.0).min(size.width - 12.0).max(1.0);
        let h = h.clamp(POPUP_MIN, POPUP_MAX.1).min(size.height - top - 8.0).max(1.0);
        let right = (f64::from(button.right()) + 40.0).min(size.width - 6.0);
        let x = (right - w).max(6.0);
        Some(wry::Rect { position: LogicalPosition::new(x, top).into(), size: LogicalSize::new(w, h).into() })
    }

    fn open_ext_popup(&mut self, id: &str) {
        self.close_ext_popup("another");
        let Some(ext) = &mut self.extensions else { return };
        let Some(e) = ext.registry.get(id) else { return };
        let Some(page) = &e.popup else { return };
        let url = e.page(page);
        let number = ext.next;
        ext.next += 1;
        let size = ext.sizes.get(id).copied();
        // The tab in front, for the extension (popup.js): its address, if
        // it is a web page.
        let front = json!({ "url": self.tabs.active_tab().map(|t| t.url.clone()).filter(|u| is_web(u)) });
        let Some(at) = self.popup_rect(size.unwrap_or((POPUP_MIN, POPUP_MIN))) else { return };
        let Some(ui) = &mut self.ui else { return };
        match ui.host.open_popup(number, id, &url, &front, at) {
            Ok(popup) => {
                ui.popup = Some(popup);
                let Some(ext) = &mut self.extensions else { return };
                ext.open = Some(Open { number, id: id.to_string(), shown: false, show_by: Instant::now() + POPUP_WAIT });
                trace::note(&format!("ext-popup\topen\t{id}"));
                // Placed at the size from last time, but shown only once its
                // page is there (it says its size, or it has loaded): a view
                // given the keyboard while its first page is on the way
                // loses it when the page comes, which closed the window at
                // once (run 29).
            }
            Err(why) => trace::note(&format!("ext-popup\tfailed\t{id}\t{why}")),
        }
    }

    fn size_ext_popup(&mut self, w: f64, h: f64) {
        let Some(at) = self.popup_rect((w, h)) else { return };
        let (Some(ext), Some(ui)) = (&mut self.extensions, &mut self.ui) else { return };
        let (Some(open), Some(popup)) = (&mut ext.open, &ui.popup) else { return };
        popup.set_bounds(at);
        if !open.shown {
            open.shown = true;
            popup.show();
            trace::note(&format!("ext-popup\tshown\t{w:.0}\t{h:.0}"));
        }
    }

    /// The extension window's page says something.
    pub(super) fn on_popup(&mut self, number: u64, event: PopupEvent) {
        let Some(ext) = &mut self.extensions else { return };
        let Some(open) = ext.open.as_ref().filter(|open| open.number == number) else { return };
        match event {
            PopupEvent::Size(w, h) => {
                ext.sizes.insert(open.id.clone(), (w, h));
                trace::note(&format!("ext-popup\tsize\t{w:.0}\t{h:.0}"));
                self.size_ext_popup(w, h);
            }
            PopupEvent::Loaded => {
                trace::note("ext-popup\tloaded");
                if !open.shown {
                    match ext.sizes.get(&open.id).copied() {
                        // The size it had last time.
                        Some((w, h)) => self.size_ext_popup(w, h),
                        // In case the page could not say how big it is itself.
                        None => {
                            if let Some(popup) = self.ui.as_ref().and_then(|ui| ui.popup.as_ref()) {
                                popup.measure(&self.proxy, number);
                            }
                        }
                    }
                }
            }
            PopupEvent::Close => self.close_ext_popup("asked"),
            // Only once it is shown has it had the keyboard to lose.
            PopupEvent::Blur if !open.shown => trace::note("ext-popup\tblur before shown"),
            PopupEvent::Blur => self.close_ext_popup("blur"),
            PopupEvent::Open(url) => {
                self.close_ext_popup("opened a tab");
                self.open_address(&url);
            }
        }
    }

    /// When the extension window must be shown even without a size.
    pub(super) fn ext_popup_deadline(&self) -> Option<Instant> {
        self.extensions.as_ref()?.open.as_ref().filter(|open| !open.shown).map(|open| open.show_by)
    }

    /// It did not say how big it is in time: shown at a size of ours.
    pub(super) fn ext_popup_overdue(&mut self) {
        trace::note("ext-popup\tno size");
        self.size_ext_popup(POPUP_FALLBACK.0, POPUP_FALLBACK.1);
    }

    /// The extension window closes (`why`, for the trace).
    pub(super) fn close_ext_popup(&mut self, why: &str) {
        let Some(ui) = &mut self.ui else { return };
        if ui.popup.take().is_some() {
            trace::note(&format!("ext-popup\tclosed\t{why}"));
        }
        if let Some(ext) = &mut self.extensions {
            ext.open = None;
        }
    }

    /// The window changed size: the extension window keeps its place.
    pub(super) fn place_ext_popup(&mut self) {
        let Some(id) = self.extensions.as_ref().and_then(|ext| ext.open.as_ref().filter(|o| o.shown).map(|o| o.id.clone())) else { return };
        let size = self.extensions.as_ref().and_then(|ext| ext.sizes.get(&id).copied()).unwrap_or(POPUP_FALLBACK);
        if let (Some(at), Some(popup)) = (self.popup_rect(size), self.ui.as_ref().and_then(|ui| ui.popup.as_ref())) {
            popup.set_bounds(at);
        }
    }

    /// When to look for the engine's window of a removal next.
    pub(super) fn ext_stray_deadline(&self) -> Option<Instant> {
        self.extensions.as_ref()?.stray.as_ref().map(|stray| stray.next)
    }

    /// Has the removal brought a window of the engine's own? Then its page
    /// goes into a tab.
    pub(super) fn ext_stray_look(&mut self) {
        let now = Instant::now();
        let (Some(ext), Some(ui)) = (&mut self.extensions, &self.ui) else { return };
        let Some(stray) = &mut ext.stray else { return };
        let Some(view) = ui.host.any_view() else {
            ext.stray = None;
            return;
        };
        let new: Vec<ext::EngineWindow> = platform::engine_windows(view).into_iter().filter(|w| !stray.before.contains(&w.handle)).collect();
        if new.is_empty() {
            if now >= stray.until {
                trace::note(&format!("ext-stray\t{}\tnone", stray.id));
                ext.stray = None;
            } else {
                stray.next = now + STRAY_EVERY;
            }
            return;
        }
        let Some(stray) = ext.stray.take() else { return };
        let what = new.iter().map(|w| format!("{} '{}'", w.class, w.title)).collect::<Vec<_>>().join("; ");
        let Some(url) = stray.url else {
            trace::note(&format!("ext-stray\t{}\t{what}\tleft, no address known", stray.id));
            return;
        };
        for window in &new {
            platform::close_engine_window(window.handle);
        }
        trace::note(&format!("ext-stray\t{}\t{what}\tclosed, opened in a tab", stray.id));
        self.open_address(&url);
        if let Some(ui) = &self.ui {
            ui.window.focus_window();
        }
    }

    // ----- the extensions page -----

    /// What the extensions page shows.
    pub(super) fn extensions_view(&self) -> Value {
        let Some(ext) = self.extensions.as_ref().filter(|ext| !ext.broken) else {
            return json!({ "on": false, "incognito": self.incognito, "items": [] });
        };
        let items: Vec<Value> = ext
            .registry
            .list
            .iter()
            .map(|e| {
                let icon = {
                    let mut known = ext.page_icons.borrow_mut();
                    match known.get(&e.id) {
                        Some((version, icon)) if *version == e.version => icon.clone(),
                        _ => {
                            let icon = read_icon(&ext.registry.folder(e), &e.icons, 48).and_then(|icon| skanpro_ui::icon_png(&icon)).map(|png| format!("data:image/png;base64,{}", manifest::base64(&png)));
                            known.insert(e.id.clone(), (e.version.clone(), icon.clone()));
                            icon
                        }
                    }
                };
                let waiting = e.waiting.as_ref().map(|w| {
                    let more: Vec<Warning> = w.warnings.iter().filter(|x| !e.warnings.contains(x)).cloned().collect();
                    json!({ "version": w.version, "perms": warning_words(&self.i18n, &more) })
                });
                json!({
                    "id": e.id,
                    "name": e.name,
                    "version": e.version,
                    "description": e.description,
                    "enabled": e.enabled,
                    "popup": e.popup.is_some(),
                    "options": e.options.is_some(),
                    "store": store_name(e.store),
                    "page": ext.stores.page(e.store, &e.id),
                    "icon": icon,
                    "perms": warning_words(&self.i18n, &e.warnings),
                    "partly": e.partly,
                    "waiting": waiting,
                    "source": e.source,
                })
            })
            .collect();
        json!({ "on": true, "ready": ext.ready, "looking": ext.looking, "items": items, "developer": self.settings.ext_developer, "own": self.own_view(ext) })
    }

    /// The extensions page asks for something.
    pub(super) fn extensions_page(&mut self, kind: &str, message: &Value) {
        let id = message.get("id").and_then(Value::as_str).filter(|id| ext::crx::is_id(id)).map(str::to_string);
        let Some(ext) = &mut self.extensions else { return };
        let open_is = |id: &str| ext.open.as_ref().is_some_and(|o| o.id == id);
        match (kind, id) {
            ("ext.enable", Some(id)) => {
                let Some(on) = message.get("on").and_then(Value::as_bool) else { return };
                if !on && open_is(&id) {
                    self.close_ext_popup("turned off");
                }
                self.engine_call(Call::Enable { id, on });
            }
            ("ext.remove", Some(id)) => {
                if open_is(&id) {
                    self.close_ext_popup("removed");
                }
                self.engine_call(Call::Remove { id });
            }
            ("ext.options", Some(id)) => {
                let Some(url) = ext.registry.get(&id).and_then(|e| e.options.as_ref().map(|o| e.page(o))) else { return };
                self.open_address(&url);
            }
            ("ext.accept", Some(id)) => {
                let Some(e) = ext.registry.get(&id) else { return };
                let Some(waiting) = e.waiting.clone() else { return };
                let store = e.store;
                let folder = ext.registry.dir.join(&waiting.folder);
                match manifest::read(&folder, self.i18n.lang()) {
                    Ok(m) => {
                        let source = e.source.as_ref().map(PathBuf::from);
                        let staged = Staged { id, store, manifest: m, folder_name: waiting.folder, folder, theme: None, source };
                        self.engine_call(Call::Add { staged: Box::new(staged), new: false });
                    }
                    Err(why) => {
                        trace::note(&format!("ext-update-failed\t{id}\t{why}"));
                        if let Some(e) = ext.registry.get_mut(&id) {
                            e.waiting = None;
                        }
                        ext.registry.save();
                        self.extensions_changed();
                    }
                }
            }
            ("ext.look", _) => {
                if let Some(worker) = &ext.worker {
                    worker.send(Order::Look);
                    ext.looking = true;
                    trace::note("ext-look");
                }
                self.extensions_changed();
            }
            ("ext.store", _) => self.open_address(STORE_HOME),
            ("ext.themes", _) => self.open_address(STORE_THEMES),
            ("ext.own.folder", _) => self.pick_own(true),
            ("ext.own.file", _) => self.pick_own(false),
            ("ext.own.reload", Some(id)) => {
                if ext.own_busy.is_some() {
                    return;
                }
                let Some(source) = ext.registry.get(&id).and_then(|e| e.source.clone()) else { return };
                trace::note(&format!("ext-own-reload\t{id}"));
                self.load_own(PathBuf::from(source));
            }
            ("ext.own.retry", _) => {
                if let Some((source, _)) = ext.own_failed.clone().filter(|_| ext.own_busy.is_none()) {
                    self.load_own(source);
                }
            }
            ("ext.own.dismiss", _) => {
                ext.own_failed = None;
                self.extensions_changed();
            }
            ("ext.own.show", Some(id)) => {
                if let Some(source) = ext.registry.get(&id).and_then(|e| e.source.as_ref()) {
                    platform::show_in_folder(Path::new(source));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_permission_has_words_in_both_languages() {
        let all = [
            Warning::AllSites,
            Warning::Sites(vec!["a.example".into()]),
            Warning::Sites(vec!["a.example".into(), "b.example".into(), "c.example".into(), "d.example".into(), "e.example".into()]),
            Warning::History,
            Warning::Tabs,
            Warning::Downloads,
            Warning::ClipboardRead,
            Warning::ClipboardWrite,
            Warning::Notifications,
            Warning::Location,
            Warning::Native,
            Warning::Management,
            Warning::Privacy,
            Warning::Block,
            Warning::Debugger,
            Warning::TopSites,
            Warning::ContentSettings,
            Warning::Capture,
            Warning::Bookmarks,
        ];
        for lang in ["en", "vi"] {
            let i18n = I18n::new(lang);
            let words = warning_words(&i18n, &all);
            assert_eq!(words.len(), all.len());
            for (warning, said) in all.iter().zip(&words) {
                assert!(!said.starts_with("ext.perm"), "{lang}: {warning:?} has no words");
                assert!(!said.contains('{'), "{lang}: {said}");
            }
            assert!(words[2].contains("a.example, b.example, c.example") && words[2].contains('2'), "{lang}: {}", words[2]);
        }
    }

    #[test]
    fn why_ones_own_extension_did_not_go_in_is_said_in_words() {
        let cases = [
            ("the folder or file is not there", "ext.own.why.gone"),
            ("not an extension: its folder, or a .crx or .zip file, is wanted", "ext.own.why.kind"),
            ("the extension has no manifest.json", "ext.own.why.no_manifest"),
            ("manifest.json cannot be read: expected `,` at line 5 column 3", "ext.own.why.manifest"),
            ("the extension has no name", "ext.own.why.manifest"),
            ("the extension has no version", "ext.own.why.manifest"),
            ("manifest.json has a \"key\" that is not a key", "ext.own.why.manifest"),
            ("the extension is larger than SKANPro takes", "ext.why.too_big"),
            ("the extension has more than 50000 files: larger than SKANPro takes", "ext.why.too_big"),
            ("copying C:\\x\\a.js: access denied", "ext.own.why.copy"),
            ("the engine found no manifest it can read", "ext.why.engine"),
            ("the engine refused (0x80004005: Unspecified error); manifest v2", "ext.own.why.mv2"),
            ("the package's signature is not good", "ext.own.why.package"),
            ("the package's zip is damaged", "ext.own.why.package"),
        ];
        for (why, key) in cases {
            assert_eq!(own_reason_key(why), key, "{why}");
        }
        for lang in ["en", "vi"] {
            let i18n = I18n::new(lang);
            for (_, key) in cases {
                assert_ne!(i18n.t(key), key, "{lang}: {key}");
            }
            assert_ne!(i18n.t("ext.own.file_kind"), "ext.own.file_kind", "{lang}");
        }
    }

    #[test]
    fn a_failure_is_told_in_words_that_say_what_to_do() {
        assert_eq!(reason_key("no connection"), "ext.why.network");
        assert_eq!(reason_key("no answer in time"), "ext.why.network");
        assert_eq!(reason_key("fetching: connection reset"), "ext.why.network");
        assert_eq!(reason_key("the store does not have it"), "ext.why.store");
        assert_eq!(reason_key("the store answered 500"), "ext.why.store");
        assert_eq!(reason_key("the extension is larger than SKANPro takes"), "ext.why.too_big");
        assert_eq!(reason_key("the engine refused (0x80070032: ...)"), "ext.why.engine");
        assert_eq!(reason_key("the package's signature is not good"), "ext.why.package");
        for lang in ["en", "vi"] {
            let i18n = I18n::new(lang);
            for key in ["ext.why.network", "ext.why.store", "ext.why.too_big", "ext.why.engine", "ext.why.package"] {
                assert_ne!(i18n.t(key), key, "{lang}: {key}");
            }
        }
    }
}
