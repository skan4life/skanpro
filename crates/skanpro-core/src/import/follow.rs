//! Following another browser (D-113): once the person asked for it, each
//! time SKANPro starts (and when it comes back to the front, now and then)
//! it looks at that browser's profile and brings in what is new there:
//! sign-ins, pages visited, the links on its bookmarks bar as pinned
//! shortcuts. This is the part that remembers what was brought, so that
//! the next look brings only what is new and follows removals there
//! without undoing the person's own changes here.
//!
//! Which sign-ins came is kept in the sealed vault (`Vault::follow`); the
//! rest, which says nothing secret, in `follow.json`.

use crate::pins::{Pins, Toggled};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq, Eq)]
#[serde(default)]
pub struct State {
    /// The profile followed (`edge/Default`); empty: none.
    pub source: String,
    /// The latest visit brought in, Unix seconds: the next look brings
    /// only later ones (so pages taken out of the history here stay out).
    pub since: u64,
    /// How the profile's files stood at the last look (`import::stamp`).
    pub stamp: u64,
    /// The bookmarks bar's links at the last look.
    pub bar_seen: Vec<String>,
    /// Of those, the ones pinned because they were there (the person's own
    /// pins of the same pages are not among them).
    pub bar_pinned: Vec<String>,
}

impl State {
    /// The state kept at `path`; a missing or broken file is a fresh start.
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).unwrap_or_default()
    }

    /// Start following `source` (or nothing): what was remembered of
    /// another one is forgotten.
    pub fn set_source(&mut self, source: &str) {
        if self.source != source {
            *self = State { source: source.to_string(), ..State::default() };
        }
    }

    /// The latest of these visits is the new mark.
    pub fn saw_visits(&mut self, visits: &[(String, String, u32, u64)]) {
        self.since = visits.iter().map(|v| v.3).fold(self.since, u64::max);
    }
}

/// What the bookmarks bar brought: pins added and taken away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Bar {
    pub pinned: usize,
    pub unpinned: usize,
}

/// Bring the bar's links in as pins: one new on the bar since the last
/// look is pinned (at the end, unless pinned already); one pinned so that
/// has left the bar is unpinned. Pins the person made, moved or took out
/// here are left as they are.
pub fn bring_bar(state: &mut State, pins: &mut Pins, bar: &[(String, String)]) -> Bar {
    let mut done = Bar::default();
    let now: HashSet<&str> = bar.iter().map(|(u, _)| u.as_str()).collect();
    let seen: HashSet<String> = state.bar_seen.iter().cloned().collect();
    // Gone from the bar there.
    let mut kept = Vec::new();
    for url in std::mem::take(&mut state.bar_pinned) {
        if now.contains(url.as_str()) {
            kept.push(url);
        } else if let Some(at) = pins.find(&url) {
            if pins.remove(at).is_some() {
                done.unpinned += 1;
            }
        }
    }
    state.bar_pinned = kept;
    // New on the bar there.
    for (url, title) in bar {
        if seen.contains(url) || pins.find(url).is_some() {
            continue;
        }
        if let Toggled::Added(_) = pins.toggle(url, title, "") {
            state.bar_pinned.push(url.clone());
            done.pinned += 1;
        }
    }
    state.bar_seen = bar.iter().map(|(u, _)| u.clone()).collect();
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(urls: &[&str]) -> Vec<(String, String)> {
        urls.iter().map(|u| (u.to_string(), format!("T {u}"))).collect()
    }

    #[test]
    fn the_bar_comes_in_as_pins_and_follows_without_undoing_the_person() {
        let dir = std::env::temp_dir().join(format!("skanpro-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut pins = Pins::load(&dir.join("pins.json"), true);
        assert!(matches!(pins.toggle("https://mine.example/", "Mine", ""), Toggled::Added(_)));
        let mut state = State::default();
        state.set_source("edge/Default");
        // First look: everything on the bar, after the person's own; one
        // already pinned is not doubled.
        let first = bring_bar(&mut state, &mut pins, &bar(&["https://a.example/", "https://mine.example/", "https://b.example/"]));
        assert_eq!(first, Bar { pinned: 2, unpinned: 0 });
        let urls: Vec<&str> = pins.list().iter().map(|p| p.url.as_str()).collect();
        assert_eq!(urls, ["https://mine.example/", "https://a.example/", "https://b.example/"]);
        assert_eq!(pins.list()[1].title, "T https://a.example/");
        // The same bar again: nothing.
        assert_eq!(bring_bar(&mut state, &mut pins, &bar(&["https://a.example/", "https://mine.example/", "https://b.example/"])), Bar::default());
        // The person unpins b here: it stays unpinned while it is on the bar.
        let at = pins.find("https://b.example/").unwrap();
        pins.remove(at);
        assert_eq!(bring_bar(&mut state, &mut pins, &bar(&["https://a.example/", "https://mine.example/", "https://b.example/"])), Bar::default());
        assert!(pins.find("https://b.example/").is_none());
        // a and mine leave the bar there, c comes: a goes, mine (the
        // person's own) stays, c comes.
        let next = bring_bar(&mut state, &mut pins, &bar(&["https://b.example/", "https://c.example/"]));
        assert_eq!(next, Bar { pinned: 1, unpinned: 1 });
        let urls: Vec<&str> = pins.list().iter().map(|p| p.url.as_str()).collect();
        assert_eq!(urls, ["https://mine.example/", "https://c.example/"]);
        // A page that is not a web page's is not pinned.
        assert_eq!(bring_bar(&mut state, &mut pins, &bar(&["https://b.example/", "https://c.example/", "javascript:alert(1)"])).pinned, 0);
        // Following another browser starts afresh.
        state.set_source("chrome/Default");
        assert!(state.bar_seen.is_empty() && state.since == 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_mark_moves_to_the_latest_visit_and_the_state_reads_back() {
        let mut state = State { source: "edge/Default".into(), since: 100, ..State::default() };
        state.saw_visits(&[("https://a/".into(), String::new(), 1, 50), ("https://b/".into(), String::new(), 1, 300)]);
        assert_eq!(state.since, 300);
        state.saw_visits(&[]);
        assert_eq!(state.since, 300);
        let dir = std::env::temp_dir().join(format!("skanpro-follow-state-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("follow.json");
        std::fs::write(&path, state.to_bytes()).unwrap();
        assert_eq!(State::load(&path), state);
        std::fs::write(&path, b"{ broken").unwrap();
        assert_eq!(State::load(&path), State::default());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
