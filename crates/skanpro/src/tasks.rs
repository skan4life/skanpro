//! The task manager page (`skanpro://localhost/tasks`): what each part of
//! SKANPro costs in memory and processor time, by tab.
//!
//! Windows' own Task Manager puts all of it under one name ("WebView2
//! Manager"). The engine can say which of its processes serves which page
//! (WebView2's `GetProcessExtendedInfos`); the system says what each costs.
//! This module turns both into the rows the page shows. The platform code
//! measures; nothing here is platform-specific.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Instant;

/// What one process is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// SKANPro itself: the window, the shell, SKANFkinAD.
    App,
    /// The engine's main process (network, storage, the other processes).
    Browser,
    /// Runs pages: their script, layout, pictures.
    Page,
    /// Draws on the graphics card, and plays video.
    Gpu,
    /// Network, sound, storage and the like.
    Utility,
    Other,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Kind::App => "app",
            Kind::Browser => "browser",
            Kind::Page => "page",
            Kind::Gpu => "gpu",
            Kind::Utility => "utility",
            Kind::Other => "other",
        }
    }
}

/// One process as measured.
#[derive(Clone, Debug)]
pub struct ProcessUse {
    pub pid: u32,
    pub kind: Kind,
    /// The main-frame ids of the pages it serves, whether as their main
    /// frame or for a frame inside them (another site's frame runs in a
    /// process of its own).
    pub frames: Vec<u32>,
    /// Bytes of memory that are its alone and in RAM (what Windows' Task
    /// Manager shows as "Memory").
    pub memory: u64,
    /// Processor time used since it started, in 100 ns units.
    pub cpu: u64,
}

/// SKANPro's own process, where the system can say what it costs without
/// help from the platform code (Linux: `/proc`; elsewhere none).
#[cfg(not(windows))]
pub fn own_process() -> Option<ProcessUse> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let kb: u64 = status.lines().find_map(|l| l.strip_prefix("RssAnon:"))?.trim().trim_end_matches("kB").trim().parse().ok()?;
    // utime and stime, fields 14 and 15, in clock ticks (100 a second on Linux).
    let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
    let after = stat.rsplit_once(')')?.1;
    let f: Vec<u64> = after.split_whitespace().map(|x| x.parse().unwrap_or(0)).collect();
    let ticks = f.get(11).copied().unwrap_or(0) + f.get(12).copied().unwrap_or(0);
    Some(ProcessUse { pid: std::process::id(), kind: Kind::App, frames: Vec::new(), memory: kb * 1024, cpu: ticks * 100_000 })
}

/// A tab as the page names it.
pub struct TabLine {
    pub frame: Option<u32>,
    pub title: String,
    pub asleep: bool,
}

/// Turns running totals of processor time into a share of the machine.
pub struct Sampler {
    last: HashMap<u32, (Instant, u64)>,
    cpus: u32,
}

impl Sampler {
    pub fn new() -> Self {
        let cpus = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
        Self { last: HashMap::new(), cpus }
    }

    /// Percent of all processors since the last sample of this process;
    /// None the first time.
    fn percent(&mut self, pid: u32, cpu: u64, now: Instant) -> Option<f64> {
        let before = self.last.insert(pid, (now, cpu));
        let (then, used) = before?;
        let wall = now.duration_since(then).as_secs_f64() * 1e7 * f64::from(self.cpus);
        if wall <= 0.0 || cpu < used {
            return None;
        }
        Some(((cpu - used) as f64 / wall * 100.0).min(100.0))
    }

    /// Forget processes that are gone.
    fn keep(&mut self, alive: &[u32]) {
        self.last.retain(|pid, _| alive.contains(pid));
    }
}

/// How busy pages out of sight keep the processor (D-086), from looks at
/// the engine's processes. A page's share is the busiest of the processes
/// that serve it (another site's frame inside it runs in a process of its
/// own), over the time since the first look taken while it was out of
/// sight: what it did in sight (drawing, scrolling) says nothing of what it
/// does out of it.
///
/// Each process keeps its looks of the last `KEPT`, not only the last one:
/// pages come up for judging at their own times, and a look taken for one
/// must not start the others' time again (run 40: judged half a second
/// apart, no page's time was ever a second long, and none was judged).
pub struct Busy {
    /// For each process, oldest first: when it was looked at, and the
    /// processor time it had used by then.
    looks: HashMap<u32, Vec<(Instant, u64)>>,
}

/// What a look says of one page out of sight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Share {
    /// The share of one processor its processes used, the busiest of them.
    Of(f64),
    /// No look yet since it went out of sight, or the last one is less
    /// than `Busy::SHORTEST` ago: this look is the start of its time.
    NotYet,
    /// Its processes cannot be told (an engine that does not say, a
    /// process that also serves a page in sight).
    Unknown,
}

