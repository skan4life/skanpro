//! Downloads with WebView2 (D-073), and what goes with them: the folder
//! and "save as" dialogs, opening a downloaded file or the folder it is
//! in, and clearing what the engine keeps of the pages.
//!
//! The engine's own download box stays hidden (`SetHandled`); SKANPro's
//! list shows what each download does. Every call into the engine happens
//! on the window's thread; the dialogs run on threads of their own so the
//! window goes on drawing behind them.

use crate::download::{Action, News, Rule};
use crate::platform::Clear;
use skanpro_core::downloads::State;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Deferral, ICoreWebView2DownloadOperation, ICoreWebView2DownloadStartingEventArgs, ICoreWebView2Profile2, ICoreWebView2_13, ICoreWebView2_4,
    COREWEBVIEW2_BROWSING_DATA_KINDS, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE,
    COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED, COREWEBVIEW2_DOWNLOAD_STATE, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
};
use webview2_com::{take_pwstr, BytesReceivedChangedEventHandler, ClearBrowsingDataCompletedHandler, DownloadStartingEventHandler, StateChangedEventHandler};
use windows::core::{Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IBindCtx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, ILCreateFromPathW, ILFree, SHCreateItemFromParsingName, SHGetKnownFolderPath, SHOpenFolderAndSelectItems,
    ShellExecuteW, FOLDERID_Downloads, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, KF_FLAG_DEFAULT, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use winit::window::Window;
use wry::{WebView, WebViewExtWindows};

/// How often a download's progress is passed on, at most: the engine says
/// so for every few kilobytes.
const PROGRESS_EVERY: Duration = Duration::from_millis(150);

/// The downloads of all views (one per browser, with the engine).
pub struct Downloads {
    rule: RefCell<Rule>,
    news: Box<dyn Fn(News)>,
    next: Cell<u64>,
    /// Downloads the engine still has, by key: running, paused, or failed
    /// in a way that may go on.
    going: RefCell<HashMap<u64, ICoreWebView2DownloadOperation>>,
    /// Downloads waiting for the person to say where they go.
    asking: RefCell<HashMap<u64, Asking>>,
}

struct Asking {
    args: ICoreWebView2DownloadStartingEventArgs,
    deferral: ICoreWebView2Deferral,
    operation: ICoreWebView2DownloadOperation,
    url: String,
}

impl Downloads {
    pub fn new(news: Box<dyn Fn(News)>) -> Rc<Self> {
        Rc::new(Self { rule: RefCell::new(Rule::default()), news, next: Cell::new(1), going: RefCell::default(), asking: RefCell::default() })
    }

    pub fn set_rule(&self, rule: Rule) {
        *self.rule.borrow_mut() = rule;
    }

    /// Hear the downloads a view starts.
    pub unsafe fn listen(self: &Rc<Self>, core: &ICoreWebView2) -> windows::core::Result<()> {
        unsafe {
            let weak = Rc::downgrade(self);
            let mut token = 0i64;
            core.cast::<ICoreWebView2_4>()?.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    let (Some(args), Some(this)) = (args, weak.upgrade()) else { return Ok(()) };
                    this.starting(&args)
                })),
                &mut token,
            )?;
            Ok(())
        }
    }

    unsafe fn starting(self: &Rc<Self>, args: &ICoreWebView2DownloadStartingEventArgs) -> windows::core::Result<()> {
        unsafe {
            // Ours to show, not the engine's box.
            args.SetHandled(true)?;
            let operation = args.DownloadOperation()?;
            let mut text = PWSTR::null();
            operation.Uri(&mut text)?;
            let url = take_pwstr(text);
            let mut text = PWSTR::null();
            args.ResultFilePath(&mut text)?;
            let suggested = PathBuf::from(take_pwstr(text));
            let key = self.next.get();
            self.next.set(key + 1);
            let rule = self.rule.borrow().clone();
            let target = rule.target(&suggested);
            if rule.ask {
                let deferral = args.GetDeferral()?;
                self.asking.borrow_mut().insert(key, Asking { args: args.clone(), deferral, operation, url });
                (self.news)(News::Ask { key, suggested: target });
            } else {
                args.SetResultFilePath(&HSTRING::from(target.as_os_str()))?;
                self.follow(key, operation, url, target)?;
            }
            Ok(())
        }
    }

    /// The person said where the file goes (`None`: nowhere).
    pub fn answer(self: &Rc<Self>, key: u64, path: Option<PathBuf>) {
        let Some(asking) = self.asking.borrow_mut().remove(&key) else { return };
        unsafe {
            let result = match path {
                Some(path) => asking.args.SetResultFilePath(&HSTRING::from(path.as_os_str())).and_then(|()| self.follow(key, asking.operation, asking.url, path)),
                None => asking.args.SetCancel(true),
            };
            if let Err(e) = result {
                eprintln!("skanpro: the download could not be started: {e}");
                let _ = asking.args.SetCancel(true);
            }
            let _ = asking.deferral.Complete();
        }
    }

    unsafe fn follow(self: &Rc<Self>, key: u64, operation: ICoreWebView2DownloadOperation, url: String, path: PathBuf) -> windows::core::Result<()> {
        unsafe {
            let mut total = 0i64;
            operation.TotalBytesToReceive(&mut total)?;
            (self.news)(News::Started { key, url, path, total: total.max(0) as u64 });
            let mut token = 0i64;

            let (weak, last) = (Rc::downgrade(self), Cell::new(None::<Instant>));
            operation.add_BytesReceivedChanged(
                &BytesReceivedChangedEventHandler::create(Box::new(move |operation, _| {
                    let (Some(operation), Some(this)) = (operation, weak.upgrade()) else { return Ok(()) };
                    if last.get().is_some_and(|at| at.elapsed() < PROGRESS_EVERY) {
                        return Ok(());
                    }
                    last.set(Some(Instant::now()));
                    this.progress(key, &operation)
                })),
                &mut token,
            )?;

            let weak: Weak<Self> = Rc::downgrade(self);
            operation.add_StateChanged(
                &StateChangedEventHandler::create(Box::new(move |operation, _| {
                    let (Some(operation), Some(this)) = (operation, weak.upgrade()) else { return Ok(()) };
                    this.progress(key, &operation)?;
                    let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
                    operation.State(&mut state)?;
                    let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                    operation.InterruptReason(&mut reason)?;
                    let mut text = PWSTR::null();
                    let path = operation.ResultFilePath(&mut text).ok().map(|()| PathBuf::from(take_pwstr(text))).filter(|p| !p.as_os_str().is_empty());
                    let (state, why) = match state {
                        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => (State::Done, String::new()),
                        COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS => (State::Running, String::new()),
                        _ if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => (State::Paused, String::new()),
                        _ if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => (State::Cancelled, String::new()),
                        _ => (State::Failed, reason_name(reason)),
                    };
                    if matches!(state, State::Done | State::Cancelled) {
                        this.going.borrow_mut().remove(&key);
                    }
                    (this.news)(News::State { key, state, reason: why, path });
                    Ok(())
                })),
                &mut token,
            )?;
            self.going.borrow_mut().insert(key, operation);
            Ok(())
        }
    }

    unsafe fn progress(&self, key: u64, operation: &ICoreWebView2DownloadOperation) -> windows::core::Result<()> {
        unsafe {
            let (mut received, mut total) = (0i64, 0i64);
            operation.BytesReceived(&mut received)?;
            operation.TotalBytesToReceive(&mut total)?;
            (self.news)(News::Progress { key, received: received.max(0) as u64, total: total.max(0) as u64 });
            Ok(())
        }
    }

    /// Pause, go on with, or cancel a download. False when the engine
    /// no longer has it, or cannot.
    pub fn act(&self, key: u64, action: Action) -> bool {
        // Out of the map first: the engine reports the change at once,
        // and its handler looks in the map.
        let Some(operation) = self.going.borrow().get(&key).cloned() else { return false };
        unsafe {
            match action {
                Action::Pause => operation.Pause().is_ok(),
                Action::Resume => {
                    let mut can = BOOL::default();
                    operation.CanResume(&mut can).is_ok() && can.as_bool() && operation.Resume().is_ok()
                }
                Action::Cancel => operation.Cancel().is_ok(),
            }
        }
    }
}

