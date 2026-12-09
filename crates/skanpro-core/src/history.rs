//! Browsing history: feeds address-bar completion, the new tab page's top
//! sites and the history page. Small on purpose (a few thousand entries in
//! one JSON file); it is a convenience, not an archive.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Visits kept at most.
pub const CAP: usize = 5000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visits: u32,
    /// Unix seconds of the latest visit.
    pub last: u64,
}

/// An address-bar completion: `text` is what the field shows, `url` is where
/// Enter goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Completion {
    pub text: String,
    pub url: String,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TopSite {
    pub host: String,
    pub title: String,
    pub url: String,
    pub visits: u32,
}

#[derive(Default)]
pub struct History {
    items: Vec<Visit>,
    /// Sites the person took off the new tab page. Visiting them again
    /// does not bring them back; only they can (Undo).
    hidden: Vec<String>,
    dirty: bool,
}

/// The file. Up to preview 3 it was the bare list of visits, which is still
/// read.
#[derive(Serialize, Deserialize, Default)]
struct Stored {
    visits: Vec<Visit>,
    #[serde(default)]
    hidden: Vec<String>,
}

/// The site an address belongs to, as the new tab page names it:
/// `https://www.youtube.com/watch?v=1` -> `youtube.com`. None for anything
/// that is not a web page.
pub fn site_of(url: &str) -> Option<String> {
    crate::omnibox::is_web(url).then(|| host_of(bare(url)).to_ascii_lowercase()).filter(|h| !h.is_empty())
}

/// `https://www.youtube.com/watch` -> `youtube.com/watch`
fn bare(url: &str) -> &str {
    let s = url.split_once("://").map_or(url, |(_, rest)| rest);
    s.strip_prefix("www.").unwrap_or(s)
}

fn host_of(bare: &str) -> &str {
    &bare[..bare.find(['/', '?', '#']).unwrap_or(bare.len())]
}

