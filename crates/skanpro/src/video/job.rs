//! Downloading one offer: its pieces fetched four at a time into a hidden
//! folder beside where the file will be, then joined into one file (or a
//! whole file fetched in parts of 8 MB, four at a time), which then takes
//! its place in the downloads folder. Pausing keeps what has come; going on
//! fetches only what is missing.

use super::fetch::{disk, Client, Fail};
use skanpro_media::offer::Offer;
use skanpro_media::remux::{self, Pieces};
use skanpro_media::{Part, Track};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

/// Fetches at once for one download: what the page's own player does,
/// about, and what servers are used to.
const AT_ONCE: usize = 4;
/// A whole file is fetched in parts this big.
const SPAN: u64 = 8 << 20;

/// What the app can do to a running download.
#[derive(Default)]
pub struct Control {
    pub stop: AtomicBool,
    pub pause: AtomicBool,
}

impl Control {
    fn halted(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.pause.load(Ordering::Relaxed)
    }
}

/// What a download says while it runs.
#[derive(Clone, Debug, PartialEq)]
pub enum Report {
    Progress { received: u64, total: u64 },
    Paused,
    Running,
    Done { path: PathBuf },
    /// In the downloads list's words (`network`, `forbidden`, `disk_full`,
    /// `video_format`, `video_protected`...).
    Failed(&'static str),
    Cancelled,
}

pub struct Plan {
    pub offer: Offer,
    pub folder: PathBuf,
    /// The file's name without its ending.
    pub name: String,
    pub client: Client,
}

/// The hidden folder the pieces go to, beside the file to be.
pub fn work_dir(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!(".{name}.skanpro"))
}

#[cfg(windows)]
fn hide(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let _ = unsafe { SetFileAttributesW(PCWSTR(wide.as_ptr()), FILE_ATTRIBUTE_HIDDEN) };
}

#[cfg(not(windows))]
fn hide(_: &Path) {}

/// Run the download to its end: done, failed, or cancelled. While paused
/// it waits. `report` is called from this thread.
pub fn run(plan: &Plan, control: &Control, report: &dyn Fn(Report)) {
    let work = work_dir(&plan.folder, &plan.name);
    if let Err(e) = std::fs::create_dir_all(&work) {
        report(Report::Failed(disk(&e).word()));
        return;
    }
    hide(&work);
    let got = AtomicU64::new(0);
    loop {
        let result = if plan.offer.whole() { whole(plan, &work, control, &got, report) } else { pieces(plan, &work, control, &got, report) };
        match result {
            Ok(path) => {
                let _ = std::fs::remove_dir_all(&work);
                report(Report::Done { path });
                return;
            }
            Err(Fail::Stopped) if control.stop.load(Ordering::Relaxed) => {
                let _ = std::fs::remove_dir_all(&work);
                report(Report::Cancelled);
                return;
            }
            Err(Fail::Stopped) => {
                // Paused: wait to go on, or to be cancelled.
                report(Report::Paused);
                while control.pause.load(Ordering::Relaxed) && !control.stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(150));
                }
                if control.stop.load(Ordering::Relaxed) {
                    let _ = std::fs::remove_dir_all(&work);
                    report(Report::Cancelled);
                    return;
                }
                report(Report::Running);
            }
            Err(f) => {
                report(Report::Failed(f.word()));
                return;
            }
        }
    }
}

/// Work through `tasks` with `AT_ONCE` threads; the first fault stops the
/// rest. `progress` is called about four times a second meanwhile.
fn in_parallel<T: Sync>(tasks: &[T], control: &Control, work: impl Fn(&T) -> Result<(), Fail> + Sync, progress: impl Fn()) -> Result<(), Fail> {
    let next = AtomicUsize::new(0);
    let failed: Mutex<Option<Fail>> = Mutex::new(None);
    let left = AtomicUsize::new(AT_ONCE.min(tasks.len()));
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE.min(tasks.len()) {
            scope.spawn(|| {
                loop {
                    if control.halted() || failed.lock().map(|f| f.is_some()).unwrap_or(true) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(task) = tasks.get(i) else { break };
                    if let Err(f) = work(task) {
                        if let Ok(mut slot) = failed.lock() {
                            slot.get_or_insert(f);
                        }
                        break;
                    }
                }
                left.fetch_sub(1, Ordering::Relaxed);
            });
        }
        while left.load(Ordering::Relaxed) > 0 {
            std::thread::sleep(Duration::from_millis(250));
            progress();
        }
    });
    if let Some(f) = failed.into_inner().ok().flatten() {
        return Err(f);
    }
    if control.halted() {
        return Err(Fail::Stopped);
    }
    Ok(())
}

/// A track's pieces, named in order.
fn named(track: &Track, tag: char, work: &Path) -> Vec<(PathBuf, Part)> {
    let mut out = Vec::new();
    if let Some(init) = &track.init {
        out.push((work.join(format!("{tag}-init")), init.clone()));
    }
    for (i, part) in track.parts.iter().enumerate() {
        out.push((work.join(format!("{tag}-{i:06}")), part.clone()));
    }
    out
}