/// The engine's reason, as a word for the list (the page words it).
fn reason_name(reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> String {
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    match reason {
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "disk_full",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY => "denied",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NAME_TOO_LONG | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_LARGE => "file",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED => "unsafe",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN => "network",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN => "forbidden",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_NO_RANGE
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNEXPECTED_RESPONSE
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CONTENT_LENGTH_MISMATCH
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CERTIFICATE_PROBLEM
        | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CROSS_ORIGIN_REDIRECT => "server",
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN => "interrupted",
        _ => "failed",
    }
    .to_string()
}

/// Clear what the engine keeps: `since` in Unix seconds, 0 for all time.
/// The profile is the one all views share, so any view will do. `done`
/// runs on this thread once the engine is finished, with whether it was.
pub fn clear_data(webview: &WebView, what: Clear, since: u64, done: Box<dyn FnOnce(bool)>) {
    let mut kinds = 0i32;
    for (wanted, kind) in [
        (what.cookies, COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE),
        (what.cache, COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE),
        (what.history, COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY),
        (what.downloads, COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY),
    ] {
        if wanted {
            kinds |= kind.0;
        }
    }
    if kinds == 0 {
        done(true);
        return;
    }
    let done = Rc::new(RefCell::new(Some(done)));
    let answer_to = done.clone();
    let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
        if let Some(done) = answer_to.borrow_mut().take() {
            done(result.is_ok());
        }
        Ok(())
    }));
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let asked = unsafe {
        webview.controller().CoreWebView2().and_then(|core| core.cast::<ICoreWebView2_13>()).and_then(|core| core.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile2>()).and_then(|profile| {
            let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(kinds);
            if since == 0 {
                profile.ClearBrowsingData(kinds, &handler)
            } else {
                // A minute past now, for what is being written as we speak.
                profile.ClearBrowsingDataInTimeRange(kinds, since as f64, now + 60.0, &handler)
            }
        })
    };
    if let Err(e) = asked {
        eprintln!("skanpro: the engine could not clear its data: {e}");
        if let Some(done) = done.borrow_mut().take() {
            done(false);
        }
    }
}

