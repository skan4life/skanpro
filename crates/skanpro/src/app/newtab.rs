//! The window's side of the new tab page (D-130, D-131): its search box,
//! which works where it is with the address bar's suggestions, the keyboard
//! handed to it when a new tab opens, and the sites' big icons for its
//! tiles.

use super::*;
use crate::bigicon::{Fetcher, Job};
use skanpro_core::site_icons::{self, Candidate};
use skanpro_core::suggest::{self, Row};

/// How long after a new tab came to the front its page may still take the
/// keyboard from the address bar. The page is there 45 ms after Ctrl+T on
/// the test machine; much later, and the person may have chosen the bar.
const HAND_OVER_WITHIN: Duration = Duration::from_millis(1500);
/// The longest text taken from the search box (the address bar's own
/// field takes no more either).
const MAX_TYPED: usize = 2048;
/// At most this many of a page's icons are read from its message.
const MAX_CANDIDATES: usize = 24;

#[derive(Default)]
pub(super) struct NewTab {
    /// Fetches big icons, started the first time one is wanted.
    fetcher: Option<Fetcher>,
    /// Sites whose big icon was looked for in this run.
    asked: HashSet<String>,
    /// The new tab page being typed into and what its box holds, and the
    /// rows it shows for that.
    typed: Option<(TabId, String)>,
    rows: Vec<Row>,
    /// A new tab just brought to the front, and when: its page takes the
    /// keyboard from the address bar once it is there.
    pub(super) hand_over: Option<(TabId, Instant)>,
}

/// An address as a suggestion row shows it: without `https://`, `www.`
/// or a lone `/` at the end.
pub(super) fn shown_address(url: &str) -> String {
    let shown = omnibox::editable(url);
    let shown = shown.strip_prefix("https://").or_else(|| shown.strip_prefix("http://")).unwrap_or(&shown);
    shown.strip_prefix("www.").unwrap_or(shown).trim_end_matches('/').to_string()
}

impl App {
    // ----- the keyboard on a new tab -----

    /// A new tab came to the front with the keyboard in the address bar
    /// (where nothing typed can get lost while its page loads): the page
    /// takes it as soon as it is there. A page that is there already says
    /// so at once.
    pub(super) fn expect_new_tab_page(&mut self, id: TabId) {
        self.newtab.hand_over = Some((id, Instant::now()));
        if let Some(ui) = &self.ui {
            ui.host.eval(id, "if (location.protocol === 'skanpro:') window.__skanproWake && window.__skanproWake();");
        }
    }

    /// The new tab page in `id` is there: its search box gets the keyboard,
    /// and whatever was typed into the address bar meanwhile. Not when the
    /// person has gone elsewhere since (another tab, a press on the bar).
    pub(super) fn newtab_ready(&mut self, id: TabId) {
        let Some((tab, since)) = self.newtab.hand_over else { return };
        if tab != id {
            return;
        }
        self.newtab.hand_over = None;
        if self.tabs.active() != Some(id) || since.elapsed() > HAND_OVER_WITHIN {
            return;
        }
        let Some(ui) = &mut self.ui else { return };
        if !ui.shell.address_focused() {
            return;
        }
        let typed: String = ui.shell.address_text().chars().take(MAX_TYPED).collect();
        ui.shell.blur_address();
        self.give_keyboard();
        trace::note(&format!("newtab-keys\t{}", typed.chars().count()));
        if let Some(ui) = &self.ui {
            ui.host.eval(id, &format!("if (location.protocol === 'skanpro:') window.__skanproTake && window.__skanproTake({});", Value::String(typed)));
        }
    }

    // ----- the search box -----

    /// What the new tab page's search box asks of the window.
    pub(super) fn newtab_page(&mut self, id: TabId, kind: &str, message: &Value) {
        let text = |name: &str| message.get(name).and_then(Value::as_str).map(|t| t.chars().take(MAX_TYPED).collect::<String>());
        match kind {
            "newtab.ready" => self.newtab_ready(id),
            // The box holds this now.
            "newtab.query" => {
                let typed = text("q").unwrap_or_default();
                if trace::on() {
                    trace::note(&format!("newtab-typed\t{}", typed.chars().count()));
                }
                self.newtab.typed = Some((id, typed.clone()));
                self.newtab_rows(id, &typed, &[]);
                if let Some(url) = suggest::engine_url(&self.settings.search_engine, &typed) {
                    self.asker.ask(&typed, url);
                }
            }
            // Enter: what is typed, as the address bar would take it.
            "newtab.go" => {
                let typed = text("q").unwrap_or_default();
                if let Some(target) = omnibox::resolve(&typed, &self.settings.search_engine) {
                    trace::note("newtab-go");
                    self.newtab.typed = None;
                    self.load(id, &target.into_url());
                    self.give_keyboard();
                }
            }
            // A row picked, among those shown for what the box held.
            "newtab.pick" => {
                let i = message.get("i").and_then(Value::as_u64).unwrap_or(u64::MAX) as usize;
                let same = self.newtab.typed.as_ref().is_some_and(|(tab, typed)| *tab == id && text("q").as_deref() == Some(typed));
                let target = same.then(|| self.newtab.rows.get(i).map(|row| row.target(&self.settings.search_engine))).flatten();
                if let Some(url) = target {
                    trace::note(&format!("newtab-pick\t{i}"));
                    self.newtab.typed = None;
                    self.load(id, &url);
                    self.give_keyboard();
                }
            }
            _ => {}
        }
    }

