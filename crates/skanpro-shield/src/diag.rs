//! Shield's own notes on what went wrong: an advertisement that got through
//! on YouTube, a list that could not be fetched, a script of ours that
//! failed inside a page. One JSON object per line in `log.jsonl`, on this
//! computer only; nothing is ever sent anywhere. Of a page, only the host
//! is noted.

use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

/// The file is cut back to its newer half when it passes this size.
const MAX_BYTES: u64 = 256 * 1024;
const MAX_DETAIL: usize = 300;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    /// Unix seconds.
    pub at: u64,
    /// `slip`, `page-error`, `fetch-failed`, `build`, ...
    pub kind: String,
    pub host: String,
    pub detail: String,
}

/// The log. Copies write to the same file and share the switch, so the
/// thread that fetches lists and the one that watches pages each hold one.
#[derive(Clone, Debug)]
pub struct Diagnostics {
    path: PathBuf,
    on: Arc<AtomicBool>,
}

impl Diagnostics {
    pub fn new(path: PathBuf, on: bool) -> Self {
        Self { path, on: Arc::new(AtomicBool::new(on)) }
    }

    pub fn set_on(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    pub fn note(&self, kind: &str, host: &str, detail: &str) {
        if !self.on.load(Ordering::Relaxed) {
            return;
        }
        let entry = Entry {
            at: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
            kind: kind.to_string(),
            host: host.chars().take(100).collect(),
            detail: detail.chars().take(MAX_DETAIL).collect(),
        };
        let Ok(mut line) = serde_json::to_string(&entry) else { return };
        line.push('\n');
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::metadata(&self.path).is_ok_and(|m| m.len() > MAX_BYTES) {
            self.trim();
        }
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.path) {
            let _ = file.write_all(line.as_bytes());
        }
    }

    /// Keep the newer half, from the start of a line.
    fn trim(&self) {
        let Ok(text) = std::fs::read_to_string(&self.path) else { return };
        let mut from = text.len() / 2;
        while !text.is_char_boundary(from) {
            from += 1;
        }
        let kept = text[from..].split_once('\n').map_or("", |(_, rest)| rest);
        let _ = std::fs::write(&self.path, kept);
    }

    /// The newest entries, newest first.
    pub fn recent(&self, max: usize) -> Vec<Entry> {
        let Ok(text) = std::fs::read_to_string(&self.path) else { return Vec::new() };
        text.lines().rev().filter_map(|line| serde_json::from_str(line).ok()).take(max).collect()
    }

    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::scratch;

    #[test]
    fn notes_come_back_newest_first() {
        let root = scratch("diag");
        let log = Diagnostics::new(root.join("shield/log.jsonl"), true);
        log.note("slip", "www.youtube.com", "youtube-ad");
        log.note("fetch-failed", "", "easylist: timed out");
        let recent = log.recent(10);
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].kind, "fetch-failed");
        assert_eq!(recent[1].host, "www.youtube.com");
        assert_eq!(log.recent(1).len(), 1);
        log.clear();
        assert!(log.recent(10).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn switched_off_it_writes_nothing() {
        let root = scratch("diag-off");
        let log = Diagnostics::new(root.join("log.jsonl"), false);
        let copy = log.clone();
        copy.note("slip", "a", "b");
        assert!(!root.join("log.jsonl").exists());
        // The switch is one for all copies.
        log.set_on(true);
        copy.note("slip", "a", "b");
        assert_eq!(log.recent(5).len(), 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_file_stays_small_and_whole() {
        let root = scratch("diag-trim");
        let log = Diagnostics::new(root.join("log.jsonl"), true);
        let long = "x".repeat(1000);
        for i in 0..1200 {
            log.note("page-error", "example.com", &format!("{i} {long}"));
        }
        let size = std::fs::metadata(root.join("log.jsonl")).unwrap().len();
        assert!(size <= MAX_BYTES + 1024, "{size}");
        let recent = log.recent(2000);
        assert!(recent.len() > 100, "{}", recent.len());
        // Long details are cut, and the newest note is the last one made.
        assert!(recent[0].detail.starts_with("1199 "));
        assert_eq!(recent[0].detail.chars().count(), MAX_DETAIL);
        let _ = std::fs::remove_dir_all(root);
    }
}
