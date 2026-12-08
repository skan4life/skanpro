//! Service workers that never finish starting.
//!
//! WebView2 has a fault (WebView2Feedback issue 5764, RESEARCH.md 9): once
//! an application listens to what pages load, a service worker that serves
//! its pages from its cache by fixed routes (Gmail's does) can hang in
//! "starting" after the browser was restarted, and everything the page asks
//! of it hangs with it. Stopping that worker gets the page moving again:
//! the engine starts the worker afresh for what was waiting.
//!
//! This is the bookkeeping: which workers with routes are starting, since
//! when, and which of them have been at it for too long. The Windows code
//! feeds it what the engine reports and stops what it names. Workers
//! without routes are none of its business: no hang is known of them, and
//! the engine itself gives up on a start after a minute.

use serde_json::Value;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// How long a worker with routes may be starting before it is stopped.
/// An installed worker starts from the disk in a few hundredths of a
/// second (measured: 4 to 36 ms); the one who reported the fault waits
/// three seconds. Cutting a slow but healthy start short costs one more
/// start, and that one is not cut short lightly (`AGAIN`).
pub const FIRST: Duration = Duration::from_millis(1500);
/// How long the start after a stop may take. What a page was waiting for
/// outlives one stop of its worker and fails at the second, so this is
/// only for a worker that hangs again.
pub const AGAIN: Duration = Duration::from_secs(10);
/// A worker that hangs again after being stopped this often is left alone.
const MAX_STOPS: u32 = 3;

#[derive(Default)]
pub struct Starts {
    /// By the engine's id for the worker's version.
    starting: HashMap<String, Start>,
    stopped: HashMap<String, u32>,
}

struct Start {
    since: Instant,
    script: String,
}

/// A worker to stop.
#[derive(Debug, PartialEq)]
pub struct Stuck {
    pub version: String,
    /// The address of the worker's script.
    pub script: String,
    pub waited: Duration,
}

impl Starts {
    /// What the engine reports about workers: the parameters of the
    /// DevTools event `ServiceWorker.workerVersionUpdated`, as JSON.
    pub fn update(&mut self, event: &str, now: Instant) {
        let Ok(report) = serde_json::from_str::<Value>(event) else { return };
        let Some(versions) = report.get("versions").and_then(Value::as_array) else { return };
        for one in versions {
            let text = |key: &str| one.get(key).and_then(Value::as_str);
            let Some(version) = text("versionId") else { continue };
            // The engine tells of a worker's routes in two forms.
            let routed = text("routerRules").is_some_and(|rules| !matches!(rules.trim(), "" | "[]"))
                || one.get("typedRouterRules").and_then(Value::as_array).is_some_and(|rules| !rules.is_empty());
            // Only a worker that is installed starts from the disk alone;
            // one being installed waits for the network.
            if text("runningStatus") != Some("starting") || text("status") != Some("activated") || !routed {
                self.starting.remove(version);
                continue;
            }
            if self.stopped.get(version).is_some_and(|times| *times >= MAX_STOPS) {
                continue;
            }
            // (The engine reports a worker again when a page joins or
            // leaves it: the clock runs from the first report of a start.)
            self.starting.entry(version.to_string()).or_insert_with(|| Start { since: now, script: text("scriptURL").unwrap_or_default().to_string() });
        }
    }

    /// How long this worker may be starting.
    fn limit(&self, version: &str) -> Duration {
        if self.stopped.contains_key(version) {
            AGAIN
        } else {
            FIRST
        }
    }

    /// The workers that have been starting for too long. Each is named
    /// once: it is expected to be stopped.
    pub fn stuck(&mut self, now: Instant) -> Vec<Stuck> {
        let due: Vec<String> = self
            .starting
            .iter()
            .filter(|(version, start)| now.saturating_duration_since(start.since) >= self.limit(version))
            .map(|(version, _)| version.clone())
            .collect();
        let mut stuck = Vec::new();
        for version in due {
            if let Some(start) = self.starting.remove(&version) {
                *self.stopped.entry(version.clone()).or_default() += 1;
                stuck.push(Stuck { version, script: start.script, waited: now.saturating_duration_since(start.since) });
            }
        }
        stuck
    }

    /// How long until the next look is due: until the first worker now
    /// starting would be stuck. `None` while none is starting.
    pub fn next_look(&self, now: Instant) -> Option<Duration> {
        self.starting.iter().map(|(version, start)| self.limit(version).saturating_sub(now.saturating_duration_since(start.since))).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: f64) -> Duration {
        Duration::from_secs_f64(n)
    }

