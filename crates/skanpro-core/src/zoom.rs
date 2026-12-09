//! Page zoom (D-090): how big pages are shown.
//!
//! The engine zooms by itself under Ctrl+wheel and Ctrl+plus/minus, and
//! says so afterwards. SKANPro remembers the size a person chose for a
//! site, as Chrome does, puts it back whenever the site comes again, in
//! any tab, and starts every other page at the default size of the
//! settings. Nothing here touches a webview: the app tells this module
//! what happened and puts the sizes it is given (`Put`).
//!
//! WebView2's rules (RESEARCH 16): a size the program puts becomes the
//! view's own and lasts across pages; a size the person makes with the
//! keys or the wheel lasts only while the page is shown, and the engine
//! goes back to the view's own when the next page comes. So when the next
//! page is of the same site, the person's size is made the view's own
//! before it leaves (`navigating`), and every new page gets its site's
//! size as it starts (`page`).

use crate::tabs::TabId;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The sizes a step goes through: Chromium's own (`kPresetZoomFactors`),
/// so that our steps and the engine's (the wheel) land on the same ones.
pub const STEPS: [f64; 17] = [0.25, 1.0 / 3.0, 0.5, 2.0 / 3.0, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0];

/// The smallest and largest sizes the engine shows.
pub const MIN: f64 = 0.25;
pub const MAX: f64 = 5.0;

/// The default sizes the settings offer, in percent.
pub const DEFAULTS: [u32; 13] = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300];

/// Two sizes nobody could tell apart. The steps are at least 0.05 apart.
pub fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.005
}

/// A size as a person reads it: 0.9 is 90 %.
pub fn percent(factor: f64) -> u32 {
    (factor * 100.0).round().clamp(1.0, 1000.0) as u32
}

/// The next size up or down from `factor`; at either end, the end.
pub fn step(factor: f64, up: bool) -> f64 {
    if up {
        STEPS.iter().copied().find(|&s| s > factor && !same(s, factor)).unwrap_or(MAX)
    } else {
        STEPS.iter().rev().copied().find(|&s| s < factor && !same(s, factor)).unwrap_or(MIN)
    }
}

/// The step nearest a percentage (a size from the settings).
pub fn from_percent(p: u32) -> f64 {
    let wanted = f64::from(p) / 100.0;
    STEPS.iter().copied().min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs())).unwrap_or(1.0)
}

/// The default size of the settings, pulled to one they offer.
pub fn normal_default(p: u32) -> u32 {
    DEFAULTS.iter().copied().min_by_key(|d| d.abs_diff(p)).unwrap_or(100)
}

/// What a size is remembered for: the site's host name, as Chrome keeps
/// it (`www.example.com` and `example.com` are two), or one of SKANPro's
/// own pages. None for a file, a blank page and the like: a size there is
/// the page's own while it is shown.
pub fn site_of(url: &str) -> Option<String> {
    if let Some(page) = crate::omnibox::internal_page(url) {
        return (!page.is_empty()).then(|| format!("skanpro://{page}"));
    }
    if !crate::omnibox::is_web(url) {
        return None;
    }
    let parsed = url::Url::parse(url).ok()?;
    parsed.host_str().filter(|h| !h.is_empty()).map(str::to_string)
}