    /// The search engine answered for `typed`: the new tab page that holds
    /// it gets the rows.
    pub(super) fn newtab_answer(&mut self, typed: &str, searches: &[String]) {
        if let Some((id, now)) = self.newtab.typed.clone() {
            if now == typed && self.tabs.active() == Some(id) {
                self.newtab_rows(id, typed, searches);
            }
        }
    }

    /// The rows under the box: the same as under the address bar.
    fn newtab_rows(&mut self, id: TabId, typed: &str, searches: &[String]) {
        let visits = suggest::visits(&self.history, typed, 2);
        self.newtab.rows = suggest::rows(typed, visits, searches);
        let engine = omnibox::engine(&self.settings.search_engine).name;
        let search_with = self.i18n.tf("address.search_with", &[("engine", engine)]);
        let rows: Vec<Value> = self
            .newtab
            .rows
            .iter()
            .map(|row| match row {
                Row::Visit { title, url } => {
                    let shown = shown_address(url);
                    let icon = skanpro_core::history::site_of(url).and_then(|site| self.site_icons.small_data_url(&site));
                    let (main, detail) = if title.trim().is_empty() { (shown, String::new()) } else { (title.clone(), shown) };
                    json!({ "kind": "page", "main": main, "detail": detail, "icon": icon })
                }
                Row::Search(q) => json!({ "kind": "search", "main": q, "detail": search_with }),
            })
            .collect();
        if trace::on() {
            trace::note(&format!("newtab-suggestions\t{}\t{}", typed.chars().count(), rows.len()));
        }
        // The face the eyes make for it (D-150): read here, with the rows,
        // so the page asks nothing more for it.
        let mood = (self.settings.eyes_lively && self.settings.eyes_feelings).then(|| skanpro_core::mascot::mood_of(typed)).flatten().map(skanpro_core::mascot::Mood::name);
        let data = json!({ "q": typed, "rows": rows, "mood": mood });
        if let Some(ui) = &self.ui {
            ui.host.eval(id, &format!("if (location.protocol === 'skanpro:') window.__skanproSuggest && window.__skanproSuggest({data});"));
        }
    }

    // ----- the sites' big icons (D-131) -----

    /// A page named its icons (page.js, on every page): the site's big one
    /// is looked for when it is due. Only for the page the tab shows, never
    /// in an incognito window, nor with the setting off, and once per site
    /// in a run.
    pub(super) fn page_icons(&mut self, id: TabId, source: &str, message: &Value) {
        if self.incognito || !self.settings.sharp_site_icons {
            return;
        }
        let Some(site) = self.tabs.get(id).and_then(|tab| skanpro_core::history::site_of(&tab.url)) else { return };
        if skanpro_core::history::site_of(source).as_deref() != Some(site.as_str()) {
            return;
        }
        if self.newtab.asked.contains(&site) || !self.site_icons.wants_big(&site, now_secs()) {
            return;
        }
        let field = |icon: &Value, name: &str| icon.get(name).and_then(Value::as_str).unwrap_or("").chars().take(4096).collect::<String>();
        let candidates: Vec<Candidate> = message
            .get("icons")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .take(MAX_CANDIDATES)
            .map(|icon| Candidate { href: field(icon, "href"), rel: field(icon, "rel"), sizes: field(icon, "sizes"), kind: field(icon, "type"), purpose: String::new() })
            .collect();
        let manifest = message.get("manifest").and_then(Value::as_str).filter(|m| m.len() <= 2048 && (m.starts_with("https://") || m.starts_with("http://"))).map(str::to_string);
        let urls = site_icons::pick(&candidates);
        // A page that names nothing yet when it is parsed may add its icons
        // by script: it is asked again once it has loaded.
        let loaded = message.get("at").and_then(Value::as_str) == Some("load");
        if urls.is_empty() && manifest.is_none() && !loaded {
            return;
        }
        trace::note(&format!("site-icon-look\t{}\t{}\t{}", candidates.len(), urls.len(), if manifest.is_some() { "manifest" } else { "-" }));
        self.newtab.asked.insert(site.clone());
        let proxy = self.proxy.clone();
        self.newtab.fetcher.get_or_insert_with(|| Fetcher::new(proxy)).fetch(Job { site, page: source.to_string(), urls, manifest });
    }

    /// The site's big icon was looked for (`bigicon.rs`).
    pub(super) fn on_site_icon(&mut self, site: String, png: Option<Vec<u8>>) {
        if trace::on() {
            let size = png.as_deref().and_then(|p| image::load_from_memory(p).ok()).map_or("none".to_string(), |p| format!("{}x{}", p.width(), p.height()));
            trace::note(&format!("site-icon\t{size}"));
        }
        if self.incognito {
            return;
        }
        let found = png.is_some();
        self.site_icons.set_big(&site, png.as_deref(), now_secs());
        self.touch();
        // A new tab page that is open gets the sharper tile.
        if found && self.history.top_sites(MAX_SITES).iter().any(|s| s.host == site) {
            let pages: Vec<TabId> = self.tabs.tabs().iter().filter(|t| is_new_tab(&t.url)).map(|t| t.id).collect();
            for id in pages {
                self.boot_page(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::shown_address;

    #[test]
    fn addresses_in_rows_are_short() {
        assert_eq!(shown_address("https://www.youtube.com/"), "youtube.com");
        assert_eq!(shown_address("https://vnexpress.net/the-thao"), "vnexpress.net/the-thao");
        assert_eq!(shown_address("http://example.com/a/"), "example.com/a");
    }
}
