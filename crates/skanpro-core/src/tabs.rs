//! The tab strip: which tabs exist, in what order, and which one is active.
//! Pure bookkeeping; the app crate owns the webviews.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(pub u64);

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: TabId,
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// Requests Shield blocked on the current page.
    pub blocked: u32,
    pub audible: bool,
    /// The page was discarded to save memory; it reloads when activated.
    pub asleep: bool,
    /// The address and the name of the page the tab was on when the person
    /// sent it somewhere else, for as long as nothing has come of that (see
    /// `set_off`).
    left: Option<(String, String)>,
    /// The tab whose page asked for this one (see `TabStrip::open_from`).
    opener: Option<TabId>,
}

impl Tab {
    /// What to call this tab in the dock: its title, or its site while the
    /// title is still unknown.
    pub fn label(&self) -> String {
        if !self.title.trim().is_empty() {
            return self.title.clone();
        }
        let (site, _) = crate::omnibox::display_parts(&self.url);
        site
    }

    /// The person sent this tab to `url`. It says so at once: the new
    /// address, a name not known yet, nothing kept out yet. And it remembers
    /// the name of the page it is on, because not every journey ends on a
    /// new page (see `journey_ended`).
    pub fn set_off(&mut self, url: &str) {
        let name = std::mem::take(&mut self.title);
        // (Sent on again before anything came of it: the page is still the
        // one whose name was put by the first time.)
        if self.left.is_none() {
            self.left = Some((self.url.clone(), name));
        }
        self.url = url.to_string();
        self.loading = true;
        self.blocked = 0;
    }

    /// True from `set_off` until the engine says what came of it.
    pub fn is_on_its_way(&self) -> bool {
        self.left.is_some()
    }

    /// A new page began to load, at `url`: sent for or not (a link, a
    /// redirect, a page loading again).
    pub fn page_started(&mut self, url: String) {
        let left = self.left.take();
        if self.url != url {
            self.title.clear();
        }
        // Sent to the address it was on (the history panel's row of the
        // page in front, Enter in the address field): the page loads again
        // under the same name, which the engine does not say again, so the
        // name it had stays (it showed the address for good, D-170).
        if self.title.is_empty() {
            if let Some((_, name)) = left.filter(|(from, _)| *from == url) {
                self.title = name;
            }
        }
        self.url = url;
        self.loading = true;
        self.blocked = 0;
    }

    /// The engine is done, and the tab is at `url`. True when a page was
    /// loaded. False when none began since the tab was sent off: the address
    /// was a file to keep, or a place inside the page the tab was on, or the
    /// engine would not go there. Then the page is the one from before, and
    /// has its name back (what it kept out is for the caller to ask anew).
    pub fn journey_ended(&mut self, url: String) -> bool {
        self.url = url;
        self.loading = false;
        match self.left.take() {
            Some((_, name)) => {
                if self.title.is_empty() {
                    self.title = name;
                }
                false
            }
            None => true,
        }
    }
}

