//! A page the engine kept whole in its back/forward cache (WebKit's, on
//! Linux and macOS; WebView2's stays off, D-097) comes back without asking
//! its site for anything and without its scripts running again, so what
//! the app learnt of it while it loaded (what Shield kept out of it, the
//! video it plays) would be gone for good: the top bar's count fell to
//! nothing on Back. So what a tab knew of the last few pages it left is
//! set aside, and given back when page.js says the page in front came back
//! whole (D-096).

use super::*;

/// Pages set aside a tab: the engine keeps a few a tab, and a page it
/// could not keep loads again and leaves its own behind.
const LEFT_A_TAB: usize = 4;

/// What was known of one page when the tab left it.
struct Left<T> {
    url: String,
    blocked: u32,
    more: Option<T>,
}

/// The last pages a tab left, oldest first.
pub(super) struct LeftPages<T> {
    pages: Vec<Left<T>>,
}

impl<T> Default for LeftPages<T> {
    fn default() -> Self {
        Self { pages: Vec::new() }
    }
}

/// The same page, whatever comes after a '#' (a page left at one of its
/// own places comes back there).
fn same_page(a: &str, b: &str) -> bool {
    a.split('#').next() == b.split('#').next()
}

impl<T> LeftPages<T> {
    /// The tab left the page at `url`, which `blocked` requests were kept
    /// out of.
    pub(super) fn keep(&mut self, url: String, blocked: u32, more: Option<T>) {
        if self.pages.len() >= LEFT_A_TAB {
            self.pages.remove(0);
        }
        self.pages.push(Left { url, blocked, more });
    }

    /// The page at `url` came back: what was known of it when the tab last
    /// left it, given back once.
    pub(super) fn take(&mut self, url: &str) -> Option<(u32, Option<T>)> {
        let at = self.pages.iter().rposition(|page| same_page(&page.url, url))?;
        let page = self.pages.remove(at);
        Some((page.blocked, page.more))
    }
}

impl App {
    /// A new page began in the tab `id`: what was known of the one it left
    /// is set aside. Before anything forgets the page left.
    pub(super) fn page_left(&mut self, id: TabId) {
        self.pages_kept.remove(&id);
        let Some((url, blocked)) = self.ui.as_ref().and_then(|ui| ui.host.shield(id)).and_then(|view| view.left()) else { return };
        if !is_web(&url) {
            return;
        }
        let video = self.video_page_left(id);
        self.left_pages.entry(id).or_default().keep(url, blocked, video);
    }

    /// The page in the tab `id` came back whole (page.js, `pageshow` with
    /// `persisted`; `n` counts its returns, `again` is the word said a
    /// second later). Only a page of the address the tab is on, only once
    /// a page start, and only what was known of a page at that address in
    /// this tab: a page that says so without cause gets back what was known
    /// of itself, once.
    pub(super) fn page_kept(&mut self, id: TabId, source: &str, n: u64, again: bool) {
        let Some(url) = self.tabs.get(id).map(|tab| tab.url.clone()) else { return };
        let index = self.tabs.index_of(id).map_or(-1, |i| i as i64);
        let heard = |what: &str| {
            if trace::on() {
                trace::note(&format!("kept-heard\t{index}\t{n}\t{}\t{what}", if again { "again" } else { "first" }));
            }
        };
        if !is_web(&url) || !same_page(source, &url) {
            return heard("elsewhere");
        }
        if self.pages_kept.contains(&id) {
            return heard("taken");
        }
        let Some((blocked, video)) = self.left_pages.get_mut(&id).and_then(|pages| pages.take(&url)) else { return heard("nothing") };
        heard("given");
        self.pages_kept.insert(id);
        let count = self.ui.as_ref().and_then(|ui| ui.host.shield(id)).map(|view| view.kept(blocked));
        if let (Some(tab), Some(count)) = (self.tabs.get_mut(id), count) {
            tab.blocked = count;
        }
        if let Some(video) = video {
            self.video_page_back(id, video);
        }
        if trace::on() {
            trace::note(&format!("page-kept\t{index}\t{}", count.unwrap_or(blocked)));
        }
        self.sync();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_left_is_given_back_once_with_what_was_known_of_it() {
        let mut pages = LeftPages::<&str>::default();
        pages.keep("https://a.example/".into(), 5, Some("video"));
        pages.keep("https://b.example/x".into(), 3, None);
        assert_eq!(pages.take("https://a.example/"), Some((5, Some("video"))));
        assert_eq!(pages.take("https://a.example/"), None);
        // Came back at one of its own places, it is the same page.
        assert_eq!(pages.take("https://b.example/x#part"), Some((3, None)));
        assert_eq!(pages.take("https://c.example/"), None);
    }

    #[test]
    fn the_last_time_a_page_was_left_counts() {
        let mut pages = LeftPages::<()>::default();
        pages.keep("https://a.example/".into(), 5, None);
        pages.keep("https://b.example/".into(), 1, None);
        pages.keep("https://a.example/".into(), 7, None);
        assert_eq!(pages.take("https://a.example/"), Some((7, None)));
        assert_eq!(pages.take("https://a.example/"), Some((5, None)));
    }

    #[test]
    fn a_tab_sets_aside_a_few_pages_at_most() {
        let mut pages = LeftPages::<()>::default();
        for n in 0..10u32 {
            pages.keep(format!("https://a.example/{n}"), n, None);
        }
        assert_eq!(pages.pages.len(), LEFT_A_TAB);
        assert_eq!(pages.take("https://a.example/5"), None);
        assert_eq!(pages.take("https://a.example/9"), Some((9, None)));
    }

    #[test]
    fn places_inside_a_page_are_the_same_page_but_queries_are_not() {
        assert!(same_page("https://a.example/p?q=1#x", "https://a.example/p?q=1"));
        assert!(!same_page("https://a.example/p?q=1", "https://a.example/p?q=2"));
    }
}