    /// One version as the engine reports it.
    fn news(version: &str, status: &str, running: &str, routed: bool) -> String {
        let mut one = serde_json::json!({
            "versionId": version,
            "registrationId": "7",
            "scriptURL": format!("https://mail.example/sw{version}.js"),
            "runningStatus": running,
            "status": status,
            "controlledClients": [],
        });
        if routed {
            one["routerRules"] = Value::from("[{\"condition\":{},\"source\":[\"cache\"]}]");
        }
        serde_json::json!({ "versions": [one] }).to_string()
    }

    #[test]
    fn a_worker_that_starts_and_then_runs_is_left_alone() {
        let mut starts = Starts::default();
        let t0 = Instant::now();
        starts.update(&news("1", "activated", "starting", true), t0);
        assert_eq!(starts.next_look(t0), Some(FIRST));
        starts.update(&news("1", "activated", "running", true), t0 + secs(0.2));
        assert_eq!(starts.next_look(t0 + secs(0.2)), None);
        assert!(starts.stuck(t0 + secs(60.0)).is_empty());
    }

    #[test]
    fn a_routed_worker_still_starting_after_a_second_and_a_half_is_stuck() {
        let mut starts = Starts::default();
        let t0 = Instant::now();
        starts.update(&news("1", "activated", "starting", true), t0);
        assert!(starts.stuck(t0 + secs(1.4)).is_empty());
        assert_eq!(starts.next_look(t0 + secs(1.4)), Some(secs(1.5) - secs(1.4)));
        assert_eq!(
            starts.stuck(t0 + secs(1.5)),
            vec![Stuck { version: "1".into(), script: "https://mail.example/sw1.js".into(), waited: secs(1.5) }]
        );
        // Named once: the stop is under way.
        assert!(starts.stuck(t0 + secs(2.0)).is_empty());
        assert_eq!(starts.next_look(t0 + secs(2.0)), None);
    }

    #[test]
    fn a_worker_stopped_once_is_given_much_longer_the_next_time() {
        // Stopping a worker a second time fails what the page was waiting
        // for, so the start that follows a stop is not cut short lightly.
        let mut starts = Starts::default();
        let t0 = Instant::now();
        starts.update(&news("1", "activated", "starting", true), t0);
        assert_eq!(starts.stuck(t0 + FIRST).len(), 1);
        let t1 = t0 + FIRST + secs(0.01);
        starts.update(&news("1", "activated", "stopped", true), t1);
        starts.update(&news("1", "activated", "starting", true), t1);
        assert_eq!(starts.next_look(t1), Some(AGAIN));
        assert!(starts.stuck(t1 + FIRST).is_empty());
        assert!(starts.stuck(t1 + AGAIN - secs(0.1)).is_empty());
        assert_eq!(starts.stuck(t1 + AGAIN).len(), 1);
    }

    #[test]
    fn a_worker_without_routes_is_left_alone() {
        // No hang is known of these, and the engine has a limit of its own.
        let mut starts = Starts::default();
        let t0 = Instant::now();
        starts.update(&news("1", "activated", "starting", false), t0);
        assert_eq!(starts.next_look(t0), None);
        assert!(starts.stuck(t0 + secs(120.0)).is_empty());
    }

    #[test]
    fn routes_told_later_start_the_clock_then() {
        let mut starts = Starts::default();
        let t0 = Instant::now();
        starts.update(&news("1", "activated", "starting", false), t0);
        starts.update(&news("1", "activated", "starting", true), t0 + secs(1.0));
        assert!(starts.stuck(t0 + secs(2.4)).is_empty());
        assert_eq!(starts.stuck(t0 + secs(2.5)).len(), 1);
    }

    #[test]
    fn a_worker_being_installed_may_take_its_time() {
        // Its script is still coming over the network.
        let mut starts = Starts::default();
        let t0 = Instant::now();
        starts.update(&news("1", "new", "starting", true), t0);
        starts.update(&news("2", "installing", "starting", true), t0);
        assert_eq!(starts.next_look(t0), None);
        assert!(starts.stuck(t0 + secs(120.0)).is_empty());
    }

    #[test]
    fn more_news_of_the_same_start_does_not_start_the_clock_again() {
        // (The engine also reports when a page joins or leaves a worker.)
        let mut starts = Starts::default();
        let t0 = Instant::now();
        starts.update(&news("1", "activated", "starting", true), t0);
        starts.update(&news("1", "activated", "starting", true), t0 + secs(1.0));
        assert_eq!(starts.stuck(t0 + secs(1.5)).len(), 1);
    }

