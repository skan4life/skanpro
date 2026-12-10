//! SKANPro: a fast, light web browser. Start with CLAUDE.md and docs/.

// A release build on Windows is a GUI program: no console window behind it.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod bigicon;
mod dislikes;
mod download;
mod ending;
mod ext;
mod feedback;
mod incognito;
mod instance;
mod keys;
mod lens;
mod menus;
mod pack;
mod pages;
mod platform;
mod present;
mod setup;
mod shield;
mod suggest;
mod tasks;
mod trace;
mod update;
mod video;
// (Only WebView2 makes anything wait for a script; the tests run everywhere.)
#[cfg(any(windows, test))]
mod waits;
mod wallpaper;
mod web;
// (The fault this is for is WebView2's.)
#[cfg(any(windows, test))]
mod workers;

use skanpro_core::paths::DataDirs;
use skanpro_core::TabId;
use std::path::PathBuf;
use std::time::{Duration, Instant};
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
    /// A site's own big icon for the new tab page's tile, as PNG, or that
    /// none was found (`bigicon.rs`, D-131).
    SiteIcon(String, Option<Vec<u8>>),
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
    /// The folder or file of an extension of the person's own, picked on
    /// the extensions page (D-180), if one was.
    ExtPicked(Option<PathBuf>),
    /// Where the person said a download goes (`None`: nowhere).
    SavedAs(u64, Option<PathBuf>),
    /// The engine is done clearing its data, and whether it could.
    Cleared(bool),
    /// The engine dropped a refused page's cookies, or could not say which
    /// it sends (D-145).
    #[cfg_attr(not(windows), allow(dead_code))]
    CookiesTrimmed(TabId, app::cookies::Asked, Option<skanpro_core::cookie_fix::Trimmed>),
    /// The history page's search, looked up in the archive too (D-146).
    HistoryFound(TabId, app::archive::Found),
    /// Finished downloads whose files are no longer where they were saved
    /// (looked for away from the main thread: a disk may be asleep).
    Missing(Vec<u64>),
    /// The engine's processes, measured, to see which pages out of sight
    /// keep the processor busy (D-086).
    Busy(Vec<tasks::ProcessUse>),
    /// The engine froze a hidden tab's page (true), or would not (D-086).
    Frozen(TabId, bool),
    /// The updater has news (D-078).
    Update(update::News),
    /// The worker that fetches extensions has news (D-079).
    Extensions(Box<ext::News>),
    /// An extension's answer from the engine: what it did with a call
    /// (`app/extensions.rs` keeps the calls apart by number).
    Engine(u64, ext::EngineAnswer),
    /// Something happened in an extension's window, the one of this number.
    Popup(u64, web::PopupEvent),
    /// The new tab page's picture was found, or not (D-081).
    Wallpaper(wallpaper::News),
    /// Saved passwords: Windows Hello's answer, other browsers found or
    /// read, where to write the passwords out (D-110, D-111).
    Passwords(app::PwNews),
    /// Looking for a page's video, and downloading it (D-120).
    Video(video::News),
    /// A search with Google Lens from a tab's page went a step further (D-089).
    Lens(TabId, Box<lens::Step>),
    /// What a tab's page did with a pin's press handed to it (D-200,
    /// `app/pin_link.rs`): the press's number and the script's answer.
    PinLink(TabId, u64, Option<String>),
    /// The feedback corner: a picture made ready, or the form sent (D-190).
    Feedback(Box<feedback::News>),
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
    /// Let a hidden tab nap (its page frozen) after so many seconds
    /// instead of five (D-086). For tests, which compare.
    pub freeze_after: Option<u64>,
    /// Let quiet pages out of sight nap as well as busy ones (D-086). For
    /// measuring what that would save, and that the pages kept awake for
    /// what they do stay awake.
    pub nap_quiet: bool,
    /// Look for updates in this feed instead of SKANPro's own (D-078). For
    /// tests: a feed named here is looked at three seconds after the start,
    /// `--no-updates` or not.
    pub update_feed: Option<String>,
    /// The public key, 64 hex digits, that signs that feed. Only for a
    /// feed on this computer.
    pub update_key: Option<String>,
    /// Wait for the program with this process id to end, and for its
    /// engine to let go of the profile, before starting: it is the version
    /// this one replaces (`update.rs`).
    pub wait_for: Option<u32>,
    /// This start follows an update: the tabs open again, whatever the
    /// setting says.
    pub after_update: bool,
    /// Install the release this program is into this folder, without a
    /// window (`setup.rs`).
    pub install_to: Option<PathBuf>,
    /// With `--install-to`: no shortcut on the desktop.
    pub no_desktop_shortcut: bool,
    /// Take SKANPro off this computer (Windows' list of apps asks so).
    pub uninstall: bool,
    /// With `--uninstall`: no window, and the data stays unless
    /// `--remove-data` says otherwise.
    pub quiet: bool,
    /// With `--uninstall`: also delete the history, tabs, settings and
    /// what sites keep.
    pub remove_data: bool,
    /// The last part of uninstalling this folder, done by a copy of the
    /// program outside it once the program in it has ended.
    pub uninstall_finish: Option<PathBuf>,
    /// A store of extensions on this computer (`http://127.0.0.1:PORT/store/`)
    /// beside the Chrome Web Store and Edge Add-ons (D-079). For tests.
    pub extension_store: Option<String>,
    /// Bing's feed of the picture of the day, on this computer
    /// (`http://127.0.0.1:PORT/...`), in place of Bing's own (D-081). For
    /// tests.
    pub wallpaper_feed: Option<String>,
    /// Send the feedback corner's form here instead of to SKANPro's relay
    /// (D-190). For tests, with a server of their own.
    pub feedback_to: Option<String>,
    /// Pace the shell's frames with a timer at the screen's rate, as before
    /// D-085, even where the system says when the screen refreshes. For
    /// measurements, which compare the two.
    pub frame_timer: bool,
    /// The options as given, for starting the next version the same way
    /// (`update.rs`): all but what to open and what concerns this start
    /// alone.
    pub kept: Vec<String>,
}

