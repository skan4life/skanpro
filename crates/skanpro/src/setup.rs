//! Installing and removing SKANPro (D-078).
//!
//! `SKANPro-Setup.exe` is a release (`pack.rs`): the program with Shield's
//! pack after it. A program that carries a pack shows the installer
//! instead of the browser, whatever its file is called. The person picks a
//! drive (each with its free space) or any folder; everything of SKANPro
//! goes there: the program, Shield's pack, and the `portable` marker that
//! keeps the profile (`data`, with the history, tabs, settings and what the
//! sites keep) beside the program. Nothing lands on C: unless C: was
//! picked. The Start menu gets a shortcut, the desktop one if wanted, and
//! Windows' list of apps learns how to remove it. No administrator is
//! asked for: the default folder is the person's own
//! (`%LOCALAPPDATA%\Programs\SKANPro`, where VS Code and Discord go).
//!
//! Removing (`--uninstall`, which the list of apps runs) asks whether the
//! data goes too, then leaves the deleting to a copy of the program in the
//! temporary folder (`--uninstall-finish`), since a running program cannot
//! delete itself on Windows.

use crate::{incognito, instance, pack, pages, platform, trace, update};
use serde_json::{json, Value};
use skanpro_core::i18n::I18n;
use skanpro_core::omnibox;
use skanpro_core::settings::Settings;
use skanpro_core::paths::DataDirs;
use skanpro_ui::Theme;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Theme as WindowTheme, Window, WindowButtons, WindowId};
use wry::{WebContext, WebView, WebViewBuilder};

/// The folder SKANPro goes in when a drive is picked, and the name a
/// picked folder gets added.
const FOLDER_NAME: &str = "SKANPro";
/// The folder in the temporary folder that the copy removing SKANPro runs from.
const COPY_PREFIX: &str = "SKANPro-uninstall-";

/// A release: this program, when it carries a pack.
pub struct Release {
    pub path: PathBuf,
    pub parts: pack::Parts,
}

/// The release this program is, if it is one.
pub fn this_release() -> Option<Release> {
    let path = std::env::current_exe().ok()?;
    let parts = pack::read_parts(&path).ok()??;
    Some(Release { path, parts })
}

/// The program's file name in a folder SKANPro is installed in.
pub fn program_name() -> &'static str {
    if cfg!(windows) {
        "skanpro.exe"
    } else {
        "skanpro"
    }
}

/// Why installing or removing did not happen.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// A SKANPro runs from that folder: it has to be closed first.
    Running,
    /// The folder cannot be written to.
    NotWritable(String),
    /// Something else, in a few words.
    Other(String),
}

impl Failure {
    /// The word the page shows it by.
    fn kind(&self) -> &'static str {
        match self {
            Failure::Running => "running",
            Failure::NotWritable(_) => "not_writable",
            Failure::Other(_) => "other",
        }
    }

    fn detail(&self) -> String {
        match self {
            Failure::Running => String::new(),
            Failure::NotWritable(why) | Failure::Other(why) => why.clone(),
        }
    }
}

fn io(what: &str) -> impl Fn(std::io::Error) -> Failure + '_ {
    move |e| match e.kind() {
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => Failure::NotWritable(format!("{what}: {e}")),
        _ => Failure::Other(format!("{what}: {e}")),
    }
}

/// Is a SKANPro running from `dir`, on the profile there?
fn running(dir: &Path) -> bool {
    platform::profile_in_use(&instance::name(&dir.join("data")))
}

/// Does `dir` hold an installed SKANPro (its program and its marker)?
pub fn is_installed(dir: &Path) -> bool {
    dir.join(program_name()).is_file() && dir.join("portable").is_file()
}

/// The folder for a folder the person picked: SKANPro's own folder inside
/// it, unless it is one already (or holds SKANPro).
pub fn folder_for(picked: &Path) -> PathBuf {
    let named = picked.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(FOLDER_NAME));
    if named || is_installed(picked) {
        picked.to_path_buf()
    } else {
        picked.join(FOLDER_NAME)
    }
}

/// The folder for a drive: the person's own programs folder on the
/// system's drive, `X:\SKANPro` on any other.
pub fn folder_for_drive(drive: &platform::Drive) -> PathBuf {
    if drive.system {
        platform::default_install_folder()
    } else {
        PathBuf::from(format!("{}:\\{FOLDER_NAME}", drive.letter))
    }
}

