//! Who waits for which script.
//!
//! WebView2 takes a script asynchronously: it runs in the documents that
//! start after the engine has confirmed it. So whatever must start with a
//! site's script waits for that script's confirmation, and for no other:
//! the journey the browser itself starts, the window a page opens, the
//! document of a frame. (A tab's own document on a journey a page started
//! never waits: DECISIONS.md, D-051.) Nothing waits longer than a limit,
//! and after the limit nothing waits for that script again.

use std::time::{Duration, Instant};

/// What waits is a `T`: the Windows code keeps closures here, the tests
/// keep names.
pub struct Waits<T> {
    /// One entry for every script handed to the engine and not confirmed:
    /// the site it is for.
    unconfirmed: Vec<String>,
    waiting: Vec<Wait<T>>,
}

struct Wait<T> {
    site: String,
    since: Instant,
    what: T,
}

impl<T> Default for Waits<T> {
    fn default() -> Self {
        Self { unconfirmed: Vec::new(), waiting: Vec::new() }
    }
}

impl<T> Waits<T> {
    /// A script for `site` has been handed to the engine.
    pub fn handed(&mut self, site: &str) {
        self.unconfirmed.push(site.to_string());
    }

    /// The engine has answered for one script of `site`. What may go now,
    /// and how long each waited.
    pub fn confirmed(&mut self, site: &str, now: Instant) -> Vec<(T, Duration)> {
        if let Some(at) = self.unconfirmed.iter().position(|one| one == site) {
            self.unconfirmed.swap_remove(at);
        }
        if self.awaited(site) {
            return Vec::new();
        }
        self.take(now, |wait| wait.site == site)
    }

    /// `what` is to go once the scripts for `site` are confirmed. Given
    /// back when there is nothing to wait for.
    pub fn wait(&mut self, site: &str, now: Instant, what: T) -> Option<T> {
        if !self.awaited(site) {
            return Some(what);
        }
        self.waiting.push(Wait { site: site.to_string(), since: now, what });
        None
    }

    /// What has waited `limit` goes regardless (with how long it waited),
    /// and nothing waits for those sites' scripts any more.
    pub fn overdue(&mut self, now: Instant, limit: Duration) -> Vec<(T, Duration)> {
        let late = |wait: &Wait<T>| now.saturating_duration_since(wait.since) >= limit;
        let sites: Vec<String> = self.waiting.iter().filter(|wait| late(wait)).map(|wait| wait.site.clone()).collect();
        if sites.is_empty() {
            return Vec::new();
        }
        self.unconfirmed.retain(|one| !sites.contains(one));
        // Whatever else waited for the same scripts goes with them: there
        // is nothing left for it to wait for.
        self.take(now, |wait| sites.contains(&wait.site))
    }

    /// Is a script for `site` on its way?
    pub fn awaited(&self, site: &str) -> bool {
        self.unconfirmed.iter().any(|one| one == site)
    }

