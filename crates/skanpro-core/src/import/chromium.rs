//! Browsers built on Chromium (Edge, Chrome, Cốc Cốc, Brave, Opera,
//! Vivaldi): their profiles (`Local State`), their passwords (`Login
//! Data`, `Login Data For Account`) and their history (`History`).
//!
//! Each password is sealed with a key of the browser's:
//! - Windows: the key is in `Local State`, sealed with DPAPI for the
//!   person's account, and opens with it; each password is `v10` +
//!   AES-256-GCM. Chrome since version 127 binds its key to Chrome itself
//!   ("app-bound encryption", `v20`): no other program may open it, so
//!   SKANPro counts those passwords as locked and the person is shown how to
//!   save them to a file in Chrome instead (as Firefox 140 does, Bugzilla
//!   1960560).
//! - macOS: the key is derived from the browser's entry in the keychain
//!   ("Chrome Safe Storage"), which macOS asks the person about; each
//!   password is `v10` + AES-128-CBC.
//! - Linux: `v10` is sealed with the fixed word "peanuts", `v11` with the
//!   desktop's keyring.

use super::{crypt, Keys};
use crate::sqlite::Db;
use crate::vault::Incoming;
use std::path::{Path, PathBuf};

/// The browsers, how they are named and where they keep their profiles.
pub struct Brand {
    pub id: &'static str,
    pub name: &'static str,
    /// Under `%LOCALAPPDATA%` (or `%APPDATA%` for Opera) on Windows.
    windows: &'static str,
    /// Under `~/Library/Application Support` on macOS.
    macos: &'static str,
    /// Under `~/.config` on Linux.
    linux: &'static str,
    /// The keychain's (or keyring's) entry for its key: service, account.
    keychain: (&'static str, &'static str),
    /// Opera keeps its one profile in the folder itself.
    roaming: bool,
}

pub const BRANDS: [Brand; 8] = [
    Brand { id: "edge", name: "Microsoft Edge", windows: r"Microsoft\Edge\User Data", macos: "Microsoft Edge", linux: "microsoft-edge", keychain: ("Microsoft Edge Safe Storage", "Microsoft Edge"), roaming: false },
    Brand { id: "chrome", name: "Google Chrome", windows: r"Google\Chrome\User Data", macos: "Google/Chrome", linux: "google-chrome", keychain: ("Chrome Safe Storage", "Chrome"), roaming: false },
    Brand { id: "coccoc", name: "Cốc Cốc", windows: r"CocCoc\Browser\User Data", macos: "Coccoc", linux: "coccoc", keychain: ("CocCoc Safe Storage", "CocCoc"), roaming: false },
    Brand { id: "brave", name: "Brave", windows: r"BraveSoftware\Brave-Browser\User Data", macos: "BraveSoftware/Brave-Browser", linux: "BraveSoftware/Brave-Browser", keychain: ("Brave Safe Storage", "Brave"), roaming: false },
    Brand { id: "opera", name: "Opera", windows: r"Opera Software\Opera Stable", macos: "com.operasoftware.Opera", linux: "opera", keychain: ("Opera Safe Storage", "Opera"), roaming: true },
    Brand { id: "operagx", name: "Opera GX", windows: r"Opera Software\Opera GX Stable", macos: "com.operasoftware.OperaGX", linux: "opera-gx", keychain: ("Opera Safe Storage", "Opera"), roaming: true },
    Brand { id: "vivaldi", name: "Vivaldi", windows: r"Vivaldi\User Data", macos: "Vivaldi", linux: "vivaldi", keychain: ("Vivaldi Safe Storage", "Vivaldi"), roaming: false },
    Brand { id: "chromium", name: "Chromium", windows: r"Chromium\User Data", macos: "Chromium", linux: "chromium", keychain: ("Chromium Safe Storage", "Chromium"), roaming: false },
];

pub fn brand(id: &str) -> Option<&'static Brand> {
    BRANDS.iter().find(|b| b.id == id)
}

