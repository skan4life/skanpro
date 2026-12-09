//! Video downloads (D-120). A page's video is found three ways: the
//! addresses the browser sees the page fetch (playlists, manifests, video
//! files: `web.rs` tells of them as they go by), what the page script
//! `grab.js` finds in the page when the person asks, and what the page says
//! of its video. `find` turns those into the qualities the video really
//! comes in; `job` downloads the one picked, beside the other downloads,
//! and joins its picture and sound into one file without touching either
//! (`skanpro-media`). Never anything under DRM or encrypted (D-121), and
//! never YouTube's own videos while the owner has not said otherwise.

pub mod fetch;
pub mod find;
pub mod job;
#[cfg(test)]
mod served;

use crate::download::{Action, News as DownloadNews};
use crate::UserEvent;
use skanpro_core::downloads::State;
use skanpro_core::TabId;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use winit::event_loop::EventLoopProxy;

/// The downloads list's keys for SKANPro's own video downloads: far above
/// any the engine gives.
pub const KEY_BASE: u64 = 1 << 62;

/// A download of ours, not the engine's.
pub fn is_ours(key: u64) -> bool {
    key >= KEY_BASE
}

/// The page script that looks for the page's video.
pub const GRAB_SCRIPT: &str = include_str!("../../../../assets/scripts/grab.js");

#[derive(Debug)]
pub enum News {
    /// The page script's answer for a look at a tab's page (`number` names
    /// the look); `None` when the page gave none.
    Scanned { tab: TabId, number: u64, json: Option<String> },
    /// The engine's cookies for the addresses a look needs, or (`pick`) the
    /// quality picked in it.
    Cookies { number: u64, pick: Option<usize>, cookies: Vec<(String, String)> },
    /// Where the person said the picked video goes (`None`: nowhere).
    Placed { number: u64, path: Option<std::path::PathBuf> },
    /// What the look found.
    Found { tab: TabId, number: u64, outcome: find::Outcome },
    /// A download of ours says how it goes.
    Job { key: u64, report: job::Report },
}

/// What the downloads list hears of a download of ours.
pub fn download_news(key: u64, report: job::Report) -> DownloadNews {
    let state = |state: State, reason: &str| DownloadNews::State { key, state, reason: reason.to_string(), path: None };
    match report {
        job::Report::Progress { received, total } => DownloadNews::Progress { key, received, total },
        job::Report::Paused => state(State::Paused, ""),
        job::Report::Running => state(State::Running, ""),
        job::Report::Done { path } => DownloadNews::State { key, state: State::Done, reason: String::new(), path: Some(path) },
        job::Report::Failed(why) => state(State::Failed, why),
        job::Report::Cancelled => state(State::Cancelled, ""),
    }
}

struct Entry {
    plan: Arc<job::Plan>,
    control: Arc<job::Control>,
    /// Its thread is at work (not failed, not over).
    running: bool,
}

/// SKANPro's own video downloads, while the program runs.
#[derive(Default)]
pub struct Jobs {
    next: u64,
    jobs: HashMap<u64, Entry>,
}

impl Jobs {
    /// Start downloading; the key it goes by in the downloads list.
    pub fn start(&mut self, plan: job::Plan, proxy: &EventLoopProxy<UserEvent>) -> u64 {
        let key = KEY_BASE + self.next;
        self.next += 1;
        self.jobs.insert(key, Entry { plan: Arc::new(plan), control: Arc::default(), running: false });
        if !self.spawn(key, proxy) {
            let _ = proxy.send_event(UserEvent::Video(News::Job { key, report: job::Report::Failed("failed") }));
        }
        key
    }

    fn spawn(&mut self, key: u64, proxy: &EventLoopProxy<UserEvent>) -> bool {
        let Some(entry) = self.jobs.get_mut(&key) else { return false };
        if entry.running {
            return true;
        }
        entry.control.stop.store(false, Ordering::Relaxed);
        entry.control.pause.store(false, Ordering::Relaxed);
        let (plan, control, proxy) = (entry.plan.clone(), entry.control.clone(), proxy.clone());
        entry.running = std::thread::Builder::new()
            .name("skanpro-video".into())
            .spawn(move || {
                job::run(&plan, &control, &|report| {
                    let _ = proxy.send_event(UserEvent::Video(News::Job { key, report }));
                })
            })
            .is_ok();
        entry.running
    }