    pub fn is_waiting(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// The view is going away: what waited has nowhere to go any more.
    pub fn clear(&mut self) {
        self.unconfirmed.clear();
        self.waiting.clear();
    }

    /// Take out the waits that `go` picks, in the order they came.
    fn take(&mut self, now: Instant, go: impl Fn(&Wait<T>) -> bool) -> Vec<(T, Duration)> {
        let (gone, stay): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting).into_iter().partition(|wait| go(wait));
        self.waiting = stay;
        gone.into_iter().map(|wait| (wait.what, now.saturating_duration_since(wait.since))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Duration = Duration::from_millis(250);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn names(gone: Vec<(&'static str, Duration)>) -> Vec<&'static str> {
        gone.into_iter().map(|(what, _)| what).collect()
    }

    #[test]
    fn with_nothing_on_its_way_nothing_waits() {
        let mut waits = Waits::default();
        let now = Instant::now();
        assert_eq!(waits.wait("a.example", now, "journey"), Some("journey"));
        assert!(!waits.is_waiting());
        // A script on its way for another site is no reason to wait either.
        waits.handed("b.example");
        assert_eq!(waits.wait("a.example", now, "journey"), Some("journey"));
        assert!(!waits.is_waiting());
    }

    #[test]
    fn what_waits_goes_when_its_own_script_is_confirmed() {
        let mut waits = Waits::default();
        let start = Instant::now();
        waits.handed("a.example");
        waits.handed("b.example");
        assert_eq!(waits.wait("a.example", start, "frame of a"), None);
        assert_eq!(waits.wait("b.example", start + ms(5), "frame of b"), None);
        assert!(waits.is_waiting());
        // The answer for b lets b's go, with the time it waited; a's stays.
        let gone = waits.confirmed("b.example", start + ms(12));
        assert_eq!(gone, vec![("frame of b", ms(7))]);
        assert!(waits.is_waiting());
        assert_eq!(names(waits.confirmed("a.example", start + ms(30))), vec!["frame of a"]);
        assert!(!waits.is_waiting());
        // And from then on nothing waits for either.
        assert_eq!(waits.wait("a.example", start + ms(40), "later"), Some("later"));
    }

    #[test]
    fn a_script_is_awaited_from_its_hand_over_to_its_answer() {
        let mut waits: Waits<&str> = Waits::default();
        let start = Instant::now();
        assert!(!waits.awaited("a.example"));
        waits.handed("a.example");
        assert!(waits.awaited("a.example"));
        assert!(!waits.awaited("b.example"));
        waits.confirmed("a.example", start);
        assert!(!waits.awaited("a.example"));
    }

    #[test]
    fn what_waited_for_an_overdue_script_goes_together() {
        // Two frames of one site, one after the other: when the older one
        // has waited the limit, the younger has nothing left to wait for.
        let mut waits = Waits::default();
        let start = Instant::now();
        waits.handed("a.example");
        assert_eq!(waits.wait("a.example", start, "old"), None);
        assert_eq!(waits.wait("a.example", start + ms(200), "young"), None);
        assert_eq!(waits.overdue(start + ms(250), LIMIT), vec![("old", ms(250)), ("young", ms(50))]);
        assert!(!waits.is_waiting());
        assert!(!waits.awaited("a.example"));
    }

    #[test]
    fn a_site_handed_two_scripts_waits_for_both() {
        // (One script of a site replaced by another: taken back and handed
        // over anew before the first answer is there.)
        let mut waits = Waits::default();
        let start = Instant::now();
        waits.handed("a.example");
        waits.handed("a.example");
        assert_eq!(waits.wait("a.example", start, "frame"), None);
        assert!(waits.confirmed("a.example", start + ms(3)).is_empty());
        assert_eq!(names(waits.confirmed("a.example", start + ms(6))), vec!["frame"]);
    }

    #[test]
    fn what_goes_goes_in_the_order_it_came() {
        let mut waits = Waits::default();
        let start = Instant::now();
        waits.handed("a.example");
        assert_eq!(waits.wait("a.example", start, "first"), None);
        assert_eq!(waits.wait("a.example", start, "second"), None);
        assert_eq!(names(waits.confirmed("a.example", start + ms(1))), vec!["first", "second"]);
    }

    #[test]
    fn a_wait_ends_at_the_limit_and_is_not_repeated() {
        let mut waits = Waits::default();
        let start = Instant::now();
        waits.handed("a.example");
        assert_eq!(waits.wait("a.example", start, "frame"), None);
        assert!(waits.overdue(start + ms(249), LIMIT).is_empty());
        assert_eq!(waits.overdue(start + ms(250), LIMIT), vec![("frame", ms(250))]);
        assert!(!waits.is_waiting());
        // The engine still owes the answer, but nothing waits for it again...
        assert_eq!(waits.wait("a.example", start + ms(300), "next frame"), Some("next frame"));
        // ... and when it does come it is taken without fuss.
        assert!(waits.confirmed("a.example", start + ms(900)).is_empty());
        // A script handed over after that is waited for like any other.
        waits.handed("a.example");
        assert_eq!(waits.wait("a.example", start + ms(1000), "new frame"), None);
    }

    #[test]
    fn a_younger_wait_outlasts_the_limit_of_an_older_one() {
        let mut waits = Waits::default();
        let start = Instant::now();
        waits.handed("a.example");
        waits.handed("b.example");
        assert_eq!(waits.wait("a.example", start, "old"), None);
        assert_eq!(waits.wait("b.example", start + ms(100), "young"), None);
        assert_eq!(names(waits.overdue(start + ms(260), LIMIT)), vec!["old"]);
        assert!(waits.is_waiting());
        // b's script is still awaited: its answer lets the young one go.
        assert_eq!(names(waits.confirmed("b.example", start + ms(270))), vec!["young"]);
    }

    #[test]
    fn an_answer_nobody_asked_for_changes_nothing() {
        let mut waits = Waits::default();
        let start = Instant::now();
        assert!(waits.confirmed("a.example", start).is_empty());
        waits.handed("a.example");
        assert_eq!(waits.wait("a.example", start, "frame"), None);
        assert!(waits.confirmed("b.example", start).is_empty());
        assert!(waits.is_waiting());
    }

    #[test]
    fn a_closed_view_lets_nothing_go() {
        let mut waits = Waits::default();
        let start = Instant::now();
        waits.handed("a.example");
        assert_eq!(waits.wait("a.example", start, "frame"), None);
        waits.clear();
        assert!(!waits.is_waiting());
        assert!(waits.confirmed("a.example", start + ms(5)).is_empty());
        assert!(waits.overdue(start + ms(500), LIMIT).is_empty());
    }
}