/// Puts SKANPro in `dir` from `release`. Installing again over a SKANPro
/// keeps its data and replaces the rest.
pub fn install(release: &Release, dir: &Path, desktop: bool) -> Result<(), Failure> {
    if !dir.is_absolute() {
        return Err(Failure::Other(format!("not a whole path: {}", dir.display())));
    }
    std::fs::create_dir_all(dir).map_err(io("making the folder"))?;
    if running(dir) {
        return Err(Failure::Running);
    }
    let name = program_name();
    let program = dir.join(name);
    let updates = dir.join(update::FOLDER);
    let aside = |what: &str| updates.join(format!("old-{}-{what}", std::process::id()));

    // The program: written beside its place, then moved in.
    let fresh = dir.join(format!("{name}.new"));
    pack::write_program(&release.path, release.parts, &fresh).map_err(io("writing the program"))?;
    if program.exists() {
        std::fs::create_dir_all(&updates).map_err(io("making the folder"))?;
        std::fs::rename(&program, aside(name)).map_err(io("moving the old program aside"))?;
    }
    std::fs::rename(&fresh, &program).map_err(io("putting the program in place"))?;

    // Shield's pack, whole or not at all.
    let unpacking = dir.join("shield.new");
    let _ = std::fs::remove_dir_all(&unpacking);
    pack::unpack(&release.path, release.parts, &unpacking).map_err(io("unpacking Shield's pack"))?;
    let shield = dir.join("shield");
    if shield.exists() {
        std::fs::create_dir_all(&updates).map_err(io("making the folder"))?;
        std::fs::rename(&shield, aside("shield")).map_err(io("moving the old pack aside"))?;
    }
    std::fs::rename(&unpacking, &shield).map_err(io("putting Shield's pack in place"))?;

    // The profile beside the program.
    if !dir.join("portable").exists() {
        std::fs::write(dir.join("portable"), b"").map_err(io("writing the marker"))?;
    }
    std::fs::create_dir_all(dir.join("data")).map_err(io("making the data folder"))?;
    // What was moved aside goes now; what cannot, at the next start.
    update::finish(dir);

    let size_kb = u32::try_from(folder_size(&shield).saturating_add(release.parts.program) / 1024).unwrap_or(u32::MAX);
    // Tests leave the machine's Start menu and list of apps alone.
    if !cfg!(test) {
        if let Err(why) = platform::add_shortcuts(&program, desktop) {
            trace::note(&format!("setup-shortcuts-failed\t{why}"));
        }
        if let Err(why) = platform::register_app(dir, &program, update::VERSION, size_kb) {
            trace::note(&format!("setup-register-failed\t{why}"));
        }
    }
    trace::note(&format!("setup-installed\t{}", dir.display()));
    Ok(())
}

fn folder_size(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .map(|entries| {
            entries.flatten().map(|e| match e.metadata() {
                Ok(m) if m.is_dir() => folder_size(&e.path()),
                Ok(m) => m.len(),
                Err(_) => 0,
            })
            .sum()
        })
        .unwrap_or(0)
}

/// Starts removing the SKANPro in `dir`: a copy of this program in the
/// temporary folder does it once this one has ended. The caller ends.
pub fn uninstall(dir: &Path, remove_data: bool) -> Result<(), Failure> {
    if !is_installed(dir) {
        return Err(Failure::Other(format!("no SKANPro in {}", dir.display())));
    }
    if running(dir) {
        return Err(Failure::Running);
    }
    let helper = std::env::temp_dir().join(format!("{COPY_PREFIX}{}", std::process::id()));
    std::fs::create_dir_all(&helper).map_err(io("the temporary folder"))?;
    let copy = helper.join(program_name());
    std::fs::copy(dir.join(program_name()), &copy).map_err(io("the temporary folder"))?;
    let mut command = std::process::Command::new(&copy);
    command.arg("--uninstall-finish").arg(dir).arg("--wait-for").arg(std::process::id().to_string()).current_dir(&helper);
    if remove_data {
        command.arg("--remove-data");
    }
    command.spawn().map_err(io("starting the remover"))?;
    Ok(())
}

