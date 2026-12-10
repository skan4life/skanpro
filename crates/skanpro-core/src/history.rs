//! Browsing history: feeds address-bar completion, the new tab page's top
//! sites and the history page. What is at hand stays small (a few thousand
//! pages in one JSON file, read at the start, written whole): the pages
//! that fall out of it go into an archive that is only ever added to, a
//! line each, and is read only when the history page looks further back
//! (D-146). Nothing is forgotten unless the person clears it.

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
    /// Pages that fell out since the archive was last given them.
    retired: Vec<Visit>,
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

/// Lower case with the Vietnamese marks taken off: "Sơn Tùng" -> "son
/// tung", "Đà Nẵng" -> "da nang" (D-170).
pub fn fold(text: &str) -> String {
    const GROUPS: [(&str, char); 7] = [
        ("àáảãạăằắẳẵặâầấẩẫậ", 'a'),
        ("èéẻẽẹêềếểễệ", 'e'),
        ("ìíỉĩị", 'i'),
        ("òóỏõọôồốổỗộơờớởỡợ", 'o'),
        ("ùúủũụưừứửữự", 'u'),
        ("ỳýỷỹỵ", 'y'),
        ("đ", 'd'),
    ];
    text.chars()
        .flat_map(char::to_lowercase)
        // Marks written as letters of their own (text in decomposed form).
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| if c.is_ascii() { c } else { GROUPS.iter().find(|(from, _)| from.contains(c)).map_or(c, |&(_, to)| to) })
        .collect()
}

/// What the history's search looks for: the words as typed, case aside;
/// and when they carry no marks, the marks of what is searched do not
/// count either, so "son tung" finds "Sơn Tùng" as people type without
/// them. Typed with marks, they must match.
pub struct Query {
    text: String,
    plain: bool,
}

