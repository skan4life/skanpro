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

/// Which pages out of sight keep the processor busy, from two looks at the
/// engine's processes some seconds apart. Chrome freezes a hidden tab only
/// when it is busy like this (its "freezing on Energy Saver"); a quiet one
/// costs next to nothing and may be waiting for a message to show.
pub struct Busy {
    last: HashMap<u32, (Instant, u64)>,
}

impl Busy {
    pub fn new() -> Self {
        Self { last: HashMap::new() }
    }

    /// For each page out of sight (by its main frame), the share of one
    /// processor that its process used since the last look; the first look
    /// at a process only notes where it stands. A process that also serves
    /// a page in sight, or anything not named in `hidden`, says nothing
    /// about the hidden pages and is left out.
    pub fn shares(&mut self, procs: &[ProcessUse], hidden: &[u32], now: Instant) -> Vec<(u32, f64)> {
        let mut out: Vec<(u32, f64)> = Vec::new();
        for p in procs.iter().filter(|p| p.kind == Kind::Page) {
            let before = self.last.insert(p.pid, (now, p.cpu));
            let Some((then, used)) = before else { continue };
            if p.frames.is_empty() || !p.frames.iter().all(|frame| hidden.contains(frame)) {
                continue;
            }
            let wall = now.duration_since(then).as_secs_f64() * 1e7;
            if wall <= 0.0 || p.cpu < used {
                continue;
            }
            let share = (p.cpu - used) as f64 / wall;
            for frame in &p.frames {
                match out.iter_mut().find(|(f, _)| f == frame) {
                    Some((_, most)) => *most = most.max(share),
                    None => out.push((*frame, share)),
                }
            }
        }
        let alive: Vec<u32> = procs.iter().map(|p| p.pid).collect();
        self.last.retain(|pid, _| alive.contains(pid));
        out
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
    fn a_hidden_page_is_busy_only_by_its_own_process() {
        let mut busy = Busy::new();
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(10);
        // 10: hidden and busy; 11: hidden and quiet; 12 shares a process
        // with 13, which is in sight; the GPU serves everybody.
        let first = [proc(1, Kind::Page, &[10], 0, 0), proc(2, Kind::Page, &[11], 0, 0), proc(3, Kind::Page, &[12, 13], 0, 0), proc(4, Kind::Gpu, &[10, 11], 0, 0)];
        assert!(busy.shares(&first, &[10, 11, 12], t0).is_empty(), "the first look only notes");
        // Over ten seconds: 3 s of processor time (30 %), 0.01 s, 5 s, 9 s.
        let second = [
            proc(1, Kind::Page, &[10], 0, 30_000_000),
            proc(2, Kind::Page, &[11], 0, 100_000),
            proc(3, Kind::Page, &[12, 13], 0, 50_000_000),
            proc(4, Kind::Gpu, &[10, 11], 0, 90_000_000),
        ];
        let shares = busy.shares(&second, &[10, 11, 12], t1);
        let of = |frame: u32| shares.iter().find(|(f, _)| *f == frame).map(|(_, s)| *s);
        assert!((of(10).unwrap() - 0.30).abs() < 1e-9, "{shares:?}");
        assert!((of(11).unwrap() - 0.001).abs() < 1e-9, "{shares:?}");
        assert_eq!(of(12), None, "its process also serves a page in sight");
        // A process that went away is forgotten.
        busy.shares(&second[..1], &[10], t1);
        assert_eq!(busy.last.len(), 1);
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
