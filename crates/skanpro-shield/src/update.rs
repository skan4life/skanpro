//! Keeping the filter lists fresh.
//!
//! Each list is checked every few hours (`catalog::List::refresh_hours`),
//! at each of its addresses in turn until one answers. A server that says
//! "unchanged" costs a few hundred bytes. What arrives is looked at before
//! it replaces the stored copy: an error page from a hotel's network must
//! not become the filter list.

use crate::catalog::{Format, List};
use crate::store::{ListState, Store};
use std::time::Duration;

/// Larger than any list we use, small enough to refuse a runaway download.
const MAX_BYTES: u64 = 24 * 1024 * 1024;
/// After a failure the next try comes sooner than the usual interval, but
/// not at once: an hour, then two, four, up to the list's own interval.
const RETRY_SECS: u64 = 3600;

pub enum Fetched {
    /// The server still has what we have.
    Same,
    New { text: String, etag: Option<String> },
}

pub trait Fetch {
    /// Get `url`. `etag` is the tag the server gave the copy we hold.
    fn get(&self, url: &str, etag: Option<&str>) -> Result<Fetched, String>;
}

/// Is it time to look for a newer copy?
pub fn due(list: &List, state: Option<&ListState>, now: u64) -> bool {
    let Some(state) = state else { return true };
    let interval = u64::from(list.refresh_hours) * 3600;
    if state.failures > 0 {
        let wait = (RETRY_SECS << (state.failures - 1).min(8)).min(interval);
        return now >= state.failed.saturating_add(wait);
    }
    now >= state.checked.saturating_add(interval)
}

/// Seconds until the first of `lists` is due.
pub fn next_due(store: &Store, lists: &[&'static List], now: u64) -> u64 {
    let state = store.state();
    let wait = |list: &&'static List| {
        let Some(s) = state.lists.get(list.id) else { return 0 };
        let interval = u64::from(list.refresh_hours) * 3600;
        let at = if s.failures > 0 {
            s.failed.saturating_add((RETRY_SECS << (s.failures - 1).min(8)).min(interval))
        } else {
            s.checked.saturating_add(interval)
        };
        at.saturating_sub(now)
    };
    lists.iter().map(wait).min().unwrap_or(u64::MAX)
}

/// Does this look like a filter list, and not like something a network on
/// the way put in its place?
fn plausible(text: &str, format: Format) -> Result<(), String> {
    let start = text.trim_start_matches('\u{feff}').trim_start();
    if start.len() < 64 {
        return Err("too short to be a list".to_string());
    }
    if start.starts_with('<') || text.contains('\0') {
        return Err("not a list (a web page or a binary file)".to_string());
    }
    let rules = text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with(['!', '#', '['])).take(3).count();
    if rules == 0 && format == Format::Adblock {
        return Err("no filters in it".to_string());
    }
    Ok(())
}

#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    /// Lists whose stored copy changed.
    pub changed: Vec<&'static str>,
    /// Lists that could not be fetched, and why (the last address's error).
    pub failed: Vec<(&'static str, String)>,
}

/// Check the lists that are due (`all`: every one of them) and store what
/// is new.
pub fn refresh(store: &Store, fetch: &dyn Fetch, lists: &[&'static List], now: u64, all: bool) -> Outcome {
    let mut state = store.state();
    let mut outcome = Outcome::default();
    for list in lists {
        if !all && !due(list, state.lists.get(list.id), now) {
            continue;
        }
        let entry = state.lists.entry(list.id.to_string()).or_default();
        // The tag only means something to the address it came from, and
        // only while the copy it describes is still there.
        let have = store.fetched(list.id);
        let mut error = String::new();
        let mut done = false;
        for url in list.urls {
            let etag = entry.etag.as_ref().filter(|(from, _)| have && from == url).map(|(_, tag)| tag.as_str());
            match fetch.get(url, etag) {
                Ok(Fetched::Same) => {
                    done = true;
                }
                Ok(Fetched::New { text, etag }) => match plausible(&text, list.format).and_then(|()| store.save_list(list.id, &text).map_err(|e| e.to_string())) {
                    Ok(()) => {
                        entry.etag = etag.map(|tag| (url.to_string(), tag));
                        entry.changed = now;
                        outcome.changed.push(list.id);
                        done = true;
                    }
                    Err(e) => error = format!("{url}: {e}"),
                },
                Err(e) => error = format!("{url}: {e}"),
            }
            if done {
                break;
            }
        }
        if done {
            entry.checked = now;
            entry.failures = 0;
        } else {
            entry.failures = entry.failures.saturating_add(1);
            entry.failed = now;
            outcome.failed.push((list.id, error));
        }
    }
    if let Err(e) = store.save_state(&state) {
        outcome.failed.push(("state", e.to_string()));
    }
    outcome
}

/// The fetcher that goes out to the network.
pub struct Http {
    agent: ureq::Agent,
}

impl Http {
    pub fn new() -> Self {
        let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build();
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60)))
            .timeout_connect(Some(Duration::from_secs(15)))
            .tls_config(tls)
            .user_agent("SKANPro")
            // "Unchanged" is an answer, not an error.
            .http_status_as_error(false)
            .build();
        Self { agent: ureq::Agent::new_with_config(config) }
    }
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

