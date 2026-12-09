//! Incognito windows (D-074): where one keeps its profile while it runs,
//! and the tidying up after it.

use skanpro_core::paths::DataDirs;
use std::path::Path;
use std::time::{Duration, SystemTime};

const PREFIX: &str = "SKANPro-incognito-";

/// A fresh folder for one incognito window, in the system's temporary
/// folder. Nobody else ever uses it.
pub fn folder() -> DataDirs {
    let nanos = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
    DataDirs { root: std::env::temp_dir().join(format!("{PREFIX}{}-{nanos:08x}", std::process::id())) }
}

/// The folder goes when the window has gone. The engine's processes let go
/// of their files a moment after the window closes: a few tries.
pub fn remove(root: &Path) {
    for _ in 0..20 {
        if std::fs::remove_dir_all(root).is_ok() || !root.exists() {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Folders that incognito windows left behind (the computer went off, the
/// program was killed). One that is still in use cannot be deleted, and
/// stays; a fresh one is left alone in any case.
pub fn sweep() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let stale = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > Duration::from_secs(600));
        if name.to_string_lossy().starts_with(PREFIX) && stale {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_window_gets_a_folder_of_its_own_in_the_temporary_folder() {
        let a = folder();
        std::thread::sleep(Duration::from_millis(2));
        let b = folder();
        assert_ne!(a.root, b.root);
        assert!(a.root.starts_with(std::env::temp_dir()));
        assert!(a.root.file_name().unwrap().to_string_lossy().starts_with(PREFIX));
    }

    #[test]
    fn the_folder_goes_at_the_end() {
        let dirs = folder();
        std::fs::create_dir_all(dirs.webview().join("Default")).unwrap();
        std::fs::write(dirs.webview().join("Default").join("Cookies"), b"x").unwrap();
        remove(&dirs.root);
        assert!(!dirs.root.exists());
    }
}