impl Busy {
    /// Shares over less time than this say little.
    pub const SHORTEST: std::time::Duration = std::time::Duration::from_secs(1);
    /// Looks older than this are forgotten (a process's newest is kept):
    /// a share is over the last minute or less, so that a page that has
    /// lately become busy is not hidden by a long quiet time before.
    pub const KEPT: std::time::Duration = std::time::Duration::from_secs(60);

    pub fn new() -> Self {
        Self { looks: HashMap::new() }
    }

    /// The share of `frame`'s page, out of sight since `since`, from the
    /// first look kept that was taken since then, and at least `SHORTEST`
    /// ago, to this one (`procs`, `now`). `hidden`: the main frames of
    /// every page out of sight; a process that serves any other says
    /// nothing about them.
    pub fn share(&self, procs: &[ProcessUse], frame: u32, hidden: &[u32], since: Instant, now: Instant) -> Share {
        let mut found = Share::Unknown;
        for p in procs.iter().filter(|p| p.kind == Kind::Page && p.frames.contains(&frame)) {
            if !p.frames.iter().all(|f| hidden.contains(f)) {
                return Share::Unknown;
            }
            let first = self.looks.get(&p.pid).and_then(|looks| looks.iter().find(|(then, _)| *then >= since && now.saturating_duration_since(*then) >= Self::SHORTEST));
            let Some(&(then, used)) = first else {
                found = Share::NotYet;
                continue;
            };
            let share = p.cpu.saturating_sub(used) as f64 / (now.duration_since(then).as_secs_f64() * 1e7);
            found = match found {
                Share::Of(most) => Share::Of(most.max(share)),
                _ if found == Share::NotYet => Share::NotYet,
                _ => Share::Of(share),
            };
        }
        found
    }

    /// Note where every process stands, for the shares to come. The
    /// processes gone are forgotten, and looks older than `KEPT`.
    pub fn note(&mut self, procs: &[ProcessUse], now: Instant) {
        self.looks.retain(|pid, _| procs.iter().any(|p| p.pid == *pid));
        for p in procs {
            let looks = self.looks.entry(p.pid).or_default();
            let old = looks.iter().take_while(|(then, _)| now.saturating_duration_since(*then) > Self::KEPT).count();
            looks.drain(..old.min(looks.len().saturating_sub(1)));
            looks.push((now, p.cpu));
        }
    }
}

