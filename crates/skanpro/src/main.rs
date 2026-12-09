//! SKANPro: a fast, light web browser. Start with CLAUDE.md and docs/.

// A release build on Windows is a GUI program: no console window behind it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod dislikes;
mod download;
mod incognito;
mod instance;
mod keys;
mod menus;
mod pages;
mod platform;
mod present;
mod shield;
mod suggest;
mod tasks;
mod trace;
// (Only WebView2 makes anything wait for a script; the tests run everywhere.)
#[cfg(any(windows, test))]
mod waits;
mod web;
// (The fault this is for is WebView2's.)
#[cfg(any(windows, test))]
mod workers;

use skanpro_core::paths::DataDirs;
use skanpro_core::TabId;
use std::path::PathBuf;
use std::time::Instant;
use winit::event_loop::EventLoop;

/// Everything that reaches the event loop from outside winit.
#[derive(Debug)]
pub enum UserEvent {
    /// Something happened in a tab's page.
    Web(TabId, web::WebEvent),
    /// The pointer did something on a part of our window frame that the
    /// system, not winit, looks after.
    Frame(FrameEvent),
    /// The fonts for emoji and other scripts have been found
    /// (`App::add_more_fonts`).
    MoreFonts,
    /// Shield's worker has news.
    Shield(shield::News),
    /// Another start of the program has handed over what it was asked to
    /// open (`instance.rs`).
    #[cfg_attr(not(windows), allow(dead_code))]
    Open(Vec<String>),
    /// The search engine's suggestions for what was typed (`suggest.rs`).
    Suggestions(String, Vec<String>),
    /// Return YouTube Dislike gave no count, and why (for the trace).
    DislikesFailed(String),
    /// The engine's processes, measured, for the task manager page in that tab.
    Tasks(TabId, Vec<tasks::ProcessUse>),
    /// A YouTube video's dislike count for a tab's page (`dislikes.rs`).
    Dislikes(TabId, String, u64),
    /// What the engine says about a download (`download.rs`).
    Download(download::News),
    /// The folder the person picked for downloads, if they did.
    FolderPicked(Option<PathBuf>),
    /// Where the person said a download goes (`None`: nowhere).
    SavedAs(u64, Option<PathBuf>),
    /// The engine is done clearing its data, and whether it could.
    Cleared(bool),
    /// Finished downloads whose files are no longer where they were saved
    /// (looked for away from the main thread: a disk may be asleep).
    Missing(Vec<u64>),
    /// The engine's processes, measured, to see which hidden pages keep the
    /// processor busy (D-077).
    Busy(Vec<tasks::ProcessUse>),
    /// The engine froze a hidden tab's page (true), or would not (D-077).
    Frozen(TabId, bool),
}

/// What the pointer does over our maximise button on Windows. The system
/// counts that button as window frame (which is what makes it offer the
/// snap layouts there), so winit never hears of it.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FrameEvent {
    /// Moved to this point, in physical pixels of the window's content.
    Pointer(f64, f64),
    Leave,
    Press,
    Release,
    /// A press on the frame outside the shell's buttons (Windows moves the
    /// window from there).
    Caption,
}

/// What the command line asked for.
#[derive(Debug, Default, PartialEq)]
pub struct Args {
    /// Keep the profile here instead of the per-user default.
    pub data_dir: Option<PathBuf>,
    /// Window size in logical pixels (the automated smoke tests use it).
    pub window_size: Option<(u32, u32)>,
    /// Write what happens, and when, to this file (see `trace.rs`).
    pub trace: Option<PathBuf>,
    /// Never fetch filter lists: use what is on this computer. (For tests,
    /// which must not depend on the network.)
    pub no_updates: bool,
    /// Sites that may start sound by themselves, beside the ones the
    /// browser lets (`web::SOUND_SITES`), each as `scheme://host[:port]`.
    /// (For tests: a page of their own stands in for YouTube.)
    pub sound_from: Vec<String>,
    /// Addresses or search terms to open, one tab each.
    pub open: Vec<String>,
    /// A window that keeps nothing (D-074): its own process, a profile in
    /// a fresh temporary folder that is deleted at the end, the engine in
    /// InPrivate mode, no history, no session. `data_dir` then names the
    /// person's profile, whose settings it borrows without writing them.
    pub incognito: bool,
    /// Freeze a hidden tab after so many seconds instead of minutes
    /// (D-075). For tests, which cannot wait that long.
    pub freeze_after: Option<u64>,
}

impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut out = Self::default();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--data-dir" => {
                    out.data_dir = Some(args.next().ok_or("--data-dir needs a folder")?.into());
                }
                "--window-size" => {
                    let value = args.next().ok_or("--window-size needs WIDTHxHEIGHT")?;
                    let size = value.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    out.window_size = Some(size.ok_or("--window-size needs WIDTHxHEIGHT, for example 1280x800")?);
                }
                "--trace" => {
                    out.trace = Some(args.next().ok_or("--trace needs a file")?.into());
                }
                "--no-updates" => out.no_updates = true,
                "--incognito" => out.incognito = true,
                "--sound-from" => {
                    out.sound_from.push(args.next().ok_or("--sound-from needs a site, for example https://example.com")?);
                }
                "--freeze-after" => {
                    let seconds = args.next().and_then(|s| s.parse().ok()).ok_or("--freeze-after needs a number of seconds")?;
                    out.freeze_after = Some(seconds);
                }
                flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
                _ => out.open.push(arg),
            }
        }
        Ok(out)
    }
}

fn main() {
    // Time is counted from when the system started the program, where it
    // says when that was; otherwise from here.
    let now = Instant::now();
    let started = platform::process_age().and_then(|age| now.checked_sub(age)).unwrap_or(now);
    let args = match Args::parse(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("skanpro: {message}");
            std::process::exit(2);
        }
    };
    if let Some(path) = &args.trace {
        trace::begin(path, started);
    }
    trace::note("main");
    let home = DataDirs::resolve(args.data_dir.clone());
    // Folders of incognito windows that ended without tidying up.
    std::thread::spawn(incognito::sweep);
    if args.incognito {
        // An incognito window is a program of its own: it never hands over
        // to the browser that runs, and nothing hands over to it.
        let dirs = incognito::folder();
        let _ = std::fs::create_dir_all(&dirs.root);
        platform::init();
        let event_loop = EventLoop::<UserEvent>::with_user_event().build().expect("the event loop starts");
        let mut app = app::App::new(args, dirs.clone(), event_loop.create_proxy());
        let result = event_loop.run_app(&mut app);
        drop(app);
        incognito::remove(&dirs.root);
        if let Err(error) = result {
            eprintln!("skanpro: {error}");
            std::process::exit(1);
        }
        return;
    }
    // One SKANPro per profile. If another one has this profile, it takes
    // what this start was asked to open, and this start is over.
    let dirs = home;
    let _ = std::fs::create_dir_all(&dirs.root);
    let name = instance::name(&dirs.root);
    if !platform::claim_profile(&name, &args.open) {
        trace::note("handed-over");
        return;
    }
    platform::init();
    let event_loop = EventLoop::<UserEvent>::with_user_event().build().expect("the event loop starts");
    platform::listen(&name, event_loop.create_proxy());
    let mut app = app::App::new(args, dirs, event_loop.create_proxy());
    if let Err(error) = event_loop.run_app(&mut app) {
        eprintln!("skanpro: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, String> {
        Args::parse(args.iter().map(|s| s.to_string()))
    }

    #[test]
    fn addresses_and_options_in_any_order() {
        let args = parse(&["vnexpress.net", "--data-dir", "/tmp/p", "--window-size", "1024x700", "https://a.vn/"]).unwrap();
        assert_eq!(args.data_dir, Some(PathBuf::from("/tmp/p")));
        assert_eq!(args.window_size, Some((1024, 700)));
        assert_eq!(args.open, ["vnexpress.net", "https://a.vn/"]);
        assert!(!args.no_updates);
        assert!(parse(&["--no-updates", "a.vn"]).unwrap().no_updates);
        assert!(!args.incognito);
        assert!(parse(&["--incognito"]).unwrap().incognito);
    }

    #[test]
    fn tests_can_freeze_hidden_tabs_sooner() {
        assert_eq!(parse(&["--freeze-after", "15", "a.vn"]).unwrap().freeze_after, Some(15));
        assert_eq!(parse(&["a.vn"]).unwrap().freeze_after, None);
        assert!(parse(&["--freeze-after", "soon"]).is_err());
    }

    #[test]
    fn sites_that_may_start_sound_can_be_named() {
        let args = parse(&["--sound-from", "http://127.0.0.2:8017", "a.vn", "--sound-from", "https://b.example"]).unwrap();
        assert_eq!(args.sound_from, ["http://127.0.0.2:8017", "https://b.example"]);
        assert_eq!(args.open, ["a.vn"]);
        assert!(parse(&["--sound-from"]).is_err());
    }

    #[test]
    fn mistakes_are_reported() {
        assert!(parse(&["--window-size", "big"]).is_err());
        assert!(parse(&["--data-dir"]).is_err());
        assert!(parse(&["--trace"]).is_err());
        assert!(parse(&["--frobnicate"]).is_err());
        assert_eq!(parse(&[]).unwrap(), Args::default());
    }
}