/// Where a browser keeps its profiles on this system, if it is there.
pub fn root(brand: &Brand, env: &super::Env) -> Option<PathBuf> {
    let dir = if cfg!(windows) {
        let base = if brand.roaming { env.app_data.as_ref() } else { env.local_app_data.as_ref() }?;
        base.join(brand.windows)
    } else if cfg!(target_os = "macos") {
        env.home.as_ref()?.join("Library").join("Application Support").join(brand.macos)
    } else {
        env.home.as_ref()?.join(".config").join(brand.linux)
    };
    dir.is_dir().then_some(dir)
}

/// The profiles under a browser's folder: their folders and the names the
/// person gave them, from `Local State` (or the folders that look like
/// profiles, when it says nothing).
pub fn profiles(root: &Path) -> Vec<(String, PathBuf)> {
    let looks_like = |dir: &Path| ["Login Data", "History"].iter().any(|f| dir.join(f).is_file());
    if looks_like(root) {
        // Opera: the folder is the profile.
        return vec![(String::new(), root.to_path_buf())];
    }
    let state = local_state(root);
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    if let Some(cache) = state.as_ref().and_then(|s| s.pointer("/profile/info_cache")).and_then(|c| c.as_object()) {
        for (dir, info) in cache {
            let path = root.join(dir);
            if looks_like(&path) {
                let name = info.get("name").and_then(|n| n.as_str()).unwrap_or(dir).to_string();
                out.push((name, path));
            }
        }
    }
    if out.is_empty() {
        if let Ok(entries) = std::fs::read_dir(root) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if (name == "Default" || name.starts_with("Profile ")) && looks_like(&entry.path()) {
                    out.push((name, entry.path()));
                }
            }
        }
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

