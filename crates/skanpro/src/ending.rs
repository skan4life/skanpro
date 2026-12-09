//! The end of the program (D-140): closing SKANPro ends everything of it.
//! Windows run 52 found the program still there long after its window had
//! closed, its engine and its files long done (the update waited 30 s for
//! it, and the old program file stayed in use). So each step of the end is
//! traced, and once everything is written a watchdog ends the process if a
//! step hangs; and the last step ends it outright, past whatever a library
//! might still wait for as the process unwinds.

use crate::{platform, trace};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

const STEPS: [&str; 5] = ["running", "shut", "loop-exiting", "loop-ended", "done"];
pub const SHUT: usize = 1;
pub const LOOP_EXITING: usize = 2;
pub const LOOP_ENDED: usize = 3;

static STEP: AtomicUsize = AtomicUsize::new(0);
static WATCHED: AtomicBool = AtomicBool::new(false);

/// The end has come this far.
pub fn reached(step: usize) {
    STEP.store(step, Ordering::SeqCst);
    trace::note(&format!("ending\t{}", STEPS[step]));
}

/// Everything is written: from now on the process ends within `most`,
/// whatever hangs.
pub fn watch(most: Duration) {
    if WATCHED.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new().name("ending".into()).spawn(move || {
        std::thread::sleep(most);
        trace::note(&format!("ending\tforced\t{}", STEPS[STEP.load(Ordering::SeqCst)]));
        platform::end_now();
    });
    if let Err(e) = spawned {
        eprintln!("skanpro: nothing watches the end: {e}");
    }
}

/// The last step: the process ends here.
pub fn now() -> ! {
    reached(STEPS.len() - 1);
    platform::end_now()
}