impl History {
    pub fn load(path: &Path) -> Self {
        let stored = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| {
                serde_json::from_str::<Stored>(&t)
                    .ok()
                    .or_else(|| serde_json::from_str::<Vec<Visit>>(&t).ok().map(|visits| Stored { visits, hidden: Vec::new() }))
            })
            .unwrap_or_default();
        Self { items: stored.visits, hidden: stored.hidden, dirty: false }
    }

    pub fn save_if_dirty(&mut self, path: &Path) -> std::io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        #[derive(Serialize)]
        struct Out<'a> {
            visits: &'a [Visit],
            hidden: &'a [String],
        }
        let text = serde_json::to_string(&Out { visits: &self.items, hidden: &self.hidden }).map_err(std::io::Error::other)?;
        crate::paths::write_atomic(path, text.as_bytes())?;
        self.dirty = false;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Record a page view. Only real web pages are remembered.
    pub fn record(&mut self, url: &str, title: &str, now: u64) {
        if !crate::omnibox::is_web(url) {
            return;
        }
        self.dirty = true;
        if let Some(v) = self.items.iter_mut().find(|v| v.url == url) {
            v.visits += 1;
            v.last = now;
            if !title.is_empty() {
                v.title = title.to_string();
            }
            return;
        }
        self.items.push(Visit { url: url.to_string(), title: title.to_string(), visits: 1, last: now });
        if self.items.len() > CAP {
            // Forget the stalest tenth in one go rather than one per visit.
            self.items.sort_by_key(|v| std::cmp::Reverse(v.last));
            self.items.truncate(CAP - CAP / 10);
        }
    }

    pub fn set_title(&mut self, url: &str, title: &str) {
        if let Some(v) = self.items.iter_mut().find(|v| v.url == url) {
            if v.title != title && !title.is_empty() {
                v.title = title.to_string();
                self.dirty = true;
            }
        }
    }

    /// Inline completion for what the user has typed so far. Before the
    /// first slash it completes to the best-known site; after it, to the
    /// best-known page under that site.
    pub fn complete(&self, typed: &str) -> Option<Completion> {
        let t = typed.to_ascii_lowercase();
        if t.is_empty() || t.contains("://") || t.chars().any(char::is_whitespace) {
            return None;
        }
        let score = |v: &Visit| (v.visits, v.last);
        if t.contains('/') {
            let best = self.items.iter().filter(|v| bare(&v.url).to_ascii_lowercase().starts_with(&t)).max_by_key(|v| score(v))?;
            return Some(Completion { text: bare(&best.url).to_string(), url: best.url.clone() });
        }
        let mut hosts: HashMap<&str, (u32, u64, &Visit)> = HashMap::new();
        for v in &self.items {
            let h = host_of(bare(&v.url));
            if h.to_ascii_lowercase().starts_with(&t) {
                let e = hosts.entry(h).or_insert((0, 0, v));
                e.0 += v.visits;
                e.1 = e.1.max(v.last);
            }
        }
        let (host, (_, _, sample)) = hosts.into_iter().max_by_key(|(h, (visits, last, _))| (*visits, *last, std::cmp::Reverse(h.len())))?;
        let scheme = sample.url.split_once("://").map_or("https", |(s, _)| s);
        let www = if sample.url.contains("://www.") { "www." } else { "" };
        Some(Completion { text: host.to_string(), url: format!("{scheme}://{www}{host}/") })
    }

    /// The most visited sites, one entry per host.
    pub fn top_sites(&self, n: usize) -> Vec<TopSite> {
        let mut by_host: HashMap<String, (u32, u64, &Visit)> = HashMap::new();
        for v in &self.items {
            let h = host_of(bare(&v.url)).to_ascii_lowercase();
            if self.hidden.contains(&h) {
                continue;
            }
            let e = by_host.entry(h).or_insert((0, 0, v));
            e.0 += v.visits;
            e.1 = e.1.max(v.last);
            if v.visits > e.2.visits {
                e.2 = v;
            }
        }
        let mut sites: Vec<_> = by_host.into_iter().collect();
        sites.sort_by(|a, b| (b.1 .0, b.1 .1, &a.0).cmp(&(a.1 .0, a.1 .1, &b.0)));
        sites
            .into_iter()
            .take(n)
            .map(|(host, (visits, _, sample))| {
                let scheme = sample.url.split_once("://").map_or("https", |(s, _)| s);
                let www = if sample.url.contains("://www.") { "www." } else { "" };
                TopSite { url: format!("{scheme}://{www}{host}/"), title: sample.title.clone(), host, visits }
            })
            .collect()
    }

    /// Latest visits first, optionally filtered by a case-insensitive substring.
    pub fn recent(&self, query: &str, limit: usize) -> Vec<&Visit> {
        let q = query.trim().to_lowercase();
        let mut out: Vec<&Visit> =
            self.items.iter().filter(|v| q.is_empty() || v.url.to_lowercase().contains(&q) || v.title.to_lowercase().contains(&q)).collect();
        out.sort_by_key(|v| std::cmp::Reverse(v.last));
        out.truncate(limit);
        out
    }

    pub fn remove(&mut self, url: &str) {
        let before = self.items.len();
        self.items.retain(|v| v.url != url);
        self.dirty |= self.items.len() != before;
    }

    pub fn clear(&mut self) {
        self.dirty |= !self.items.is_empty();
        self.items.clear();
    }

    /// Forget the pages visited at or after `since` (Unix seconds; 0 is
    /// all of them). A page is one entry however often it was visited, so
    /// a page last seen in that time goes, its older visits with it.
    pub fn clear_since(&mut self, since: u64) {
        let before = self.items.len();
        self.items.retain(|v| v.last < since);
        self.dirty |= self.items.len() != before;
    }

    /// The sites (`site_of`) of the pages in the history.
    pub fn sites(&self) -> std::collections::HashSet<String> {
        self.items.iter().filter_map(|v| site_of(&v.url)).collect()
    }

    /// Take in pages visited in another browser (D-111): (address, title,
    /// visits, last visit in Unix seconds). A page already here keeps the
    /// larger count and the later visit, so bringing the same pages in
    /// twice changes nothing. When there are more than fit, the stalest
    /// go. Returns how many pages are new.
    pub fn import(&mut self, visits: Vec<(String, String, u32, u64)>) -> usize {
        let mut index: HashMap<String, usize> = self.items.iter().enumerate().map(|(i, v)| (v.url.clone(), i)).collect();
        let mut added = 0;
        for (url, title, count, last) in visits {
            if !crate::omnibox::is_web(&url) || url.len() > 4096 {
                continue;
            }
            match index.get(&url) {
                Some(&i) => {
                    let v = &mut self.items[i];
                    if count > v.visits || last > v.last || (v.title.is_empty() && !title.is_empty()) {
                        v.visits = v.visits.max(count);
                        v.last = v.last.max(last);
                        if v.title.is_empty() {
                            v.title = title;
                        }
                        self.dirty = true;
                    }
                }
                None => {
                    index.insert(url.clone(), self.items.len());
                    self.items.push(Visit { url, title, visits: count.max(1), last });
                    self.dirty = true;
                    added += 1;
                }
            }
        }
        if self.items.len() > CAP {
            self.items.sort_by_key(|v| std::cmp::Reverse(v.last));
            self.items.truncate(CAP);
        }
        added
    }

    /// Take a site off the new tab page, or (`false`) put it back.
    pub fn hide(&mut self, site: &str, hidden: bool) {
        let site = site.to_ascii_lowercase();
        let there = self.hidden.contains(&site);
        if hidden && !there && !site.is_empty() {
            self.hidden.push(site);
            self.dirty = true;
        } else if !hidden && there {
            self.hidden.retain(|h| *h != site);
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_from_another_browser_come_in_once() {
        let mut h = History::default();
        h.record("https://here.example/", "Here", 500);
        let from = || vec![("https://here.example/".to_string(), "There".to_string(), 9, 400), ("https://new.example/".to_string(), "New".to_string(), 3, 300), ("chrome://settings/".to_string(), String::new(), 1, 1)];
        assert_eq!(h.import(from()), 1);
        let here = h.recent("here", 1)[0].clone();
        assert_eq!((here.title.as_str(), here.visits, here.last), ("Here", 9, 500));
        assert_eq!(h.import(from()), 0, "twice is once");
        assert_eq!(h.len(), 2);
        assert_eq!(h.top_sites(1)[0].host, "here.example");
        let many: Vec<_> = (0..CAP as u64 + 10).map(|i| (format!("https://s{i}.example/"), String::new(), 1, 1000 + i)).collect();
        h.import(many);
        assert_eq!(h.len(), CAP);
        assert!(h.recent("here.example", 1).is_empty(), "the stalest went");
    }

    #[test]
    fn clearing_a_time_range_keeps_older_pages() {
        let mut h = History::default();
        h.record("https://old.example/", "Old", 100);
        h.record("https://new.example/", "New", 200);
        h.record("https://both.example/", "Both", 50);
        h.record("https://both.example/", "Both", 250);
        h.clear_since(150);
        let left: Vec<&str> = h.recent("", 10).iter().map(|v| v.url.as_str()).collect();
        assert_eq!(left, ["https://old.example/"]);
        assert_eq!(h.sites(), ["old.example".to_string()].into_iter().collect());
        h.clear_since(0);
        assert!(h.is_empty());
    }

    fn sample() -> History {
        let mut h = History::default();
        for (i, (url, title, times)) in [
            ("https://www.youtube.com/", "YouTube", 5),
            ("https://www.youtube.com/watch?v=abc", "Video", 2),
            ("https://yahoo.com/", "Yahoo", 3),
            ("https://vnexpress.net/the-thao", "Thể thao", 4),
            ("http://localhost:3000/", "Dev", 1),
        ]
        .into_iter()
        .enumerate()
        {
            for k in 0..times {
                h.record(url, title, 1000 + (i * 10 + k) as u64);
            }
        }
        h
    }

    #[test]
    fn completes_to_the_most_visited_site() {
        let h = sample();
        let c = h.complete("y").unwrap();
        assert_eq!(c.text, "youtube.com", "7 visits across two pages beat yahoo's 3");
        assert_eq!(c.url, "https://www.youtube.com/");
        assert_eq!(h.complete("YA").unwrap().text, "yahoo.com");
        assert_eq!(h.complete("loc").unwrap().url, "http://localhost:3000/");
        assert!(h.complete("zzz").is_none());
        assert!(h.complete("you tube").is_none());
    }

    #[test]
    fn completes_paths_after_a_slash() {
        let h = sample();
        let c = h.complete("vnexpress.net/t").unwrap();
        assert_eq!(c.text, "vnexpress.net/the-thao");
        assert_eq!(c.url, "https://vnexpress.net/the-thao");
    }

    #[test]
    fn ignores_internal_and_non_web_urls() {
        let mut h = History::default();
        h.record("skanpro://localhost/settings", "", 1);
        h.record("about:blank", "", 1);
        h.record("file:///etc/passwd", "", 1);
        assert!(h.is_empty());
    }

    #[test]
    fn top_sites_group_by_host() {
        let h = sample();
        let top = h.top_sites(3);
        assert_eq!(top.iter().map(|t| t.host.as_str()).collect::<Vec<_>>(), ["youtube.com", "vnexpress.net", "yahoo.com"]);
        assert_eq!(top[0].visits, 7);
        assert_eq!(top[0].title, "YouTube");
    }

    #[test]
    fn recent_filters_and_orders() {
        let h = sample();
        assert_eq!(h.recent("", 2)[0].url, "http://localhost:3000/");
        assert_eq!(h.recent("thể", 10).len(), 1);
    }

    #[test]
    fn stays_under_the_cap() {
        let mut h = History::default();
        for i in 0..(CAP + 50) {
            h.record(&format!("https://s{i}.vn/"), "", i as u64);
        }
        assert!(h.len() <= CAP);
        assert!(h.recent("", 1)[0].url.ends_with(&format!("s{}.vn/", CAP + 49)), "the newest visit survives pruning");
    }

    #[test]
    fn hidden_sites_leave_the_tiles_until_they_are_put_back() {
        let mut h = sample();
        h.hide("YouTube.com", true);
        assert_eq!(h.top_sites(1)[0].host, "vnexpress.net");
        h.record("https://www.youtube.com/", "YouTube", 2000);
        assert!(h.top_sites(10).iter().all(|t| t.host != "youtube.com"), "a visit does not undo it");
        h.hide("youtube.com", false);
        assert_eq!(h.top_sites(1)[0].host, "youtube.com");
    }

    #[test]
    fn sites_are_named_like_the_tiles() {
        assert_eq!(site_of("https://www.YouTube.com/watch?v=1").as_deref(), Some("youtube.com"));
        assert_eq!(site_of("http://localhost:3000/x").as_deref(), Some("localhost:3000"));
        assert_eq!(site_of("skanpro://localhost/newtab"), None);
        assert_eq!(site_of("about:blank"), None);
    }

    #[test]
    fn reads_the_old_file_and_keeps_what_was_hidden() {
        let dir = std::env::temp_dir().join(format!("skanpro-history-old-{}", std::process::id()));
        let p = dir.join("history.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&p, r#"[{"url":"https://a.vn/","title":"A","visits":2,"last":5}]"#).unwrap();
        let mut h = History::load(&p);
        assert_eq!(h.len(), 1);
        h.hide("a.vn", true);
        h.save_if_dirty(&p).unwrap();
        let back = History::load(&p);
        assert_eq!(back.len(), 1);
        assert!(back.top_sites(5).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn round_trips_through_a_file() {
        let p = std::env::temp_dir().join(format!("skanpro-history-{}.json", std::process::id()));
        let mut h = sample();
        h.save_if_dirty(&p).unwrap();
        assert_eq!(History::load(&p).len(), h.len());
        let _ = std::fs::remove_file(p);
    }
}