fn local_state(root: &Path) -> Option<serde_json::Value> {
    std::fs::read(root.join("Local State")).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

/// The key that opens a browser's passwords, as this system keeps it.
pub enum Key {
    /// Windows: AES-256-GCM.
    Gcm(Vec<u8>),
    /// macOS and Linux: AES-128-CBC, for `v10` and `v11`.
    Cbc { v10: Option<[u8; 16]>, v11: Option<[u8; 16]> },
    /// Not to be had.
    None,
}

fn cbc_key(secret: &[u8], rounds: u32) -> [u8; 16] {
    let mut key = [0u8; 16];
    crypt::pbkdf2_sha1(secret, b"saltysalt", rounds, &mut key);
    key
}

/// The browser's key. On macOS this asks the keychain, which may ask the
/// person.
pub fn key(brand: &Brand, root: &Path, keys: &dyn Keys) -> Key {
    if cfg!(windows) {
        use base64::Engine;
        let sealed = local_state(root)
            .and_then(|s| s.pointer("/os_crypt/encrypted_key").and_then(|k| k.as_str()).map(str::to_string))
            .and_then(|k| base64::engine::general_purpose::STANDARD.decode(k).ok());
        match sealed.as_deref().and_then(|s| s.strip_prefix(b"DPAPI")).and_then(|s| keys.unprotect(s)) {
            Some(key) if key.len() == 32 => Key::Gcm(key),
            _ => Key::None,
        }
    } else if cfg!(target_os = "macos") {
        match keys.safe_storage(brand.keychain.0, brand.keychain.1) {
            Some(secret) => Key::Cbc { v10: Some(cbc_key(&secret, 1003)), v11: None },
            None => Key::None,
        }
    } else {
        let v11 = keys.safe_storage(brand.keychain.0, brand.keychain.1).map(|s| cbc_key(&s, 1));
        Key::Cbc { v10: Some(cbc_key(b"peanuts", 1)), v11 }
    }
}

/// What became of one sealed password.
#[derive(Debug, PartialEq, Eq)]
pub enum Opened {
    Text(String),
    /// Bound to the browser that sealed it (`v20`).
    Locked,
    Failed,
}

pub fn open(blob: &[u8], key: &Key, keys: &dyn Keys) -> Opened {
    if blob.is_empty() {
        return Opened::Text(String::new());
    }
    let text = |bytes: Option<Vec<u8>>| bytes.and_then(|b| String::from_utf8(b).ok()).map_or(Opened::Failed, Opened::Text);
    if blob.starts_with(b"v20") {
        return Opened::Locked;
    }
    match (blob.get(..3), key) {
        (Some(b"v10" | b"v11"), Key::Gcm(key)) if blob.len() > 3 + 12 + 16 => text(crypt::aes_gcm(key, &blob[3..15], &blob[15..])),
        (Some(b"v10"), Key::Cbc { v10: Some(k), .. }) => text(crypt::aes_cbc(k, &[b' '; 16], &blob[3..]).and_then(|p| crypt::unpad(p, 16))),
        (Some(b"v11"), Key::Cbc { v11: Some(k), .. }) => text(crypt::aes_cbc(k, &[b' '; 16], &blob[3..]).and_then(|p| crypt::unpad(p, 16))),
        (Some(b"v10" | b"v11"), _) => Opened::Failed,
        // Before Chrome 80, each password was sealed with DPAPI itself.
        _ if cfg!(windows) => text(keys.unprotect(blob)),
        _ => Opened::Failed,
    }
}

/// Chromium's time: microseconds since 1601. To Unix seconds.
fn unix(webkit: i64) -> u64 {
    (webkit.max(0) as u64 / 1_000_000).saturating_sub(11_644_473_600)
}

const LOGIN_FILES: [&str; 2] = ["Login Data", "Login Data For Account"];

/// How many passwords a profile has, and how many of them are bound to the
/// browser, without opening any.
pub fn count_logins(profile: &Path) -> (usize, usize) {
    let (mut all, mut locked) = (0, 0);
    for file in LOGIN_FILES {
        let Ok(db) = Db::open(&profile.join(file)) else { continue };
        let _ = db.rows("logins", &["origin_url", "password_value", "blacklisted_by_user"], |row| {
            if row[2].int() == 0 && row[0].text().starts_with("http") && !row[1].bytes().is_empty() {
                all += 1;
                locked += usize::from(row[1].bytes().starts_with(b"v20"));
            }
            true
        });
    }
    (all, locked)
}

/// What a profile's passwords gave.
#[derive(Default, Debug)]
pub struct Logins {
    pub logins: Vec<Incoming>,
    /// Sites where the person told the browser never to save.
    pub never: Vec<String>,
    pub locked: usize,
    pub failed: usize,
    /// Every file of passwords there is was read to its end, and every
    /// password in it opened or is known to be locked: what is not among
    /// `logins` is not in that browser (D-113 follows its removals only then).
    pub whole: bool,
}

pub fn logins(profile: &Path, key: &Key, keys: &dyn Keys) -> Logins {
    let mut out = Logins { whole: true, ..Logins::default() };
    for file in LOGIN_FILES {
        let path = profile.join(file);
        let Ok(db) = Db::open(&path) else {
            out.whole &= !path.exists();
            continue;
        };
        let read = db.rows(
            "logins",
            &["origin_url", "signon_realm", "username_value", "password_value", "blacklisted_by_user", "date_created", "date_last_used", "date_password_modified"],
            |row| {
                let url = if row[0].text().is_empty() { row[1].text() } else { row[0].text() };
                if !url.starts_with("http") {
                    return true;
                }
                if row[4].int() != 0 {
                    out.never.push(url.to_string());
                    return true;
                }
                if row[3].bytes().is_empty() {
                    return true;
                }
                match open(row[3].bytes(), key, keys) {
                    Opened::Text(password) => out.logins.push(Incoming {
                        url: url.to_string(),
                        username: row[2].text().to_string(),
                        password,
                        note: String::new(),
                        created: unix(row[5].int()),
                        used: unix(row[6].int()),
                        changed: unix(row[7].int()),
                    }),
                    Opened::Locked => out.locked += 1,
                    Opened::Failed => out.failed += 1,
                }
                true
            },
        );
        out.whole &= read.is_ok();
    }
    out.whole &= out.failed == 0;
    out
}

/// Pages visited, from `History`: (address, title, visits, last visit in
/// Unix seconds), the latest `limit`.
pub fn history(profile: &Path, limit: usize, since: u64) -> Vec<(String, String, u32, u64)> {
    let Ok(db) = Db::open(&profile.join("History")) else { return Vec::new() };
    let mut out = Vec::new();
    let _ = db.rows("urls", &["url", "title", "visit_count", "last_visit_time", "hidden"], |row| {
        let url = row[0].text();
        if row[4].int() == 0 && (url.starts_with("https://") || url.starts_with("http://")) && unix(row[3].int()) > since {
            out.push((url.to_string(), row[1].text().to_string(), row[2].int().clamp(1, i64::from(u32::MAX)) as u32, unix(row[3].int())));
        }
        true
    });
    super::latest(out, limit)
}

/// The bookmarks bar's own links, in its order: (address, title). Folders
/// on the bar are left out (a pin is one page). None when the profile has
/// no `Bookmarks` file that can be read.
pub fn bookmarks(profile: &Path) -> Option<Vec<(String, String)>> {
    let text = std::fs::read(profile.join("Bookmarks")).ok()?;
    let tree: serde_json::Value = serde_json::from_slice(&text).ok()?;
    let bar = tree.pointer("/roots/bookmark_bar/children")?.as_array()?;
    Some(
        bar.iter()
            .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("url"))
            .filter_map(|b| Some((b.get("url")?.as_str()?.to_string(), b.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string())))
            .filter(|(url, _)| url.starts_with("https://") || url.starts_with("http://"))
            .collect(),
    )
}