    #[test]
    fn a_worker_that_hangs_again_is_stopped_again_but_not_for_ever() {
        let mut starts = Starts::default();
        let mut now = Instant::now();
        for stops in 0..MAX_STOPS {
            starts.update(&news("1", "activated", "starting", true), now);
            let limit = if stops == 0 { FIRST } else { AGAIN };
            assert!(starts.stuck(now + limit - secs(0.1)).is_empty());
            now += limit;
            assert_eq!(starts.stuck(now).len(), 1);
            starts.update(&news("1", "activated", "stopped", true), now);
        }
        starts.update(&news("1", "activated", "starting", true), now);
        assert_eq!(starts.next_look(now), None);
        assert!(starts.stuck(now + secs(60.0)).is_empty());
        // Another worker is still looked after.
        starts.update(&news("2", "activated", "starting", true), now);
        assert_eq!(starts.stuck(now + FIRST).len(), 1);
    }

    #[test]
    fn the_next_look_is_for_the_worker_whose_time_is_up_first() {
        let mut starts = Starts::default();
        let t0 = Instant::now();
        starts.update(&news("1", "activated", "starting", true), t0);
        starts.update(&news("2", "activated", "starting", true), t0 + secs(1.0));
        assert_eq!(starts.next_look(t0 + secs(1.0)), Some(secs(0.5)));
        // Past due is due now.
        assert_eq!(starts.next_look(t0 + secs(30.0)), Some(Duration::ZERO));
        let stuck: Vec<String> = starts.stuck(t0 + secs(30.0)).into_iter().map(|one| one.version).collect();
        assert_eq!(stuck.len(), 2);
        assert!(stuck.contains(&"1".to_string()) && stuck.contains(&"2".to_string()));
        // A worker on its longer second chance does not hold up the look
        // for one on its first.
        let t1 = t0 + secs(31.0);
        starts.update(&news("1", "activated", "starting", true), t1);
        starts.update(&news("3", "activated", "starting", true), t1 + secs(1.0));
        assert_eq!(starts.next_look(t1 + secs(1.0)), Some(FIRST));
        let stuck: Vec<String> = starts.stuck(t1 + secs(1.0) + FIRST).into_iter().map(|one| one.version).collect();
        assert_eq!(stuck, vec!["3".to_string()]);
        assert_eq!(starts.next_look(t1 + secs(2.5)), Some(AGAIN - secs(2.5)));
    }

    #[test]
    fn several_workers_in_one_report_are_each_read() {
        let mut starts = Starts::default();
        let t0 = Instant::now();
        let routes = "[{\"condition\":{},\"source\":[\"cache\"]}]";
        let report = serde_json::json!({ "versions": [
            { "versionId": "1", "scriptURL": "https://a.example/sw.js", "runningStatus": "starting", "status": "activated", "routerRules": routes },
            { "versionId": "2", "scriptURL": "https://b.example/sw.js", "runningStatus": "stopped", "status": "activated", "routerRules": routes },
            // (Routes that are an empty list are no routes.)
            { "versionId": "3", "scriptURL": "https://c.example/sw.js", "runningStatus": "starting", "status": "activated", "routerRules": "[]" },
            // (The engine tells of routes in two forms; either will do.)
            { "versionId": "4", "scriptURL": "https://d.example/sw.js", "runningStatus": "starting", "status": "activated", "typedRouterRules": [{ "id": 1 }] },
        ]});
        starts.update(&report.to_string(), t0);
        let mut stuck: Vec<String> = starts.stuck(t0 + FIRST).into_iter().map(|one| one.script).collect();
        stuck.sort();
        assert_eq!(stuck, vec!["https://a.example/sw.js", "https://d.example/sw.js"]);
        assert!(starts.stuck(t0 + secs(120.0)).is_empty());
    }

    #[test]
    fn what_is_not_such_a_report_is_ignored() {
        let mut starts = Starts::default();
        let t0 = Instant::now();
        for junk in ["", "not json", "[]", "{}", "{\"versions\":7}", "{\"versions\":[7,{\"versionId\":3}]}", "{\"versions\":[{\"runningStatus\":\"starting\",\"status\":\"activated\"}]}"] {
            starts.update(junk, t0);
        }
        assert_eq!(starts.next_look(t0), None);
        assert!(starts.stuck(t0 + secs(60.0)).is_empty());
    }
}
