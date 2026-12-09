//! How long the history's work takes at its cap (D-142): recording a visit,
//! writing the file, completing what is typed. `cargo run --release -p
//! skanpro-core --example history_cost [entries] [folder]`.
use skanpro_core::history::History;
use std::time::Instant;

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(skanpro_core::history::CAP);
    let dir = std::path::PathBuf::from(std::env::args().nth(2).unwrap_or_else(|| std::env::temp_dir().display().to_string()));
    let file = dir.join("history-cost.json");
    let mut h = History::default();
    for i in 0..n {
        let url = format!("https://www.example{}.com/some/path/to/article-{i}?ref=front&utm_source=x", i % 400);
        let title = format!("An article title of a typical length, number {i} - Example site");
        h.record(&url, &title, 1_700_000_000 + i as u64);
    }
    let t = Instant::now();
    for i in 0..100 {
        h.record(&format!("https://www.example{}.com/some/path/to/article-{}?ref=front&utm_source=x", i % 400, n - 1 - i), "again", 1_800_000_000);
    }
    let record = t.elapsed() / 100;
    let mut save = Vec::new();
    for _ in 0..20 {
        h.record("https://new.example.com/", "x", 1_900_000_000);
        let t = Instant::now();
        h.save_if_dirty(&file).unwrap();
        save.push(t.elapsed());
    }
    save.sort();
    let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
    let t = Instant::now();
    for _ in 0..100 {
        let _ = h.complete("example3");
    }
    let complete = t.elapsed() / 100;
    let t = Instant::now();
    for _ in 0..20 {
        let _ = History::load(&file);
    }
    let load = t.elapsed() / 20;
    println!("entries {n}, file {} KB: record {record:?}, save median {:?} (max {:?}), complete {complete:?}, load {load:?}", size / 1024, save[save.len() / 2], save[save.len() - 1]);
    let _ = std::fs::remove_file(&file);
}
