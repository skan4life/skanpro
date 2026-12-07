//! A record of what happened and when (`--trace FILE`): how long startup
//! really takes, and the facts the automated smoke tests go by. Off unless
//! asked for.

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

pub struct Trace {
    out: Option<File>,
    start: Instant,
}

impl Trace {
    /// `start` is when the program began.
    pub fn new(path: Option<&Path>, start: Instant) -> Self {
        let out = path.and_then(|path| match File::create(path) {
            Ok(file) => Some(file),
            Err(e) => {
                eprintln!("skanpro: could not write the trace: {e}");
                None
            }
        });
        Self { out, start }
    }

    pub fn on(&self) -> bool {
        self.out.is_some()
    }

    /// One line: milliseconds since the start, a tab, then `what`.
    pub fn note(&mut self, what: &str) {
        if let Some(out) = &mut self.out {
            let ms = self.start.elapsed().as_secs_f64() * 1000.0;
            let _ = writeln!(out, "{ms:.1}\t{what}");
        }
    }
}