/// Removes the SKANPro in `dir` (run by the copy `uninstall` started, once
/// the program in `dir` has ended): the shortcuts, the entry in the list of
/// apps, the program, Shield's pack, and with `remove_data` the profile.
/// Only what an install puts there: anything else in the folder stays,
/// and so does the folder then.
pub fn finish_uninstall(dir: &Path, remove_data: bool) {
    if !is_installed(dir) {
        return;
    }
    platform::remove_shortcuts(dir);
    platform::unregister_app(dir);
    let name = program_name();
    // The program's file may stay held a moment after the program ended.
    for _ in 0..30 {
        if std::fs::remove_file(dir.join(name)).is_ok() || !dir.join(name).exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    for file in [format!("{name}.new"), "portable".to_string()] {
        let _ = std::fs::remove_file(dir.join(file));
    }
    for folder in ["shield", "shield.new", update::FOLDER] {
        let _ = std::fs::remove_dir_all(dir.join(folder));
    }
    if remove_data {
        // The engine lets go of its files a moment after the program ends.
        incognito::remove(&dir.join("data"));
    }
    let _ = std::fs::remove_dir(dir);
    trace::note(&format!("setup-removed\t{}", dir.display()));
}

/// The copy `uninstall` put in the temporary folder takes its own folder
/// away once it has ended. Only such a folder: a program started from
/// anywhere else leaves its folder where it is.
pub fn remove_own_copy() {
    let Some(own) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf)) else { return };
    if is_uninstall_copy(&own, &std::env::temp_dir()) {
        platform::delete_when_gone(&own);
    }
}

fn is_uninstall_copy(folder: &Path, temp: &Path) -> bool {
    let named = folder.file_name().is_some_and(|name| name.to_string_lossy().starts_with(COPY_PREFIX));
    let whole = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    named && folder.parent().is_some_and(|parent| whole(parent) == whole(temp))
}

// ----- the window -----

/// What the window is for.
pub enum Mode {
    Install(Release),
    Uninstall(PathBuf),
}

#[derive(Debug)]
enum Event {
    /// A message from the page.
    Ipc(String),
    /// The folder dialog's answer.
    Picked(Option<PathBuf>),
    /// Installing ended.
    Done(Result<(), Failure>),
}

struct Setup {
    mode: Mode,
    proxy: EventLoopProxy<Event>,
    i18n: I18n,
    /// The engine's profile for this window: a fresh temporary folder.
    profile: DataDirs,
    context: Option<WebContext>,
    window: Option<Rc<Window>>,
    view: Option<WebView>,
    /// Where SKANPro is going, while it is being installed ...
    pending: Option<PathBuf>,
    /// ... and where it went, once it is there.
    installed: Option<PathBuf>,
    busy: bool,
}

/// Shows the installer, or the remover, until the person is done.
pub fn run(mode: Mode) {
    platform::init();
    let Ok(event_loop) = EventLoop::<Event>::with_user_event().build() else { return };
    // The words of the profile being removed, else Vietnamese (SKANPro's own).
    let language = match &mode {
        Mode::Uninstall(dir) => Settings::load(&DataDirs { root: dir.join("data") }.settings()).language,
        Mode::Install(_) => "vi".to_string(),
    };
    let profile = incognito::folder();
    let mut setup = Setup {
        mode,
        proxy: event_loop.create_proxy(),
        i18n: I18n::new(&language),
        context: Some(WebContext::new(Some(profile.root.clone()))),
        profile,
        window: None,
        view: None,
        pending: None,
        installed: None,
        busy: false,
    };
    let _ = event_loop.run_app(&mut setup);
    setup.view = None;
    setup.context = None;
    incognito::remove(&setup.profile.root);
}

/// The installer's page where its window shows it: `skanpro://localhost/setup`,
/// or on Windows, where wry serves it, `https://skanpro.localhost/setup`.
fn is_setup_page(url: &str) -> bool {
    let rest = url.strip_prefix(omnibox::INTERNAL_PREFIX).or_else(|| if cfg!(windows) { url.strip_prefix("https://skanpro.localhost/") } else { None });
    rest.and_then(|rest| rest.split(['?', '#']).next()) == Some("setup")
}