/// What an option that takes a value says when the value is missing.
fn needs_value(flag: &str) -> Option<&'static str> {
    Some(match flag {
        "--data-dir" => "--data-dir needs a folder",
        "--window-size" => "--window-size needs WIDTHxHEIGHT",
        "--trace" => "--trace needs a file",
        "--sound-from" => "--sound-from needs a site, for example https://example.com",
        "--freeze-after" => "--freeze-after needs a number of seconds",
        "--update-feed" => "--update-feed needs an address",
        "--update-key" => "--update-key needs 64 hex digits",
        "--wait-for" => "--wait-for needs a process id",
        "--install-to" => "--install-to needs a folder",
        "--uninstall-finish" => "--uninstall-finish needs a folder",
        "--extension-store" => "--extension-store needs an address on this computer",
        "--wallpaper-feed" => "--wallpaper-feed needs an address on this computer",
        "--feedback-to" => "--feedback-to needs an address",
        _ => return None,
    })
}

/// Options that concern one start alone: never passed on to the next
/// version.
const THIS_START_ONLY: [&str; 8] = ["--wait-for", "--after-update", "--install-to", "--no-desktop-shortcut", "--uninstall", "--quiet", "--remove-data", "--uninstall-finish"];

impl Args {
    fn parse(mut args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut out = Self::default();
        while let Some(arg) = args.next() {
            let value = match needs_value(&arg) {
                Some(missing) => args.next().ok_or(missing)?,
                None => String::new(),
            };
            match arg.as_str() {
                "--data-dir" => out.data_dir = Some(value.clone().into()),
                "--window-size" => {
                    let size = value.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    out.window_size = Some(size.ok_or("--window-size needs WIDTHxHEIGHT, for example 1280x800")?);
                }
                "--trace" => out.trace = Some(value.clone().into()),
                "--no-updates" => out.no_updates = true,
                "--incognito" => out.incognito = true,
                "--sound-from" => out.sound_from.push(value.clone()),
                "--freeze-after" => out.freeze_after = Some(value.parse().map_err(|_| "--freeze-after needs a number of seconds")?),
                "--update-feed" => out.update_feed = Some(value.clone()),
                "--update-key" => out.update_key = Some(value.clone()),
                "--wait-for" => out.wait_for = Some(value.parse().map_err(|_| "--wait-for needs a process id")?),
                "--after-update" => out.after_update = true,
                "--install-to" => out.install_to = Some(value.clone().into()),
                "--no-desktop-shortcut" => out.no_desktop_shortcut = true,
                "--uninstall" => out.uninstall = true,
                "--quiet" => out.quiet = true,
                "--remove-data" => out.remove_data = true,
                "--uninstall-finish" => out.uninstall_finish = Some(value.clone().into()),
                "--extension-store" => out.extension_store = Some(value.clone()),
                "--wallpaper-feed" => out.wallpaper_feed = Some(value.clone()),
                "--feedback-to" => out.feedback_to = Some(value.clone()),
                "--frame-timer" => out.frame_timer = true,
                "--nap-quiet" => out.nap_quiet = true,
                flag if flag.starts_with("--") => return Err(format!("unknown option {flag}")),
                _ => {
                    out.open.push(arg);
                    continue;
                }
            }
            if !THIS_START_ONLY.contains(&arg.as_str()) {
                out.kept.push(arg.clone());
                if needs_value(&arg).is_some() {
                    out.kept.push(value);
                }
            }
        }
        Ok(out)
    }
}

