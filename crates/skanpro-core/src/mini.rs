//! The mini player: a video that goes on in a small window of its own,
//! above everything, while another tab is in front (DECISIONS.md D-063).
//!
//! The engine draws that window and plays the video in it; this decides
//! when the browser asks a page for it, and keeps track of whose video is
//! in it. There is one such window at a time: the engine has one.

use crate::tabs::TabId;

/// What the browser asks of the video in a tab's page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Into the window, because the person asked for it.
    Open,
    /// Into the window by itself: the person is leaving the tab while its
    /// video plays with sound.
    Auto,
    /// Back into the page.
    Close,
}

impl Ask {
    /// The word the page's script knows it by (`assets/mini.js`).
    pub fn word(self) -> &'static str {
        match self {
            Ask::Open => "open",
            Ask::Auto => "auto",
            Ask::Close => "close",
        }
    }
}

/// What the page's script answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// A video went into the window.
    Opened,
    /// The video came back into the page.
    Closed,
    /// A video of the page was in the window already.
    Already,
    /// No video that fits; or, asked to close, none in the window.
    NoVideo,
    /// The page forbids the window for that video.
    Forbidden,
    /// The engine has no such window.
    Unsupported,
    /// The engine said no (its reason), or the page could not be asked.
    Refused(String),
}

impl Answer {
    /// The script's word for it (for the trace).
    pub fn word(&self) -> String {
        match self {
            Answer::Opened => "opened".into(),
            Answer::Closed => "closed".into(),
            Answer::Already => "already".into(),
            Answer::NoVideo => "none".into(),
            Answer::Forbidden => "forbidden".into(),
            Answer::Unsupported => "unsupported".into(),
            Answer::Refused(why) => format!("refused: {why}"),
        }
    }

    /// From the script's word. Anything else is a refusal, with what was
    /// said (cut short: a page can make the answer say anything).
    pub fn from_word(word: &str) -> Answer {
        match word {
            "opened" => Answer::Opened,
            "closed" => Answer::Closed,
            "already" => Answer::Already,
            "none" => Answer::NoVideo,
            "forbidden" => Answer::Forbidden,
            "unsupported" => Answer::Unsupported,
            _ => {
                let why = word.strip_prefix("refused: ").unwrap_or(word);
                Answer::Refused(why.chars().take(100).collect())
            }
        }
    }
}

/// The video in the window: whose tab it belongs to, and whether it went
/// there by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mini {
    pub tab: TabId,
    pub by_itself: bool,
}

#[derive(Debug, Default)]
pub struct MiniPlayer {
    now: Option<Mini>,
}

impl MiniPlayer {
    /// The video in the window, if there is one.
    pub fn now(&self) -> Option<Mini> {
        self.now
    }

    /// The video of `tab` is in the window.
    pub fn holds(&self, tab: TabId) -> bool {
        self.now.is_some_and(|mini| mini.tab == tab)
    }

    /// What the person's own ask (Alt+P, the menu) means with `front` in
    /// front: its video into the window, or back.
    pub fn toggle(&self, front: TabId) -> Ask {
        if self.holds(front) {
            Ask::Close
        } else {
            Ask::Open
        }
    }

    /// The tab in front changes from `from` to `to`. `auto`: the person's
    /// setting for videos that go into the window by themselves. `sounds`:
    /// the engine's word on whether a tab's page plays sound. What to ask
    /// of which tab, in that order.
    pub fn switched(&self, from: Option<TabId>, to: TabId, auto: bool, sounds: impl Fn(TabId) -> bool) -> Vec<(TabId, Ask)> {
        let mut asks = Vec::new();
        // Back to a tab whose video went up by itself: it comes back down.
        let coming_back = self.now.is_some_and(|mini| mini.tab == to && mini.by_itself);
        if coming_back {
            asks.push((to, Ask::Close));
        }
        let Some(from) = from.filter(|from| *from != to) else { return asks };
        if !auto || !sounds(from) {
            return asks;
        }
        let free = match self.now {
            None => true,
            // Up there already.
            Some(mini) if mini.tab == from => false,
            // The person's own choice stays.
            Some(Mini { by_itself: false, .. }) => false,
            // Given up just now, or gone quiet.
            Some(mini) => mini.tab == to || !sounds(mini.tab),
        };
        if free {
            asks.push((from, Ask::Auto));
        }
        asks
    }