/// The page's data: one row per process, the biggest first (SKANPro's own
/// first of all), and the tabs that sleep.
pub fn rows(procs: &[ProcessUse], tabs: &[TabLine], sampler: &mut Sampler, now: Instant) -> Value {
    let mut sorted: Vec<&ProcessUse> = procs.iter().collect();
    sorted.sort_by_key(|p| (p.kind != Kind::App, std::cmp::Reverse(p.memory)));
    let mut total_memory = 0u64;
    let mut total_cpu = 0f64;
    let mut out = Vec::new();
    for p in sorted {
        let cpu = sampler.percent(p.pid, p.cpu, now);
        total_memory += p.memory;
        total_cpu += cpu.unwrap_or(0.0);
        let mut names: Vec<&str> = Vec::new();
        for tab in tabs {
            if tab.frame.is_some_and(|f| p.frames.contains(&f)) && !names.contains(&tab.title.as_str()) {
                names.push(&tab.title);
            }
        }
        out.push(json!({
            "pid": p.pid,
            "kind": p.kind.key(),
            "tabs": names,
            "memory": p.memory,
            "cpu": cpu.map(|c| (c * 10.0).round() / 10.0),
        }));
    }
    let alive: Vec<u32> = procs.iter().map(|p| p.pid).collect();
    sampler.keep(&alive);
    let asleep: Vec<&str> = tabs.iter().filter(|t| t.asleep).map(|t| t.title.as_str()).collect();
    json!({ "rows": out, "memory": total_memory, "cpu": (total_cpu * 10.0).round() / 10.0, "asleep": asleep, "measured": !procs.is_empty() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn proc(pid: u32, kind: Kind, frames: &[u32], memory: u64, cpu: u64) -> ProcessUse {
        ProcessUse { pid, kind, frames: frames.to_vec(), memory, cpu }
    }

    #[test]
    fn rows_name_the_tabs_a_process_serves_and_put_skanpro_first() {
        let tabs = vec![
            TabLine { frame: Some(10), title: "YouTube".into(), asleep: false },
            TabLine { frame: Some(11), title: "Báo".into(), asleep: false },
            TabLine { frame: None, title: "Ngủ".into(), asleep: true },
        ];
        let procs = vec![
            proc(5, Kind::Page, &[10, 11], 300 << 20, 0),
            proc(1, Kind::App, &[], 20 << 20, 0),
            proc(2, Kind::Browser, &[], 80 << 20, 0),
        ];
        let mut sampler = Sampler::new();
        let v = rows(&procs, &tabs, &mut sampler, Instant::now());
        let rows = v["rows"].as_array().unwrap();
        assert_eq!(rows[0]["kind"], "app");
        assert_eq!(rows[1]["kind"], "page");
        assert_eq!(rows[1]["tabs"], json!(["YouTube", "Báo"]));
        assert_eq!(rows[1]["cpu"], Value::Null, "no share before a second sample");
        assert_eq!(v["memory"], 400u64 << 20);
        assert_eq!(v["asleep"], json!(["Ngủ"]));
    }

    #[test]
    fn a_page_out_of_sight_is_busy_by_its_own_processes_since_it_went() {
        let mut busy = Busy::new();
        let t0 = Instant::now();
        let secs = |s: u64| t0 + Duration::from_secs(s);
        // 10: out of sight since t0 + 1 s, its page in process 1 and an ad
        // of another site in process 5; 11: out of sight, quiet; 12 shares
        // process 3 with 13, which is in sight; the GPU serves everybody.
        let hidden = [10, 11, 12];
        let look = |cpu1: u64, cpu5: u64| {
            vec![
                proc(1, Kind::Page, &[10], 0, cpu1),
                proc(2, Kind::Page, &[11], 0, 0),
                proc(3, Kind::Page, &[12, 13], 0, 0),
                proc(4, Kind::Gpu, &[10, 11], 0, 0),
                proc(5, Kind::Page, &[10], 0, cpu5),
            ]
        };
        assert_eq!(busy.share(&look(0, 0), 10, &hidden, secs(1), secs(1)), Share::NotYet, "no look yet");
        busy.note(&look(0, 0), t0);
        assert_eq!(busy.share(&look(0, 0), 10, &hidden, secs(1), secs(5)), Share::NotYet, "the last look was taken in sight");
        busy.note(&look(0, 0), secs(2));
        assert_eq!(busy.share(&look(0, 0), 10, &hidden, secs(1), secs(2)), Share::NotYet, "too short a time");
        // Over four seconds: process 1 used 0.04 s (1 %), the ad 1.2 s (30 %).
        let Share::Of(share) = busy.share(&look(400_000, 12_000_000), 10, &hidden, secs(1), secs(6)) else { panic!() };
        assert!((share - 0.30).abs() < 1e-9, "{share}");
        assert_eq!(busy.share(&look(0, 0), 11, &hidden, secs(1), secs(6)), Share::Of(0.0));
        assert_eq!(busy.share(&look(0, 0), 12, &hidden, secs(1), secs(6)), Share::Unknown, "its process also serves a page in sight");
        assert_eq!(busy.share(&look(0, 0), 99, &hidden, secs(1), secs(6)), Share::Unknown, "no process says it serves it");
        // A process that went away is forgotten.
        busy.note(&look(0, 0)[..1], secs(6));
        assert_eq!(busy.looks.len(), 1);
    }

    #[test]
    fn looks_taken_for_other_pages_do_not_keep_a_page_from_being_judged() {
        // Run 40: the pages out of sight came up for judging one after
        // another, half a second apart, and each look became where every
        // page's time started: none was ever a second old when its page's
        // turn came, and no page was judged again.
        let mut busy = Busy::new();
        let t0 = Instant::now();
        let ms = |m: u64| t0 + Duration::from_millis(m);
        let look = |cpu: u64| vec![proc(1, Kind::Page, &[10], 0, cpu)];
        // Out of sight since t0: the look as it went, then two for others.
        busy.note(&look(0), ms(100));
        busy.note(&look(1_000_000), ms(1_600));
        busy.note(&look(2_000_000), ms(2_100));
        // 0.23 s of processor time in the 2.3 s since the first look.
        let Share::Of(share) = busy.share(&look(2_300_000), 10, &[10], t0, ms(2_400)) else { panic!("not judged") };
        assert!((share - 0.1).abs() < 1e-9, "{share}");
        // Looks older than a minute are forgotten, but for the newest.
        busy.note(&look(9_000_000), ms(63_100));
        assert_eq!(busy.looks[&1].iter().map(|(then, _)| *then).collect::<Vec<_>>(), vec![ms(2_100), ms(63_100)]);
    }

    #[test]
    fn processor_share_comes_from_two_samples() {
        let mut sampler = Sampler { last: HashMap::new(), cpus: 4 };
        let t0 = Instant::now();
        assert_eq!(sampler.percent(7, 1_000, t0), None);
        // One second later, half a second of processor time: 1/8 of four processors.
        let share = sampler.percent(7, 1_000 + 5_000_000, t0 + Duration::from_secs(1)).unwrap();
        assert!((share - 12.5).abs() < 0.01, "{share}");
        sampler.keep(&[]);
        assert!(sampler.last.is_empty());
    }
}