impl Query {
    pub fn new(query: &str) -> Self {
        let text = query.trim().to_lowercase();
        let plain = fold(&text) == text;
        Self { text, plain }
    }

    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub fn matches(&self, haystack: &str) -> bool {
        if self.text.is_empty() {
            return true;
        }
        if self.plain {
            fold(haystack).contains(&self.text)
        } else {
            haystack.to_lowercase().contains(&self.text)
        }
    }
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
        Self { items: stored.visits, hidden: stored.hidden, dirty: false, retired: Vec::new() }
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
        #[derive(Serialize)]
        struct Out<'a> {
            visits: &'a [Visit],
            hidden: &'a [String],
        }
        let bytes = serde_json::to_vec(&Out { visits: &self.items, hidden: &self.hidden }).ok()?;
        self.dirty = false;
        Some(bytes)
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
            // The stalest tenth goes to the archive in one go rather than
            // one page per visit.
            self.items.sort_by_key(|v| std::cmp::Reverse(v.last));
            let gone = self.items.split_off(CAP - CAP / 10);
            self.retired.extend(gone);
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

    /// Latest visits first, optionally filtered by what was typed (case
    /// aside, and marks aside when none were typed: `Query`).
    pub fn recent(&self, query: &str, limit: usize) -> Vec<&Visit> {
        let q = Query::new(query);
        let mut out: Vec<&Visit> = self.items.iter().filter(|v| q.is_empty() || q.matches(&v.url) || q.matches(&v.title)).collect();
        out.sort_by_key(|v| std::cmp::Reverse(v.last));
        out.truncate(limit);
        out
    }

    pub fn remove(&mut self, url: &str) {
        let before = self.items.len();
        self.items.retain(|v| v.url != url);
        self.retired.retain(|v| v.url != url);
        self.dirty |= self.items.len() != before;
    }

    pub fn clear(&mut self) {
        self.dirty |= !self.items.is_empty();
        self.items.clear();
        self.retired.clear();
    }

    /// Forget the pages visited at or after `since` (Unix seconds; 0 is
    /// all of them). A page is one entry however often it was visited, so
    /// a page last seen in that time goes, its older visits with it.
    pub fn clear_since(&mut self, since: u64) {
        let before = self.items.len();
        self.items.retain(|v| v.last < since);
        self.retired.retain(|v| v.last < since);
        self.dirty |= self.items.len() != before;
    }

    /// What to add to the archive: the pages that fell out since the last
    /// time, a line each (D-146).
    pub fn take_retired(&mut self) -> Option<Vec<u8>> {
        if self.retired.is_empty() {
            return None;
        }
        // Oldest first, as the archive is: it is read from its end.
        self.retired.sort_by_key(|v| v.last);
        let mut out = Vec::new();
        for visit in self.retired.drain(..) {
            if serde_json::to_writer(&mut out, &visit).is_ok() {
                out.push(b'\n');
            }
        }
        Some(out)
    }

    /// The addresses at hand, which the archive's older lines for the same
    /// pages give way to.
    pub fn urls(&self) -> std::collections::HashSet<&str> {
        self.items.iter().map(|v| v.url.as_str()).collect()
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

/// The archive of pages that fell out of the history (D-146): JSON lines,
/// oldest first, only ever added to, except when the person clears or
/// removes something.
pub mod archive {
    use super::Visit;
    use std::collections::HashSet;

    /// The visits in `text` that match `query` (as `History::recent` does),
    /// newest first, one per page, leaving out the pages in `skip` (they
    /// are at hand, with a newer visit): `take` of them after the first
    /// `from`, and whether there are more.
    pub fn search(text: &str, query: &str, skip: &HashSet<&str>, from: usize, take: usize) -> (Vec<Visit>, bool) {
        let q = super::Query::new(query);
        let mut seen: HashSet<String> = HashSet::new();
        let mut out = Vec::new();
        let mut matched = 0usize;
        for line in text.lines().rev() {
            // Most lines are passed over without being read as JSON.
            if !q.is_empty() && !q.matches(line) {
                continue;
            }
            let Ok(visit) = serde_json::from_str::<Visit>(line) else { continue };
            if skip.contains(visit.url.as_str()) || !seen.insert(visit.url.clone()) {
                continue;
            }
            if !q.is_empty() && !q.matches(&visit.url) && !q.matches(&visit.title) {
                continue;
            }
            matched += 1;
            if matched <= from {
                continue;
            }
            if out.len() == take {
                return (out, true);
            }
            out.push(visit);
        }
        (out, false)
    }

    /// `text` with only the visits `keep` keeps; lines that do not read
    /// (cut short by a crash) go too.
    pub fn keep_only(text: &str, keep: impl Fn(&Visit) -> bool) -> String {
        let mut out = String::with_capacity(text.len());
        for line in text.lines() {
            if serde_json::from_str::<Visit>(line).is_ok_and(|v| keep(&v)) {
                out.push_str(line);
                out.push('\n');
            }
        }
        out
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

    #[test]
    fn pages_that_fall_out_go_to_the_archive_and_can_be_found_there() {
        let mut h = History::default();
        for i in 0..=CAP {
            h.record(&format!("https://site{i}.example/page"), &format!("Page {i}"), 1000 + i as u64);
        }
        assert_eq!(h.len(), CAP - CAP / 10);
        let lines = h.take_retired().expect("the stalest tenth");
        assert!(h.take_retired().is_none(), "given once");
        let text = String::from_utf8(lines).unwrap();
        assert_eq!(text.lines().count(), CAP / 10 + 1);
        // The oldest page is no longer at hand, but in the archive.
        assert!(h.recent("site0.example", 10).is_empty());
        let (found, more) = archive::search(&text, "SITE0.example", &h.urls(), 0, 10);
        assert_eq!(found.iter().map(|v| v.url.as_str()).collect::<Vec<_>>(), ["https://site0.example/page"]);
        assert!(!more);
        // Newest first, paged.
        let (first, more) = archive::search(&text, "", &h.urls(), 0, 3);
        assert!(more);
        assert!(first[0].last > first[1].last && first[1].last > first[2].last);
        let (next, _) = archive::search(&text, "", &h.urls(), 3, 3);
        assert!(next[0].last < first[2].last);
    }

    #[test]
    fn the_archive_gives_way_to_the_page_at_hand_and_shows_a_page_once() {
        let older = r#"{"url":"https://a.example/","title":"A","visits":1,"last":10}"#;
        let newer = r#"{"url":"https://a.example/","title":"A again","visits":2,"last":20}"#;
        let other = r#"{"url":"https://b.example/","title":"B","visits":1,"last":15}"#;
        let text = format!("{older}\n{other}\n{newer}\n{{\"url\":\"cut");
        let none = std::collections::HashSet::new();
        let (found, _) = archive::search(&text, "", &none, 0, 10);
        assert_eq!(found.iter().map(|v| v.title.as_str()).collect::<Vec<_>>(), ["A again", "B"]);
        let at_hand: std::collections::HashSet<&str> = ["https://a.example/"].into_iter().collect();
        let (found, _) = archive::search(&text, "", &at_hand, 0, 10);
        assert_eq!(found.iter().map(|v| v.title.as_str()).collect::<Vec<_>>(), ["B"]);
    }

    #[test]
    fn clearing_reaches_the_archive_and_what_waits_for_it() {
        let text = "{\"url\":\"https://a.example/\",\"title\":\"A\",\"visits\":1,\"last\":10}\n{\"url\":\"https://b.example/\",\"title\":\"B\",\"visits\":1,\"last\":30}\nbroken\n";
        assert_eq!(archive::keep_only(text, |v| v.last < 20).lines().count(), 1);
        assert_eq!(archive::keep_only(text, |v| v.url != "https://a.example/").lines().count(), 1);
        let mut h = History::default();
        for i in 0..=CAP {
            h.record(&format!("https://site{i}.example/"), "", 1000 + i as u64);
        }
        h.clear();
        assert!(h.take_retired().is_none(), "nothing cleared reaches the archive afterwards");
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
    fn typed_without_marks_finds_words_with_them() {
        assert_eq!(fold("Sơn Tùng M-TP, Đà Nẵng"), "son tung m-tp, da nang");
        // Decomposed text: the marks are letters of their own.
        assert_eq!(fold("Tu\u{300}ng"), "tung");
        let mut h = History::default();
        h.record("https://www.youtube.com/watch?v=1", "Sơn Tùng M-TP | Chúng Ta Của Tương Lai", 10);
        h.record("https://dantri.com.vn/", "Dân trí", 20);
        assert_eq!(h.recent("son tung", 10).len(), 1);
        assert_eq!(h.recent("SƠN", 10).len(), 1);
        assert_eq!(h.recent("dan tri", 10).len(), 1);
        // Typed with marks, the marks count.
        assert_eq!(h.recent("sởn", 10).len(), 0);
        assert_eq!(h.recent("dân", 10).len(), 1);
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