/// Ask for a folder, starting in `start`. `done` runs on another thread.
pub fn pick_folder(window: &Window, start: &Path, done: Box<dyn FnOnce(Option<PathBuf>) + std::marker::Send>) {
    let start = start.to_path_buf();
    on_own_thread(window, move |owner| unsafe { ask_folder(owner, &start) }, done);
}

/// Ask where to save a file, offering `suggested`. `done` runs on another
/// thread.
pub fn save_as(window: &Window, suggested: &Path, done: Box<dyn FnOnce(Option<PathBuf>) + std::marker::Send>) {
    let suggested = suggested.to_path_buf();
    on_own_thread(window, move |owner| unsafe { ask_save(owner, &suggested) }, done);
}

/// Ask for a file of one kind (`what`, its name in the dialog, and
/// `patterns`, `*.crx;*.zip`), starting in `start`. `done` runs on
/// another thread.
pub fn pick_file(window: &Window, start: &Path, what: &str, patterns: &str, done: Box<dyn FnOnce(Option<PathBuf>) + std::marker::Send>) {
    let start = start.to_path_buf();
    let (what, patterns) = (what.to_string(), patterns.to_string());
    on_own_thread(window, move |owner| unsafe { ask_file(owner, &start, &what, &patterns) }, done);
}