/// Where a new tab goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    End,
    /// Right after the active tab: links opened from a page stay beside it.
    AfterActive,
    Index(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedTab {
    pub url: String,
    pub title: String,
    pub index: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CloseOutcome {
    /// The tab that became active because the closed one was active.
    pub now_active: Option<TabId>,
    /// The last tab was closed.
    pub empty: bool,
}

const CLOSED_STACK: usize = 25;

#[derive(Default)]
pub struct TabStrip {
    tabs: Vec<Tab>,
    active: Option<TabId>,
    next_id: u64,
    closed: Vec<ClosedTab>,
}

impl TabStrip {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn tabs(&self) -> &[Tab] {
        &self.tabs
    }
    pub fn len(&self) -> usize {
        self.tabs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }
    pub fn active(&self) -> Option<TabId> {
        self.active
    }
    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
    pub fn active_index(&self) -> Option<usize> {
        self.active.and_then(|id| self.index_of(id))
    }
    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }
    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    pub fn active_tab(&self) -> Option<&Tab> {
        self.active.and_then(|id| self.get(id))
    }

    pub fn open(&mut self, url: &str, title: &str, at: Placement, activate: bool) -> TabId {
        self.next_id += 1;
        let id = TabId(self.next_id);
        let index = match at {
            Placement::End => self.tabs.len(),
            Placement::AfterActive => self.active_index().map_or(self.tabs.len(), |i| i + 1),
            Placement::Index(i) => i.min(self.tabs.len()),
        };
        let tab = Tab {
            id,
            url: url.to_string(),
            title: title.to_string(),
            loading: false,
            can_go_back: false,
            can_go_forward: false,
            blocked: 0,
            audible: false,
            asleep: false,
            left: None,
            opener: None,
        };
        self.tabs.insert(index, tab);
        if activate || self.active.is_none() {
            self.active = Some(id);
        }
        id
    }

    /// A tab for a window that the page in `opener` asked for. In front, it
    /// stands right beside that page. Behind (a link clicked with the
    /// middle button, or with Ctrl), it goes after the tabs that have come
    /// of that page already, so that links opened one after the other stand
    /// in the order they were clicked.
    pub fn open_from(&mut self, opener: TabId, url: &str, title: &str, behind: bool) -> TabId {
        let Some(at) = self.index_of(opener) else { return self.open(url, title, Placement::End, !behind) };
        let index = if behind { at + 1 + self.came_of(at) } else { at + 1 };
        let id = self.open(url, title, Placement::Index(index), !behind);
        if let Some(tab) = self.get_mut(id) {
            tab.opener = Some(opener);
        }
        id
    }

    /// How many of the tabs right after the one at `index` came of it:
    /// opened by its page, or by the page of one of those.
    fn came_of(&self, index: usize) -> usize {
        let mut family = vec![self.tabs[index].id];
        for tab in &self.tabs[index + 1..] {
            match tab.opener {
                Some(parent) if family.contains(&parent) => family.push(tab.id),
                _ => break,
            }
        }
        family.len() - 1
    }

    /// Close a tab. If it was active, its right neighbour takes over (the
    /// left one when there is none), which is what keeps the pointer over
    /// the next close target when closing several tabs in a row.
    pub fn close(&mut self, id: TabId) -> Option<CloseOutcome> {
        let index = self.index_of(id)?;
        let tab = self.tabs.remove(index);
        if !crate::omnibox::is_internal(&tab.url) {
            self.closed.push(ClosedTab { url: tab.url, title: tab.title, index });
            if self.closed.len() > CLOSED_STACK {
                self.closed.remove(0);
            }
        }
        let mut now_active = None;
        if self.active == Some(id) {
            self.active = self.tabs.get(index).or_else(|| self.tabs.last()).map(|t| t.id);
            now_active = self.active;
        }
        Some(CloseOutcome { now_active, empty: self.tabs.is_empty() })
    }

    pub fn activate(&mut self, id: TabId) -> bool {
        let known = self.index_of(id).is_some();
        if known {
            self.active = Some(id);
        }
        known
    }

    /// The tab after (or before) the active one, wrapping around.
    pub fn neighbour(&self, forward: bool) -> Option<TabId> {
        let n = self.tabs.len();
        let i = self.active_index()?;
        let j = if forward { (i + 1) % n } else { (i + n - 1) % n };
        Some(self.tabs[j].id)
    }

    /// Ctrl+1..8 pick a tab by position, Ctrl+9 picks the last one.
    pub fn nth(&self, digit: usize) -> Option<TabId> {
        let i = if digit >= 9 { self.tabs.len().checked_sub(1)? } else { digit.checked_sub(1)? };
        self.tabs.get(i).map(|t| t.id)
    }

    pub fn move_to(&mut self, id: TabId, index: usize) {
        if let Some(from) = self.index_of(id) {
            let tab = self.tabs.remove(from);
            self.tabs.insert(index.min(self.tabs.len()), tab);
        }
    }

    /// A tab of the last time that was not opened again at this start
    /// (D-140): it waits behind "Reopen closed tab" like a tab closed now.
    /// The tabs are named in their order in the dock, the one that was in
    /// front last, so that it is the first to come back.
    pub fn remember_closed(&mut self, url: &str, title: &str, index: usize) {
        if crate::omnibox::is_internal(url) {
            return;
        }
        self.closed.push(ClosedTab { url: url.to_string(), title: title.to_string(), index });
        if self.closed.len() > CLOSED_STACK {
            self.closed.remove(0);
        }
    }

    pub fn pop_closed(&mut self) -> Option<ClosedTab> {
        self.closed.pop()
    }

    /// Is there a closed tab to bring back?
    pub fn has_closed(&self) -> bool {
        !self.closed.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(n: usize) -> (TabStrip, Vec<TabId>) {
        let mut s = TabStrip::new();
        let ids = (0..n).map(|i| s.open(&format!("https://site{i}.vn/"), "", Placement::End, i == 0)).collect();
        (s, ids)
    }

    #[test]
    fn first_tab_becomes_active_even_when_not_asked() {
        let mut s = TabStrip::new();
        let id = s.open("https://a.vn/", "", Placement::End, false);
        assert_eq!(s.active(), Some(id));
    }

    #[test]
    fn links_open_beside_the_active_tab() {
        let (mut s, ids) = strip(3);
        s.activate(ids[0]);
        let new = s.open("https://new.vn/", "", Placement::AfterActive, false);
        assert_eq!(s.index_of(new), Some(1));
        assert_eq!(s.active(), Some(ids[0]), "background tab does not steal focus");
    }

    fn order(s: &TabStrip) -> Vec<TabId> {
        s.tabs().iter().map(|t| t.id).collect()
    }

    #[test]
    fn a_window_a_page_asks_for_opens_beside_it_in_front() {
        let (mut s, ids) = strip(3);
        s.activate(ids[1]);
        let new = s.open_from(ids[1], "https://new.vn/", "", false);
        assert_eq!(order(&s), [ids[0], ids[1], new, ids[2]]);
        assert_eq!(s.active(), Some(new));
    }

    #[test]
    fn a_tab_opened_behind_leaves_its_page_in_front() {
        let (mut s, ids) = strip(3);
        s.activate(ids[1]);
        let new = s.open_from(ids[1], "https://new.vn/", "", true);
        assert_eq!(order(&s), [ids[0], ids[1], new, ids[2]]);
        assert_eq!(s.active(), Some(ids[1]));
    }

    /// Search results opened one after the other with the middle button
    /// stand in the dock in the order they were clicked.
    #[test]
    fn tabs_opened_behind_keep_the_order_they_were_asked_for() {
        let (mut s, ids) = strip(2);
        let first = s.open_from(ids[0], "https://first.vn/", "", true);
        let second = s.open_from(ids[0], "https://second.vn/", "", true);
        let third = s.open_from(ids[0], "https://third.vn/", "", true);
        assert_eq!(order(&s), [ids[0], first, second, third, ids[1]]);
        assert_eq!(s.active(), Some(ids[0]));
        // One that opens in front stands next to its page, before them.
        let front = s.open_from(ids[0], "https://front.vn/", "", false);
        assert_eq!(order(&s), [ids[0], front, first, second, third, ids[1]]);
        assert_eq!(s.active(), Some(front));
    }

    #[test]
    fn what_a_tab_opened_behind_opens_itself_stays_with_it() {
        let (mut s, ids) = strip(2);
        let first = s.open_from(ids[0], "https://first.vn/", "", true);
        let second = s.open_from(ids[0], "https://second.vn/", "", true);
        s.activate(first);
        let grandchild = s.open_from(first, "https://grandchild.vn/", "", true);
        assert_eq!(order(&s), [ids[0], first, grandchild, second, ids[1]]);
        // Back on the first page: the next one goes behind all that came of it.
        s.activate(ids[0]);
        let last = s.open_from(ids[0], "https://last.vn/", "", true);
        assert_eq!(order(&s), [ids[0], first, grandchild, second, last, ids[1]]);
    }

    #[test]
    fn a_tab_from_elsewhere_ends_the_row_of_tabs_a_page_opened() {
        let (mut s, ids) = strip(3);
        let first = s.open_from(ids[0], "https://first.vn/", "", true);
        // The person drags another tab in between.
        s.move_to(ids[2], 2);
        assert_eq!(order(&s), [ids[0], first, ids[2], ids[1]]);
        let second = s.open_from(ids[0], "https://second.vn/", "", true);
        assert_eq!(order(&s), [ids[0], first, second, ids[2], ids[1]]);
        // A tab whose row has gone (closed) is no part of it any more.
        s.close(first);
        s.close(second);
        let third = s.open_from(ids[0], "https://third.vn/", "", true);
        assert_eq!(order(&s), [ids[0], third, ids[2], ids[1]]);
    }

    #[test]
    fn a_window_asked_for_by_a_tab_that_is_gone_opens_at_the_end() {
        let (mut s, ids) = strip(3);
        s.close(ids[1]);
        let new = s.open_from(ids[1], "https://new.vn/", "", true);
        assert_eq!(order(&s), [ids[0], ids[2], new]);
        assert_eq!(s.active(), Some(ids[0]));
    }

    #[test]
    fn closing_active_picks_right_then_left() {
        let (mut s, ids) = strip(3);
        s.activate(ids[1]);
        assert_eq!(s.close(ids[1]).unwrap().now_active, Some(ids[2]));
        assert_eq!(s.close(ids[2]).unwrap().now_active, Some(ids[0]));
        let last = s.close(ids[0]).unwrap();
        assert!(last.empty && last.now_active.is_none());
        assert!(s.close(ids[0]).is_none(), "closing twice is a no-op");
    }

    #[test]
    fn closing_inactive_keeps_active() {
        let (mut s, ids) = strip(3);
        let out = s.close(ids[2]).unwrap();
        assert_eq!(out.now_active, None);
        assert_eq!(s.active(), Some(ids[0]));
    }

    #[test]
    fn the_tabs_of_the_last_time_wait_behind_reopen() {
        let mut s = TabStrip::new();
        s.remember_closed("https://a.vn/", "A", 0);
        s.remember_closed("skanpro://localhost/settings", "", 1);
        s.remember_closed("https://b.vn/", "B", 2);
        assert_eq!(s.pop_closed().map(|c| (c.url, c.index)), Some(("https://b.vn/".to_string(), 2)));
        assert_eq!(s.pop_closed().map(|c| c.url), Some("https://a.vn/".to_string()));
        assert!(!s.has_closed());
        for n in 0..40 {
            s.remember_closed(&format!("https://{n}.vn/"), "", n);
        }
        assert_eq!(s.pop_closed().map(|c| c.url), Some("https://39.vn/".to_string()));
    }

    #[test]
    fn reopen_closed_in_reverse_order_and_skips_internal_pages() {
        let (mut s, ids) = strip(3);
        let internal = s.open("skanpro://localhost/settings", "", Placement::End, false);
        assert!(!s.has_closed());
        s.close(ids[1]);
        s.close(internal);
        s.close(ids[2]);
        assert!(s.has_closed());
        assert_eq!(s.pop_closed().unwrap().url, "https://site2.vn/");
        let c = s.pop_closed().unwrap();
        assert_eq!((c.url.as_str(), c.index), ("https://site1.vn/", 1));
        assert!(s.pop_closed().is_none());
        assert!(!s.has_closed());
        // One of the browser's own pages is not something to bring back.
        let internal = s.open("skanpro://localhost/settings", "", Placement::End, false);
        s.close(internal);
        assert!(!s.has_closed());
    }

    #[test]
    fn cycling_and_digits() {
        let (mut s, ids) = strip(3);
        assert_eq!(s.neighbour(false), Some(ids[2]));
        s.activate(ids[2]);
        assert_eq!(s.neighbour(true), Some(ids[0]));
        assert_eq!(s.nth(2), Some(ids[1]));
        assert_eq!(s.nth(9), Some(ids[2]));
        assert_eq!(s.nth(5), None);
        s.move_to(ids[0], 2);
        assert_eq!(s.index_of(ids[0]), Some(2));
    }

    #[test]
    fn label_falls_back_to_site() {
        let (s, ids) = strip(1);
        assert_eq!(s.get(ids[0]).unwrap().label(), "site0.vn");
    }

    /// A tab the person sends somewhere shows the new address at once, but
    /// not every journey ends on a new page: an address can be a file to
    /// keep, or a place inside the page the tab is on. Then the engine says
    /// "done" without a page having begun, and the tab is what it was.
    #[test]
    fn a_journey_that_ends_on_no_new_page_leaves_the_tab_as_it_was() {
        let mut s = TabStrip::new();
        let id = s.open("https://video.example/watch?v=1", "A video", Placement::End, true);
        let tab = s.get_mut(id).unwrap();
        tab.blocked = 23;
        tab.set_off("https://files.example/report.pdf");
        assert_eq!((tab.url.as_str(), tab.title.as_str(), tab.loading, tab.blocked), ("https://files.example/report.pdf", "", true, 0));
        assert_eq!(tab.label(), "files.example");
        assert!(tab.is_on_its_way());
        // The engine keeps the file and stays where it was.
        assert!(!tab.journey_ended("https://video.example/watch?v=1".into()));
        assert_eq!((tab.url.as_str(), tab.title.as_str(), tab.loading), ("https://video.example/watch?v=1", "A video", false));
        assert!(!tab.is_on_its_way());
    }

    #[test]
    fn a_journey_that_ends_on_a_new_page_takes_that_pages_name() {
        let mut s = TabStrip::new();
        let id = s.open("https://a.example/", "A", Placement::End, true);
        let tab = s.get_mut(id).unwrap();
        tab.set_off("https://b.example/");
        tab.page_started("https://b.example/".into());
        assert!(!tab.is_on_its_way());
        // (The page has not named itself yet when the engine is done.)
        assert!(tab.journey_ended("https://b.example/".into()));
        assert_eq!((tab.url.as_str(), tab.title.as_str(), tab.loading), ("https://b.example/", "", false));
        // A page that loads by itself (a link, a redirect) was never sent
        // for: it is a new page all the same.
        tab.title = "B".into();
        tab.blocked = 5;
        tab.page_started("https://c.example/".into());
        assert_eq!((tab.title.as_str(), tab.loading, tab.blocked), ("", true, 0));
        assert!(tab.journey_ended("https://c.example/".into()));
        // The same page loaded again keeps its name while it loads.
        tab.title = "C".into();
        tab.page_started("https://c.example/".into());
        assert_eq!(tab.title, "C");
        assert!(tab.journey_ended("https://c.example/".into()));
        // Sent to the address it is on, it keeps its name too: the engine
        // does not say a name again that has not changed.
        tab.set_off("https://c.example/");
        assert_eq!(tab.title, "");
        tab.page_started("https://c.example/".into());
        assert!(tab.journey_ended("https://c.example/".into()));
        assert_eq!(tab.title, "C");
        // Sent elsewhere, the name before is not the new page's.
        tab.set_off("https://d.example/");
        tab.page_started("https://d.example/".into());
        assert!(tab.journey_ended("https://d.example/".into()));
        assert_eq!(tab.title, "");
    }

    #[test]
    fn a_tab_that_stays_keeps_the_newest_name_of_its_page() {
        let mut s = TabStrip::new();
        let id = s.open("https://video.example/watch?v=1", "A video", Placement::End, true);
        let tab = s.get_mut(id).unwrap();
        // Sent somewhere twice before anything came of it ...
        tab.set_off("https://files.example/one.zip");
        tab.set_off("https://files.example/two.zip");
        assert!(!tab.journey_ended("https://video.example/watch?v=1".into()));
        assert_eq!(tab.title, "A video");
        // ... and a page that renamed itself while the tab was waiting.
        tab.set_off("https://files.example/three.zip");
        tab.title = "(1) A video".into();
        assert!(!tab.journey_ended("https://video.example/watch?v=1".into()));
        assert_eq!(tab.title, "(1) A video");
    }
}