    /// The page of `tab` answered `ask`. `front`: the tab in front now.
    /// What to ask of that tab next, if anything.
    pub fn answered(&mut self, tab: TabId, ask: Ask, answer: &Answer, front: Option<TabId>) -> Option<Ask> {
        match answer {
            Answer::Opened => {
                let by_itself = ask == Ask::Auto;
                self.now = Some(Mini { tab, by_itself });
                // Its tab came back to the front while it went up.
                if by_itself && front == Some(tab) {
                    return Some(Ask::Close);
                }
            }
            Answer::Already => {
                if !self.holds(tab) {
                    self.now = Some(Mini { tab, by_itself: false });
                }
            }
            Answer::Closed => self.gone(tab),
            // Nothing of the page's in the window.
            _ if ask == Ask::Close => self.gone(tab),
            _ => {}
        }
        None
    }

    /// The page of `tab` says its video went into the window (`inside`)
    /// or left it, by some other way than the browser's asking.
    pub fn told(&mut self, tab: TabId, inside: bool, front: Option<TabId>) {
        if !inside {
            self.gone(tab);
        } else if front == Some(tab) && !self.holds(tab) {
            // A page opens the window only after a click in it.
            self.now = Some(Mini { tab, by_itself: false });
        }
    }

    /// The tab closed, or its page gave way to another: the engine took
    /// the window away with it.
    pub fn gone(&mut self, tab: TabId) {
        if self.holds(tab) {
            self.now = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: TabId = TabId(1);
    const B: TabId = TabId(2);
    const C: TabId = TabId(3);

    fn with(now: Option<Mini>) -> MiniPlayer {
        MiniPlayer { now }
    }
    fn by_hand(tab: TabId) -> Option<Mini> {
        Some(Mini { tab, by_itself: false })
    }
    fn by_itself(tab: TabId) -> Option<Mini> {
        Some(Mini { tab, by_itself: true })
    }

    #[test]
    fn leaving_a_tab_whose_video_sounds_floats_the_video() {
        let mini = MiniPlayer::default();
        assert_eq!(mini.switched(Some(A), B, true, |tab| tab == A), [(A, Ask::Auto)]);
    }

    #[test]
    fn a_quiet_tab_floats_nothing_and_neither_does_the_switch_when_off() {
        let mini = MiniPlayer::default();
        assert_eq!(mini.switched(Some(A), B, true, |_| false), []);
        assert_eq!(mini.switched(Some(A), B, false, |_| true), []);
        // The first tab shown, and the same tab again, leave nothing.
        assert_eq!(mini.switched(None, A, true, |_| true), []);
        assert_eq!(mini.switched(Some(A), A, true, |_| true), []);
    }

    #[test]
    fn coming_back_brings_back_what_floated_by_itself() {
        let mini = with(by_itself(A));
        assert_eq!(mini.switched(Some(B), A, true, |_| false), [(A, Ask::Close)]);
        // And when the tab left sounds, its video takes the window that is
        // being given up.
        assert_eq!(mini.switched(Some(B), A, true, |_| true), [(A, Ask::Close), (B, Ask::Auto)]);
        // With the switch off, what floated by itself still comes back.
        assert_eq!(mini.switched(Some(B), A, false, |_| true), [(A, Ask::Close)]);
    }

    #[test]
    fn what_the_person_floated_stays_where_they_put_it() {
        let mini = with(by_hand(A));
        // Back to its tab: it stays in the window, and the tab left keeps
        // its video.
        assert_eq!(mini.switched(Some(B), A, true, |_| true), []);
        // Away from its tab: it is up there already.
        assert_eq!(mini.switched(Some(A), B, true, |_| true), []);
        // Away from another tab that sounds: the person's window stays.
        assert_eq!(mini.switched(Some(B), C, true, |_| true), []);
    }

    #[test]
    fn a_video_that_floated_by_itself_gives_way_only_once_it_is_quiet() {
        let mini = with(by_itself(C));
        assert_eq!(mini.switched(Some(A), B, true, |_| true), []);
        assert_eq!(mini.switched(Some(A), B, true, |tab| tab == A), [(A, Ask::Auto)]);
    }

    #[test]
    fn alt_p_floats_the_video_in_front_or_brings_it_back() {
        assert_eq!(MiniPlayer::default().toggle(A), Ask::Open);
        assert_eq!(with(by_hand(A)).toggle(A), Ask::Close);
        assert_eq!(with(by_itself(A)).toggle(A), Ask::Close);
        // Another tab's video in the window: the one in front takes it.
        assert_eq!(with(by_hand(B)).toggle(A), Ask::Open);
    }

    #[test]
    fn answers_say_whose_video_is_in_the_window() {
        let mut mini = MiniPlayer::default();
        assert_eq!(mini.answered(A, Ask::Open, &Answer::Opened, Some(A)), None);
        assert_eq!(mini.now(), by_hand(A));
        assert_eq!(mini.answered(B, Ask::Auto, &Answer::Opened, Some(C)), None);
        assert_eq!(mini.now(), by_itself(B));
        // A tab that was not in the window has nothing to say about it.
        mini.answered(A, Ask::Close, &Answer::Closed, Some(A));
        assert_eq!(mini.now(), by_itself(B));
        mini.answered(B, Ask::Close, &Answer::Closed, Some(B));
        assert_eq!(mini.now(), None);
    }

    #[test]
    fn nothing_in_the_window_to_close_means_it_is_empty() {
        let mut mini = with(by_itself(A));
        mini.answered(A, Ask::Close, &Answer::NoVideo, Some(A));
        assert_eq!(mini.now(), None);
    }

    #[test]
    fn a_refusal_changes_nothing() {
        let mut mini = with(by_hand(A));
        for answer in [Answer::NoVideo, Answer::Forbidden, Answer::Unsupported, Answer::Refused("NotAllowedError".into())] {
            mini.answered(B, Ask::Open, &answer, Some(B));
            mini.answered(C, Ask::Auto, &answer, Some(A));
            assert_eq!(mini.now(), by_hand(A), "{answer:?}");
        }
    }

    #[test]
    fn a_page_whose_video_is_up_already_keeps_how_it_got_there() {
        let mut mini = with(by_itself(A));
        mini.answered(A, Ask::Open, &Answer::Already, Some(A));
        assert_eq!(mini.now(), by_itself(A));
        // Not known until now (the page's own button put it there).
        let mut mini = MiniPlayer::default();
        mini.answered(A, Ask::Open, &Answer::Already, Some(A));
        assert_eq!(mini.now(), by_hand(A));
    }

    #[test]
    fn a_video_that_floated_while_its_tab_came_back_comes_back_at_once() {
        let mut mini = MiniPlayer::default();
        assert_eq!(mini.answered(A, Ask::Auto, &Answer::Opened, Some(A)), Some(Ask::Close));
        let mut mini = MiniPlayer::default();
        assert_eq!(mini.answered(A, Ask::Auto, &Answer::Opened, Some(B)), None);
        // By hand it was meant to be in front.
        let mut mini = MiniPlayer::default();
        assert_eq!(mini.answered(A, Ask::Open, &Answer::Opened, Some(A)), None);
    }

    #[test]
    fn a_page_speaks_for_its_own_tab_only() {
        // Its video left the window (its close button, the page itself).
        let mut mini = with(by_itself(A));
        mini.told(B, false, Some(B));
        assert_eq!(mini.now(), by_itself(A));
        mini.told(A, false, Some(B));
        assert_eq!(mini.now(), None);
        // Its video went into the window by the page's own button: only
        // the tab in front can have been clicked.
        mini.told(A, true, Some(A));
        assert_eq!(mini.now(), by_hand(A));
        let mut mini = MiniPlayer::default();
        mini.told(A, true, Some(B));
        assert_eq!(mini.now(), None);
        // What the browser itself put there stays as it went.
        let mut mini = with(by_itself(A));
        mini.told(A, true, Some(A));
        assert_eq!(mini.now(), by_itself(A));
    }

    #[test]
    fn a_tab_that_closes_or_loads_another_page_takes_its_window_along() {
        let mut mini = with(by_hand(A));
        mini.gone(B);
        assert_eq!(mini.now(), by_hand(A));
        assert!(mini.holds(A) && !mini.holds(B));
        mini.gone(A);
        assert_eq!(mini.now(), None);
    }

    #[test]
    fn the_words_between_the_browser_and_the_page() {
        assert_eq!([Ask::Open.word(), Ask::Auto.word(), Ask::Close.word()], ["open", "auto", "close"]);
        assert_eq!(Answer::from_word("opened"), Answer::Opened);
        assert_eq!(Answer::from_word("closed"), Answer::Closed);
        assert_eq!(Answer::from_word("already"), Answer::Already);
        assert_eq!(Answer::from_word("none"), Answer::NoVideo);
        assert_eq!(Answer::from_word("forbidden"), Answer::Forbidden);
        assert_eq!(Answer::from_word("unsupported"), Answer::Unsupported);
        assert_eq!(Answer::from_word("refused: NotAllowedError"), Answer::Refused("NotAllowedError".into()));
        assert_eq!(Answer::from_word("whatever a page says"), Answer::Refused("whatever a page says".into()));
        assert_eq!(Answer::from_word(&"x".repeat(500)), Answer::Refused("x".repeat(100)));
    }

    #[test]
    fn an_answer_reads_back_as_the_word_it_came_as() {
        for word in ["opened", "closed", "already", "none", "forbidden", "unsupported", "refused: NotAllowedError"] {
            assert_eq!(Answer::from_word(word).word(), word);
        }
    }
}
