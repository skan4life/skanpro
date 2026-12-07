//! Fetches today's copy of every filter list in the catalog into
//! `<folder>/lists/`, for the data pack that ships beside the program
//! (`tools/shield-pack/build.sh`).
//!
//!   cargo run -p skanpro-shield --example fetch-lists -- <folder>

use skanpro_shield::catalog::LISTS;
use skanpro_shield::store::Store;
use skanpro_shield::update::{refresh, Http};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let Some(folder) = std::env::args().nth(1).map(PathBuf::from) else {
        eprintln!("usage: fetch-lists <folder>");
        std::process::exit(2);
    };
    // The store keeps fetched lists in `<its folder>/lists`, which is the
    // layout of the pack too.
    let store = Store::new(folder.clone(), None);
    let lists: Vec<_> = LISTS.iter().collect();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let outcome = refresh(&store, &Http::new(), &lists, now, true);
    // That file is the profile's business, not the pack's.
    let _ = std::fs::remove_file(folder.join("state.json"));
    for list in &lists {
        let size = store.list(list.id).map_or(0, |text| text.len());
        println!("{:>9} bytes  {}", size, list.id);
    }
    for (id, error) in &outcome.failed {
        eprintln!("FAILED {id}: {error}");
    }
    if !outcome.failed.is_empty() || lists.iter().any(|list| !store.fetched(list.id)) {
        std::process::exit(1);
    }
}