/// An address without its fragment: a jump within a page is the same page.
fn page_of(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

/// The sizes chosen for sites, kept in the profile (`zoom.json`). In an
/// incognito window they are read from the profile and never written, as
/// in Chrome: what is zoomed there is forgotten with the window.
#[derive(Debug, Default)]
pub struct Sites {
    sizes: BTreeMap<String, f64>,
    /// Where they are kept; None: nowhere (incognito, tests).
    path: Option<PathBuf>,
    dirty: bool,
}

/// The most sites remembered: the oldest choices go first. A person
/// zooms a handful of sites; this only keeps the file small whatever
/// happens.
const MAX_SITES: usize = 500;

impl Sites {
    /// The sizes kept at `path` (none when there is no file or it cannot be
    /// read). `keep`: changes are written back there.
    pub fn load(path: &Path, keep: bool) -> Self {
        let sizes = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<BTreeMap<String, f64>>(&text).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|(site, factor)| !site.is_empty() && site.len() <= 300 && factor.is_finite())
            .map(|(site, factor)| (site, factor.clamp(MIN, MAX)))
            .take(MAX_SITES)
            .collect();
        Self { sizes, path: keep.then(|| path.to_path_buf()), dirty: false }
    }

    pub fn get(&self, site: &str) -> Option<f64> {
        self.sizes.get(site).copied()
    }

    /// The person chose `factor` for `site`: the default size is not kept,
    /// since the site follows the default then (and a later change of it).
    fn choose(&mut self, site: &str, factor: f64, default: f64) {
        let before = self.sizes.get(site).copied();
        if same(factor, default) {
            self.sizes.remove(site);
        } else {
            if before.is_none() && self.sizes.len() >= MAX_SITES {
                if let Some(first) = self.sizes.keys().next().cloned() {
                    self.sizes.remove(&first);
                }
            }
            self.sizes.insert(site.to_string(), factor);
        }
        if before != self.sizes.get(site).copied() {
            self.dirty = true;
        }
    }

    fn forget(&mut self, site: &str) -> bool {
        let gone = self.sizes.remove(site).is_some();
        self.dirty |= gone;
        gone
    }

    /// The sites with a size of their own, in percent, by name.
    pub fn list(&self) -> Vec<(String, u32)> {
        self.sizes.iter().map(|(site, factor)| (site.clone(), percent(*factor))).collect()
    }

    /// Something changed that is not written yet.
    pub fn unsaved(&self) -> bool {
        self.dirty && self.path.is_some()
    }

    /// Write the sizes where they are kept, if anything changed.
    pub fn save(&mut self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            self.dirty = false;
            return Ok(());
        };
        if !self.dirty {
            return Ok(());
        }
        let text = serde_json::to_string_pretty(&self.sizes).map_err(std::io::Error::other)?;
        crate::paths::write_atomic(path, text.as_bytes())?;
        self.dirty = false;
        Ok(())
    }
}

/// Show a tab's page at this size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Put {
    pub tab: TabId,
    pub factor: f64,
}

#[derive(Clone, Debug)]
struct Seen {
    /// The size the page is shown at.
    now: f64,
    /// The view's own size: the last one SKANPro put. The engine keeps it
    /// from page to page and goes back to it under its own Ctrl+0.
    own: f64,
    /// Sizes SKANPro put that the engine has not confirmed yet, oldest
    /// first: the engine's word on them is no choice of the person's.
    asked: Vec<f64>,
    /// The page shown (without its fragment) and its site.
    page: String,
    site: Option<String>,
}

impl Seen {
    /// The engine starts every view at 100 %.
    fn fresh() -> Self {
        Self { now: 1.0, own: 1.0, asked: Vec::new(), page: String::new(), site: None }
    }
}

pub struct Zoom {
    default: f64,
    per_site: bool,
    pub sites: Sites,
    tabs: HashMap<TabId, Seen>,
}

impl Zoom {
    /// `default_percent`: the size of the settings. `per_site`: sizes are
    /// remembered for sites (otherwise a size lasts while its page is shown).
    pub fn new(default_percent: u32, per_site: bool, sites: Sites) -> Self {
        Self { default: from_percent(default_percent), per_site, sites, tabs: HashMap::new() }
    }

    /// The default size.
    pub fn default_factor(&self) -> f64 {
        self.default
    }

    /// The size of a tab's page (the default for a tab not seen yet).
    pub fn of(&self, tab: TabId) -> f64 {
        self.tabs.get(&tab).map_or(self.default, |seen| seen.asked.last().copied().unwrap_or(seen.now))
    }

    /// The tab's page has a size other than the default: the percentage
    /// the address bar shows.
    pub fn shown(&self, tab: TabId) -> Option<u32> {
        let factor = self.of(tab);
        (!same(factor, self.default)).then(|| percent(factor))
    }

    /// The size the page at `url` should start at.
    fn wanted(&self, site: Option<&str>) -> f64 {
        match site {
            Some(site) if self.per_site => self.sites.get(site).unwrap_or(self.default),
            _ => self.default,
        }
    }

