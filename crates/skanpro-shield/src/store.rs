//! Shield's files.
//!
//! In the profile (`<data>/shield/`):
//! - `lists/<id>.txt`  the filter lists as last fetched
//! - `state.json`      when each was fetched, and the tag it came with
//! - `user.txt`        the person's own filters, one per line
//! - `stats.json`      how much was blocked, all in all
//! - `log.jsonl`       the diagnostics log (`diag`)
//!
//! Beside the program (`shield/`, the data pack from `tools/shield-pack`):
//! - `resources.json`  uBlock Origin's scriptlets and stand-in resources
//! - `consent/`        what answers cookie boxes (`consent.rs`)
//! - `lists/<id>.txt`  the lists as they were when the pack was made, so
//!   that the very first start blocks without waiting for a download

use crate::catalog::{Format, Use};
use crate::engine::Source;
use serde::{Deserialize, Serialize};
use skanpro_core::paths::write_atomic;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ListState {
    /// The address the stored copy came from and the tag the server gave
    /// it; sent back so that an unchanged list is not downloaded again.
    pub etag: Option<(String, String)>,
    /// Unix seconds of the last check that got an answer.
    pub checked: u64,
    /// Unix seconds of the last time the content changed.
    pub changed: u64,
    /// Checks in a row that failed.
    pub failures: u32,
    /// Unix seconds of the last failed check.
    pub failed: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct State {
    pub lists: BTreeMap<String, ListState>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Stats {
    /// Requests blocked since `since`.
    pub blocked: u64,
    /// Unix seconds when counting began.
    pub since: u64,
}

#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
    pack: Option<PathBuf>,
}

impl Store {
    /// `dir` is Shield's folder in the profile; `pack` the data pack beside
    /// the program, when there is one.
    pub fn new(dir: PathBuf, pack: Option<PathBuf>) -> Self {
        Self { dir, pack }
    }

    fn list_path(&self, id: &str) -> PathBuf {
        self.dir.join("lists").join(format!("{id}.txt"))
    }

    pub fn log_path(&self) -> PathBuf {
        self.dir.join("log.jsonl")
    }

    pub fn user_path(&self) -> PathBuf {
        self.dir.join("user.txt")
    }

    /// A list's text: the copy fetched last, or else the one in the pack.
    pub fn list(&self, id: &str) -> Option<String> {
        std::fs::read_to_string(self.list_path(id))
            .ok()
            .or_else(|| std::fs::read_to_string(self.pack.as_ref()?.join("lists").join(format!("{id}.txt"))).ok())
    }

    /// Has this list ever been fetched (not just shipped)?
    pub fn fetched(&self, id: &str) -> bool {
        self.list_path(id).exists()
    }

    pub fn save_list(&self, id: &str, text: &str) -> std::io::Result<()> {
        write_atomic(&self.list_path(id), text.as_bytes())
    }

    /// uBlock Origin's scriptlets and stand-ins, as JSON.
    pub fn resources(&self) -> Option<String> {
        std::fs::read_to_string(self.pack.as_ref()?.join("resources.json")).ok()
    }

    pub fn user_filters(&self) -> String {
        std::fs::read_to_string(self.user_path()).unwrap_or_default()
    }

    /// Everything the engine is built from: the lists in use as far as
    /// they are on disk, each as much of it as is in use, then the person's
    /// own filters. Also says which of the lists were missing.
    pub fn sources(&self, uses: &[Use]) -> (Vec<Source>, Vec<&'static str>) {
        let mut sources = Vec::new();
        let mut missing = Vec::new();
        for Use { list, only } in uses {
            match self.list(list.id) {
                Some(text) => sources.push(Source { text, trusted: list.trusted, format: list.format, only: *only }),
                None => missing.push(list.id),
            }
        }
        let user = self.user_filters();
        if !user.trim().is_empty() {
            // Whoever can write to the profile can do more than a filter can.
            sources.push(Source { text: user, trusted: true, format: Format::Adblock, only: None });
        }
        (sources, missing)
    }

    /// The cookie-box engine and its rules from the data pack (`consent/`,
    /// D-143), if the pack has them.
    pub fn consent(&self) -> Option<(String, String)> {
        let dir = self.pack.as_ref()?.join("consent");
        Some((std::fs::read_to_string(dir.join("engine.js")).ok()?, std::fs::read_to_string(dir.join("rules.json")).ok()?))
    }

    pub fn state(&self) -> State {
        read_json(&self.dir.join("state.json"))
    }

    pub fn save_state(&self, state: &State) -> std::io::Result<()> {
        write_json(&self.dir.join("state.json"), state)
    }

    pub fn stats(&self) -> Stats {
        read_json(&self.dir.join("stats.json"))
    }

    pub fn save_stats(&self, stats: &Stats) -> std::io::Result<()> {
        write_json(&self.dir.join("stats.json"), stats)
    }

    /// The count's file and its content, for a writer thread (D-142).
    pub fn stats_file(&self, stats: &Stats) -> (PathBuf, Vec<u8>) {
        (self.dir.join("stats.json"), serde_json::to_vec_pretty(stats).unwrap_or_default())
    }
}

fn read_json<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> T {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(value).map_err(std::io::Error::other)?;
    write_atomic(path, text.as_bytes())
}

#[cfg(test)]
pub(crate) fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("skanpro-shield-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    #[test]
    fn a_fetched_list_wins_over_the_shipped_one() {
        let root = scratch("store");
        let pack = root.join("pack");
        std::fs::create_dir_all(pack.join("lists")).unwrap();
        std::fs::write(pack.join("lists/easylist.txt"), "shipped").unwrap();
        std::fs::write(pack.join("resources.json"), "[]").unwrap();
        let store = Store::new(root.join("profile"), Some(pack));
        assert_eq!(store.list("easylist").as_deref(), Some("shipped"));
        assert!(!store.fetched("easylist"));
        store.save_list("easylist", "fetched").unwrap();
        assert_eq!(store.list("easylist").as_deref(), Some("fetched"));
        assert!(store.fetched("easylist"));
        assert_eq!(store.resources().as_deref(), Some("[]"));
        assert_eq!(store.list("abpvn"), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn sources_are_the_lists_on_disk_plus_the_persons_own() {
        let root = scratch("sources");
        let store = Store::new(root.clone(), None);
        store.save_list("easylist", "||ads.example^").unwrap();
        let lists = ["easylist", "abpvn"].map(|id| Use { list: catalog::find(id).unwrap(), only: None });
        let (sources, missing) = store.sources(&lists);
        assert_eq!(sources.len(), 1);
        assert_eq!(missing, ["abpvn"]);
        std::fs::write(store.user_path(), "example.com##.mine\n").unwrap();
        let (sources, _) = store.sources(&lists);
        assert_eq!(sources.len(), 2);
        assert!(sources[1].trusted && !sources[0].trusted);
        assert_eq!(store.resources(), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn as_shipped_the_list_against_cookie_notices_answers_youtube_and_nothing_else() {
        use crate::engine::Shield;
        use crate::preprocess::Target;
        let root = scratch("part");
        let store = Store::new(root.clone(), None);
        store.save_list("ublock-cookies", "www.youtube.com##.consent\nnews.example##.cookies\n##.cookie-banner\n").unwrap();
        let hidden = |switches: &BTreeMap<String, bool>, url: &str| {
            let (sources, _) = store.sources(&catalog::in_use(switches));
            let shield = Shield::build(sources, None, Target::Chromium);
            crate::page::filled_in(&shield.page(url, false).unwrap().script).1["hide"].clone()
        };
        let mut switches = BTreeMap::new();
        assert_eq!(hidden(&switches, "https://www.youtube.com/watch?v=x"), serde_json::json!([".consent"]));
        assert_eq!(hidden(&switches, "https://news.example/"), serde_json::json!([]));
        // The switch of that part, off.
        switches.insert("youtube-cookies".to_string(), false);
        assert_eq!(hidden(&switches, "https://www.youtube.com/watch?v=x"), serde_json::json!([]));
        // The whole list, for the person who asks for it.
        switches.insert("cookies".to_string(), true);
        assert_eq!(hidden(&switches, "https://news.example/"), serde_json::json!([".cookies"]));
        assert_eq!(hidden(&switches, "https://www.youtube.com/watch?v=x"), serde_json::json!([".consent"]));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn state_and_stats_survive_a_restart_and_a_broken_file() {
        let root = scratch("state");
        let store = Store::new(root.clone(), None);
        assert_eq!(store.state(), State::default());
        let mut state = State::default();
        state.lists.insert("easylist".into(), ListState { etag: Some(("https://a/".into(), "\"x\"".into())), checked: 10, changed: 5, failures: 0, failed: 0 });
        store.save_state(&state).unwrap();
        store.save_stats(&Stats { blocked: 42, since: 7 }).unwrap();
        let again = Store::new(root.clone(), None);
        assert_eq!(again.state(), state);
        assert_eq!(again.stats().blocked, 42);
        std::fs::write(root.join("stats.json"), "{ broken").unwrap();
        assert_eq!(again.stats(), Stats::default());
        let _ = std::fs::remove_dir_all(root);
    }
}
