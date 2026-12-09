//! When tabs out of sight nap and when they sleep (D-086).
//!
//! A tab that naps keeps its page: the engine freezes it, so it runs no
//! script and uses no processor, and it wakes as it was, without loading
//! again. A tab that sleeps gives its page back: the engine's process for
//! it ends, and the page loads again when the tab is shown. Naps come a few
//! seconds out of sight to pages that keep the processor busy, sleep after
//! the time the settings say.
//!
//! Napping pages are woken ahead of being wanted (the pointer comes onto
//! the tab's tile, Ctrl goes down for a change of tabs), so that a switch
//! finds them awake.
//!
//! The app tells this what happens to its tabs and asks what is due. There
//! is no clock here: every call that needs the time is given `now`.

use crate::TabId;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// A tab out of sight this long naps. Short, because the page is woken
/// before it is wanted; a tab one flicks back to within the time never
/// naps.
pub const FREEZE_AFTER: Duration = Duration::from_secs(5);
/// A tab that made sound this recently, or had its video in the mini
/// player, does not nap: music between two songs, a video paused for a
/// moment, which the media keys may start again.
pub const USED_LATELY: Duration = Duration::from_secs(5 * 60);
/// A napping tab woken ahead of a click or a key that did not come naps
/// again after this long, so that a hand that hovers or holds Ctrl a lot
/// does not wake and freeze the same page over and over.
pub const WOKEN_STAYS: Duration = Duration::from_secs(30);
/// While a tab out of sight is in use, it is looked at this often, to know
/// when it was last in use.
pub const IN_USE_LOOK: Duration = Duration::from_secs(60);
/// A page the engine would not freeze (a lock held, its database being
/// written) is asked again after this long.
pub const NAP_AGAIN: Duration = Duration::from_secs(60);
/// A page out of sight naps only while it keeps the processor busy: at
/// least this share of one processor (Chrome's rule for freezing, D-077).
/// A quiet page costs next to nothing out of sight (the engine wakes it at
/// most once a second and asks it for little memory, D-066), freezing it
/// saved nothing measurable (RESEARCH 11.1, 13), and it may be waiting to
/// ring or to show what comes.
pub const BUSY_SHARE: f64 = 0.02;
/// A page found quiet is looked at again about this long after: it may
/// get busy. All quiet pages on one beat of this length, so that one look
/// at the engine's processes serves them all.
pub const QUIET_LOOK: Duration = Duration::from_secs(30);
/// A page that could not be judged yet (no look at its processes since it
/// went out of sight) is looked at again this long after.
pub const LOOK_SOON: Duration = Duration::from_secs(2);
/// A page out of sight, or loaded out of sight, this long whose title
/// changes is showing the person something in the dock: a countdown, a
/// count of new messages. Before that, a new title is the page settling.
pub const TITLE_SETTLES: Duration = Duration::from_secs(3);

/// A tab with a page, as the app sees it now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub id: TabId,
    /// Making sound, or showing its video in the mini player.
    pub in_use: bool,
    /// Its page is still loading.
    pub loading: bool,
    /// One of the browser's own pages, which the browser keeps telling
    /// things (the downloads' progress, the task manager's numbers): it
    /// costs little and does not nap.
    pub ours: bool,
}

/// What is due now: pages that may nap, pages to give back. A tab is in
/// one list at most.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Due {
    /// The app naps those that keep the processor busy (`BUSY_SHARE`) and
    /// says of the others `quiet` or `not_judged`.
    pub nap: Vec<TabId>,
    pub sleep: Vec<TabId>,
}

/// How a tab was when it came to the front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    /// Its page had not napped.
    Awake,
    /// Its page was frozen: the engine wakes it as it is shown.
    Frozen,
    /// Its page had napped and was woken ahead.
    Woken,
}

impl Back {
    pub fn name(self) -> &'static str {
        match self {
            Self::Awake => "awake",
            Self::Frozen => "frozen",
            Self::Woken => "woken",
        }
    }
}