/// The files that change when the profile's passwords, history or
/// bookmarks bar change.
pub fn watched(profile: &Path) -> Vec<PathBuf> {
    ["Login Data", "Login Data-wal", "Login Data For Account", "Login Data For Account-wal", "History", "History-wal", "Bookmarks"].iter().map(|f| profile.join(f)).collect()
}

pub fn count_history(profile: &Path) -> usize {
    let Ok(db) = Db::open(&profile.join("History")) else { return 0 };
    let mut n = 0;
    let _ = db.rows("urls", &["hidden"], |row| {
        n += usize::from(row[0].int() == 0);
        true
    });
    n
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::import::crypt::seal;

    pub struct FakeKeys {
        pub dpapi: Vec<u8>,
        pub secret: Option<Vec<u8>>,
    }

    impl Keys for FakeKeys {
        /// Stands in for DPAPI: "sealed" is the plain text after a marker.
        fn unprotect(&self, blob: &[u8]) -> Option<Vec<u8>> {
            blob.strip_prefix(self.dpapi.as_slice()).map(<[u8]>::to_vec)
        }
        fn safe_storage(&self, _service: &str, _account: &str) -> Option<Vec<u8>> {
            self.secret.clone()
        }
    }

    pub fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// A profile as this system's Chrome would write it, under `root`.
    pub fn make_profile(root: &Path, keys: &FakeKeys) -> Option<PathBuf> {
        use base64::Engine;
        let profile = root.join("Default");
        std::fs::create_dir_all(&profile).ok()?;
        let gcm_key = [0x33u8; 32];
        let sealed_key = [b"DPAPI".as_slice(), &keys.dpapi, &gcm_key].concat();
        let state = serde_json::json!({
            "os_crypt": { "encrypted_key": base64::engine::general_purpose::STANDARD.encode(&sealed_key) },
            "profile": { "info_cache": { "Default": { "name": "Duy" }, "Profile 9": { "name": "gone" } } }
        });
        std::fs::write(root.join("Local State"), state.to_string()).ok()?;
        let seal_pw = |plain: &str| -> Vec<u8> {
            if cfg!(windows) {
                [b"v10".as_slice(), &[7u8; 12], &seal::aes_gcm(&gcm_key, &[7u8; 12], plain.as_bytes())].concat()
            } else {
                let rounds = if cfg!(target_os = "macos") { 1003 } else { 1 };
                let secret = if cfg!(target_os = "macos") { keys.secret.clone().unwrap() } else { b"peanuts".to_vec() };
                [b"v10".as_slice(), &seal::aes_cbc(&cbc_key(&secret, rounds), &[b' '; 16], plain.as_bytes())].concat()
            }
        };
        let rows = [
            ("https://accounts.google.com/signin", "https://accounts.google.com/", "duy@example.com", hex(&seal_pw("mật khẩu 1")), 0, 13_300_000_000_000_000i64),
            ("https://bank.example/", "https://bank.example/", "duy", hex(b"v20whatever-bound-to-chrome"), 0, 0),
            ("", "android://hash@com.example.app/", "x", hex(&seal_pw("y")), 0, 0),
            ("https://never.example/", "https://never.example/", "", String::new(), 1, 0),
            ("https://federated.example/", "https://federated.example/", "z", String::new(), 0, 0),
        ];
        let values: Vec<String> = rows
            .iter()
            .map(|(o, r, u, p, b, d)| format!("('{o}', '{r}', '{u}', bytes.fromhex('{p}'), {b}, {d}, {d}, {d})"))
            .collect();
        let script = format!(
            "import sqlite3,sys\ncon=sqlite3.connect(sys.argv[1]+'/Login Data')\n\
             con.execute('CREATE TABLE logins (origin_url VARCHAR NOT NULL, action_url VARCHAR, username_element VARCHAR, username_value VARCHAR, password_element VARCHAR, password_value BLOB, submit_element VARCHAR, signon_realm VARCHAR NOT NULL, date_created INTEGER NOT NULL, blacklisted_by_user INTEGER NOT NULL, scheme INTEGER NOT NULL, password_type INTEGER, times_used INTEGER, form_data BLOB, display_name VARCHAR, icon_url VARCHAR, federation_url VARCHAR, skip_zero_click INTEGER, generation_upload_status INTEGER, possible_username_pairs BLOB, id INTEGER PRIMARY KEY AUTOINCREMENT, date_last_used INTEGER NOT NULL DEFAULT 0, moving_blocked_for BLOB, date_password_modified INTEGER NOT NULL DEFAULT 0, sender_email VARCHAR, sender_name VARCHAR, date_received INTEGER, sharing_notification_displayed INTEGER NOT NULL DEFAULT 0, keychain_identifier BLOB, sender_profile_image_url VARCHAR, date_last_filled INTEGER NOT NULL DEFAULT 0, UNIQUE (origin_url, username_element, username_value, password_element, signon_realm))')\n\
             for v in [{}]:\n    con.execute('INSERT INTO logins (origin_url, signon_realm, username_value, password_value, blacklisted_by_user, date_created, date_last_used, date_password_modified, scheme) VALUES (?,?,?,?,?,?,?,?,0)', v)\n\
             con.commit()\n\
             h=sqlite3.connect(sys.argv[1]+'/History')\n\
             h.execute('CREATE TABLE urls(id INTEGER PRIMARY KEY AUTOINCREMENT,url LONGVARCHAR,title LONGVARCHAR,visit_count INTEGER DEFAULT 0 NOT NULL,typed_count INTEGER DEFAULT 0 NOT NULL,last_visit_time INTEGER NOT NULL,hidden INTEGER DEFAULT 0 NOT NULL)')\n\
             h.executemany('INSERT INTO urls (url, title, visit_count, last_visit_time, hidden) VALUES (?,?,?,?,?)', [('https://vnexpress.net/', 'VnExpress', 30, 13300000000000000, 0), ('https://old.example/', 'Old', 2, 13200000000000000, 0), ('https://h.example/', 'H', 1, 13300000000000000, 1), ('chrome://settings/', 'S', 5, 13300000000000000, 0)])\n\
             h.commit()\n",
            values.join(", ")
        );
        let ok = std::process::Command::new("python3").arg("-I").arg("-c").arg(&script).arg(&profile).status().ok()?.success();
        ok.then_some(profile)
    }

    #[test]
    fn opens_what_it_may_and_counts_what_is_bound_to_chrome() {
        let root = std::env::temp_dir().join(format!("skanpro-chromium-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let keys = FakeKeys { dpapi: b"sealed-for-duy:".to_vec(), secret: Some(b"keychain-secret".to_vec()) };
        let Some(profile) = make_profile(&root, &keys) else {
            eprintln!("no python3 with sqlite3 here: skipped");
            return;
        };
        assert_eq!(profiles(&root), vec![("Duy".to_string(), profile.clone())]);
        assert_eq!(count_logins(&profile), (2, 1), "not an app's, a site never saved for, or one with no password");
        let brand = brand("chrome").unwrap();
        let key = key(brand, &root, &keys);
        assert!(!matches!(key, Key::None));
        let got = logins(&profile, &key, &keys);
        assert_eq!(got.locked, 1);
        assert_eq!(got.failed, 0);
        assert_eq!(got.never, vec!["https://never.example/".to_string()]);
        assert_eq!(got.logins.len(), 1, "the app's password is not a site's");
        let l = &got.logins[0];
        assert_eq!((l.url.as_str(), l.username.as_str(), l.password.as_str()), ("https://accounts.google.com/signin", "duy@example.com", "mật khẩu 1"));
        assert_eq!(l.created, 13_300_000_000 - 11_644_473_600);
        // Without the key nothing opens.
        let none = logins(&profile, &Key::None, &FakeKeys { dpapi: b"other".to_vec(), secret: None });
        assert!(none.logins.is_empty());
        assert_eq!((none.locked, none.failed), (1, 1));
        let visits = history(&profile, 10, 0);
        assert_eq!(visits.iter().map(|v| v.0.as_str()).collect::<Vec<_>>(), ["https://vnexpress.net/", "https://old.example/"]);
        assert_eq!(visits[0].2, 30);
        assert_eq!(count_history(&profile), 3);
        // Only what was visited after a moment.
        let after = history(&profile, 10, 13_250_000_000 - 11_644_473_600);
        assert_eq!(after.iter().map(|v| v.0.as_str()).collect::<Vec<_>>(), ["https://vnexpress.net/"]);
        assert!(got.whole, "all read: one not there is gone there");
        assert!(!none.whole, "without the key, not all could be read");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_bookmarks_bar_gives_its_own_links_in_order() {
        let profile = std::env::temp_dir().join(format!("skanpro-bookmarks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&profile);
        std::fs::create_dir_all(&profile).unwrap();
        assert_eq!(bookmarks(&profile), None, "no file");
        let file = serde_json::json!({
            "checksum": "x", "version": 1,
            "roots": {
                "bookmark_bar": { "type": "folder", "name": "Thanh dấu trang", "children": [
                    { "type": "url", "name": "Google Dịch", "url": "https://translate.google.com/" },
                    { "type": "folder", "name": "Dịch vụ", "children": [ { "type": "url", "name": "Inside", "url": "https://inside.example/" } ] },
                    { "type": "url", "name": "Bookmarklet", "url": "javascript:void(0)" },
                    { "type": "url", "name": "ChatGPT", "url": "https://chatgpt.com/" }
                ] },
                "other": { "type": "folder", "children": [ { "type": "url", "name": "Other", "url": "https://other.example/" } ] }
            }
        });
        std::fs::write(profile.join("Bookmarks"), file.to_string()).unwrap();
        assert_eq!(
            bookmarks(&profile),
            Some(vec![("https://translate.google.com/".to_string(), "Google Dịch".to_string()), ("https://chatgpt.com/".to_string(), "ChatGPT".to_string())])
        );
        std::fs::write(profile.join("Bookmarks"), "{ half written").unwrap();
        assert_eq!(bookmarks(&profile), None);
        let _ = std::fs::remove_dir_all(&profile);
    }
}
