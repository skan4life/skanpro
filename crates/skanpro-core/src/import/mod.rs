//! Bringing in what the person has in other browsers (D-111): their saved
//! passwords and the pages they visited, from Edge, Chrome, Cốc Cốc,
//! Brave, Opera, Vivaldi and Firefox on this computer. Only when the person
//! presses for it, one browser profile at a time, and nothing leaves the
//! computer.
//!
//! `find` looks and counts without opening any password; `take` opens
//! them. Both read files that may be large and take the system's key
//! store (which may ask the person on macOS), so the app runs them on a
//! thread of their own.

pub mod chromium;
pub mod crypt;
pub mod der;
pub mod firefox;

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
    #[serde(skip)]
    dir: PathBuf,
    #[serde(skip)]
    root: PathBuf,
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
            if passwords + history > 0 {
                let lock = (locked > 0).then_some(Lock::AppBound);
                out.push(Source { id: profile_id(brand.id, &dir), browser: brand.id, name: brand.name, profile, passwords, locked, lock, history, dir, root: root.clone() });
            }
        }
    }
    let firefox_root = if cfg!(windows) {
        env.app_data.as_ref().map(|d| d.join("Mozilla").join("Firefox"))
    } else if cfg!(target_os = "macos") {
        env.home.as_ref().map(|h| h.join("Library").join("Application Support").join("Firefox"))
    } else {
        env.home.as_ref().map(|h| h.join(".mozilla").join("firefox"))
    };
    if let Some(root) = firefox_root {
        for (profile, dir) in firefox::profiles(&root) {
            let passwords = firefox::count_logins(&dir);
            let history = firefox::count_history(&dir);
            if passwords + history == 0 {
                continue;
            }
            // Opening the key is cheap and says whether a primary password
            // stands in the way, which the person had better know first.
            let lock = (passwords > 0 && firefox::key(&dir, b"") == Err(firefox::Locked::PrimaryPassword)).then_some(Lock::PrimaryPassword);
            let locked = if lock.is_some() { passwords } else { 0 };
            out.push(Source { id: profile_id("firefox", &dir), browser: "firefox", name: "Mozilla Firefox", profile, passwords, locked, lock, history, dir, root: root.clone() });
        }
    }
    out
}

/// What to bring in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct What {
    pub passwords: bool,
    pub history: bool,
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
}

/// Open what `source` has. `limit` caps the pages of history, the latest kept.
pub fn take(source: &Source, what: What, keys: &dyn Keys, limit: usize) -> Taken {
    let mut taken = Taken::default();
    if source.browser == "firefox" {
        if what.passwords && source.passwords > 0 {
            match firefox::key(&source.dir, b"") {
                Ok(key) => {
                    let (logins, failed) = firefox::logins(&source.dir, &key);
                    taken.logins = logins;
                    taken.failed = failed;
                }
                Err(firefox::Locked::PrimaryPassword) => taken.locked = source.passwords,
                Err(firefox::Locked::NoKey) => taken.failed = source.passwords,
            }
        }
        if what.history {
            taken.visits = firefox::history(&source.dir, limit);
        }
        return taken;
    }
    let Some(brand) = chromium::brand(source.browser) else { return taken };
    if what.passwords && source.passwords > 0 {
        let key = chromium::key(brand, &source.root, keys);
        let got = chromium::logins(&source.dir, &key, keys);
        taken.logins = got.logins;
        taken.never = got.never;
        taken.locked = got.locked;
        taken.failed = got.failed;
    }
    if what.history {
        taken.visits = chromium::history(&source.dir, limit);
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
        let taken = take(edge, What { passwords: true, history: true }, &keys, 1);
        assert_eq!(taken.logins.len(), 1);
        assert_eq!(taken.locked, 1);
        assert_eq!(taken.visits.len(), 1, "the limit holds");
        assert_eq!(taken.visits[0].0, "https://vnexpress.net/", "the latest first");
        let only_history = take(edge, What { passwords: false, history: true }, &keys, 10);
        assert!(only_history.logins.is_empty());
        let fx = &found[1];
        assert_eq!((fx.passwords, fx.lock, fx.history), (2, None, 2));
        let taken = take(fx, What { passwords: true, history: false }, &keys, 10);
        assert_eq!(taken.logins.len(), 2);
        assert!(taken.visits.is_empty());
    }
}
