//! A pinned shortcut of the site already in front (D-200): the page's own
//! link to the pinned page is pressed, instead of the address being loaded
//! afresh. A site that changes pages itself (YouTube) shows the page at
//! once, its scripts, pictures and connections already there; any other
//! site loads it as a click on the link would, which is what a pin did.
//! Where the page has no such link, is not of the pin's site, or fetches
//! whole pages from its server anyway (Turbo, pjax: GitHub), the address is
//! loaded as before. The script is `assets/scripts/pin-link.js`;
//! its answer comes back as `UserEvent::PinLink`.

use super::*;

const PIN_LINK_SCRIPT: &str = include_str!("../../../../assets/scripts/pin-link.js");

/// How long a page that took the click itself has to go to the pinned page
/// before the app loads the address after all. (YouTube moves once its
/// data for the page has come: well under a second on an ordinary line.)
const PIN_LINK_GRACE: Duration = Duration::from_secs(3);

/// A press handed to a page, until it is known what came of it.
pub(super) struct PinLink {
    number: u64,
    tab: TabId,
    url: String,
    /// The page the tab was on when the pin was pressed.
    from: String,
    /// Once the page has taken the click: by when it must have moved.
    due: Option<Instant>,
}

/// May the page at `from` be asked to go to the pinned page `to` itself:
/// a web page of the very origin of `to`, and `to` no place inside a page?
pub(super) fn same_origin(from: &str, to: &str) -> bool {
    match (url::Url::parse(from), url::Url::parse(to)) {
        (Ok(here), Ok(there)) => matches!(here.scheme(), "http" | "https") && here.origin() == there.origin() && there.fragment().is_none(),
        _ => false,
    }
}

/// The same page, whatever comes after a '#'.
fn same_page(a: &str, b: &str) -> bool {
    let page = |url: &str| url.split('#').next().unwrap_or_default().to_string();
    page(a) == page(b)
}

/// What the script's answer (JSON) says came of the press.
fn answer(said: Option<&str>) -> &'static str {
    match said.map(|said| said.trim().trim_matches('"')) {
        Some("followed") => "followed",
        Some("taken") => "taken",
        _ => "none",
    }
}

impl App {
    /// The pin of `url` was pressed for the tab in front, `id`.
    pub(super) fn pin_here(&mut self, id: TabId, url: &str) {
        let Some(tab) = self.tabs.get(id) else { return };
        let from = tab.url.clone();
        let ready = !tab.loading && !tab.asleep && same_origin(&from, url) && self.ui.as_ref().is_some_and(|ui| ui.host.has(id));
        if !ready {
            return self.load(id, url);
        }
        self.pin_presses += 1;
        let number = self.pin_presses;
        self.pin_link = Some(PinLink { number, tab: id, url: url.to_string(), from, due: None });
        let script = format!("({PIN_LINK_SCRIPT})({})", serde_json::Value::from(url));
        let proxy = self.proxy.clone();
        let Some(ui) = &self.ui else { return };
        ui.host.look_in_page(
            id,
            &script,
            Box::new(move |said| {
                let _ = proxy.send_event(UserEvent::PinLink(id, number, said));
            }),
        );
    }

    /// The page said what came of the press.
    pub(super) fn pin_link_said(&mut self, id: TabId, number: u64, said: Option<String>) {
        let Some(link) = self.pin_link.take_if(|link| link.number == number && link.tab == id) else { return };
        let how = answer(said.as_deref());
        trace::note(&format!("pin-link\t{how}"));
        match how {
            // The page shows the pinned page itself, or should soon. (On
            // the pinned page already, it may stay where it is: a site's
            // own link to the page it is on often only takes it to the top.)
            "taken" if !same_page(&link.from, &link.url) => self.pin_link = Some(PinLink { due: Some(Instant::now() + PIN_LINK_GRACE), ..link }),
            // The engine goes there as for any link.
            "taken" | "followed" => {}
            _ => {
                if self.tabs.get(id).is_some() {
                    self.load(id, &link.url);
                }
            }
        }
    }

    /// By when a page that took a press must have moved, if one did.
    pub(super) fn pin_link_due(&self) -> Option<Instant> {
        self.pin_link.as_ref().and_then(|link| link.due)
    }

    /// A page took a press and had its time: still on the page it was on,
    /// it loads the pinned address after all.
    pub(super) fn pin_link_overdue(&mut self) {
        let Some(link) = self.pin_link.take() else { return };
        let Some(at) = self.ui.as_ref().and_then(|ui| ui.host.url(link.tab)) else { return };
        if !same_page(&at, &link.from) {
            trace::note("pin-link\tshown");
            return;
        }
        trace::note("pin-link\tlate");
        self.load(link.tab, &link.url);
    }

    /// A new page began in a tab: a press its page took is over.
    pub(super) fn pin_link_page_started(&mut self, id: TabId) {
        if self.pin_link.as_ref().is_some_and(|link| link.tab == id && link.due.is_some()) {
            self.pin_link = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_web_page_of_the_pins_own_origin_is_asked() {
        assert!(same_origin("https://www.youtube.com/watch?v=x", "https://www.youtube.com/"));
        assert!(same_origin("https://github.com/a/b/issues", "https://github.com/a/b"));
        assert!(!same_origin("https://m.youtube.com/", "https://www.youtube.com/"));
        assert!(!same_origin("http://www.youtube.com/", "https://www.youtube.com/"));
        assert!(!same_origin("http://127.0.0.1:8017/a", "http://127.0.0.1:8018/a"));
        assert!(!same_origin("skanpro://localhost/settings", "skanpro://localhost/history"));
        assert!(!same_origin("https://www.youtube.com/", "https://www.youtube.com/#top"));
        assert!(!same_origin("about:blank", "https://www.youtube.com/"));
    }

    #[test]
    fn a_page_is_the_same_whatever_follows_its_hash() {
        assert!(same_page("https://a.b/c?d=1#x", "https://a.b/c?d=1"));
        assert!(!same_page("https://a.b/c?d=1", "https://a.b/c?d=2"));
    }

    #[test]
    fn the_scripts_answer_is_read_strictly() {
        assert_eq!(answer(Some("\"taken\"")), "taken");
        assert_eq!(answer(Some("\"followed\"")), "followed");
        assert_eq!(answer(Some("\"none\"")), "none");
        assert_eq!(answer(Some("{}")), "none");
        assert_eq!(answer(Some("\"taken by a page\"")), "none");
        assert_eq!(answer(None), "none");
    }

    #[test]
    fn the_script_is_one_call_with_the_address_as_a_string() {
        let script = format!("({PIN_LINK_SCRIPT})({})", serde_json::Value::from("https://a.b/c'd\"e"));
        assert!(script.ends_with(")(\"https://a.b/c'd\\\"e\")"));
    }
}