fn pieces(plan: &Plan, work: &Path, control: &Control, got: &AtomicU64, report: &dyn Fn(Report)) -> Result<PathBuf, Fail> {
    let offer = &plan.offer;
    let video = offer.video.as_ref().map(|t| named(t, 'v', work)).unwrap_or_default();
    let audio = offer.audio.as_ref().map(|t| named(t, 'a', work)).unwrap_or_default();
    let all: Vec<&(PathBuf, Part)> = video.iter().chain(audio.iter()).collect();
    // What came before a pause, or before SKANPro was told to go on.
    let mut had = 0u64;
    let mut missing = Vec::new();
    for task in &all {
        match std::fs::metadata(&task.0) {
            Ok(m) => had += m.len(),
            Err(_) => missing.push(*task),
        }
    }
    got.store(had, Ordering::Relaxed);
    let count = all.len().max(1) as u64;
    let done_count = AtomicU64::new((all.len() - missing.len()) as u64);
    let estimate = || {
        let received = got.load(Ordering::Relaxed);
        let done = done_count.load(Ordering::Relaxed);
        // The pieces so far say how big the rest will be, once there are a
        // few; until then the manifest's bandwidth does.
        let measured = if done >= 3 { received / done * count } else { 0 };
        let total = if measured > 0 { measured } else { offer.bytes };
        (received, total.max(received))
    };
    in_parallel(
        &missing,
        control,
        |task| {
            plan.client.piece(&task.1, &task.0, &control.stop, got).map(|_| {
                done_count.fetch_add(1, Ordering::Relaxed);
            })
        },
        || {
            let (received, total) = estimate();
            report(Report::Progress { received, total });
        },
    )?;
    let (received, _) = estimate();
    report(Report::Progress { received, total: received });
    let list = |tasks: &[(PathBuf, Part)], shift: f64| Pieces { files: tasks.iter().map(|(p, part)| (p.clone(), part.range.map_or(0, |r| r.0))).collect(), shift };
    let v = (!video.is_empty()).then(|| list(&video, offer.video_shift));
    let a = (!audio.is_empty()).then(|| list(&audio, offer.audio_shift));
    let joined = remux::join(v.as_ref(), a.as_ref(), &work.join("joined"), &mut |_, _| {}).map_err(|e| match e {
        remux::Error::Io(e) => disk(&e),
        remux::Error::Protected => Fail::Protected,
        remux::Error::Unsupported(_) | remux::Error::Empty => Fail::Format,
    })?;
    place(&joined.path, &plan.folder, &plan.name, joined.ending)
}

/// The file takes its place: its name, numbered if taken.
fn place(from: &Path, folder: &Path, name: &str, ending: &str) -> Result<PathBuf, Fail> {
    let target = skanpro_core::downloads::unique_path(folder, &format!("{name}.{ending}"));
    std::fs::rename(from, &target).map_err(|e| disk(&e))?;
    Ok(target)
}

fn whole(plan: &Plan, work: &Path, control: &Control, got: &AtomicU64, report: &dyn Fn(Report)) -> Result<PathBuf, Fail> {
    let Some(part) = plan.offer.video.as_ref().and_then(|t| t.parts.first()) else { return Err(Fail::Format) };
    let file = work.join("whole");
    let probe = plan.client.probe(&part.url)?;
    if !probe.ranges || probe.length == 0 {
        got.store(0, Ordering::Relaxed);
        let reporter = std::thread::scope(|scope| {
            let handle = scope.spawn(|| plan.client.stream(&part.url, &file, &control.stop, got));
            while !handle.is_finished() {
                std::thread::sleep(Duration::from_millis(250));
                let received = got.load(Ordering::Relaxed);
                report(Report::Progress { received, total: probe.length.max(received) });
                if control.pause.load(Ordering::Relaxed) {
                    // A file that cannot be fetched in parts starts again
                    // from its beginning after a pause.
                    control.stop.store(true, Ordering::Relaxed);
                }
            }
            handle.join().unwrap_or(Err(Fail::Network))
        });
        if control.pause.load(Ordering::Relaxed) {
            control.stop.store(false, Ordering::Relaxed);
            return Err(Fail::Stopped);
        }
        reporter?;
    } else {
        let length = probe.length;
        let spans: Vec<(u64, u64)> = (0..length.div_ceil(SPAN)).map(|i| (i * SPAN, SPAN.min(length - i * SPAN))).collect();
        // Which spans are in the file already (kept beside it).
        let ledger = work.join("whole.done");
        let done: Vec<u64> = std::fs::read_to_string(&ledger).unwrap_or_default().lines().filter_map(|l| l.parse().ok()).collect();
        if !file.exists() {
            std::fs::File::create(&file).map_err(|e| disk(&e))?;
        }
        let had: u64 = spans.iter().filter(|(s, _)| done.contains(s)).map(|(_, l)| l).sum();
        got.store(had, Ordering::Relaxed);
        let missing: Vec<(u64, u64)> = spans.into_iter().filter(|(s, _)| !done.contains(s)).collect();
        let ledger_lock = Mutex::new(());
        in_parallel(
            &missing,
            control,
            |&(start, len)| {
                plan.client.span(&part.url, start, len, &file, &control.stop, got)?;
                let _guard = ledger_lock.lock();
                use std::io::Write;
                let mut l = std::fs::OpenOptions::new().create(true).append(true).open(&ledger).map_err(|e| disk(&e))?;
                writeln!(l, "{start}").map_err(|e| disk(&e))?;
                Ok(())
            },
            || report(Report::Progress { received: got.load(Ordering::Relaxed), total: length }),
        )?;
    }
    report(Report::Progress { received: got.load(Ordering::Relaxed), total: got.load(Ordering::Relaxed) });
    place(&file, &plan.folder, &plan.name, plan.offer.ending)
}
