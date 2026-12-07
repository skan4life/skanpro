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
        };
        self.tabs.insert(index, tab);
        if activate || self.active.is_none() {
            self.active = Some(id);
        }
        id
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

    pub fn pop_closed(&mut self) -> Option<ClosedTab> {
        self.closed.pop()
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
    fn reopen_closed_in_reverse_order_and_skips_internal_pages() {
        let (mut s, ids) = strip(3);
        let internal = s.open("skanpro://localhost/settings", "", Placement::End, false);
        s.close(ids[1]);
        s.close(internal);
        s.close(ids[2]);
        assert_eq!(s.pop_closed().unwrap().url, "https://site2.vn/");
        let c = s.pop_closed().unwrap();
        assert_eq!((c.url.as_str(), c.index), ("https://site1.vn/", 1));
        assert!(s.pop_closed().is_none());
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
}