    /// Put `factor` on the tab's view: it becomes the view's own.
    fn put(&mut self, tab: TabId, factor: f64, out: &mut Vec<Put>) {
        let Some(seen) = self.tabs.get_mut(&tab) else { return };
        if same(factor, seen.own) && same(factor, seen.now) && seen.asked.is_empty() {
            return;
        }
        // The engine answers only a size that changes what is shown.
        if !same(factor, seen.now) || !seen.asked.is_empty() {
            if seen.asked.len() >= 8 {
                seen.asked.remove(0);
            }
            seen.asked.push(factor);
        }
        seen.own = factor;
        out.push(Put { tab, factor });
    }

    /// A view was made for the tab, to show `url`: the size to put before
    /// its first page comes, if it is not the engine's 100 %.
    pub fn view_made(&mut self, tab: TabId, url: &str) -> Option<f64> {
        let site = site_of(url);
        let wanted = self.wanted(site.as_deref());
        self.tabs.insert(tab, Seen { page: page_of(url).to_string(), site, ..Seen::fresh() });
        let mut out = Vec::new();
        self.put(tab, wanted, &mut out);
        out.first().map(|p| p.factor)
    }

    /// The tab is setting off for `url` (the engine has not left the page
    /// yet). When the next page keeps the size (the same site, or the same
    /// page again), a size the person made is made the view's own, which
    /// the engine would otherwise drop: the size to put, if any. It does
    /// not change what is shown.
    pub fn navigating(&mut self, tab: TabId, url: &str) -> Option<f64> {
        let per_site = self.per_site;
        let seen = self.tabs.get_mut(&tab)?;
        let to = page_of(url);
        let site = site_of(to);
        let keeps = to == seen.page || (per_site && site.is_some() && site == seen.site);
        if !keeps || same(seen.now, seen.own) || !seen.asked.is_empty() {
            return None;
        }
        seen.own = seen.now;
        Some(seen.now)
    }

    /// A new page started in the tab (the engine's ContentLoading): the
    /// size to put, if the view is not at it.
    pub fn page(&mut self, tab: TabId, url: &str) -> Option<f64> {
        let page = page_of(url).to_string();
        let site = site_of(&page);
        let seen = self.tabs.entry(tab).or_insert_with(Seen::fresh);
        let again = seen.page == page;
        let kept = seen.own;
        seen.page = page;
        seen.site = site.clone();
        let wanted = match site.as_deref() {
            Some(site) if self.per_site => self.sites.get(site).unwrap_or(self.default),
            // A page's own size lasts while it is shown, reloads too.
            _ if again => kept,
            _ => self.default,
        };
        let mut out = Vec::new();
        self.put(tab, wanted, &mut out);
        out.first().map(|p| p.factor)
    }

    /// The engine says the tab's page is shown at `factor` now.
    /// `by_person`: the person was zooming (Ctrl held, or a zoom key just
    /// pressed); otherwise the engine went back to the view's own size by
    /// itself (a new page). A size the person made is remembered for the
    /// site and put on the site's other tabs.
    pub fn engine_says(&mut self, tab: TabId, factor: f64, by_person: bool) -> Vec<Put> {
        let seen = self.tabs.entry(tab).or_insert_with(Seen::fresh);
        seen.now = factor;
        // Ours: it and whatever was put before it are behind us.
        if let Some(i) = seen.asked.iter().position(|asked| same(*asked, factor)) {
            seen.asked.drain(..=i);
            return Vec::new();
        }
        if !by_person {
            return Vec::new();
        }
        // The person's: what we put before is moot (the engine may never
        // answer it now).
        seen.asked.clear();
        let site = seen.site.clone();
        self.remember(tab, site, factor)
    }

    /// The person chose `factor` for the tab's page: kept for its site,
    /// and shown on the site's other tabs.
    fn remember(&mut self, tab: TabId, site: Option<String>, factor: f64) -> Vec<Put> {
        let mut out = Vec::new();
        let (Some(site), true) = (site, self.per_site) else { return out };
        self.sites.choose(&site, factor, self.default);
        let others: Vec<TabId> = self.tabs.iter().filter(|(id, seen)| **id != tab && seen.site.as_deref() == Some(site.as_str())).map(|(id, _)| *id).collect();
        for other in others {
            self.put(other, factor, &mut out);
        }
        out
    }