impl Fetch for Http {
    fn get(&self, url: &str, etag: Option<&str>) -> Result<Fetched, String> {
        let mut request = self.agent.get(url);
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        let mut response = request.call().map_err(|e| e.to_string())?;
        match response.status().as_u16() {
            304 => Ok(Fetched::Same),
            200 => {
                let etag = response.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_string);
                let text = response.body_mut().with_config().limit(MAX_BYTES).read_to_string().map_err(|e| e.to_string())?;
                Ok(Fetched::New { text, etag })
            }
            status => Err(format!("the server answered {status}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use crate::store::scratch;
    use std::cell::RefCell;
    use std::collections::HashMap;

    /// A list and its tag, or why there is no answer.
    type Answer = Result<(String, Option<String>), String>;

    /// A network made of a table: address -> what it answers.
    #[derive(Default)]
    struct Fake {
        answers: RefCell<HashMap<String, Answer>>,
        asked: RefCell<Vec<(String, Option<String>)>>,
    }

    impl Fake {
        fn serve(&self, url: &str, text: &str, etag: Option<&str>) {
            self.answers.borrow_mut().insert(url.to_string(), Ok((text.to_string(), etag.map(str::to_string))));
        }
        fn fail(&self, url: &str) {
            self.answers.borrow_mut().insert(url.to_string(), Err("no route".to_string()));
        }
    }

    impl Fetch for Fake {
        fn get(&self, url: &str, etag: Option<&str>) -> Result<Fetched, String> {
            self.asked.borrow_mut().push((url.to_string(), etag.map(str::to_string)));
            match self.answers.borrow().get(url) {
                Some(Ok((_, tag))) if tag.is_some() && tag.as_deref() == etag => Ok(Fetched::Same),
                Some(Ok((text, tag))) => Ok(Fetched::New { text: text.clone(), etag: tag.clone() }),
                Some(Err(e)) => Err(e.clone()),
                None => Err("not found".to_string()),
            }
        }
    }

    fn list_text(rule: &str) -> String {
        format!("! Title: a list\n! Expires: 1 day\n! a comment long enough to pass for a real header\n{rule}\n")
    }

    const HOUR: u64 = 3600;

    #[test]
    fn a_new_list_is_stored_and_an_unchanged_one_is_not_fetched_twice() {
        let root = scratch("update");
        let store = Store::new(root.clone(), None);
        let abpvn = catalog::find("abpvn").unwrap();
        let net = Fake::default();
        net.serve(abpvn.urls[0], &list_text("||ads.example^"), Some("\"v1\""));

        let outcome = refresh(&store, &net, &[abpvn], 1000, false);
        assert_eq!(outcome, Outcome { changed: vec!["abpvn"], failed: vec![] });
        assert!(store.list("abpvn").unwrap().contains("||ads.example^"));

        // Not due yet: the network is not even asked.
        assert_eq!(refresh(&store, &net, &[abpvn], 1000 + HOUR, false), Outcome::default());
        assert_eq!(net.asked.borrow().len(), 1);

        // Due: asked with the tag, answered "the same".
        assert_eq!(refresh(&store, &net, &[abpvn], 1000 + 25 * HOUR, false), Outcome::default());
        assert_eq!(net.asked.borrow().last().unwrap().1.as_deref(), Some("\"v1\""));
        assert_eq!(store.state().lists["abpvn"].checked, 1000 + 25 * HOUR);
        assert_eq!(store.state().lists["abpvn"].changed, 1000);

        // The list changed on the server.
        net.serve(abpvn.urls[0], &list_text("||other.example^"), Some("\"v2\""));
        assert_eq!(refresh(&store, &net, &[abpvn], 1000 + 26 * HOUR, true).changed, ["abpvn"]);
        assert!(store.list("abpvn").unwrap().contains("||other.example^"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn the_next_address_is_tried_when_one_fails() {
        let root = scratch("update-mirror");
        let store = Store::new(root.clone(), None);
        let easylist = catalog::find("easylist").unwrap();
        let net = Fake::default();
        net.fail(easylist.urls[0]);
        net.serve(easylist.urls[1], "<html>Please sign in to the hotel network</html>".repeat(4).as_str(), None);
        net.serve(easylist.urls[2], &list_text("||ads.example^"), Some("\"m3\""));
        let outcome = refresh(&store, &net, &[easylist], 50, false);
        assert_eq!(outcome.changed, ["easylist"]);
        assert!(outcome.failed.is_empty());
        assert_eq!(net.asked.borrow().len(), 3);
        // The tag belongs to the address that gave it: the first address
        // is asked without it next time.
        refresh(&store, &net, &[easylist], 50 + 25 * HOUR, false);
        assert_eq!(net.asked.borrow()[3], (easylist.urls[0].to_string(), None));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn failures_keep_the_old_copy_and_are_retried_sooner() {
        let root = scratch("update-fail");
        let store = Store::new(root.clone(), None);
        let abpvn = catalog::find("abpvn").unwrap();
        store.save_list("abpvn", "old copy").unwrap();
        let net = Fake::default();
        net.serve(abpvn.urls[0], "<!doctype html><title>Error</title><p>Something long enough to be looked at twice.</p>", None);
        let outcome = refresh(&store, &net, &[abpvn], 100, false);
        assert!(outcome.changed.is_empty());
        assert_eq!(outcome.failed.len(), 1);
        assert!(outcome.failed[0].1.contains("not a list"), "{}", outcome.failed[0].1);
        assert_eq!(store.list("abpvn").as_deref(), Some("old copy"));

        let state = store.state();
        let entry = state.lists.get("abpvn");
        assert!(!due(abpvn, entry, 100 + HOUR - 1));
        assert!(due(abpvn, entry, 100 + HOUR));
        // Second failure: two hours.
        refresh(&store, &net, &[abpvn], 100 + HOUR, false);
        let state = store.state();
        assert!(!due(abpvn, state.lists.get("abpvn"), 100 + 2 * HOUR));
        assert!(due(abpvn, state.lists.get("abpvn"), 100 + 3 * HOUR));
        assert_eq!(next_due(&store, &[abpvn], 100 + 2 * HOUR), HOUR);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_lost_copy_is_fetched_again_whatever_the_tag_says() {
        let root = scratch("update-lost");
        let store = Store::new(root.clone(), None);
        let abpvn = catalog::find("abpvn").unwrap();
        let net = Fake::default();
        net.serve(abpvn.urls[0], &list_text("||ads.example^"), Some("\"v1\""));
        refresh(&store, &net, &[abpvn], 0, true);
        std::fs::remove_file(root.join("lists/abpvn.txt")).unwrap();
        assert_eq!(refresh(&store, &net, &[abpvn], 10, true).changed, ["abpvn"]);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn what_counts_as_a_list() {
        assert!(plausible(&list_text("||ads.example^"), Format::Adblock).is_ok());
        assert!(plausible("", Format::Adblock).is_err());
        assert!(plausible(&"! only comments here, line after line\n".repeat(5), Format::Adblock).is_err());
        assert!(plausible(&"# hosts file\n127.0.0.1 ads.example\n".repeat(4), Format::Hosts).is_ok());
        assert!(plausible(&format!("\u{feff}  <html>{}</html>", "x".repeat(100)), Format::Adblock).is_err());
    }

    /// Goes out to the real network: `cargo test -p skanpro-shield -- --ignored`.
    #[test]
    #[ignore]
    fn the_real_fetcher_gets_a_real_list() {
        let quick = catalog::find("ublock-quick-fixes").unwrap();
        let http = Http::new();
        let url = quick.urls.last().unwrap();
        let Fetched::New { text, etag } = http.get(url, None).unwrap() else { panic!("expected a body") };
        assert!(plausible(&text, quick.format).is_ok());
        let etag = etag.expect("the server tags its answers");
        assert!(matches!(http.get(url, Some(&etag)).unwrap(), Fetched::Same));
    }
}
