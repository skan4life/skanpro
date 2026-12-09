//! Bringing in what the person has in other browsers (D-111): their saved
//! passwords, the pages they visited and the links on their bookmarks bar,
//! from Edge, Chrome, Cốc Cốc, Brave, Opera, Vivaldi and Firefox on this
//! computer. Only when the person presses for it, or once they asked for
//! it to happen on every start (D-113), one browser profile at a time, and
//! nothing leaves the computer.
//!
//! `find` looks and counts without opening any password; `take` opens
//! them. Both read files that may be large and take the system's key
//! store (which may ask the person on macOS), so the app runs them on a
//! thread of their own.

pub mod chromium;
pub mod crypt;
pub mod der;
pub mod firefox;
pub mod follow;

use crate::vault::Incoming;
use serde::Serialize;
use std::path::PathBuf;

/// What the system keeps for other programs, as the platform gives it.
pub trait Keys {
    /// Windows: open a DPAPI blob sealed for this account. Elsewhere None.
    fn unprotect(&self, blob: &[u8]) -> Option<Vec<u8>>;
    /// macOS: the keychain's secret for (service, account), which macOS may
    /// ask the person about; Linux: the keyring's. Windows: None.
    fn safe_storage(&self, service: &str, account: &str) -> Option<Vec<u8>>;
}

/// The folders the browsers are under.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub local_app_data: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub home: Option<PathBuf>,
}

impl Env {
    pub fn from_system() -> Self {
        let var = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        Self { local_app_data: var("LOCALAPPDATA"), app_data: var("APPDATA"), home: var("HOME").or_else(|| var("USERPROFILE")) }
    }
}

/// Why a profile's passwords cannot all be opened here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Lock {
    /// Chrome binds its key to itself (app-bound encryption).
    AppBound,
    /// Firefox has a primary password.
    PrimaryPassword,
}

/// A browser profile that has something to bring in.
#[derive(Clone, Debug, Serialize)]
pub struct Source {
    /// `edge/Default`, `firefox/abc.default-release`: names it for `take`.
    pub id: String,
    /// The browser: `edge`, `chrome`, `coccoc`, `firefox`...
    pub browser: &'static str,
    pub name: &'static str,
    /// The profile's name in that browser, when it has one.
    pub profile: String,
    pub passwords: usize,
    /// Of those, how many cannot be opened here, and why.
    pub locked: usize,
    pub lock: Option<Lock>,
    pub history: usize,
    /// Links on its bookmarks bar.
    pub bookmarks: usize,
    /// When the person last browsed in it (its history file last changed),
    /// Unix seconds: the one used last is the one offered (D-113).
    pub used: u64,
    #[serde(skip)]
    dir: PathBuf,
    #[serde(skip)]
    root: PathBuf,
}

impl Source {
    /// The browser's everyday name, without the maker: "Edge", "Chrome",
    /// "Firefox". For a short line such as the offer's question.
    pub fn short_name(&self) -> &'static str {
        ["Microsoft ", "Google ", "Mozilla "].iter().find_map(|maker| self.name.strip_prefix(maker)).unwrap_or(self.name)
    }
}