impl Setup {
    fn open(&mut self, el: &ActiveEventLoop) -> Result<(), String> {
        let title = self.i18n.t(if matches!(self.mode, Mode::Install(_)) { "setup.title" } else { "uninstall.title" });
        let size = if matches!(self.mode, Mode::Install(_)) { (620.0, 520.0) } else { (520.0, 340.0) };
        let attrs = Window::default_attributes()
            .with_title(title)
            .with_inner_size(LogicalSize::new(size.0, size.1))
            .with_resizable(false)
            .with_enabled_buttons(WindowButtons::MINIMIZE | WindowButtons::CLOSE)
            .with_visible(false);
        let window = Rc::new(el.create_window(platform::window_attributes(attrs)).map_err(|e| e.to_string())?);
        let dark = window.theme() == Some(WindowTheme::Dark);
        let background = if dark { Theme::dark() } else { Theme::light() }.bg_top;
        let proxy = self.proxy.clone();
        let context = self.context.as_mut().ok_or("no engine profile")?;
        // On Windows wry serves the page at https://skanpro.localhost/ here
        // (`is_setup_page`): this window's throwaway profile has no
        // extensions, so it needs no scheme of its own (D-080).
        let view = platform::configure_setup_view(WebViewBuilder::new_with_web_context(context))
            .with_url(omnibox::internal_url("setup"))
            .with_custom_protocol("skanpro".into(), |_id, request| pages::respond(&request))
            .with_background_color((background.0, background.1, background.2, 255))
            .with_devtools(false)
            .with_hotkeys_zoom(false)
            .with_ipc_handler(move |request| {
                // Only the page of ours this window shows may speak.
                if is_setup_page(&request.uri().to_string()) {
                    let _ = proxy.send_event(Event::Ipc(request.into_body()));
                }
            })
            .with_navigation_handler(|url| is_setup_page(&url))
            .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
            .build(&*window)
            .map_err(|e| e.to_string())?;
        window.set_visible(true);
        let _ = view.focus();
        self.window = Some(window);
        self.view = Some(view);
        trace::note(&format!("setup-window\t{}", if matches!(self.mode, Mode::Install(_)) { "install" } else { "uninstall" }));
        Ok(())
    }

    fn eval(&self, script: &str) {
        if let Some(view) = &self.view {
            let _ = view.evaluate_script(script);
        }
    }

    /// Everything the page needs (`pages.js`, `render.setup`).
    fn boot(&self) {
        let dark = self.window.as_ref().and_then(|w| w.theme()) == Some(WindowTheme::Dark);
        let mut theme = if dark { Theme::dark() } else { Theme::light() };
        if let Some(accent) = platform::accent(dark) {
            theme.set_accent(accent);
        }
        let css = |c: skanpro_ui::Rgba| format!("rgba({},{},{},{:.3})", c.0, c.1, c.2, f32::from(c.3) / 255.0);
        let a = theme.accent;
        let luma = 0.2126 * f32::from(a.0) + 0.7152 * f32::from(a.1) + 0.0722 * f32::from(a.2);
        let drives = platform::drives();
        let suggest: serde_json::Map<String, Value> = drives.iter().map(|d| (d.letter.clone(), Value::String(folder_for_drive(d).to_string_lossy().into_owned()))).collect();
        let registered = platform::registered_folder().filter(|dir| is_installed(dir));
        let (mode, folder) = match &self.mode {
            Mode::Install(_) => ("install", registered.clone().unwrap_or_else(platform::default_install_folder)),
            Mode::Uninstall(dir) => ("uninstall", dir.clone()),
        };
        let data = json!({
            "lang": self.i18n.lang(),
            "strings": serde_json::from_str::<Value>(&self.i18n.json()).unwrap_or(Value::Null),
            "version": update::VERSION,
            "theme": {
                "dark": theme.dark,
                "bg": css(theme.bg_top),
                "surface": css(theme.chip),
                "ink": css(theme.ink),
                "ink2": css(theme.ink2),
                "ink3": css(theme.ink3),
                "hairline": css(theme.hairline),
                "hover": css(theme.hover),
                "accent": css(a),
                "danger": css(theme.danger),
                "on_accent": if luma > 150.0 { "#101014" } else { "#FFFFFF" },
            },
            "settings": { "reduce_motion": false },
            "features": {},
            "setup": {
                "mode": mode,
                "drives": drives,
                "suggest": suggest,
                "folder": folder,
                "installed": registered,
                "pick": platform::has_file_dialogs(),
                "done": self.installed,
            },
        });
        self.eval(&format!("window.__skanproBoot({data});"));
    }

