//! Browser extensions from the Chrome Web Store and Edge Add-ons (D-079).
//!
//! The engine runs them (WebView2 loads unpacked Manifest V3 extensions);
//! this module gets them there. On an extension's store page the top bar
//! offers to add it; the package is fetched from the store's own download
//! address, its signature checked (`crx`), unpacked safely (`unzip`) into
//! `extensions/<id>/<version>/` of the profile with the developer's key
//! written into its manifest (so it keeps its id), and read (`manifest`)
//! for what the person is asked. The list of what is installed, with what
//! the toolbar and the extensions page need, is `extensions/extensions.json`;
//! the engine keeps its own (which ones are on) in its profile.
//!
//! The worker thread here does everything that waits on the network or the
//! disk: fetching, checking, unpacking, and every few hours asking the
//! stores for newer versions. The main thread hands the unpacked folders
//! to the engine (`platform::add_extension`).

pub mod crx;
pub mod manifest;
pub mod own;
pub mod store;
pub mod theme;
pub mod unzip;

use manifest::{Manifest, Warning};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use store::{Store, Stores};

use crate::trace;

/// The folder in the profile.
pub const FOLDER: &str = "extensions";
const LIST: &str = "extensions.json";
/// A package larger than this is refused (the largest in the Chrome Web
/// Store are a few hundred MB, with models or dictionaries inside).
const MOST_PACKAGE: u64 = 512 << 20;
/// The first look for newer versions, after a start.
const FIRST_LOOK: Duration = Duration::from_secs(3 * 60);
/// And then (Chrome looks every five hours).
const LOOK_EVERY: Duration = Duration::from_secs(5 * 60 * 60);

/// An extension as the engine has it in its profile.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineExtension {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

/// A window of the engine's own on the screen (Windows): a page that an
/// extension opens with no tab to open it from (the page it names for its
/// removal) gets one of these from the engine, outside SKANPro (run 29).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineWindow {
    pub handle: isize,
    pub class: String,
    pub title: String,
}

/// The page an extension asked to have opened when it is removed
/// (`chrome.runtime.setUninstallURL`), as the engine keeps it in the
/// profile's preferences (`extensions.settings.<id>.uninstall_url`, in
/// "Secure Preferences" or "Preferences"). The engine writes those files
/// some seconds after a change, so one set a moment ago may not be there.
pub fn uninstall_url(profile: &Path, id: &str) -> Option<String> {
    if !crx::is_id(id) {
        return None;
    }
    ["Secure Preferences", "Preferences"].iter().find_map(|name| {
        let text = std::fs::read_to_string(profile.join(name)).ok()?;
        let prefs: serde_json::Value = serde_json::from_str(&text).ok()?;
        let url = prefs.pointer(&format!("/extensions/settings/{id}/uninstall_url"))?.as_str()?;
        let parsed = url::Url::parse(url).ok()?;
        matches!(parsed.scheme(), "http" | "https").then(|| parsed.to_string())
    })
}

/// What the engine did with a call about extensions (it answers later, on
/// the main thread).
#[derive(Debug)]
pub enum EngineAnswer {
    List(Result<Vec<EngineExtension>, String>),
    Added(Result<EngineExtension, String>),
    Done(Result<(), String>),
}

/// One installed extension, as SKANPro keeps it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    pub store: Store,
    pub version: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The folder the engine was given, inside `extensions/`.
    pub folder: String,
    #[serde(default)]
    pub popup: Option<String>,
    #[serde(default)]
    pub options: Option<String>,
    #[serde(default)]
    pub icons: Vec<(u32, String)>,
    #[serde(default)]
    pub warnings: Vec<Warning>,
    #[serde(default)]
    pub partly: bool,
    #[serde(default = "on")]
    pub enabled: bool,
    /// A newer version that asks for more than this one: it waits for the
    /// person's yes on the extensions page.
    #[serde(default)]
    pub waiting: Option<Waiting>,
    /// The person's own (D-180): the folder or file it was copied from, so
    /// that "Reload" copies it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

fn on() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    pub version: String,
    pub warnings: Vec<Warning>,
    /// Where it is unpacked, inside `extensions/`: `<id>/<version>`.
    #[serde(default)]
    pub folder: String,
}