/// How long a start waits at most for the engine of the SKANPro before it
/// to end (D-144).
const ENGINE_LEFT_WAIT: Duration = Duration::from_secs(5);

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
    // Removing SKANPro, its last part: done by a copy outside its folder
    // once the program there has ended (`setup.rs`).
    if let Some(dir) = &args.uninstall_finish {
        if let Some(pid) = args.wait_for {
            platform::wait_for_exit(pid, Duration::from_secs(60));
        }
        setup::finish_uninstall(dir, args.remove_data);
        setup::remove_own_copy();
        return;
    }
    if args.uninstall {
        let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from)) else { std::process::exit(1) };
        if !args.quiet {
            setup::run(setup::Mode::Uninstall(dir));
            return;
        }
        if let Err(failure) = setup::uninstall(&dir, args.remove_data) {
            eprintln!("skanpro: SKANPro was not removed: {failure:?}");
            std::process::exit(1);
        }
        return;
    }
    // A program that carries Shield's pack is SKANPro-Setup.exe: it
    // installs, with a window or (`--install-to`) without.
    if let Some(release) = setup::this_release() {
        let Some(dir) = &args.install_to else {
            setup::run(setup::Mode::Install(release));
            return;
        };
        if let Err(failure) = setup::install(&release, dir, !args.no_desktop_shortcut) {
            eprintln!("skanpro: SKANPro was not installed: {failure:?}");
            trace::note(&format!("setup-failed\t{failure:?}"));
            std::process::exit(1);
        }
        return;
    }
    if args.install_to.is_some() {
        eprintln!("skanpro: --install-to is for SKANPro-Setup.exe, which carries what is installed");
        std::process::exit(2);
    }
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
        ending::reached(ending::LOOP_ENDED);
        drop(app);
        incognito::remove(&dirs.root);
        if let Err(error) = result {
            eprintln!("skanpro: {error}");
            std::process::exit(1);
        }
        ending::now();
    }
    // One SKANPro per profile. If another one has this profile, it takes
    // what this start was asked to open, and this start is over.
    let dirs = home;
    let _ = std::fs::create_dir_all(&dirs.root);
    // The version this one replaces is closing: its profile is free once
    // it has gone (D-078).
    if let Some(pid) = args.wait_for {
        let waited = update::wait_until_gone(pid, &dirs.webview(), Duration::from_secs(30));
        trace::note(&format!("waited-for-old\t{}", waited.as_millis()));
    }
    let name = instance::name(&dirs.root);
    if !platform::claim_profile(&name, &args.open) {
        trace::note("handed-over");
        return;
    }
    // The engine of the SKANPro that had this profile until a moment ago
    // may still be on its way out (D-144).
    let waited = update::wait_for_engine(&dirs.webview(), ENGINE_LEFT_WAIT);
    if waited >= Duration::from_millis(50) {
        trace::note(&format!("engine-left-over\t{}", waited.as_millis()));
    }
    // What an update left to do, before Shield reads its pack.
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from)) {
        if let Some(from) = update::finish(&dir) {
            trace::note(&format!("updated\t{from}\t{}", update::VERSION));
            platform::set_registered_version(&dir, update::VERSION);
        }
    }
    platform::init();
    let event_loop = EventLoop::<UserEvent>::with_user_event().build().expect("the event loop starts");
    platform::listen(&name, event_loop.create_proxy());
    let mut app = app::App::new(args, dirs, event_loop.create_proxy());
    let result = event_loop.run_app(&mut app);
    ending::reached(ending::LOOP_ENDED);
    drop(app);
    if let Err(error) = result {
        eprintln!("skanpro: {error}");
        std::process::exit(1);
    }
    ending::now();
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
        assert!(parse(&["--nap-quiet"]).unwrap().nap_quiet);
        assert!(!parse(&["a.vn"]).unwrap().nap_quiet);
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
    fn the_next_version_starts_with_the_same_options() {
        let args = parse(&["--data-dir", "D:/p", "a.vn", "--trace", "t.txt", "--wait-for", "77", "--after-update", "--no-updates", "b.vn"]).unwrap();
        assert_eq!(args.kept, ["--data-dir", "D:/p", "--trace", "t.txt", "--no-updates"]);
        assert_eq!((args.wait_for, args.after_update), (Some(77), true));
        assert_eq!(args.open, ["a.vn", "b.vn"]);
        let args = parse(&["--update-feed", "http://127.0.0.1:9/latest.json", "--update-key", "ab"]).unwrap();
        assert_eq!(args.kept, ["--update-feed", "http://127.0.0.1:9/latest.json", "--update-key", "ab"]);
        assert!(parse(&["--wait-for", "me"]).is_err());
    }

    #[test]
    fn frames_can_be_paced_by_the_old_timer_for_measuring() {
        assert!(!parse(&[]).unwrap().frame_timer);
        let args = parse(&["--frame-timer", "--trace", "t.txt"]).unwrap();
        assert!(args.frame_timer);
        assert_eq!(args.kept, ["--frame-timer", "--trace", "t.txt"]);
    }

    #[test]
    fn installing_and_uninstalling_have_their_options() {
        let args = parse(&["--install-to", "D:/SKANPro", "--no-desktop-shortcut"]).unwrap();
        assert_eq!((args.install_to, args.no_desktop_shortcut), (Some(PathBuf::from("D:/SKANPro")), true));
        let args = parse(&["--uninstall", "--quiet", "--remove-data"]).unwrap();
        assert!(args.uninstall && args.quiet && args.remove_data);
        assert!(args.kept.is_empty());
        assert!(parse(&["--install-to"]).is_err());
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