    fn on_message(&mut self, el: &ActiveEventLoop, body: &str) {
        let Ok(message) = serde_json::from_str::<Value>(body) else { return };
        let text = |key: &str| message.get(key).and_then(Value::as_str).map(str::to_string);
        match text("t").as_deref() {
            Some("page.hello") => {
                trace::note("setup-page");
                self.boot();
            }
            // Where the page's buttons are (`pages.js`, `reportSetup`): for
            // the Windows checks, which press them.
            Some("setup.parts") => {
                if let Some(parts) = message.get("parts") {
                    trace::note(&format!("setup-parts\t{parts}"));
                }
            }
            Some("setup.pick") => {
                let Some(window) = &self.window else { return };
                let start = text("folder").map(PathBuf::from).and_then(|f| f.parent().map(Path::to_path_buf)).unwrap_or_default();
                let proxy = self.proxy.clone();
                platform::pick_folder(window, &start, Box::new(move |picked| {
                    let _ = proxy.send_event(Event::Picked(picked));
                }));
            }
            Some("setup.install") if !self.busy => {
                let Mode::Install(release) = &self.mode else { return };
                let Some(folder) = text("folder").map(PathBuf::from) else { return };
                let desktop = message.get("desktop").and_then(Value::as_bool).unwrap_or(true);
                self.busy = true;
                self.installed = None;
                self.pending = Some(folder.clone());
                let (path, parts) = (release.path.clone(), release.parts);
                let proxy = self.proxy.clone();
                std::thread::spawn(move || {
                    let done = install(&Release { path, parts }, &folder, desktop);
                    let _ = proxy.send_event(Event::Done(done));
                });
            }
            Some("setup.open") => {
                if let Some(dir) = &self.installed {
                    let _ = std::process::Command::new(dir.join(program_name())).current_dir(dir).spawn();
                }
                el.exit();
            }
            Some("setup.close") => el.exit(),
            Some("uninstall.go") if !self.busy => {
                let Mode::Uninstall(dir) = &self.mode else { return };
                let remove_data = message.get("remove_data").and_then(Value::as_bool).unwrap_or(false);
                match uninstall(dir, remove_data) {
                    Ok(()) => el.exit(),
                    Err(failure) => self.tell_done(Err(failure)),
                }
            }
            _ => {}
        }
    }

    fn tell_done(&self, result: Result<(), Failure>) {
        let said = match &result {
            Ok(()) => json!({ "ok": true, "folder": self.installed }),
            Err(failure) => json!({ "ok": false, "why": failure.kind(), "detail": failure.detail() }),
        };
        self.eval(&format!("window.__setupDone && window.__setupDone({said});"));
    }
}