    /// One of the downloads list's buttons. False: no such download of ours.
    pub fn act(&mut self, key: u64, action: Action, proxy: &EventLoopProxy<UserEvent>) -> bool {
        let Some(entry) = self.jobs.get(&key) else { return false };
        match action {
            Action::Pause => entry.control.pause.store(true, Ordering::Relaxed),
            // A download that failed goes on with what it has.
            Action::Resume if !entry.running => return self.spawn(key, proxy),
            Action::Resume => entry.control.pause.store(false, Ordering::Relaxed),
            Action::Cancel if !entry.running => {
                self.forget(key);
                let _ = proxy.send_event(UserEvent::Video(News::Job { key, report: job::Report::Cancelled }));
            }
            Action::Cancel => entry.control.stop.store(true, Ordering::Relaxed),
        }
        true
    }

    /// A download said how it goes (on the main thread).
    pub fn heard(&mut self, key: u64, report: &job::Report) {
        match report {
            job::Report::Done { .. } | job::Report::Cancelled => {
                self.jobs.remove(&key);
            }
            job::Report::Failed(_) => {
                if let Some(entry) = self.jobs.get_mut(&key) {
                    entry.running = false;
                }
            }
            _ => {}
        }
    }

    /// The list no longer has this download: a running one stops, and what
    /// a stopped one left behind goes.
    pub fn forget(&mut self, key: u64) {
        let Some(entry) = self.jobs.remove(&key) else { return };
        entry.control.stop.store(true, Ordering::Relaxed);
        if !entry.running {
            let _ = std::fs::remove_dir_all(job::work_dir(&entry.plan.folder, &entry.plan.name));
        }
    }
}

/// Look for what `candidates` are, away from the main thread; the answer
/// comes as `News::Found`.
pub fn resolve(tab: TabId, number: u64, scan: find::Scan, candidates: Vec<find::Candidate>, cookies: Vec<(String, String)>, proxy: &EventLoopProxy<UserEvent>) {
    let proxy = proxy.clone();
    let started = std::thread::Builder::new().name("skanpro-video-find".into()).spawn(move || {
        let client = fetch::Client::new(fetch::Headers { user_agent: scan.ua.clone(), referer: scan.page.clone(), cookies });
        let outcome = find::resolve(&client, &scan, &candidates);
        let _ = proxy.send_event(UserEvent::Video(News::Found { tab, number, outcome }));
    });
    if started.is_err() {
        eprintln!("skanpro: could not start looking for the page's video");
    }
}

/// The addresses whose cookies a request to these would carry: the first
/// of each site (scheme, host and port), at most `most`.
pub fn cookie_addresses<'a>(urls: impl Iterator<Item = &'a str>, most: usize) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    urls.filter(|u| fetch::origin(u).is_some_and(|o| seen.insert(o))).take(most).map(str::to_string).collect()
}

/// A file's name from the page's title and the quality: `Title (1080p)`.
/// Made safe for every file system, short enough for Windows' paths.
pub fn file_name(title: &str, quality: &str, fallback: &str) -> String {
    let title: String = title.chars().map(|c| if matches!(c, '/' | '\\') { '-' } else { c }).collect();
    let title = title.trim();
    let title: String = if title.is_empty() { fallback.to_string() } else { title.chars().take(100).collect() };
    let name = if quality.is_empty() { title } else { format!("{title} ({quality})") };
    skanpro_core::downloads::safe_file_name(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_from_the_title_and_stay_safe() {
        assert_eq!(file_name("AC/DC: Live  ", "1080p", "video"), "AC-DC_ Live (1080p)");
        assert_eq!(file_name("   ", "720p", "video"), "video (720p)");
        assert_eq!(file_name("Bài hát", "", "video"), "Bài hát");
        assert!(file_name(&"x".repeat(400), "2160p", "video").chars().count() < 130);
    }

    #[test]
    fn one_cookie_address_per_site() {
        let urls = ["https://a.example/1.m3u8", "https://a.example/2.m3u8", "http://a.example/3", "https://b.example/x", "nonsense"];
        assert_eq!(cookie_addresses(urls.into_iter(), 8), ["https://a.example/1.m3u8", "http://a.example/3", "https://b.example/x"]);
        assert_eq!(cookie_addresses(urls.into_iter(), 1).len(), 1);
    }

    #[test]
    fn our_keys_are_not_the_engines() {
        assert!(is_ours(KEY_BASE + 3));
        assert!(!is_ours(42));
        let news = download_news(KEY_BASE, job::Report::Failed("video_protected"));
        assert_eq!(news, DownloadNews::State { key: KEY_BASE, state: State::Failed, reason: "video_protected".into(), path: None });
    }
}
