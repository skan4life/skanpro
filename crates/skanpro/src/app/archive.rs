//! The history page further back than the history at hand: the archive of
//! pages that fell out of it (D-146), read away from the main thread, as it
//! grows with the years (100 000 pages are about 18 MB).

use super::*;
use skanpro_core::history::{archive, Visit};

/// What the archive gave for a search of the history page.
#[derive(Debug)]
pub struct Found {
    query: String,
    offset: usize,
    /// The pages at hand first, then the archive's.
    visits: Vec<Visit>,
    more: bool,
    took: Duration,
}

impl App {
    /// The history page asks for what matches `query`, from `offset` on.
    pub(super) fn history_search(&mut self, id: TabId, query: String, offset: usize) {
        let Some(ui) = &self.ui else { return };
        let found = self.history.recent(&query, offset + HISTORY_PAGE + 1);
        let path = self.dirs.history_archive();
        if found.len() > offset + HISTORY_PAGE || !path.exists() {
            let more = found.len() > offset + HISTORY_PAGE;
            let visits: Vec<&Visit> = found.into_iter().skip(offset).take(HISTORY_PAGE).collect();
            let data = self.history_page(ui.shell.theme(), &query, offset, &visits, more);
            ui.host.eval(id, &format!("if (location.protocol === 'skanpro:') window.__skanproHistory && window.__skanproHistory({data});"));
            return;
        }
        // Everything at hand that matches is in `found`: the archive gives
        // the rest of the page, skipping what earlier pages showed of it.
        let from = offset.saturating_sub(found.len());
        let visits: Vec<Visit> = found.into_iter().skip(offset).cloned().collect();
        let take = HISTORY_PAGE - visits.len();
        let at_hand: HashSet<String> = self.history.urls().into_iter().map(str::to_string).collect();
        let proxy = self.proxy.clone();
        let looked = std::thread::Builder::new().name("history-archive".into()).spawn(move || {
            let began = Instant::now();
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let skip: HashSet<&str> = at_hand.iter().map(String::as_str).collect();
            let (older, more) = archive::search(&text, &query, &skip, from, take);
            let mut visits = visits;
            visits.extend(older);
            let _ = proxy.send_event(UserEvent::HistoryFound(id, Found { query, offset, visits, more, took: began.elapsed() }));
        });
        if let Err(e) = looked {
            eprintln!("skanpro: could not look through the history's archive: {e}");
        }
    }

    pub(super) fn history_found(&mut self, id: TabId, found: Found) {
        trace::note(&format!("history-archive\t{}\t{:.1}", found.visits.len(), found.took.as_secs_f64() * 1000.0));
        let Some(ui) = &self.ui else { return };
        let visits: Vec<&Visit> = found.visits.iter().collect();
        let data = self.history_page(ui.shell.theme(), &found.query, found.offset, &visits, found.more);
        ui.host.eval(id, &format!("if (location.protocol === 'skanpro:') window.__skanproHistory && window.__skanproHistory({data});"));
    }

    /// Keep in the archive only the visits `keep` keeps: the person
    /// removed a page or cleared a time. What waits to be added to it is
    /// written first, so that nothing cleared comes back. Rare, and asked
    /// for, so it is done here and now.
    pub(super) fn edit_history_archive(&self, keep: impl Fn(&Visit) -> bool) {
        let path = self.dirs.history_archive();
        if !path.exists() {
            return;
        }
        self.writer.flush(Duration::from_secs(2));
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let kept = archive::keep_only(&text, keep);
        let result = if kept.is_empty() { std::fs::remove_file(&path) } else { skanpro_core::paths::write_atomic(&path, kept.as_bytes()) };
        if let Err(e) = result {
            eprintln!("skanpro: could not change the history's archive: {e}");
        }
    }
}