    /// One step bigger or smaller (the keys while the address bar has
    /// them, the buttons of the menu).
    pub fn step(&mut self, tab: TabId, up: bool) -> Vec<Put> {
        let target = step(self.of(tab), up);
        self.set(tab, target)
    }

    /// Back to the default size; the site's own size is forgotten.
    pub fn reset(&mut self, tab: TabId) -> Vec<Put> {
        let target = self.default;
        self.set(tab, target)
    }

    fn set(&mut self, tab: TabId, factor: f64) -> Vec<Put> {
        let mut out = Vec::new();
        if !self.tabs.contains_key(&tab) {
            return out;
        }
        self.put(tab, factor, &mut out);
        let site = self.tabs.get(&tab).and_then(|seen| seen.site.clone());
        out.extend(self.remember(tab, site, factor));
        out
    }

    /// The tab's view is gone (closed, or put to sleep).
    pub fn gone(&mut self, tab: TabId) {
        self.tabs.remove(&tab);
    }

    /// The settings changed: every tab goes to the size it should have now.
    pub fn configure(&mut self, default_percent: u32, per_site: bool) -> Vec<Put> {
        let default = from_percent(default_percent);
        if same(default, self.default) && per_site == self.per_site {
            return Vec::new();
        }
        self.default = default;
        self.per_site = per_site;
        self.settle(|_| true)
    }

    /// The site's size is forgotten (from the settings page): its tabs go
    /// to the default size.
    pub fn forget(&mut self, site: &str) -> Vec<Put> {
        if !self.sites.forget(site) {
            return Vec::new();
        }
        self.settle(|seen| seen.site.as_deref() == Some(site))
    }

