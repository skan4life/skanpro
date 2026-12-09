//! Where SKANPro keeps its files.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "SKANPro";

/// The root of all persistent state for one profile.
#[derive(Clone, Debug)]
pub struct DataDirs {
    pub root: PathBuf,
}

impl DataDirs {
    /// Resolution order: an explicit override (`--data-dir`), a `portable`
    /// marker file beside the executable, then the per-user OS location.
    pub fn resolve(explicit: Option<PathBuf>) -> Self {
        if let Some(root) = explicit {
            return Self { root };
        }
        if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
            if dir.join("portable").exists() {
                return Self { root: dir.join("data") };
            }
        }
        Self { root: default_root() }
    }

    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn session(&self) -> PathBuf {
        self.root.join("session.json")
    }
    pub fn history(&self) -> PathBuf {
        self.root.join("history.json")
    }
    /// The pages that fell out of the history, kept for the history page
    /// (D-146).
    pub fn history_archive(&self) -> PathBuf {
        self.root.join("history-archive.jsonl")
    }
    /// The engine's own profile (cookies, cache, site storage).
    pub fn webview(&self) -> PathBuf {
        self.root.join("webview")
    }
    pub fn shield(&self) -> PathBuf {
        self.root.join("shield")
    }
    /// The icons of the sites on the new tab page.
    pub fn site_icons(&self) -> PathBuf {
        self.root.join("site-icons.json")
    }
    pub fn downloads(&self) -> PathBuf {
        self.root.join("downloads.json")
    }
    /// Saved passwords, sealed (D-110).
    pub fn passwords(&self) -> PathBuf {
        self.root.join("passwords.vault")
    }
    /// The key that seals them, itself sealed by the system (DPAPI on
    /// Windows; on macOS the keychain holds it and this only names it).
    pub fn passwords_key(&self) -> PathBuf {
        self.root.join("passwords.key")
    }
    /// What following another browser remembers (D-113).
    pub fn follow(&self) -> PathBuf {
        self.root.join("follow.json")
    }
    /// The sizes chosen for sites (D-090).
    pub fn zoom(&self) -> PathBuf {
        self.root.join("zoom.json")
    }
    /// The pinned shortcuts (D-093).
    pub fn pins(&self) -> PathBuf {
        self.root.join("pins.json")
    }
}

fn default_root() -> PathBuf {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    if cfg!(windows) {
        env("APPDATA").unwrap_or_else(|| PathBuf::from(".")).join(APP_NAME)
    } else if cfg!(target_os = "macos") {
        env("HOME").unwrap_or_else(|| PathBuf::from(".")).join("Library/Application Support").join(APP_NAME)
    } else {
        env("XDG_DATA_HOME")
            .or_else(|| env("HOME").map(|h| h.join(".local/share")))
            .unwrap_or_else(|| PathBuf::from("."))
            .join("skanpro")
    }
}

/// The user's download folder (best effort, never fails).
pub fn downloads_dir() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    home.map(|h| h.join("Downloads")).unwrap_or_else(|| PathBuf::from("."))
}

/// Write a file so that a crash or power cut never leaves it half-written:
/// write a sibling temp file, flush it, then rename over the target.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_override_wins() {
        let d = DataDirs::resolve(Some(PathBuf::from("/x/y")));
        assert_eq!(d.settings(), PathBuf::from("/x/y/settings.json"));
    }

    #[test]
    fn atomic_write_replaces_content() {
        let dir = std::env::temp_dir().join(format!("skanpro-test-{}", std::process::id()));
        let file = dir.join("a/b.json");
        write_atomic(&file, b"one").unwrap();
        write_atomic(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        let _ = std::fs::remove_dir_all(dir);
    }
}