#[derive(Debug)]
pub struct Naps {
    /// See `FREEZE_AFTER` (tests change it).
    freeze_after: Duration,
    /// Since when each tab with a page has been out of sight.
    hidden_since: HashMap<TabId, Instant>,
    /// Tabs whose page the engine was asked to freeze this time out of
    /// sight: true once it has, false while it is asked.
    frozen: HashMap<TabId, bool>,
    /// When each tab was last seen in use (`USED_LATELY`).
    used: HashMap<TabId, Instant>,
    /// Tabs whose page keeps a line open to its site or may notify.
    live: HashSet<TabId>,
    /// Napping tabs woken ahead, not shown since, and when.
    woken: HashMap<TabId, Instant>,
    /// Tabs whose page the engine would not freeze, and when it said so.
    refused: HashMap<TabId, Instant>,
    /// Tabs whose page was looked at and not napped (quiet, or not to be
    /// judged yet), and when to look again.
    look_again: HashMap<TabId, Instant>,
    /// Where the quiet pages' beat (`QUIET_LOOK`) began: the first time a
    /// page was found quiet.
    beat: Option<Instant>,
}

impl Naps {
    pub fn new(freeze_after: Duration) -> Self {
        Self {
            freeze_after,
            hidden_since: HashMap::new(),
            frozen: HashMap::new(),
            used: HashMap::new(),
            live: HashSet::new(),
            woken: HashMap::new(),
            refused: HashMap::new(),
            look_again: HashMap::new(),
            beat: None,
        }
    }

    /// Bring the record in line with the tabs that have a page now and the
    /// one in front: a tab newly out of sight starts its time, one in use
    /// is noted as used now, and what is known of tabs without a page or in
    /// front is forgotten. True when a tab went out of sight: how busy it
    /// keeps the processor counts from now.
    pub fn look(&mut self, pages: &[Page], active: Option<TabId>, now: Instant) -> bool {
        let has_page = |id: &TabId| pages.iter().any(|p| p.id == *id);
        self.hidden_since.retain(|id, _| has_page(id) && Some(*id) != active);
        let mut went = false;
        for page in pages.iter().filter(|p| Some(p.id) != active) {
            if let Entry::Vacant(entry) = self.hidden_since.entry(page.id) {
                entry.insert(now);
                went = true;
            }
            if page.in_use {
                self.used.insert(page.id, now);
            }
        }
        let hidden = &self.hidden_since;
        self.frozen.retain(|id, _| hidden.contains_key(id));
        self.woken.retain(|id, _| hidden.contains_key(id));
        self.refused.retain(|id, _| hidden.contains_key(id));
        self.look_again.retain(|id, _| hidden.contains_key(id));
        self.used.retain(|id, _| has_page(id));
        self.live.retain(|id| has_page(id));
        went
    }

    /// Since when this tab has been out of sight (or loaded out of sight).
    pub fn out_of_sight_since(&self, id: TabId) -> Option<Instant> {
        self.hidden_since.get(&id).copied()
    }

    /// What is due at `now`. `limit`: the time out of sight before a tab
    /// sleeps; `None` when tab sleep is off, and then nothing is ever due.
    pub fn due(&self, pages: &[Page], now: Instant, limit: Option<Duration>) -> Due {
        let Some(limit) = limit else { return Due::default() };
        let mut due = Due::default();
        for page in pages {
            if self.sleep_at(page, limit).is_some_and(|at| now >= at) {
                due.sleep.push(page.id);
            } else if self.nap_at(page).is_some_and(|at| now >= at) {
                due.nap.push(page.id);
            }
        }
        due
    }

    /// When something falls due next, after `now`: a nap, a sleep, a look
    /// at a tab in use. None while nothing will without news from the pages
    /// (sound, a load ending, a tab shown or woken): nothing need wake the
    /// browser while no tab is out of sight.
    pub fn next(&self, pages: &[Page], now: Instant, limit: Option<Duration>) -> Option<Instant> {
        let limit = limit?;
        pages
            .iter()
            .filter(|p| self.hidden_since.contains_key(&p.id))
            .flat_map(|p| [self.nap_at(p), self.sleep_at(p, limit), p.in_use.then_some(now + IN_USE_LOOK)])
            .flatten()
            .filter(|at| *at > now)
            .min()
    }

    /// When this tab may nap, if it may at all: `freeze_after` out of
    /// sight, `USED_LATELY` after it was last in use, `WOKEN_STAYS` after
    /// it was woken ahead, `NAP_AGAIN` after the engine would not, when it
    /// is to be looked at again. Never for the browser's own pages; not
    /// while it loads, is in use or keeps a line open, nor once it is asked
    /// this time out of sight.
    fn nap_at(&self, page: &Page) -> Option<Instant> {
        let since = *self.hidden_since.get(&page.id)?;
        if page.ours || page.loading || page.in_use || self.live.contains(&page.id) || self.frozen.contains_key(&page.id) {
            return None;
        }
        let mut at = since + self.freeze_after;
        for (time, wait) in [(self.used.get(&page.id), USED_LATELY), (self.woken.get(&page.id), WOKEN_STAYS), (self.refused.get(&page.id), NAP_AGAIN)] {
            if let Some(time) = time {
                at = at.max(*time + wait);
            }
        }
        if let Some(again) = self.look_again.get(&page.id) {
            at = at.max(*again);
        }
        Some(at)
    }