impl ApplicationHandler<Event> for Setup {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(e) = self.open(el) {
                eprintln!("skanpro: could not open the installer: {e}");
                el.exit();
            }
        }
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: Event) {
        match event {
            Event::Ipc(body) => self.on_message(el, &body),
            Event::Picked(Some(picked)) => {
                let folder = folder_for(&picked);
                self.eval(&format!("window.__setupFolder && window.__setupFolder({});", json!(folder)));
            }
            Event::Picked(None) => {}
            Event::Done(result) => {
                trace::note(&format!("setup-done\t{}", result.as_ref().map_or_else(|failure| failure.kind(), |()| "ok")));
                self.busy = false;
                if result.is_ok() {
                    self.installed = self.pending.take();
                }
                self.tell_done(result);
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            // Not while files are being written.
            WindowEvent::CloseRequested if !self.busy => el.exit(),
            WindowEvent::Resized(size) => {
                if let Some(view) = &self.view {
                    let _ = view.set_bounds(wry::Rect { position: winit::dpi::PhysicalPosition::new(0, 0).into(), size: size.into() });
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        platform::pump();
        let wait = platform::idle_wait().unwrap_or(Duration::from_millis(250));
        el.set_control_flow(ControlFlow::WaitUntil(std::time::Instant::now() + wait));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-setup-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_release(dir: &Path, program: &[u8]) -> Release {
        let path = dir.join("SKANPro-Setup.exe");
        std::fs::write(&path, pack::build(program, &[("resources.json", b"{}"), ("lists/easylist.txt", b"||ads^")])).unwrap();
        let parts = pack::read_parts(&path).unwrap().unwrap();
        Release { path, parts }
    }

    #[test]
    fn only_the_installers_own_page_may_speak_in_its_window() {
        assert!(is_setup_page("skanpro://localhost/setup"));
        assert!(is_setup_page("skanpro://localhost/setup?x#y"));
        assert_eq!(is_setup_page("https://skanpro.localhost/setup"), cfg!(windows));
        assert!(!is_setup_page("skanpro://localhost/settings"));
        assert!(!is_setup_page("skanpro://localhost/setupx"));
        assert!(!is_setup_page("https://skanpro.localhost.evil.example/setup"));
        assert!(!is_setup_page("https://evil.example/setup"));
    }

    #[test]
    fn installing_puts_everything_in_the_folder_picked() {
        let dir = folder("install");
        let release = make_release(&dir, b"the program");
        let target = dir.join("D").join("SKANPro");
        install(&release, &target, true).unwrap();
        assert_eq!(std::fs::read(target.join(program_name())).unwrap(), b"the program");
        assert_eq!(std::fs::read(target.join("shield/lists/easylist.txt")).unwrap(), b"||ads^");
        assert!(target.join("portable").is_file() && target.join("data").is_dir());
        assert!(is_installed(&target));
        // The profile there is where the browser keeps its data.
        std::fs::write(target.join("data/history.json"), b"[]").unwrap();

        // Again, over it: the program and the pack are new, the data stays.
        let newer = make_release(&dir, b"the program, newer");
        install(&newer, &target, false).unwrap();
        assert_eq!(std::fs::read(target.join(program_name())).unwrap(), b"the program, newer");
        assert_eq!(std::fs::read(target.join("data/history.json")).unwrap(), b"[]");
        assert!(!target.join("shield.new").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn removing_takes_only_what_installing_put_there() {
        let dir = folder("remove");
        let release = make_release(&dir, b"the program");
        let target = dir.join("Games");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("save.dat"), b"someone else's").unwrap();
        install(&release, &target, true).unwrap();
        finish_uninstall(&target, false);
        assert!(std::env::current_exe().unwrap().exists(), "the folder of the program removing stays");
        assert!(!target.join(program_name()).exists() && !target.join("shield").exists() && !target.join("portable").exists());
        assert!(target.join("data").is_dir(), "the data stays unless asked");
        assert_eq!(std::fs::read(target.join("save.dat")).unwrap(), b"someone else's");

        install(&release, &target, true).unwrap();
        finish_uninstall(&target, true);
        assert!(!target.join("data").exists());
        assert!(target.join("save.dat").exists(), "the folder stays: it is not only ours");

        // A folder without SKANPro in it is left alone.
        let other = dir.join("Other");
        std::fs::create_dir_all(other.join("data")).unwrap();
        finish_uninstall(&other, true);
        assert!(other.join("data").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_copy_in_the_temporary_folder_takes_its_folder_away() {
        let temp = folder("copy");
        let copy = temp.join(format!("{COPY_PREFIX}42"));
        std::fs::create_dir_all(&copy).unwrap();
        assert!(is_uninstall_copy(&copy, &temp));
        assert!(!is_uninstall_copy(&temp.join("SKANPro"), &temp), "an installed SKANPro's folder");
        assert!(!is_uninstall_copy(&copy, &temp.join("elsewhere")), "a folder of that name elsewhere");
        let exe = std::env::current_exe().unwrap();
        assert!(!is_uninstall_copy(exe.parent().unwrap(), &std::env::temp_dir()), "the tests' own folder");
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn a_picked_folder_gets_a_folder_of_its_own() {
        assert_eq!(folder_for(Path::new("/media/d")), Path::new("/media/d/SKANPro"));
        assert_eq!(folder_for(Path::new("/media/d/skanpro")), Path::new("/media/d/skanpro"));
        let drive = platform::Drive { letter: "D".into(), label: String::new(), free: 1, total: 2, system: false, removable: false };
        assert_eq!(folder_for_drive(&drive), PathBuf::from("D:\\SKANPro"));
        let system = platform::Drive { system: true, ..drive };
        assert_eq!(folder_for_drive(&system), platform::default_install_folder());
    }

    #[test]
    fn a_folder_that_is_not_whole_is_refused() {
        let dir = folder("relative");
        let release = make_release(&dir, b"p");
        assert!(matches!(install(&release, Path::new("SKANPro"), true), Err(Failure::Other(_))));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