fn profile_id(browser: &str, dir: &std::path::Path) -> String {
    format!("{browser}/{}", dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
}

/// The browser profiles on this computer that have passwords or history.
pub fn find(env: &Env) -> Vec<Source> {
    let mut out = Vec::new();
    for brand in &chromium::BRANDS {
        let Some(root) = chromium::root(brand, env) else { continue };
        for (profile, dir) in chromium::profiles(&root) {
            let (passwords, locked) = chromium::count_logins(&dir);
            let history = chromium::count_history(&dir);
            let bookmarks = chromium::bookmarks(&dir).map_or(0, |b| b.len());
            if passwords + history + bookmarks > 0 {
                let lock = (locked > 0).then_some(Lock::AppBound);
                let used = changed_at(&dir.join("History"));
                out.push(Source { id: profile_id(brand.id, &dir), browser: brand.id, name: brand.name, profile, passwords, locked, lock, history, bookmarks, used, dir, root: root.clone() });
            }
        }
    }
    if let Some(root) = firefox_root(env) {
        for (profile, dir) in firefox::profiles(&root) {
            let passwords = firefox::count_logins(&dir);
            let history = firefox::count_history(&dir);
            let bookmarks = firefox::bookmarks(&dir).map_or(0, |b| b.len());
            if passwords + history + bookmarks == 0 {
                continue;
            }
            // Opening the key is cheap and says whether a primary password
            // stands in the way, which the person had better know first.
            let lock = (passwords > 0 && firefox::key(&dir, b"") == Err(firefox::Locked::PrimaryPassword)).then_some(Lock::PrimaryPassword);
            let locked = if lock.is_some() { passwords } else { 0 };
            let used = changed_at(&dir.join("places.sqlite")).max(changed_at(&dir.join("places.sqlite-wal")));
            out.push(Source { id: profile_id("firefox", &dir), browser: "firefox", name: "Mozilla Firefox", profile, passwords, locked, lock, history, bookmarks, used, dir, root: root.clone() });
        }
    }
    out
}

/// When a file last changed, Unix seconds (0: not there).
fn changed_at(path: &std::path::Path) -> u64 {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// The profile to offer to follow (D-113): the one browsed in last, among
/// those with something SKANPro can bring in (not only locked passwords).
pub fn pick(sources: &[Source]) -> Option<&Source> {
    sources.iter().filter(|s| s.passwords.saturating_sub(s.locked) + s.history + s.bookmarks > 0).max_by_key(|s| s.used)
}

/// A mark of how things stand in a profile's files (their sizes and times):
/// when it is the same as last time, nothing there changed and nothing is
/// read (D-113).
pub fn stamp(source: &Source) -> u64 {
    use std::hash::{Hash, Hasher};
    let files = if source.browser == "firefox" { firefox::watched(&source.dir) } else { chromium::watched(&source.dir) };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for f in files {
        match std::fs::metadata(&f) {
            Ok(m) => (m.len(), m.modified().ok()).hash(&mut h),
            Err(_) => 0u8.hash(&mut h),
        }
    }
    h.finish()
}

/// The profile named `id` (as `find` names them), without counting what
/// is in it: for a look at the browser followed (D-113), which reads only
/// what changed.
pub fn find_one(env: &Env, id: &str) -> Option<Source> {
    let (browser, _) = id.split_once('/')?;
    let bare = |browser: &'static str, name: &'static str, profile: String, dir: PathBuf, root: PathBuf| Source {
        id: id.to_string(),
        browser,
        name,
        profile,
        passwords: 0,
        locked: 0,
        lock: None,
        history: 0,
        bookmarks: 0,
        used: 0,
        dir,
        root,
    };
    if browser == "firefox" {
        let root = firefox_root(env)?;
        let (profile, dir) = firefox::profiles(&root).into_iter().find(|(_, dir)| profile_id("firefox", dir) == id)?;
        return Some(bare("firefox", "Mozilla Firefox", profile, dir, root));
    }
    let brand = chromium::brand(browser)?;
    let root = chromium::root(brand, env)?;
    let (profile, dir) = chromium::profiles(&root).into_iter().find(|(_, dir)| profile_id(brand.id, dir) == id)?;
    Some(bare(brand.id, brand.name, profile, dir, root))
}

fn firefox_root(env: &Env) -> Option<PathBuf> {
    if cfg!(windows) {
        env.app_data.as_ref().map(|d| d.join("Mozilla").join("Firefox"))
    } else if cfg!(target_os = "macos") {
        env.home.as_ref().map(|h| h.join("Library").join("Application Support").join("Firefox"))
    } else {
        env.home.as_ref().map(|h| h.join(".mozilla").join("firefox"))
    }
}

/// What to bring in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct What {
    pub passwords: bool,
    pub history: bool,
    /// The links on the bookmarks bar, which become pinned shortcuts.
    pub bookmarks: bool,
    /// Only pages visited after this (Unix seconds); 0: all.
    pub since: u64,
}

/// What came out of a profile.
#[derive(Debug, Default)]
pub struct Taken {
    pub logins: Vec<Incoming>,
    /// Sites the person told that browser never to save on.
    pub never: Vec<String>,
    /// (address, title, visits, last visit in Unix seconds).
    pub visits: Vec<(String, String, u32, u64)>,
    /// Passwords that could not be opened here: bound to their browser, or
    /// behind a primary password.
    pub locked: usize,
    /// Passwords that should have opened and did not.
    pub failed: usize,
    /// Every password there was read (opened, or known to be locked): one
    /// not among `logins` is not in that browser any more.
    pub whole: bool,
    /// The bookmarks bar's links, when asked for and readable.
    pub bar: Option<Vec<(String, String)>>,
}

/// Open what `source` has. `limit` caps the pages of history, the latest kept.
pub fn take(source: &Source, what: What, keys: &dyn Keys, limit: usize) -> Taken {
    let mut taken = Taken::default();
    if source.browser == "firefox" {
        if what.passwords {
            let there = firefox::count_logins(&source.dir);
            taken.whole = firefox::logins_whole(&source.dir);
            if there > 0 {
                match firefox::key(&source.dir, b"") {
                    Ok(key) => {
                        let (logins, failed) = firefox::logins(&source.dir, &key);
                        taken.logins = logins;
                        taken.failed = failed;
                    }
                    Err(firefox::Locked::PrimaryPassword) => taken.locked = there,
                    Err(firefox::Locked::NoKey) => taken.failed = there,
                }
            }
            taken.whole &= taken.failed == 0;
        }
        if what.history {
            taken.visits = firefox::history(&source.dir, limit, what.since);
        }
        if what.bookmarks {
            taken.bar = firefox::bookmarks(&source.dir);
        }
        return taken;
    }
    let Some(brand) = chromium::brand(source.browser) else { return taken };
    if what.passwords {
        let key = chromium::key(brand, &source.root, keys);
        let got = chromium::logins(&source.dir, &key, keys);
        taken.logins = got.logins;
        taken.never = got.never;
        taken.locked = got.locked;
        taken.failed = got.failed;
        taken.whole = got.whole;
    }
    if what.history {
        taken.visits = chromium::history(&source.dir, limit, what.since);
    }
    if what.bookmarks {
        taken.bar = chromium::bookmarks(&source.dir);
    }
    taken
}

/// The `limit` most recently visited of `visits`, the latest first.
fn latest(mut visits: Vec<(String, String, u32, u64)>, limit: usize) -> Vec<(String, String, u32, u64)> {
    visits.sort_by(|a, b| b.3.cmp(&a.3).then(b.2.cmp(&a.2)));
    visits.truncate(limit);
    visits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_and_takes_from_every_browser_it_knows() {
        let home = std::env::temp_dir().join(format!("skanpro-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let env = Env { local_app_data: Some(home.join("Local")), app_data: Some(home.join("Roaming")), home: Some(home.clone()) };
        let keys = chromium::tests::FakeKeys { dpapi: b"for-duy:".to_vec(), secret: Some(b"s".to_vec()) };
        let edge_root = chromium::root(&chromium::BRANDS[0], &Env { local_app_data: Some(home.join("Local")), ..env.clone() });
        assert!(edge_root.is_none(), "nothing there yet");
        let edge_dir = if cfg!(windows) {
            home.join("Local").join(r"Microsoft\Edge\User Data")
        } else if cfg!(target_os = "macos") {
            home.join("Library/Application Support/Microsoft Edge")
        } else {
            home.join(".config/microsoft-edge")
        };
        if chromium::tests::make_profile(&edge_dir, &keys).is_none() {
            eprintln!("no python3 with sqlite3 here: skipped");
            return;
        }
        let ff_root = if cfg!(windows) {
            home.join("Roaming").join(r"Mozilla\Firefox")
        } else if cfg!(target_os = "macos") {
            home.join("Library/Application Support/Firefox")
        } else {
            home.join(".mozilla/firefox")
        };
        assert!(firefox::tests::make_profile(&ff_root.join("Profiles").join("x.default"), "", false, true).is_some());
        std::fs::write(ff_root.join("profiles.ini"), "[Profile0]\nName=default\nIsRelative=1\nPath=Profiles/x.default\n").unwrap();

        let found = find(&env);
        let ids: Vec<&str> = found.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["edge/Default", "firefox/x.default"]);
        let edge = &found[0];
        assert_eq!((edge.name, edge.profile.as_str(), edge.passwords, edge.locked, edge.lock, edge.history), ("Microsoft Edge", "Duy", 2, 1, Some(Lock::AppBound), 3));
        assert_eq!(edge.short_name(), "Edge");
        let taken = take(edge, What { passwords: true, history: true, ..What::default() }, &keys, 1);
        assert_eq!(taken.logins.len(), 1);
        assert_eq!(taken.locked, 1);
        assert_eq!(taken.visits.len(), 1, "the limit holds");
        assert_eq!(taken.visits[0].0, "https://vnexpress.net/", "the latest first");
        let only_history = take(edge, What { history: true, ..What::default() }, &keys, 10);
        assert!(only_history.logins.is_empty());
        let fx = &found[1];
        assert_eq!((fx.passwords, fx.lock, fx.history, fx.bookmarks), (2, None, 2, 2));
        // One profile by its name, for a look at the one followed.
        let one = find_one(&env, "edge/Default").unwrap();
        assert_eq!((one.browser, one.dir.clone()), ("edge", edge.dir.clone()));
        assert_eq!(find_one(&env, "firefox/x.default").unwrap().dir, fx.dir);
        assert!(find_one(&env, "edge/Profile 9").is_none() && find_one(&env, "nonsense").is_none() && find_one(&env, "edge/../x").is_none());
        // The same files, the same mark; a change there, another.
        let mark = stamp(&one);
        assert_eq!(stamp(&one), mark);
        std::fs::write(one.dir.join("Bookmarks"), "{}").unwrap();
        assert_ne!(stamp(&one), mark);
        // The one offered is the one browsed in last.
        let mut two = found.clone();
        two[0].used = 10;
        two[1].used = 20;
        assert_eq!(pick(&two).unwrap().id, "firefox/x.default");
        two[1].passwords = 0;
        two[1].history = 0;
        two[1].bookmarks = 0;
        assert_eq!(pick(&two).unwrap().id, "edge/Default", "nothing to bring from the other");
        let taken = take(fx, What { passwords: true, ..What::default() }, &keys, 10);
        assert_eq!(taken.logins.len(), 2);
        assert!(taken.visits.is_empty());
    }
}