    /// When this tab sleeps, if it may: `limit` after it went out of sight
    /// or was last in use, whichever is later. Never while in use.
    fn sleep_at(&self, page: &Page, limit: Duration) -> Option<Instant> {
        let since = *self.hidden_since.get(&page.id)?;
        if page.in_use {
            return None;
        }
        let rested = self.used.get(&page.id).map_or(since, |used| since.max(*used));
        Some(rested + limit)
    }

    /// The engine was asked to freeze this tab's page.
    pub fn asked(&mut self, id: TabId) {
        self.frozen.insert(id, false);
        self.woken.remove(&id);
        self.look_again.remove(&id);
    }

    /// The page was looked at when it could nap and found quiet: it stays
    /// awake, and is looked at again on the quiet pages' beat, at the first
    /// beat at least half a `QUIET_LOOK` from now.
    pub fn quiet(&mut self, id: TabId, now: Instant) {
        let beat = *self.beat.get_or_insert(now);
        let step = QUIET_LOOK.as_nanos();
        let beats = (now + QUIET_LOOK / 2).saturating_duration_since(beat).as_nanos().div_ceil(step);
        let again = beat + Duration::from_nanos(u64::try_from(beats * step).unwrap_or(u64::MAX));
        self.look_again.insert(id, again);
    }

    /// The page could not be judged yet: looked at again `LOOK_SOON` later.
    pub fn not_judged(&mut self, id: TabId, now: Instant) {
        self.look_again.insert(id, now + LOOK_SOON);
    }

    /// The engine's answer: it froze the page, or would not. True when the
    /// page froze although the tab came back meanwhile: it must be woken.
    pub fn answered(&mut self, id: TabId, frozen: bool, now: Instant) -> bool {
        match self.frozen.get(&id) {
            Some(_) if frozen => {
                self.frozen.insert(id, true);
                false
            }
            Some(_) => {
                self.frozen.remove(&id);
                self.refused.insert(id, now);
                false
            }
            None => frozen && !self.hidden_since.contains_key(&id),
        }
    }

    /// The tab gave its page back.
    pub fn slept(&mut self, id: TabId) {
        self.hidden_since.remove(&id);
        self.frozen.remove(&id);
        self.woken.remove(&id);
        self.refused.remove(&id);
        self.look_again.remove(&id);
        self.used.remove(&id);
        self.live.remove(&id);
    }

    /// The tab came to the front: how it was. Its time out of sight starts
    /// anew next time.
    pub fn shown(&mut self, id: TabId) -> Back {
        let back = if self.frozen.remove(&id) == Some(true) {
            Back::Frozen
        } else if self.woken.remove(&id).is_some() {
            Back::Woken
        } else {
            Back::Awake
        };
        self.hidden_since.remove(&id);
        self.refused.remove(&id);
        self.look_again.remove(&id);
        back
    }

    /// Wake this tab's page ahead of its being shown? True when it is
    /// frozen: the app then resumes it, and it naps again `WOKEN_STAYS`
    /// later unless shown.
    pub fn wake(&mut self, id: TabId, now: Instant) -> bool {
        if self.frozen.get(&id) != Some(&true) {
            return false;
        }
        self.frozen.remove(&id);
        self.woken.insert(id, now);
        true
    }

    /// The tab made sound, or stopped.
    pub fn used(&mut self, id: TabId, now: Instant) {
        self.used.insert(id, now);
    }

    /// The tab's page keeps a line open to its site, or may notify: no nap
    /// until it loads another page. True when that is news.
    pub fn keep_awake(&mut self, id: TabId) -> bool {
        self.live.insert(id)
    }

    /// The page of this tab, out of sight, changed its title. True when
    /// that shows the person something (`TITLE_SETTLES`): a timer counting
    /// down in a tab must go on counting, so the app keeps it awake.
    pub fn shows_in_title(&self, id: TabId, now: Instant) -> bool {
        self.hidden_since.get(&id).is_some_and(|since| now.saturating_duration_since(*since) >= TITLE_SETTLES)
    }

