//! The downloads list: what was downloaded, from where, to where, and how
//! far along each download is. The engine does the downloading; this is the
//! record the top bar's button, its panel and the downloads page show. One
//! small JSON file beside the history.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Downloads remembered at most. The oldest finished ones go first.
pub const CAP: usize = 300;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Running,
    Paused,
    Done,
    /// Stopped by a fault: the network, the disk, the server, or the end
    /// of the program while it ran.
    Failed,
    /// Stopped by the person.
    Cancelled,
}

impl State {
    /// Still going, or able to go on.
    pub fn active(self) -> bool {
        matches!(self, State::Running | State::Paused)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Download {
    pub id: u64,
    pub url: String,
    /// Where the file is, or will be once it is complete.
    pub path: String,
    /// Bytes so far, and in all (0 when the server does not say).
    pub received: u64,
    pub total: u64,
    pub state: State,
    /// Why it failed, in the engine's words (`interrupted` when the
    /// program ended while it ran).
    #[serde(default)]
    pub reason: String,
    /// Unix seconds.
    pub started: u64,
    #[serde(default)]
    pub ended: u64,
    /// A video SKANPro fetched itself, out of a page (D-120): `url` is
    /// the page's address, where it can be found again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video: bool,
    /// Bytes a second lately, smoothed; only while it runs.
    #[serde(skip)]
    pub rate: f64,
    /// When `received` last changed, in milliseconds of the caller's
    /// clock, for `rate`.
    #[serde(skip)]
    seen_ms: u64,
}

impl Download {
    /// The file's name, as the list shows it.
    pub fn name(&self) -> &str {
        Path::new(&self.path).file_name().and_then(|n| n.to_str()).unwrap_or(&self.path)
    }

    /// How far along, 0 to 1, when the size is known.
    pub fn fraction(&self) -> Option<f32> {
        match self.state {
            State::Done => Some(1.0),
            _ if self.total > 0 => Some((self.received as f64 / self.total as f64).clamp(0.0, 1.0) as f32),
            _ => None,
        }
    }

    /// Seconds left at the current speed, when both are known.
    pub fn seconds_left(&self) -> Option<u64> {
        (self.state == State::Running && self.total > self.received && self.rate > 1.0).then(|| ((self.total - self.received) as f64 / self.rate).ceil() as u64)
    }
}

#[derive(Default)]
pub struct Downloads {
    /// Oldest first.
    items: Vec<Download>,
    next_id: u64,
    dirty: bool,
}

impl Downloads {
    /// Read the list. Downloads that were still going when the program
    /// ended cannot go on: they are kept as failed.
    pub fn load(path: &Path) -> Self {
        let mut items: Vec<Download> = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let mut dirty = false;
        for d in items.iter_mut().filter(|d| d.state.active()) {
            d.state = State::Failed;
            d.reason = "interrupted".into();
            dirty = true;
        }
        let next_id = items.iter().map(|d| d.id).max().map_or(1, |m| m + 1);
        Self { items, next_id, dirty }
    }

    pub fn save_if_dirty(&mut self, path: &Path) -> std::io::Result<()> {
        match self.to_save() {
            Some(bytes) => crate::paths::write_atomic(path, &bytes),
            None => Ok(()),
        }
    }

    /// The file's new content if anything changed since the last time it
    /// was asked for, for the writer thread (D-142).
    pub fn to_save(&mut self) -> Option<Vec<u8>> {
        if !self.dirty {
            return None;
        }
        let bytes = serde_json::to_vec(&self.items).ok()?;
        self.dirty = false;
        Some(bytes)
    }

    /// A download began. Returns its id.
    pub fn start(&mut self, url: &str, path: &Path, total: u64, now: u64) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.items.push(Download {
            id,
            url: url.to_string(),
            path: path.to_string_lossy().into_owned(),
            received: 0,
            total,
            state: State::Running,
            reason: String::new(),
            started: now,
            ended: 0,
            video: false,
            rate: 0.0,
            seen_ms: 0,
        });
        if self.items.len() > CAP {
            // The oldest that is over; a list of only running ones keeps all.
            if let Some(at) = self.items.iter().position(|d| !d.state.active()) {
                self.items.remove(at);
            }
        }
        self.dirty = true;
        id
    }

    /// More bytes arrived. `now_ms`: a clock in milliseconds, for the speed.
    /// Not written to disk for this alone.
    pub fn progress(&mut self, id: u64, received: u64, total: u64, now_ms: u64) {
        let Some(d) = self.get_mut(id) else { return };
        if d.seen_ms > 0 && now_ms > d.seen_ms && received >= d.received {
            let instant = (received - d.received) as f64 * 1000.0 / (now_ms - d.seen_ms) as f64;
            // Smoothed over the last couple of seconds of reports.
            d.rate = if d.rate > 0.0 { d.rate * 0.7 + instant * 0.3 } else { instant };
        }
        if received != d.received || d.seen_ms == 0 {
            d.seen_ms = now_ms;
        }
        d.received = received;
        if total > 0 {
            d.total = total;
        }
    }

    /// The download changed state: paused, resumed, done, failed,
    /// cancelled. `reason` says why it failed.
    pub fn set_state(&mut self, id: u64, state: State, reason: &str, now: u64) {
        let Some(d) = self.get_mut(id) else { return };
        if d.state == state && d.reason == reason {
            return;
        }
        d.state = state;
        d.reason = reason.to_string();
        if !state.active() {
            d.ended = now;
            d.rate = 0.0;
            if state == State::Done && d.total == 0 {
                d.total = d.received;
            }
        }
        if state == State::Paused {
            d.rate = 0.0;
        }
        self.dirty = true;
    }

    /// The file was moved or renamed by the engine at the end (it can
    /// pick another name when the first is taken by then).
    pub fn set_path(&mut self, id: u64, path: &Path) {
        let path = path.to_string_lossy();
        if let Some(d) = self.get_mut(id).filter(|d| d.path != path) {
            d.path = path.into_owned();
            self.dirty = true;
        }
    }

    /// The download is a video SKANPro fetches itself (D-120).
    pub fn set_video(&mut self, id: u64) {
        if let Some(d) = self.get_mut(id).filter(|d| !d.video) {
            d.video = true;
            self.dirty = true;
        }
    }

    pub fn get(&self, id: u64) -> Option<&Download> {
        self.items.iter().find(|d| d.id == id)
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut Download> {
        self.items.iter_mut().find(|d| d.id == id)
    }

    /// Take one off the list (the file stays where it is).
    pub fn remove(&mut self, id: u64) {
        let before = self.items.len();
        self.items.retain(|d| d.id != id || d.state.active());
        self.dirty |= self.items.len() != before;
    }

    /// Forget the downloads that began at or after `since` (Unix seconds;
    /// 0: all). Ones still going stay. The files stay.
    pub fn clear_since(&mut self, since: u64) {
        let before = self.items.len();
        self.items.retain(|d| d.started < since || d.state.active());
        self.dirty |= self.items.len() != before;
    }

    /// Newest first, matching `query` in the name or the address.
    pub fn list(&self, query: &str) -> Vec<&Download> {
        let q = query.trim().to_lowercase();
        self.items.iter().rev().filter(|d| q.is_empty() || d.name().to_lowercase().contains(&q) || d.url.to_lowercase().contains(&q)).collect()
    }

    /// How many are going (running or paused).
    pub fn active(&self) -> usize {
        self.items.iter().filter(|d| d.state.active()).count()
    }

    /// How far along the running downloads are together, 0 to 1: what the
    /// ring on the top bar's button shows. None when nothing runs, or no
    /// running download knows its size.
    pub fn overall(&self) -> Option<f32> {
        let (got, all) = self.items.iter().filter(|d| d.state.active() && d.total > 0).fold((0u64, 0u64), |(g, a), d| (g + d.received.min(d.total), a + d.total));
        (all > 0).then(|| (got as f64 / all as f64) as f32)
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// A file name the file system takes, from what a server suggested: no
/// folders, no characters Windows refuses, none of its reserved names.
pub fn safe_file_name(suggested: &str) -> String {
    let base = suggested.rsplit(['/', '\\']).next().unwrap_or("");
    let mut name: String = base.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
    // Windows drops trailing dots and spaces itself, which can change the
    // name into one that is taken, or into nothing.
    while name.ends_with(['.', ' ']) {
        name.pop();
    }
    let name = name.trim_start().to_string();
    if name.is_empty() {
        return "download".into();
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        return format!("_{name}");
    }
    // Long names: Windows paths stop at 260 characters in many programs.
    if name.chars().count() > 150 {
        let (stem, ext) = split_ext(&name);
        let stem: String = stem.chars().take(140).collect();
        return format!("{stem}{ext}");
    }
    name
}

/// `name` in `dir`, or `name (1)`, `name (2)`... if that is taken.
pub fn unique_path(dir: &Path, name: &str) -> PathBuf {
    unique_path_with(dir, name, |p| p.exists())
}

fn unique_path_with(dir: &Path, name: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if !taken(&first) {
        return first;
    }
    let (stem, ext) = split_ext(name);
    (1..10_000).map(|n| dir.join(format!("{stem} ({n}){ext}"))).find(|p| !taken(p)).unwrap_or(first)
}

/// `archive.tar.gz` -> (`archive`, `.tar.gz`); `file.pdf` -> (`file`,
/// `.pdf`); `.bashrc` -> (`.bashrc`, ``).
fn split_ext(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    for double in [".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst"] {
        if lower.ends_with(double) && name.len() > double.len() {
            return name.split_at(name.len() - double.len());
        }
    }
    match name.rfind('.') {
        Some(0) | None => (name, ""),
        Some(at) => name.split_at(at),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_runs_and_ends() {
        let mut list = Downloads::default();
        let id = list.start("https://example.com/a.zip", Path::new("/d/a.zip"), 1000, 10);
        assert_eq!(list.active(), 1);
        list.progress(id, 0, 1000, 1_000);
        list.progress(id, 500, 1000, 2_000);
        let d = list.get(id).unwrap();
        assert_eq!(d.fraction(), Some(0.5));
        assert!((d.rate - 500.0).abs() < 1.0, "{}", d.rate);
        assert_eq!(d.seconds_left(), Some(1));
        assert_eq!(list.overall(), Some(0.5));
        list.set_state(id, State::Done, "", 20);
        let d = list.get(id).unwrap();
        assert_eq!((d.state, d.ended, d.fraction()), (State::Done, 20, Some(1.0)));
        assert_eq!(list.active(), 0);
        assert_eq!(list.overall(), None);
        assert_eq!(d.name(), "a.zip");
    }

    #[test]
    fn an_unknown_size_gives_no_fraction() {
        let mut list = Downloads::default();
        let id = list.start("https://example.com/s", Path::new("/d/s"), 0, 10);
        list.progress(id, 300, 0, 5);
        assert_eq!(list.get(id).unwrap().fraction(), None);
        assert_eq!(list.overall(), None);
        list.set_state(id, State::Done, "", 11);
        assert_eq!(list.get(id).unwrap().total, 300, "done: the size is what came");
    }

    #[test]
    fn what_ran_when_the_program_ended_is_failed_on_the_next_start() {
        let dir = std::env::temp_dir().join(format!("skanpro-dl-{}", std::process::id()));
        let file = dir.join("downloads.json");
        let mut list = Downloads::default();
        let a = list.start("https://example.com/a", Path::new("/d/a"), 10, 1);
        let b = list.start("https://example.com/b", Path::new("/d/b"), 10, 2);
        list.set_state(a, State::Done, "", 3);
        list.save_if_dirty(&file).unwrap();
        let back = Downloads::load(&file);
        assert_eq!(back.get(a).unwrap().state, State::Done);
        let b = back.get(b).unwrap();
        assert_eq!((b.state, b.reason.as_str()), (State::Failed, "interrupted"));
        let mut back = back;
        assert_eq!(back.start("https://example.com/c", Path::new("/d/c"), 0, 4), 3, "ids go on");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn clearing_keeps_what_still_runs_and_what_is_older() {
        let mut list = Downloads::default();
        let old = list.start("https://example.com/old", Path::new("/d/old"), 1, 100);
        list.set_state(old, State::Done, "", 101);
        let new = list.start("https://example.com/new", Path::new("/d/new"), 1, 200);
        list.set_state(new, State::Done, "", 201);
        let running = list.start("https://example.com/run", Path::new("/d/run"), 1, 300);
        list.clear_since(150);
        let left: Vec<u64> = list.list("").iter().map(|d| d.id).collect();
        assert_eq!(left, [running, old]);
        list.remove(running);
        assert!(list.get(running).is_some(), "a running download is cancelled first, not removed");
        list.clear_since(0);
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn the_list_stays_under_the_cap() {
        let mut list = Downloads::default();
        for n in 0..(CAP as u64 + 5) {
            let id = list.start("https://example.com/f", Path::new("/d/f"), 1, n);
            list.set_state(id, State::Done, "", n);
        }
        assert_eq!(list.len(), CAP);
        assert_eq!(list.list("")[0].started, CAP as u64 + 4, "newest first");
    }

    #[test]
    fn search_finds_names_and_addresses() {
        let mut list = Downloads::default();
        list.start("https://files.example/x1", Path::new("/d/Báo cáo.pdf"), 1, 1);
        list.start("https://other.example/y", Path::new("/d/photo.jpg"), 1, 2);
        assert_eq!(list.list("báo").len(), 1);
        assert_eq!(list.list("FILES.example").len(), 1);
        assert_eq!(list.list("").len(), 2);
    }

    #[test]
    fn file_names_are_made_safe() {
        assert_eq!(safe_file_name("report.pdf"), "report.pdf");
        assert_eq!(safe_file_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_file_name(r"C:\Windows\evil.exe"), "evil.exe");
        assert_eq!(safe_file_name("a:b*c?.txt"), "a_b_c_.txt");
        assert_eq!(safe_file_name("name. . "), "name");
        assert_eq!(safe_file_name(""), "download");
        assert_eq!(safe_file_name("..."), "download");
        assert_eq!(safe_file_name("CON.txt"), "_CON.txt");
        assert_eq!(safe_file_name("com1"), "_com1");
        assert_eq!(safe_file_name("COMPUTER.txt"), "COMPUTER.txt");
        assert_eq!(safe_file_name("Tài liệu.docx"), "Tài liệu.docx");
        let long = format!("{}.zip", "x".repeat(300));
        let safe = safe_file_name(&long);
        assert!(safe.ends_with(".zip") && safe.chars().count() == 144, "{}", safe.len());
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        let dir = Path::new("/d");
        let taken = ["/d/a.zip", "/d/a (1).zip", "/d/b.tar.gz", "/d/.env"];
        let check = |p: &Path| taken.iter().any(|t| Path::new(t) == p);
        assert_eq!(unique_path_with(dir, "a.zip", check), Path::new("/d/a (2).zip"));
        assert_eq!(unique_path_with(dir, "b.tar.gz", check), Path::new("/d/b (1).tar.gz"));
        assert_eq!(unique_path_with(dir, ".env", check), Path::new("/d/.env (1)"));
        assert_eq!(unique_path_with(dir, "new.txt", check), Path::new("/d/new.txt"));
    }
}
