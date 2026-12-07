//! A record of what happened and when (`--trace FILE`): how long startup
//! really takes, and the facts the automated smoke tests go by. Off unless
//! asked for. Any part of the program may add a line.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

static ON: AtomicBool = AtomicBool::new(false);
static OUT: Mutex<Option<(File, Instant)>> = Mutex::new(None);

/// Start writing to `path`. `start` is when the program began.
pub fn begin(path: &Path, start: Instant) {
    match File::create(path) {
        Ok(file) => {
            if let Ok(mut out) = OUT.lock() {
                *out = Some((file, start));
                ON.store(true, Ordering::Relaxed);
            }
        }
        Err(e) => eprintln!("skanpro: could not write the trace: {e}"),
    }
}

/// Whether anyone is listening: ask before building a costly line.
pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// One line: milliseconds since the start, a tab, then `what`.
pub fn note(what: &str) {
    if !on() {
        return;
    }
    if let Ok(mut out) = OUT.lock() {
        if let Some((file, start)) = out.as_mut() {
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            let _ = writeln!(file, "{ms:.1}\t{what}");
        }
    }
}
