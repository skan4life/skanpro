//! How big pages are shown (D-090): the app's side of `skanpro_core::zoom`.
//! The engine zooms under Ctrl+wheel and Ctrl+plus/minus by itself and
//! says so; this tells the bookkeeping what happened, puts the sizes it
//! asks for on the views, shows the size in the address bar while it is
//! not the default, and keeps the sites' sizes on disk.

use super::*;
use skanpro_core::zoom::{self, Put};
use skanpro_ui::ZoomBadge;

/// A size the person makes is written this long after the last change:
/// a turn of the wheel makes several.
const ZOOM_SAVE_DELAY: Duration = Duration::from_secs(2);

impl App {
    /// The sites' sizes: the person's, or, in an incognito window, the
    /// person's to read and nothing to keep (as in Chrome).
    pub(super) fn load_zoom(args: &Args, dirs: &DataDirs, settings: &Settings) -> zoom::Zoom {
        let sites = if args.incognito {
            zoom::Sites::load(&DataDirs::resolve(args.data_dir.clone()).zoom(), false)
        } else {
            zoom::Sites::load(&dirs.zoom(), true)
        };
        zoom::Zoom::new(settings.zoom.default, settings.zoom.per_site, sites)
    }

    /// Put the sizes the bookkeeping asks for on the views.
    fn zoom_puts(&mut self, puts: Vec<Put>) {
        let Some(ui) = &self.ui else { return };
        for put in &puts {
            ui.host.set_zoom(put.tab, put.factor);
        }
        if trace::on() {
            for put in &puts {
                trace::note(&format!("zoom-put\t{}\t{}", self.tabs.index_of(put.tab).map_or(-1, |i| i as i64), zoom::percent(put.factor)));
            }
        }
    }

    /// Something changed that is kept: write it soon.
    fn zoom_kept(&mut self) {
        if self.zoom.sites.unsaved() && self.zoom_save_at.is_none() {
            self.zoom_save_at = Some(Instant::now() + ZOOM_SAVE_DELAY);
        }
    }

    pub(super) fn save_zoom(&mut self) {
        self.zoom_save_at = None;
        if let Err(e) = self.zoom.sites.save() {
            eprintln!("skanpro: could not keep the pages' sizes: {e}");
        }
    }

    /// The size a new view for the tab starts at (its first page's).
    pub(super) fn zoom_for_new_view(&mut self, id: TabId, url: &str) -> f64 {
        let factor = self.zoom.view_made(id, url).unwrap_or(1.0);
        if trace::on() && !zoom::same(factor, 1.0) {
            trace::note(&format!("zoom-view\t{}\t{}", self.tabs.index_of(id).map_or(-1, |i| i as i64), zoom::percent(factor)));
        }
        factor
    }

    /// The tab sets off for `url`.
    pub(super) fn zoom_navigating(&mut self, id: TabId, url: &str) {
        if let Some(factor) = self.zoom.navigating(id, url) {
            self.zoom_puts(vec![Put { tab: id, factor }]);
        }
    }

    /// A new page started in the tab.
    pub(super) fn zoom_page(&mut self, id: TabId, url: &str) {
        if let Some(factor) = self.zoom.page(id, url) {
            self.zoom_puts(vec![Put { tab: id, factor }]);
        }
    }

    /// The engine says the tab's page is shown at `factor`.
    pub(super) fn zoom_said(&mut self, id: TabId, factor: f64, by_person: bool) {
        let before = self.zoom.shown(id);
        let puts = self.zoom.engine_says(id, factor, by_person);
        if trace::on() {
            let who = if by_person { "person" } else { "engine" };
            trace::note(&format!("zoom\t{}\t{}\t{who}", self.tabs.index_of(id).map_or(-1, |i| i as i64), zoom::percent(factor)));
        }
        self.zoom_puts(puts);
        self.zoom_kept();
        if before != self.zoom.shown(id) {
            self.sync();
        }
        // The settings page lists the sites' sizes.
        if by_person {
            self.boot_settings_page();
        }
    }

    /// The person asked for a size: a step bigger or smaller, or the
    /// default one (keys, the address bar's size, its wheel).
    pub(super) fn zoom_asked(&mut self, step: Option<bool>) {
        let Some(id) = self.tabs.active() else { return };
        if !self.ui.as_ref().is_some_and(|ui| ui.host.has(id)) {
            return;
        }
        let puts = match step {
            Some(up) => self.zoom.step(id, up),
            None => self.zoom.reset(id),
        };
        if trace::on() {
            let what = match step {
                Some(true) => "in",
                Some(false) => "out",
                None => "reset",
            };
            trace::note(&format!("zoom-asked\t{what}\t{}", zoom::percent(self.zoom.of(id))));
        }
        self.zoom_puts(puts);
        self.zoom_kept();
        self.sync();
        self.boot_settings_page();
    }

    /// The default size or the remembering changed in the settings.
    pub(super) fn zoom_settings_changed(&mut self) {
        let puts = self.zoom.configure(self.settings.zoom.default, self.settings.zoom.per_site);
        self.zoom_puts(puts);
        self.sync();
    }

    /// The settings page forgets a site's size.
    pub(super) fn zoom_forget(&mut self, site: &str) {
        let puts = self.zoom.forget(site);
        trace::note("zoom-forgot");
        self.zoom_puts(puts);
        self.zoom_kept();
        self.sync();
        self.boot_settings_page();
    }

    /// What the address bar shows of the page's size.
    pub(super) fn zoom_badge(&self, id: TabId) -> Option<ZoomBadge> {
        let percent = self.zoom.shown(id)?;
        Some(ZoomBadge { percent, bigger: self.zoom.of(id) > self.zoom.default_factor() })
    }

    /// The sites with a size of their own, for the settings page.
    pub(super) fn zoom_view(&self) -> Value {
        let sites: Vec<Value> = self.zoom.sites.list().into_iter().map(|(site, percent)| json!({ "site": site, "percent": percent })).collect();
        json!({ "sites": sites, "defaults": zoom::DEFAULTS })
    }

    /// The settings page, if one is open, shows the sites' sizes again.
    pub(super) fn boot_settings_page(&self) {
        let Some(ui) = &self.ui else { return };
        for id in ui.host.ids() {
            if ui.host.url(id).as_deref().and_then(omnibox::internal_page) == Some("settings") {
                self.boot_page(id);
            }
        }
    }
}