impl Installed {
    pub fn from_staged(staged: &Staged, enabled: bool) -> Self {
        let m = &staged.manifest;
        Self {
            id: staged.id.clone(),
            store: staged.store,
            version: m.version.clone(),
            name: m.name.clone(),
            description: m.description.clone(),
            folder: staged.folder_name.clone(),
            popup: m.popup.clone(),
            options: m.options.clone(),
            icons: m.icons.clone(),
            warnings: m.warnings.clone(),
            partly: m.partly,
            enabled,
            waiting: None,
            source: staged.source.as_ref().map(|p| p.to_string_lossy().into_owned()),
        }
    }

    /// An address of one of the extension's own pages.
    pub fn page(&self, path: &str) -> String {
        format!("chrome-extension://{}/{path}", self.id)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct ListFile {
    extensions: Vec<Installed>,
}

/// What is installed: `extensions/extensions.json`.
pub struct Registry {
    pub dir: PathBuf,
    pub list: Vec<Installed>,
}

impl Registry {
    pub fn load(dir: PathBuf) -> Self {
        let list = std::fs::read(dir.join(LIST)).ok().and_then(|bytes| serde_json::from_slice::<ListFile>(&bytes).ok()).map(|f| f.extensions).unwrap_or_default();
        // Only entries that make sense: an id, and a folder of its own.
        let list = list.into_iter().filter(|e| crx::is_id(&e.id) && e.folder.starts_with(&format!("{}/", e.id)) && !e.folder.contains("..")).collect();
        Self { dir, list }
    }

    pub fn save(&self) {
        let file = ListFile { extensions: self.list.clone() };
        if let Ok(bytes) = serde_json::to_vec_pretty(&file) {
            if let Err(e) = skanpro_core::paths::write_atomic(&self.dir.join(LIST), &bytes) {
                eprintln!("skanpro: could not keep the list of extensions: {e}");
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&Installed> {
        self.list.iter().find(|e| e.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Installed> {
        self.list.iter_mut().find(|e| e.id == id)
    }

    /// The extension's folder on disk.
    pub fn folder(&self, extension: &Installed) -> PathBuf {
        self.dir.join(&extension.folder)
    }

    /// Puts `extension` in the list, in place of an older entry of it.
    pub fn put(&mut self, extension: Installed) {
        match self.list.iter_mut().find(|e| e.id == extension.id) {
            Some(slot) => *slot = extension,
            None => self.list.push(extension),
        }
    }

    pub fn remove(&mut self, id: &str) -> Option<Installed> {
        let at = self.list.iter().position(|e| e.id == id)?;
        Some(self.list.remove(at))
    }

    /// Folders of extensions that are no longer installed, or of versions
    /// no longer in use (an update or a removal whose files were still
    /// held): taken away.
    pub fn sweep(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            let Some(installed) = self.get(&name) else {
                if crx::is_id(&name) {
                    let _ = std::fs::remove_dir_all(&path);
                }
                continue;
            };
            let Ok(versions) = std::fs::read_dir(&path) else { continue };
            for version in versions.flatten() {
                let wanted = format!("{name}/{}", version.file_name().to_string_lossy());
                let waits = installed.waiting.as_ref().is_some_and(|w| w.folder == wanted);
                if wanted != installed.folder && !waits {
                    let _ = std::fs::remove_dir_all(version.path());
                }
            }
        }
    }
}

/// A package fetched, checked and unpacked, ready for the engine.
#[derive(Clone, Debug, PartialEq)]
pub struct Staged {
    pub id: String,
    pub store: Store,
    pub manifest: Manifest,
    /// Where it is, inside `extensions/`: `<id>/<version>`.
    pub folder_name: String,
    pub folder: PathBuf,
    /// It is a theme (D-082): what SKANPro takes of it. A theme is never
    /// given to the engine.
    pub theme: Option<theme::ThemeFound>,
    /// The person's own (D-180): where it was copied from.
    pub source: Option<PathBuf>,
}

/// Is this file of the package left out of the folder? The engine refuses
/// an extension with a name starting with `_` at its top, except
/// `_locales`; the stores put their `_metadata` there.
pub(crate) fn left_out(name: &str) -> bool {
    let top = name.split('/').next().unwrap_or(name);
    (top.starts_with('_') && top != "_locales") || top == "__MACOSX"
}

/// Checks a package and unpacks it into a new folder `extensions/<id>/...`.
pub fn stage(bytes: &[u8], store: Store, id: &str, dir: &Path, lang: &str) -> Result<Staged, String> {
    let package = crx::open(bytes, id)?;
    // The version is known only from the manifest inside: unpack to a
    // temporary name first.
    let home = dir.join(id);
    std::fs::create_dir_all(&home).map_err(|e| format!("making the extension's folder: {e}"))?;
    let unpacking = home.join(format!(".new-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&unpacking);
    let staged = (|| {
        unzip::unpack(package.zip, &unpacking, left_out)?;
        let manifest = manifest::read(&unpacking, lang)?;
        let theme = theme::read(&unpacking)?;
        manifest::write_key(&unpacking, &package.key)?;
        // A version folder that is there already (a removal whose files
        // were held) is never written into: the engine drops an extension
        // whose files change.
        let mut folder_name = manifest.version.clone();
        let mut n = 1;
        while home.join(&folder_name).exists() {
            folder_name = format!("{}.{n}", manifest.version);
            n += 1;
        }
        let folder = home.join(&folder_name);
        std::fs::rename(&unpacking, &folder).map_err(|e| format!("putting the extension in place: {e}"))?;
        Ok(Staged { id: id.to_string(), store, manifest, folder_name: format!("{id}/{folder_name}"), folder, theme, source: None })
    })();
    if staged.is_err() {
        let _ = std::fs::remove_dir_all(&unpacking);
    }
    staged
}

// ----- the worker -----

#[derive(Debug)]
pub enum Order {
    /// Fetch the extension `id` from `store`, check and unpack it; the
    /// person is asked before it is added.
    Fetch { store: Store, id: String },
    /// Look for newer versions now.
    Look,
    /// Copy the person's own extension (a folder, a .crx or a .zip, D-180)
    /// into the profile, for the engine: new, or again after a change.
    Own { source: PathBuf },
}

#[derive(Debug)]
pub enum News {
    /// Fetching the extension, this far along (bytes, and the size if the
    /// store said it).
    Fetching { id: String, done: u64, size: Option<u64> },
    /// Fetched, checked and unpacked: the person is asked whether to add it.
    Ready(Staged),
    /// A newer version of an installed extension, asking for nothing more:
    /// it goes in by itself.
    Update(Staged),
    /// A newer version that asks for more: it waits for the person (the
    /// unpacked folder is kept for that).
    Waiting(Staged),
    Failed { id: String, why: String },
    /// A look for newer versions is over.
    Looked,
    /// The person's own extension, copied and read: it goes to the engine
    /// at once (D-180).
    Own(Staged),
    /// It could not be (no manifest, a broken package...).
    OwnFailed { source: PathBuf, why: String },
}

pub struct Worker {
    orders: Sender<Order>,
}

/// What the worker needs to know of the program.
#[derive(Clone)]
pub struct Setup {
    pub dir: PathBuf,
    pub stores: Stores,
    /// The engine's version, `143.0.3650.75`.
    pub engine: String,
    /// The language names and descriptions are read in.
    pub lang: String,
    /// Look for updates at all (not for tests that must not use the network).
    pub updates: bool,
}

impl Worker {
    pub fn start(setup: Setup, tell: impl Fn(News) + Send + 'static) -> Self {
        let (orders, inbox) = channel::<Order>();
        let _ = std::thread::Builder::new().name("extensions".into()).spawn(move || {
            let mut wait = FIRST_LOOK;
            loop {
                let order = match inbox.recv_timeout(wait) {
                    Ok(order) => order,
                    Err(RecvTimeoutError::Timeout) => {
                        wait = LOOK_EVERY;
                        if !setup.updates {
                            continue;
                        }
                        Order::Look
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                match order {
                    Order::Fetch { store, id } => {
                        let news = match fetch_and_stage(&setup, store, &id, None, &tell) {
                            Ok(staged) => News::Ready(staged),
                            Err(why) => News::Failed { id, why },
                        };
                        trace_news(&news);
                        tell(news);
                    }
                    Order::Look => {
                        for news in look_for_updates(&setup, &tell) {
                            trace_news(&news);
                            tell(news);
                        }
                        tell(News::Looked);
                    }
                    Order::Own { source } => {
                        let news = match own::stage(&source, &setup.dir, &setup.lang) {
                            Ok(staged) => News::Own(staged),
                            Err(why) => News::OwnFailed { source, why },
                        };
                        trace_news(&news);
                        tell(news);
                    }
                }
            }
        });
        Self { orders }
    }

    pub fn send(&self, order: Order) {
        let _ = self.orders.send(order);
    }
}

fn trace_news(news: &News) {
    if !trace::on() {
        return;
    }
    trace::note(&match news {
        News::Ready(s) => format!("ext-fetched\t{}\t{}", s.id, s.manifest.version),
        News::Update(s) => format!("ext-update-found\t{}\t{}", s.id, s.manifest.version),
        News::Waiting(s) => format!("ext-update-waits\t{}\t{}", s.id, s.manifest.version),
        News::Failed { id, why } => format!("ext-failed\t{id}\t{why}"),
        News::Own(s) => format!("ext-own\t{}\t{}\t{}", s.id, s.manifest.version, s.source.as_deref().map(|p| p.display().to_string()).unwrap_or_default()),
        News::OwnFailed { source, why } => format!("ext-own-failed\t{}\t{why}", source.display()),
        News::Fetching { .. } | News::Looked => return,
    });
}

fn agent(timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(timeout))
        .tls_config(tls)
        .user_agent(format!("SKANPro/{}", env!("CARGO_PKG_VERSION")))
        .http_status_as_error(true)
        .build();
    ureq::Agent::new_with_config(config)
}

fn short(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(404) => "the store does not have it".into(),
        ureq::Error::StatusCode(code) => format!("the store answered {code}"),
        ureq::Error::Timeout(_) => "no answer in time".into(),
        ureq::Error::HostNotFound => "no connection".into(),
        other => other.to_string().chars().take(100).collect(),
    }
}

/// Fetches a package (from `url`, or the store's download address), checks
/// and unpacks it.
fn fetch_and_stage(setup: &Setup, store: Store, id: &str, url: Option<&str>, tell: &dyn Fn(News)) -> Result<Staged, String> {
    use std::io::Read;
    let url = match url {
        Some(url) => url.to_string(),
        None => setup.stores.package(store, id, &setup.engine).ok_or("no store for it")?,
    };
    let mut answer = agent(Duration::from_secs(15 * 60)).get(&url).call().map_err(|e| short(&e))?;
    let size = answer.body().content_length();
    if size.is_some_and(|s| s > MOST_PACKAGE) {
        return Err("the extension is larger than SKANPro takes".into());
    }
    let mut reader = answer.body_mut().with_config().limit(MOST_PACKAGE).reader();
    let mut bytes = Vec::with_capacity(size.unwrap_or(1 << 20) as usize);
    let mut buffer = vec![0u8; 64 * 1024];
    let mut told = std::time::Instant::now();
    loop {
        let n = reader.read(&mut buffer).map_err(|e| format!("fetching: {}", e.to_string().chars().take(100).collect::<String>()))?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&buffer[..n]);
        if told.elapsed() > Duration::from_millis(200) {
            told = std::time::Instant::now();
            tell(News::Fetching { id: id.to_string(), done: bytes.len() as u64, size });
        }
    }
    stage(&bytes, store, id, &setup.dir, &setup.lang)
}

/// Asks the stores about every installed extension; returns what to tell.
fn look_for_updates(setup: &Setup, tell: &dyn Fn(News)) -> Vec<News> {
    let registry = Registry::load(setup.dir.clone());
    let mut out = Vec::new();
    for installed in &registry.list {
        // A version already waiting for the person is not fetched again.
        let known = installed.waiting.as_ref().map_or(installed.version.as_str(), |w| w.version.as_str());
        let Some(check) = setup.stores.update_check(installed.store, &installed.id, known, &setup.engine) else { continue };
        let answer = agent(Duration::from_secs(30)).get(&check).call().map_err(|e| short(&e)).and_then(|mut a| {
            a.body_mut().with_config().limit(256 * 1024).read_to_string().map_err(|e| e.to_string().chars().take(100).collect())
        });
        let found = answer.and_then(|xml| store::read_update(&xml, &installed.id));
        let (version, url) = match found {
            Ok(Some(found)) => found,
            Ok(None) => continue,
            Err(why) => {
                trace::note(&format!("ext-update-failed\t{}\t{why}", installed.id));
                continue;
            }
        };
        if !manifest::newer(&version, known) {
            continue;
        }
        if !setup.stores.may_fetch(installed.store, &url) {
            trace::note(&format!("ext-update-failed\t{}\tthe store named an address that is not https", installed.id));
            continue;
        }
        match fetch_and_stage(setup, installed.store, &installed.id, Some(&url), tell) {
            Ok(staged) if manifest::asks_more(&installed.warnings, &staged.manifest.warnings) => out.push(News::Waiting(staged)),
            Ok(staged) => out.push(News::Update(staged)),
            Err(why) => out.push(News::Failed { id: installed.id.clone(), why }),
        }
    }
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    pub fn tiny_id() -> String {
        let ids: serde_json::Value = serde_json::from_str(include_str!("testdata/ids.json")).unwrap();
        ids["tiny"].as_str().unwrap().to_string()
    }

    const TINY: &[u8] = include_bytes!("testdata/tiny.crx");

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-ext-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// A web server on this machine that answers each path with its body
    /// (`files` is given the server's address); returns that address and
    /// what it was asked for.
    fn serve(files: impl FnOnce(&str) -> Vec<(String, Vec<u8>)>) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let files = files(&address);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                let path = line.split(' ').nth(1).unwrap_or("/").to_string();
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                        break;
                    }
                }
                log.lock().unwrap().push(path.clone());
                let mut stream = stream;
                match files.iter().find(|(p, _)| *p == path) {
                    Some((_, body)) => {
                        let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                        let _ = stream.write_all(body);
                    }
                    None => {
                        let _ = write!(stream, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    }
                }
            }
        });
        (address, asked)
    }

    #[test]
    fn a_package_is_staged_in_a_folder_named_by_its_version_with_its_key() {
        let dir = scratch("stage");
        let staged = stage(TINY, Store::Chrome, &tiny_id(), &dir, "vi").unwrap();
        assert_eq!(staged.folder_name, format!("{}/2.5.1", tiny_id()));
        assert_eq!(staged.folder, dir.join(tiny_id()).join("2.5.1"));
        assert_eq!(staged.manifest.name, "Thử nhỏ");
        let raw = manifest::raw(&staged.folder);
        let key = crx::open(TINY, &tiny_id()).unwrap().key;
        assert_eq!(raw["key"], manifest::base64(&key));
        assert!(!staged.folder.join("_metadata").exists());
        assert!(staged.folder.join("_locales").exists());
        // The same version again: a folder of its own, never the old one.
        let again = stage(TINY, Store::Chrome, &tiny_id(), &dir, "vi").unwrap();
        assert_eq!(again.folder_name, format!("{}/2.5.1.1", tiny_id()));
        // Nothing half made is left.
        let left: Vec<_> = std::fs::read_dir(dir.join(tiny_id())).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(left.iter().all(|n| !n.starts_with(".new")), "{left:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_theme_is_staged_with_what_skanpro_takes_of_it() {
        let ids: serde_json::Value = serde_json::from_str(include_str!("testdata/ids.json")).unwrap();
        let id = ids["theme"].as_str().unwrap();
        let dir = scratch("theme");
        let staged = stage(include_bytes!("testdata/theme.crx"), Store::Chrome, id, &dir, "vi").unwrap();
        assert_eq!(staged.manifest.name, "SKANPro Test Theme");
        let found = staged.theme.clone().expect("a theme");
        assert_eq!(found.picture.as_deref(), Some("images/ntp.png"));
        assert!(staged.folder.join("images/ntp.png").is_file());
        let t = &found.theme;
        assert_eq!((t.frame.as_str(), t.toolbar.as_str()), ("#1A73E8", "#E8F0FE"), "the frame's colour from its picture");
        assert_eq!((t.frame_text.as_str(), t.toolbar_text.as_str(), t.ntp.as_str()), ("#FFFFFF", "#202124", "#281E3C"));
        let place = t.picture.clone().unwrap();
        assert_eq!((place.x.as_str(), place.y.as_str(), place.repeat.as_str(), place.scale), ("center", "bottom", "no-repeat", 1));
        // An extension is not a theme.
        assert_eq!(stage(TINY, Store::Chrome, &tiny_id(), &dir, "vi").unwrap().theme, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_bad_package_leaves_nothing_behind() {
        let dir = scratch("bad");
        let mut bytes = TINY.to_vec();
        let at = bytes.len() - 10;
        bytes[at] ^= 0xFF;
        assert!(stage(&bytes, Store::Chrome, &tiny_id(), &dir, "vi").is_err());
        let left = std::fs::read_dir(dir.join(tiny_id())).map(|d| d.count()).unwrap_or(0);
        assert_eq!(left, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_engine_is_not_given_names_it_refuses() {
        assert!(left_out("_metadata/verified_contents.json"));
        assert!(left_out("_config.js"));
        assert!(left_out("__MACOSX/x"));
        assert!(!left_out("_locales/vi/messages.json"));
        assert!(!left_out("js/_private.js"));
        assert!(!left_out("manifest.json"));
    }

    #[test]
    fn the_list_survives_a_restart_and_drops_nonsense() {
        let dir = scratch("registry");
        let staged = stage(TINY, Store::Edge, &tiny_id(), &dir, "en").unwrap();
        let mut registry = Registry::load(dir.clone());
        assert!(registry.list.is_empty());
        registry.put(Installed::from_staged(&staged, true));
        registry.save();
        let again = Registry::load(dir.clone());
        assert_eq!(again.list.len(), 1);
        let e = &again.list[0];
        assert_eq!((e.name.as_str(), e.store, e.enabled), ("Tiny Test", Store::Edge, true));
        assert_eq!(again.folder(e), staged.folder);
        assert_eq!(e.page("popup.html"), format!("chrome-extension://{}/popup.html", tiny_id()));
        assert_eq!(manifest::icon_for(&e.icons, 20), Some("img/48.png"));
        // An entry whose folder is not its own is not believed.
        let mut evil = e.clone();
        evil.id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into();
        evil.folder = format!("{}/../../x", evil.id);
        let mut registry = again;
        registry.put(evil);
        registry.save();
        assert_eq!(Registry::load(dir.clone()).list.len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_worker_copies_ones_own_extension_and_says_why_one_cannot_go() {
        let root = scratch("worker-own");
        let folder = root.join("mine");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("manifest.json"), r#"{"manifest_version": 3, "name": "Mine", "version": "0.1"}"#).unwrap();
        let dir = root.join("extensions");
        let setup = Setup { dir: dir.clone(), stores: Stores::default(), engine: "143.0.0.0".into(), lang: "vi".into(), updates: false };
        let (tx, rx) = channel();
        let worker = Worker::start(setup, move |news| {
            let _ = tx.send(news);
        });
        worker.send(Order::Own { source: folder.clone() });
        match rx.recv_timeout(Duration::from_secs(20)).unwrap() {
            News::Own(staged) => {
                assert_eq!((staged.store, staged.manifest.name.as_str()), (Store::Own, "Mine"));
                assert!(staged.folder.starts_with(&dir) && staged.source.is_some());
                // As SKANPro keeps it: where it came from, for "Reload".
                let installed = Installed::from_staged(&staged, true);
                assert!(installed.source.as_deref().is_some_and(|s| s.ends_with("mine")));
                let mut registry = Registry::load(dir.clone());
                registry.put(installed);
                registry.save();
                assert_eq!(Registry::load(dir.clone()).list[0].store, Store::Own);
            }
            other => panic!("{other:?}"),
        }
        worker.send(Order::Own { source: root.join("nothing here") });
        match rx.recv_timeout(Duration::from_secs(20)).unwrap() {
            News::OwnFailed { source, why } => assert_eq!((source, why.as_str()), (root.join("nothing here"), "the folder or file is not there")),
            other => panic!("{other:?}"),
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_page_for_a_removal_is_read_from_the_engines_preferences() {
        let profile = scratch("prefs");
        std::fs::create_dir_all(&profile).unwrap();
        let id = tiny_id();
        assert_eq!(uninstall_url(&profile, &id), None, "no preferences yet");
        std::fs::write(profile.join("Preferences"), r#"{"extensions":{"settings":{}}}"#).unwrap();
        assert_eq!(uninstall_url(&profile, &id), None);
        let secure = format!(r#"{{"extensions":{{"settings":{{"{id}":{{"uninstall_url":"https://example.com/bye?from=ext"}}}}}}}}"#);
        std::fs::write(profile.join("Secure Preferences"), secure).unwrap();
        assert_eq!(uninstall_url(&profile, &id).as_deref(), Some("https://example.com/bye?from=ext"));
        // Only web pages, and only for an extension's id.
        let odd = format!(r#"{{"extensions":{{"settings":{{"{id}":{{"uninstall_url":"javascript:alert(1)"}}}}}}}}"#);
        std::fs::write(profile.join("Secure Preferences"), odd).unwrap();
        assert_eq!(uninstall_url(&profile, &id), None);
        assert_eq!(uninstall_url(&profile, "../x"), None);
    }

    #[test]
    fn sweeping_takes_old_versions_and_removed_extensions_only() {
        let dir = scratch("sweep");
        let first = stage(TINY, Store::Chrome, &tiny_id(), &dir, "en").unwrap();
        let second = stage(TINY, Store::Chrome, &tiny_id(), &dir, "en").unwrap();
        let gone = dir.join("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb").join("1.0");
        std::fs::create_dir_all(&gone).unwrap();
        std::fs::write(dir.join("not-an-extension.txt"), "x").unwrap();
        let mut registry = Registry::load(dir.clone());
        registry.put(Installed::from_staged(&second, true));
        registry.save();
        registry.sweep();
        assert!(second.folder.is_dir());
        assert!(!first.folder.exists());
        assert!(!gone.parent().unwrap().exists());
        assert!(dir.join("not-an-extension.txt").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_worker_fetches_from_the_store_and_finds_updates() {
        let id = tiny_id();
        let (address, asked) = serve(|address| {
            // The update service names a package on the store, as Google's does.
            let answer = format!(r#"<gupdate><app appid="{id}" status="ok"><updatecheck status="ok" version="2.5.1" codebase="{address}/store/crx/{id}.crx"/></app></gupdate>"#);
            vec![(format!("/store/crx/{id}.crx"), TINY.to_vec()), (format!("/store/update/{id}.xml"), answer.into_bytes())]
        });
        let dir = scratch("worker");
        let setup = Setup { dir: dir.clone(), stores: Stores::with_local(Some(&format!("{address}/store/"))), engine: "143.0.0.0".into(), lang: "vi".into(), updates: false };
        let (tx, rx) = channel();
        let worker = Worker::start(setup.clone(), move |news| {
            let _ = tx.send(news);
        });
        worker.send(Order::Fetch { store: Store::Local, id: id.clone() });
        let staged = loop {
            match rx.recv_timeout(Duration::from_secs(20)).unwrap() {
                News::Ready(staged) => break staged,
                News::Fetching { .. } => {}
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(staged.manifest.version, "2.5.1");
        assert!(asked.lock().unwrap().contains(&format!("/store/crx/{id}.crx")));

        // Installed at an older version that asked for less: the newer one
        // waits for the person.
        let mut registry = Registry::load(dir.clone());
        let mut installed = Installed::from_staged(&staged, true);
        installed.version = "2.0".into();
        installed.warnings = vec![Warning::Tabs];
        registry.put(installed.clone());
        registry.save();
        let news = look_for_updates(&setup, &|_| {});
        assert!(matches!(news.as_slice(), [News::Waiting(s)] if s.manifest.version == "2.5.1"), "{news:?}");
        assert!(asked.lock().unwrap().iter().any(|p| p == &format!("/store/update/{id}.xml")));
        // Asking for nothing more: it goes in by itself.
        installed.warnings = staged.manifest.warnings.clone();
        registry.put(installed.clone());
        registry.save();
        let news = look_for_updates(&setup, &|_| {});
        assert!(matches!(news.as_slice(), [News::Update(s)] if s.manifest.version == "2.5.1"), "{news:?}");
        // Already at that version: nothing to do.
        installed.version = "2.5.1".into();
        registry.put(installed);
        registry.save();
        assert!(look_for_updates(&setup, &|_| {}).is_empty());
        drop(worker);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_update_service_may_not_send_the_tests_store_elsewhere() {
        let id = tiny_id();
        let (address, asked) = serve(|_| {
            let answer = format!(r#"<gupdate><app appid="{id}" status="ok"><updatecheck status="ok" version="9.0" codebase="http://127.0.0.1:1/evil.crx"/></app></gupdate>"#);
            vec![(format!("/store/update/{id}.xml"), answer.into_bytes())]
        });
        let dir = scratch("elsewhere");
        let staged = stage(TINY, Store::Local, &id, &dir, "en").unwrap();
        let mut registry = Registry::load(dir.clone());
        registry.put(Installed::from_staged(&staged, true));
        registry.save();
        let setup = Setup { dir: dir.clone(), stores: Stores::with_local(Some(&format!("{address}/store/"))), engine: "1".into(), lang: "en".into(), updates: false };
        assert!(look_for_updates(&setup, &|_| {}).is_empty());
        assert_eq!(asked.lock().unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