    /// Every tab that `which` names goes to the size it should have.
    fn settle(&mut self, which: impl Fn(&Seen) -> bool) -> Vec<Put> {
        let mut ids: Vec<TabId> = self.tabs.iter().filter(|(_, seen)| which(seen)).map(|(id, _)| *id).collect();
        ids.sort();
        let mut out = Vec::new();
        for id in ids {
            let wanted = self.wanted(self.tabs.get(&id).and_then(|seen| seen.site.as_deref()));
            self.put(id, wanted, &mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: TabId = TabId(1);
    const B: TabId = TabId(2);

    fn zoom() -> Zoom {
        Zoom::new(100, true, Sites::default())
    }

    #[test]
    fn steps_follow_chromes_and_stop_at_the_ends() {
        assert_eq!(step(1.0, true), 1.1);
        assert_eq!(step(1.0, false), 0.9);
        assert_eq!(step(1.1, false), 1.0);
        // From between two steps to the next one, as the engine does.
        assert_eq!(step(1.17, true), 1.25);
        assert_eq!(step(1.17, false), 1.1);
        assert_eq!(step(5.0, true), MAX);
        assert_eq!(step(0.25, false), MIN);
        assert_eq!(percent(1.0 / 3.0), 33);
        assert_eq!(percent(2.0 / 3.0), 67);
        assert_eq!(from_percent(67), 2.0 / 3.0);
        assert_eq!(from_percent(104), 1.0);
        assert_eq!(normal_default(104), 100);
        assert_eq!(normal_default(9000), 300);
    }

    #[test]
    fn sizes_are_kept_per_host_and_for_our_pages() {
        assert_eq!(site_of("https://www.example.com/a?b#c").as_deref(), Some("www.example.com"));
        assert_eq!(site_of("http://EXAMPLE.com:8080/").as_deref(), Some("example.com"));
        assert_eq!(site_of("skanpro://localhost/settings#shield").as_deref(), Some("skanpro://settings"));
        assert_eq!(site_of("file:///C:/a.html"), None);
        assert_eq!(site_of("about:blank"), None);
    }

    #[test]
    fn a_new_view_starts_at_its_sites_size() {
        let mut z = zoom();
        assert_eq!(z.view_made(A, "https://a.example/"), None, "100 % is where the engine starts");
        z.sites.choose("b.example", 1.25, 1.0);
        assert_eq!(z.view_made(B, "https://b.example/x"), Some(1.25));
        assert_eq!(z.shown(B), Some(125));
        // The engine confirms: nothing more to do, nothing remembered anew.
        assert!(z.engine_says(B, 1.25, false).is_empty());
        assert_eq!(z.shown(A), None);
    }

    #[test]
    fn what_the_person_zooms_is_kept_for_the_site_and_its_other_tabs() {
        let mut z = zoom();
        z.view_made(A, "https://a.example/1");
        z.view_made(B, "https://a.example/2");
        let puts = z.engine_says(A, 1.5, true);
        assert_eq!(puts, vec![Put { tab: B, factor: 1.5 }], "the other tab of the site follows");
        assert_eq!(z.sites.get("a.example"), Some(1.5));
        assert_eq!(z.shown(A), Some(150));
        // B's confirmation is not a choice of the person's.
        assert!(z.engine_says(B, 1.5, true).is_empty());
        assert_eq!(z.sites.get("a.example"), Some(1.5));
        // Back to 100 % by the wheel: the site follows the default again.
        z.engine_says(A, 1.0, true);
        assert_eq!(z.sites.get("a.example"), None);
        assert!(!z.sites.unsaved(), "nowhere to keep them in a test");
    }

    #[test]
    fn the_persons_size_goes_on_to_the_sites_next_page() {
        let mut z = zoom();
        z.view_made(A, "https://a.example/1");
        z.page(A, "https://a.example/1");
        z.engine_says(A, 1.25, true);
        // Before the engine leaves the page, the size becomes the view's own.
        assert_eq!(z.navigating(A, "https://a.example/2"), Some(1.25));
        assert_eq!(z.page(A, "https://a.example/2"), None, "the view is at it already");
        assert_eq!(z.shown(A), Some(125));
        // Another site: nothing to keep; it starts at its own size.
        assert_eq!(z.navigating(A, "https://b.example/"), None);
        z.engine_says(A, 1.25, false);
        assert_eq!(z.page(A, "https://b.example/"), Some(1.0));
        assert!(z.engine_says(A, 1.0, false).is_empty());
        assert_eq!(z.shown(A), None);
        assert_eq!(z.sites.get("a.example"), Some(1.25), "a.example keeps its size");
        // And back: a.example's size again.
        assert_eq!(z.page(A, "https://a.example/3"), Some(1.25));
    }

    #[test]
    fn the_engines_own_return_to_the_views_size_is_no_choice() {
        let mut z = zoom();
        z.view_made(A, "https://a.example/1");
        z.page(A, "https://a.example/1");
        z.engine_says(A, 1.5, true);
        // The engine dropped the person's size on a new page before the
        // view had it (it went faster than us): not the person's doing.
        assert!(z.engine_says(A, 1.0, false).is_empty());
        assert_eq!(z.sites.get("a.example"), Some(1.5));
        // The new page gets the site's size.
        assert_eq!(z.page(A, "https://a.example/2"), Some(1.5));
    }

    #[test]
    fn reset_and_steps_of_our_own() {
        let mut z = zoom();
        z.view_made(A, "https://a.example/");
        z.view_made(B, "https://a.example/b");
        let puts = z.step(A, true);
        assert_eq!(puts, vec![Put { tab: A, factor: 1.1 }, Put { tab: B, factor: 1.1 }]);
        assert_eq!(z.shown(A), Some(110), "shown before the engine confirms");
        assert!(z.engine_says(A, 1.1, true).is_empty(), "the engine confirming ours is no new choice");
        z.engine_says(B, 1.1, false);
        let puts = z.reset(A);
        assert_eq!(puts, vec![Put { tab: A, factor: 1.0 }, Put { tab: B, factor: 1.0 }]);
        assert_eq!(z.sites.get("a.example"), None);
        // The engine's Ctrl+0 went first (back to the view's size), then ours.
        let mut z = zoom();
        z.view_made(A, "https://a.example/");
        z.sites.choose("a.example", 1.5, 1.0);
        z.page(A, "https://a.example/");
        z.engine_says(A, 1.5, false);
        z.engine_says(A, 1.75, true);
        z.engine_says(A, 1.5, true);
        assert_eq!(z.reset(A), vec![Put { tab: A, factor: 1.0 }]);
        assert_eq!(z.sites.get("a.example"), None);
    }

    #[test]
    fn without_sizes_per_site_a_size_lasts_while_its_page_is_shown() {
        let mut z = Zoom::new(100, false, Sites::default());
        z.view_made(A, "https://a.example/1");
        z.view_made(B, "https://a.example/2");
        assert!(z.engine_says(A, 1.25, true).is_empty(), "no other tab follows");
        assert_eq!(z.sites.get("a.example"), None);
        // The same page again (a reload) keeps it...
        assert_eq!(z.navigating(A, "https://a.example/1#top"), Some(1.25));
        assert_eq!(z.page(A, "https://a.example/1"), None);
        // ...another page of the site does not.
        assert_eq!(z.navigating(A, "https://a.example/3"), None);
        z.engine_says(A, 1.25, false);
        assert_eq!(z.page(A, "https://a.example/3"), Some(1.0));
    }

    #[test]
    fn a_new_default_reaches_every_tab_that_has_no_size_of_its_own() {
        let mut z = zoom();
        z.view_made(A, "https://a.example/");
        z.view_made(B, "https://b.example/");
        z.engine_says(B, 1.5, true);
        let puts = z.configure(110, true);
        // B keeps its size, which becomes its view's own (nothing changes
        // on the screen).
        assert_eq!(puts, vec![Put { tab: A, factor: 1.1 }, Put { tab: B, factor: 1.5 }]);
        assert_eq!(z.shown(A), None, "the default is not shown as a size of its own");
        assert_eq!(z.shown(B), Some(150));
        // A site at the new default follows it from now on.
        z.engine_says(A, 1.1, false);
        z.engine_says(B, 1.1, true);
        assert_eq!(z.sites.get("b.example"), None);
        // Remembering turned off: every tab at the default.
        z.engine_says(B, 1.5, true);
        assert_eq!(z.configure(110, false), vec![Put { tab: B, factor: 1.1 }]);
        assert_eq!(z.sites.get("b.example"), Some(1.5), "kept, for when it is turned on again");
        assert!(z.configure(110, false).is_empty());
    }

    #[test]
    fn a_forgotten_site_goes_back_to_the_default() {
        let mut z = zoom();
        z.view_made(A, "https://a.example/");
        z.view_made(B, "https://b.example/");
        z.engine_says(A, 0.8, true);
        z.engine_says(B, 1.25, true);
        assert_eq!(z.sites.list(), vec![("a.example".to_string(), 80), ("b.example".to_string(), 125)]);
        assert_eq!(z.forget("a.example"), vec![Put { tab: A, factor: 1.0 }]);
        assert!(z.forget("a.example").is_empty());
        assert_eq!(z.sites.list(), vec![("b.example".to_string(), 125)]);
    }

    #[test]
    fn sizes_are_kept_on_disk_but_never_from_an_incognito_window() {
        let dir = std::env::temp_dir().join(format!("skanpro-zoom-{}", std::process::id()));
        let path = dir.join("zoom.json");
        let _ = std::fs::remove_dir_all(&dir);
        let mut kept = Sites::load(&path, true);
        kept.choose("a.example", 1.25, 1.0);
        assert!(kept.unsaved());
        kept.save().unwrap();
        assert!(!kept.unsaved());
        let again = Sites::load(&path, true);
        assert_eq!(again.get("a.example"), Some(1.25));
        let mut incognito = Sites::load(&path, false);
        assert_eq!(incognito.get("a.example"), Some(1.25), "an incognito window sees them");
        incognito.choose("b.example", 2.0, 1.0);
        assert!(!incognito.unsaved());
        incognito.save().unwrap();
        assert_eq!(Sites::load(&path, true).get("b.example"), None, "and never writes");
        // A file that is not ours, or values out of range.
        std::fs::write(&path, r#"{"a.example": 99, "": 1.5, "b.example": "x"}"#).unwrap();
        assert_eq!(Sites::load(&path, true).get("a.example"), None, "an unreadable file is no sizes at all");
        std::fs::write(&path, r#"{"a.example": 99, "": 1.5}"#).unwrap();
        let read = Sites::load(&path, true);
        assert_eq!(read.get("a.example"), Some(MAX));
        assert_eq!(read.list().len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_list_stays_small() {
        let mut sites = Sites::default();
        for i in 0..(MAX_SITES + 20) {
            sites.choose(&format!("s{i:04}.example"), 1.25, 1.0);
        }
        assert_eq!(sites.list().len(), MAX_SITES);
    }
}
