//! Downloads, as the engines report them (D-073). The engine does the
//! downloading; the platform code passes on what it says as `News`, and the
//! app keeps the list (`skanpro_core::downloads`) that the top bar's button,
//! its panel and the downloads page show. Downloads belong to the window,
//! not to a tab: a tab can close while its download goes on.

use skanpro_core::downloads::{safe_file_name, unique_path, State};
use std::path::{Path, PathBuf};

/// What an engine says about a download. `key` is the engine's name for
/// it while the program runs.
#[derive(Debug, Clone, PartialEq)]
pub enum News {
    /// Where should this file go? Only when the person asked to be asked;
    /// the answer goes back through `TabHost::answer_download`.
    #[cfg_attr(not(windows), allow(dead_code))]
    Ask { key: u64, suggested: PathBuf },
    Started { key: u64, url: String, path: PathBuf, total: u64 },
    #[cfg_attr(not(windows), allow(dead_code))]
    Progress { key: u64, received: u64, total: u64 },
    /// Paused, going again, done, failed or cancelled. `path`: where the
    /// file ended up, when the engine says.
    State { key: u64, state: State, reason: String, path: Option<PathBuf> },
}

/// Where downloads go, from the settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rule {
    /// Empty: the system's Downloads folder.
    pub folder: PathBuf,
    pub ask: bool,
}

impl Rule {
    /// The folder a download goes to now: the chosen one while it is
    /// there (a drive can be gone), else the system's (which the person
    /// may have moved to another drive: the system says where it is).
    pub fn folder(&self) -> PathBuf {
        self.folder_or(crate::platform::downloads_folder)
    }

    fn folder_or(&self, system: impl FnOnce() -> PathBuf) -> PathBuf {
        if !self.folder.as_os_str().is_empty() && self.folder.is_dir() {
            self.folder.clone()
        } else {
            system()
        }
    }

    /// Where a file the engine wanted to save as `suggested` goes: its
    /// name, made safe, in `folder()`, numbered if that name is taken.
    pub fn target(&self, suggested: &Path) -> PathBuf {
        self.target_in(self.folder(), suggested)
    }

    /// The same, in `folder`. A folder that is not there yet is made, as
    /// Chrome does (a new account, a system without one); where it cannot
    /// be made, the file goes where the engine meant it to.
    fn target_in(&self, mut folder: PathBuf, suggested: &Path) -> PathBuf {
        let name = suggested.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if std::fs::create_dir_all(&folder).is_err() {
            if let Some(engine) = suggested.parent().filter(|p| p.is_dir()) {
                folder = engine.to_path_buf();
            }
        }
        unique_path(&folder, &safe_file_name(&name))
    }
}

/// What the person can do to a download that is going.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pause,
    Resume,
    Cancel,
}

/// Downloads through wry's own handlers, on the engines where SKANPro does
/// not talk to the engine itself (macOS, Linux). wry tells when a download
/// starts and when it ends, by its address, and nothing in between: the
/// list shows these without progress, and they cannot be paused.
#[cfg(not(windows))]
pub struct WryDownloads {
    rule: std::cell::RefCell<Rule>,
    news: Box<dyn Fn(News)>,
    next: std::cell::Cell<u64>,
    /// Running downloads: address, key, file.
    running: std::cell::RefCell<Vec<(String, u64, PathBuf)>>,
}

#[cfg(not(windows))]
impl WryDownloads {
    pub fn new(news: Box<dyn Fn(News)>) -> std::rc::Rc<Self> {
        std::rc::Rc::new(Self { rule: Default::default(), news, next: std::cell::Cell::new(1), running: Default::default() })
    }

    pub fn set_rule(&self, rule: Rule) {
        *self.rule.borrow_mut() = rule;
    }

    pub fn configure<'a>(self: &std::rc::Rc<Self>, builder: wry::WebViewBuilder<'a>) -> wry::WebViewBuilder<'a> {
        let (started, ended) = (std::rc::Rc::downgrade(self), std::rc::Rc::downgrade(self));
        builder
            .with_download_started_handler(move |url, path| {
                let Some(this) = started.upgrade() else { return false };
                let target = this.rule.borrow().target(path);
                path.clone_from(&target);
                let key = this.next.get();
                this.next.set(key + 1);
                this.running.borrow_mut().push((url.clone(), key, target.clone()));
                (this.news)(News::Started { key, url, path: target, total: 0 });
                true
            })
            .with_download_completed_handler(move |url, path, ok| {
                let Some(this) = ended.upgrade() else { return };
                let found = {
                    let mut running = this.running.borrow_mut();
                    running.iter().position(|(u, ..)| *u == url).map(|at| running.remove(at))
                };
                if let Some((_, key, target)) = found {
                    let (state, reason) = if ok { (State::Done, "") } else { (State::Failed, "failed") };
                    (this.news)(News::State { key, state, reason: reason.into(), path: path.or(Some(target)) });
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_folder_falls_back_to_the_systems() {
        let rule = Rule { folder: PathBuf::from("/no/such/folder/anywhere"), ask: false };
        assert_eq!(rule.folder(), crate::platform::downloads_folder());
        assert_eq!(rule.folder_or(|| PathBuf::from("the system's")), PathBuf::from("the system's"));
        let here = std::env::temp_dir();
        let rule = Rule { folder: here.clone(), ask: false };
        assert_eq!(rule.folder(), here);
        let target = rule.target(Path::new("C:/Users/x/Downloads/../evil:name?.zip"));
        assert_eq!(target.parent(), Some(here.as_path()));
        assert_eq!(target.file_name().unwrap(), "evil_name_.zip");
    }

    #[test]
    fn the_downloads_folder_is_made_when_it_is_not_there() {
        let base = std::env::temp_dir().join(format!("skanpro-dl-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let rule = Rule::default();
        let folder = base.join("Downloads");
        let target = rule.target_in(folder.clone(), Path::new("/engine/meant/report.pdf"));
        assert!(folder.is_dir(), "the folder was made");
        assert_eq!(target, folder.join("report.pdf"));
        // Where it cannot be made (a file stands in its way), the engine's
        // own folder is used.
        let blocked = base.join("blocked");
        std::fs::write(&blocked, b"a file, not a folder").unwrap();
        let engine = base.join("engine");
        std::fs::create_dir_all(&engine).unwrap();
        let target = rule.target_in(blocked.join("Downloads"), &engine.join("report.pdf"));
        assert_eq!(target, engine.join("report.pdf"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
