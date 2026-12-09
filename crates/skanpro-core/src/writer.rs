//! Files written out of the way (D-142). Writing a file safely means waiting
//! for the disk (`write_atomic` flushes it before the rename), and on
//! Windows the virus scanner looks at every file closed. The history alone
//! is close to a megabyte at its cap and was written again after every
//! title change, on the thread that draws the window and hands the engine
//! its requests. Here one thread of its own does the writing: the caller
//! hands over the bytes and goes on. When several versions of one file wait,
//! only the newest is written. A file can also be added to (the history's
//! archive, D-146): what is added is written before any whole file handed
//! over with it, so that what leaves the history is in the archive first.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// What the thread is told.
enum Job {
    Write(PathBuf, Vec<u8>),
    Append(PathBuf, Vec<u8>),
    /// Answer once everything handed over before is on disk.
    Flush(Sender<()>),
}

/// Told after each file: which, how many bytes, how long it took, and the
/// error if it failed.
pub type Report = Box<dyn Fn(&Path, usize, Duration, Option<&std::io::Error>) + Send>;

pub struct Writer {
    to_thread: Option<Sender<Job>>,
}

impl Writer {
    /// A writer with its thread. If no thread can be started, files are
    /// written where they are handed over, as before.
    pub fn new(report: Report) -> Self {
        let (tx, rx) = channel::<Job>();
        let spawned = std::thread::Builder::new().name("writer".into()).spawn(move || run(&rx, &report));
        Self { to_thread: spawned.is_ok().then_some(tx) }
    }

    /// Write `bytes` to `path` soon. The file is replaced whole, never left
    /// half-written.
    pub fn write(&self, path: PathBuf, bytes: Vec<u8>) {
        let job = Job::Write(path, bytes);
        let Some(tx) = &self.to_thread else {
            write_now(job);
            return;
        };
        if let Err(back) = tx.send(job) {
            write_now(back.0);
        }
    }

    /// Add `bytes` to the end of `path` soon (made if it is not there).
    pub fn append(&self, path: PathBuf, bytes: Vec<u8>) {
        let job = Job::Append(path, bytes);
        let Some(tx) = &self.to_thread else {
            write_now(job);
            return;
        };
        if let Err(back) = tx.send(job) {
            write_now(back.0);
        }
    }

    /// Wait, at most `most`, until everything handed over is on disk.
    /// Whether it is.
    pub fn flush(&self, most: Duration) -> bool {
        let Some(tx) = &self.to_thread else { return true };
        let (done, wait) = channel();
        tx.send(Job::Flush(done)).is_ok() && wait.recv_timeout(most).is_ok()
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.flush(Duration::from_secs(5));
    }
}

fn write_now(job: Job) {
    let result = match &job {
        Job::Write(path, bytes) => crate::paths::write_atomic(path, bytes).map_err(|e| (path, e)),
        Job::Append(path, bytes) => append_to(path, bytes).map_err(|e| (path, e)),
        Job::Flush(_) => Ok(()),
    };
    if let Err((path, e)) = result {
        eprintln!("skanpro: could not write {}: {e}", path.display());
    }
}

/// Add to the end of a file, on disk before this returns. A line cut short
/// by a crash is the reader's to skip.
fn append_to(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_data()
}

fn run(rx: &Receiver<Job>, report: &Report) {
    let mut waiting: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    let mut adding: HashMap<PathBuf, Vec<u8>> = HashMap::new();
    let mut answers: Vec<Sender<()>> = Vec::new();
    while let Ok(first) = rx.recv() {
        // Everything already waiting is taken in one go: a newer version of
        // a file replaces the one before it, unwritten.
        let mut next = Some(first);
        while let Some(job) = next {
            match job {
                Job::Write(path, bytes) => {
                    waiting.insert(path, bytes);
                }
                // Nothing added is skipped: it is all added, in order.
                Job::Append(path, bytes) => adding.entry(path).or_default().extend(bytes),
                Job::Flush(answer) => answers.push(answer),
            }
            next = rx.try_recv().ok();
        }
        for (path, bytes) in adding.drain() {
            let began = Instant::now();
            let result = append_to(&path, &bytes);
            if let Err(e) = &result {
                eprintln!("skanpro: could not add to {}: {e}", path.display());
            }
            report(&path, bytes.len(), began.elapsed(), result.as_ref().err());
        }
        for (path, bytes) in waiting.drain() {
            let began = Instant::now();
            let result = crate::paths::write_atomic(&path, &bytes);
            if let Err(e) = &result {
                eprintln!("skanpro: could not write {}: {e}", path.display());
            }
            report(&path, bytes.len(), began.elapsed(), result.as_ref().err());
        }
        for answer in answers.drain(..) {
            let _ = answer.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-writer-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn what_is_handed_over_is_on_disk_after_a_flush() {
        let dir = scratch("flush");
        let w = Writer::new(Box::new(|_, _, _, _| {}));
        w.write(dir.join("a.json"), b"one".to_vec());
        w.write(dir.join("b.json"), b"two".to_vec());
        assert!(w.flush(Duration::from_secs(5)));
        assert_eq!(std::fs::read(dir.join("a.json")).unwrap(), b"one");
        assert_eq!(std::fs::read(dir.join("b.json")).unwrap(), b"two");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_added_is_all_added_in_order() {
        let dir = scratch("append");
        let w = Writer::new(Box::new(|_, _, _, _| {}));
        for i in 0..100 {
            w.append(dir.join("a.jsonl"), format!("{i}\n").into_bytes());
        }
        assert!(w.flush(Duration::from_secs(5)));
        let all: Vec<String> = (0..100).map(|i| format!("{i}\n")).collect();
        assert_eq!(std::fs::read_to_string(dir.join("a.jsonl")).unwrap(), all.concat());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_newest_version_of_a_file_wins_and_older_ones_may_be_skipped() {
        let dir = scratch("newest");
        let written = Arc::new(Mutex::new(0usize));
        let count = written.clone();
        let w = Writer::new(Box::new(move |_, _, _, _| *count.lock().unwrap() += 1));
        for i in 0..200 {
            w.write(dir.join("h.json"), format!("{i}").into_bytes());
        }
        assert!(w.flush(Duration::from_secs(5)));
        assert_eq!(std::fs::read_to_string(dir.join("h.json")).unwrap(), "199");
        let n = *written.lock().unwrap();
        assert!((1..=200).contains(&n), "{n}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_writer_that_goes_leaves_its_files_written() {
        let dir = scratch("drop");
        {
            let w = Writer::new(Box::new(|_, _, _, _| {}));
            w.write(dir.join("s.json"), b"last".to_vec());
        }
        assert_eq!(std::fs::read(dir.join("s.json")).unwrap(), b"last");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