    /// The tab sets off for another page: whether that one keeps a line
    /// open is its own say.
    pub fn new_page(&mut self, id: TabId) {
        self.live.remove(&id);
    }

    /// The tab's page finished loading. One out of sight counts its time
    /// out of sight from now: the person has not seen it yet.
    pub fn loaded(&mut self, id: TabId, now: Instant) {
        if let Some(since) = self.hidden_since.get_mut(&id) {
            *since = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: TabId = TabId(1);
    const B: TabId = TabId(2);
    const C: TabId = TabId(3);
    const D: TabId = TabId(4);
    const LIMIT: Option<Duration> = Some(Duration::from_secs(30 * 60));

    fn page(id: TabId) -> Page {
        Page { id, in_use: false, loading: false, ours: false }
    }

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    /// A in front, B and C out of sight since `t0`.
    fn start() -> (Naps, Vec<Page>, Instant) {
        let mut naps = Naps::new(FREEZE_AFTER);
        let pages = vec![page(A), page(B), page(C)];
        let t0 = Instant::now();
        naps.look(&pages, Some(A), t0);
        (naps, pages, t0)
    }

    #[test]
    fn a_tab_out_of_sight_naps_after_a_few_seconds_and_the_one_in_front_never() {
        let (naps, pages, t0) = start();
        assert_eq!(naps.due(&pages, t0 + secs(4), LIMIT), Due::default());
        assert_eq!(naps.next(&pages, t0, LIMIT), Some(t0 + FREEZE_AFTER));
        let due = naps.due(&pages, t0 + FREEZE_AFTER, LIMIT);
        assert_eq!(due.nap.len(), 2);
        assert!(!due.nap.contains(&A));
        assert!(due.sleep.is_empty());
    }

    #[test]
    fn nothing_is_due_with_tab_sleep_off() {
        let (naps, pages, t0) = start();
        assert_eq!(naps.due(&pages, t0 + secs(3600), None), Due::default());
        assert_eq!(naps.next(&pages, t0, None), None);
    }

    #[test]
    fn a_tab_is_asked_once_and_again_a_while_after_the_engine_would_not() {
        let (mut naps, pages, t0) = start();
        let t1 = t0 + FREEZE_AFTER;
        naps.asked(B);
        assert!(!naps.due(&pages, t1 + secs(1), LIMIT).nap.contains(&B), "asked already");
        // Refused (a lock held): asked again later.
        assert!(!naps.answered(B, false, t1));
        assert!(!naps.due(&pages, t1 + secs(30), LIMIT).nap.contains(&B));
        assert!(naps.due(&pages, t1 + NAP_AGAIN, LIMIT).nap.contains(&B));
        // Frozen: nothing more until it is shown.
        naps.asked(B);
        assert!(!naps.answered(B, true, t1 + NAP_AGAIN));
        assert!(!naps.due(&pages, t1 + secs(600), LIMIT).nap.contains(&B));
    }

    #[test]
    fn a_tab_in_use_does_not_nap_or_sleep_and_rests_a_while_after() {
        let (mut naps, mut pages, t0) = start();
        pages[1].in_use = true;
        naps.look(&pages, Some(A), t0 + secs(1));
        assert!(!naps.due(&pages, t0 + secs(3 * 3600), LIMIT).nap.contains(&B));
        assert!(!naps.due(&pages, t0 + secs(3 * 3600), LIMIT).sleep.contains(&B));
        // Looked at again while in use: the next look is due a minute on.
        assert_eq!(naps.next(&pages[1..2], t0 + secs(1), LIMIT), Some(t0 + secs(1) + IN_USE_LOOK));
        // Silent from t0 + 2 h: no nap for five minutes, no sleep for half an hour.
        let quiet = t0 + secs(2 * 3600);
        naps.used(B, quiet);
        pages[1].in_use = false;
        naps.look(&pages, Some(A), quiet);
        assert!(!naps.due(&pages, quiet + secs(60), LIMIT).nap.contains(&B));
        assert!(naps.due(&pages, quiet + USED_LATELY, LIMIT).nap.contains(&B));
        assert!(!naps.due(&pages, quiet + secs(29 * 60), LIMIT).sleep.contains(&B));
        assert!(naps.due(&pages, quiet + secs(30 * 60), LIMIT).sleep.contains(&B));
    }

    #[test]
    fn the_browsers_own_pages_do_not_nap_but_sleep() {
        let (naps, mut pages, t0) = start();
        pages[1].ours = true;
        let due = naps.due(&pages, t0 + secs(60), LIMIT);
        assert_eq!(due.nap, vec![C]);
        assert!(naps.due(&pages, t0 + secs(30 * 60), LIMIT).sleep.contains(&B));
    }

    #[test]
    fn a_page_still_loading_or_keeping_a_line_open_does_not_nap() {
        let (mut naps, mut pages, t0) = start();
        pages[1].loading = true;
        assert!(naps.keep_awake(C));
        assert!(!naps.keep_awake(C), "said once");
        let due = naps.due(&pages, t0 + secs(60), LIMIT);
        assert!(due.nap.is_empty(), "{due:?}");
        // B loaded at t0 + 60 s, out of sight all along: five seconds from then.
        pages[1].loading = false;
        naps.loaded(B, t0 + secs(60));
        assert!(!naps.due(&pages, t0 + secs(62), LIMIT).nap.contains(&B));
        assert!(naps.due(&pages, t0 + secs(65), LIMIT).nap.contains(&B));
        // C keeps its line until it sets off for another page.
        naps.new_page(C);
        assert!(naps.due(&pages, t0 + secs(65), LIMIT).nap.contains(&C));
        // A chat still sleeps after the half hour.
        naps.keep_awake(C);
        assert!(naps.due(&pages, t0 + secs(30 * 60), LIMIT).sleep.contains(&C));
    }

    #[test]
    fn a_quiet_page_is_looked_at_again_a_while_later_and_one_not_judged_soon() {
        let (mut naps, pages, t0) = start();
        let t1 = t0 + FREEZE_AFTER;
        naps.quiet(B, t1);
        naps.not_judged(C, t1);
        assert!(naps.due(&pages, t1 + secs(1), LIMIT).nap.is_empty());
        assert_eq!(naps.next(&pages, t1, LIMIT), Some(t1 + LOOK_SOON));
        assert_eq!(naps.due(&pages, t1 + LOOK_SOON, LIMIT).nap, vec![C]);
        assert!(naps.due(&pages, t1 + QUIET_LOOK, LIMIT).nap.contains(&B));
        // Looked at and quiet does not put off its sleep.
        assert!(naps.due(&pages, t0 + secs(30 * 60), LIMIT).sleep.contains(&B));
        // Shown, it starts afresh.
        naps.shown(B);
        naps.look(&pages, Some(A), t1 + secs(2));
        assert_eq!(naps.next(&pages[1..2], t1 + secs(2), LIMIT), Some(t1 + secs(2) + FREEZE_AFTER));
    }

    #[test]
    fn quiet_pages_found_at_different_times_are_looked_at_again_together() {
        // One look at the engine's processes then serves them all, rather
        // than one look for each page at its own time.
        let mut naps = Naps::new(FREEZE_AFTER);
        let pages = vec![page(A), page(B), page(C), page(D)];
        let t0 = Instant::now();
        naps.look(&pages, Some(A), t0);
        let t1 = t0 + FREEZE_AFTER;
        naps.quiet(B, t1);
        naps.quiet(C, t1 + secs(7));
        assert_eq!(naps.next(&pages, t1, LIMIT), Some(t1 + QUIET_LOOK));
        let quiet_due = |naps: &Naps, at: Instant| naps.due(&pages, at, LIMIT).nap.iter().filter(|id| [B, C].contains(id)).count();
        assert_eq!(quiet_due(&naps, t1 + QUIET_LOOK - secs(1)), 0);
        assert_eq!(quiet_due(&naps, t1 + QUIET_LOOK), 2);
        // Found quiet more than half the time before the next look: the one after.
        naps.quiet(D, t1 + secs(20));
        assert!(!naps.due(&pages, t1 + QUIET_LOOK, LIMIT).nap.contains(&D));
        assert!(naps.due(&pages, t1 + QUIET_LOOK * 2, LIMIT).nap.contains(&D));
    }

    #[test]
    fn going_out_of_sight_is_news_once() {
        let mut naps = Naps::new(FREEZE_AFTER);
        let pages = vec![page(A), page(B)];
        let t0 = Instant::now();
        assert!(naps.look(&pages, Some(A), t0), "B went out of sight");
        assert!(!naps.look(&pages, Some(A), t0 + secs(1)));
        assert_eq!(naps.out_of_sight_since(B), Some(t0));
        assert!(naps.look(&pages, Some(B), t0 + secs(2)), "A went");
        assert_eq!(naps.out_of_sight_since(B), None);
    }

    #[test]
    fn a_title_that_changes_out_of_sight_shows_the_person_something() {
        let (mut naps, _, t0) = start();
        assert!(!naps.shows_in_title(B, t0 + secs(1)), "the page settling as it goes out of sight");
        assert!(naps.shows_in_title(B, t0 + TITLE_SETTLES));
        assert!(!naps.shows_in_title(A, t0 + secs(60)), "the tab in front");
        naps.loaded(B, t0 + secs(60));
        assert!(!naps.shows_in_title(B, t0 + secs(61)), "loaded a moment ago");
        assert!(naps.shows_in_title(B, t0 + secs(60) + TITLE_SETTLES));
    }

    #[test]
    fn a_napping_tab_woken_ahead_naps_again_only_a_while_later() {
        let (mut naps, pages, t0) = start();
        let t1 = t0 + FREEZE_AFTER;
        assert!(!naps.wake(B, t1), "not frozen: nothing to wake");
        naps.asked(B);
        naps.answered(B, true, t1);
        assert!(naps.wake(B, t1 + secs(10)));
        assert!(!naps.wake(B, t1 + secs(11)), "awake already");
        assert!(!naps.due(&pages, t1 + secs(30), LIMIT).nap.contains(&B));
        assert_eq!(naps.next(&pages[1..2], t1 + secs(10), LIMIT), Some(t1 + secs(10) + WOKEN_STAYS));
        assert!(naps.due(&pages, t1 + secs(10) + WOKEN_STAYS, LIMIT).nap.contains(&B));
    }

    #[test]
    fn a_tab_brought_to_the_front_says_how_it_was_and_starts_afresh() {
        let (mut naps, pages, t0) = start();
        let t1 = t0 + FREEZE_AFTER;
        for id in [B, C] {
            naps.asked(id);
            naps.answered(id, true, t1);
        }
        naps.wake(C, t1 + secs(1));
        assert_eq!(naps.shown(B), Back::Frozen);
        naps.look(&pages, Some(B), t1 + secs(2));
        assert_eq!(naps.shown(C), Back::Woken);
        naps.look(&pages, Some(C), t1 + secs(3));
        assert_eq!(naps.shown(A), Back::Awake);
        naps.look(&pages, Some(A), t1 + secs(4));
        // Out of sight again: B since t1 + 3 s, C since t1 + 4 s.
        let due = naps.due(&pages, t1 + secs(8), LIMIT);
        assert_eq!(due.nap, vec![B]);
        let due = naps.due(&pages, t1 + secs(9), LIMIT);
        assert_eq!(due.nap.len(), 2);
    }

    #[test]
    fn a_page_that_froze_as_its_tab_came_back_is_woken() {
        let (mut naps, pages, t0) = start();
        let t1 = t0 + FREEZE_AFTER;
        naps.asked(B);
        naps.shown(B);
        naps.look(&pages, Some(B), t1);
        assert!(naps.answered(B, true, t1), "in front and frozen: wake it");
        assert!(!naps.answered(C, false, t1));
    }

    #[test]
    fn a_tab_sleeps_after_the_set_time_instead_of_napping() {
        let (mut naps, pages, t0) = start();
        let late = t0 + secs(30 * 60);
        let due = naps.due(&pages, late, LIMIT);
        assert_eq!(due.sleep.len(), 2);
        assert!(due.nap.is_empty());
        naps.slept(B);
        let gone = vec![page(A), page(C)];
        naps.look(&gone, Some(A), late);
        assert_eq!(naps.due(&gone, late, LIMIT).sleep, vec![C]);
        assert_eq!(naps.next(&gone, late + secs(1), LIMIT), None, "nothing more is due");
    }

    #[test]
    fn tabs_without_a_page_are_forgotten() {
        let (mut naps, _, t0) = start();
        naps.keep_awake(C);
        naps.used(C, t0);
        naps.look(&[page(A)], Some(A), t0 + secs(1));
        assert!(naps.hidden_since.is_empty() && naps.live.is_empty() && naps.used.is_empty());
        assert_eq!(naps.next(&[page(A)], t0 + secs(1), LIMIT), None);
    }
}