pub fn has_file_dialogs() -> bool {
    true
}

/// The person's Downloads folder, where Windows says it is: it can be
/// moved to another drive (its Properties, "Location"), and then
/// `%USERPROFILE%\Downloads` is not it.
pub fn downloads_folder() -> PathBuf {
    let known = unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None) };
    known.ok().map(|text| PathBuf::from(take_pwstr(text))).filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(skanpro_core::paths::downloads_dir)
}

/// A dialog of the system's, on a thread of its own with COM, owned by the
/// window (which the dialog keeps from taking clicks while it is up).
fn on_own_thread(
    window: &Window,
    ask: impl FnOnce(Option<HWND>) -> windows::core::Result<Option<PathBuf>> + std::marker::Send + 'static,
    done: Box<dyn FnOnce(Option<PathBuf>) + std::marker::Send>,
) {
    let owner = super::hwnd_of(window).map(|hwnd| hwnd.0 as isize);
    std::thread::spawn(move || {
        let answer = unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
            let answer = ask(owner.map(|hwnd| HWND(hwnd as *mut _)));
            if com {
                CoUninitialize();
            }
            answer
        };
        done(answer.unwrap_or_else(|e| {
            eprintln!("skanpro: the dialog failed: {e}");
            None
        }));
    });
}

unsafe fn shell_item(path: &Path) -> Option<IShellItem> {
    unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path.as_os_str()), None::<&IBindCtx>).ok() }
}

unsafe fn ask_folder(owner: Option<HWND>, start: &Path) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)?;
        if let Some(item) = shell_item(start) {
            let _ = dialog.SetFolder(&item);
        }
        // An error here is the person closing the dialog.
        if dialog.Show(owner).is_err() {
            return Ok(None);
        }
        let path = take_pwstr(dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?);
        Ok(Some(PathBuf::from(path)))
    }
}

unsafe fn ask_file(owner: Option<HWND>, start: &Path, what: &str, patterns: &str) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_FILEMUSTEXIST)?;
        let (name, spec) = (HSTRING::from(format!("{what} ({})", patterns.replace(';', ", "))), HSTRING::from(patterns));
        dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(spec.as_ptr()) }])?;
        if let Some(item) = shell_item(start) {
            let _ = dialog.SetFolder(&item);
        }
        if dialog.Show(owner).is_err() {
            return Ok(None);
        }
        let path = take_pwstr(dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?);
        Ok(Some(PathBuf::from(path)))
    }
}

unsafe fn ask_save(owner: Option<HWND>, suggested: &Path) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let dialog: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST)?;
        if let Some(item) = suggested.parent().and_then(|dir| shell_item(dir)) {
            let _ = dialog.SetFolder(&item);
        }
        if let Some(name) = suggested.file_name() {
            dialog.SetFileName(&HSTRING::from(name))?;
        }
        // A name typed without its ending keeps the file's.
        if let Some(ext) = suggested.extension() {
            dialog.SetDefaultExtension(&HSTRING::from(ext))?;
        }
        if dialog.Show(owner).is_err() {
            return Ok(None);
        }
        let path = take_pwstr(dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?);
        Ok(Some(PathBuf::from(path)))
    }
}

/// Open a downloaded file as a double click in Explorer would. Off the
/// window's thread: the system can take its time finding the program.
pub fn open_file(path: &Path) {
    let path = HSTRING::from(path.as_os_str());
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let _ = ShellExecuteW(None, &HSTRING::from("open"), &path, None, None, SW_SHOWNORMAL);
        if com {
            CoUninitialize();
        }
    });
}

/// Open the folder a file is in, with the file selected.
pub fn show_in_folder(path: &Path) {
    let path = HSTRING::from(path.as_os_str());
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        let item = ILCreateFromPathW(&path);
        if !item.is_null() {
            let _ = SHOpenFolderAndSelectItems(item, None, 0);
            ILFree(Some(item));
        }
        if com {
            CoUninitialize();
        }
    });
}
