//! Downloads in the window (D-073): the engine's news kept in the list,
//! the top bar's button and its panel, the downloads page, the folder in
//! the settings, and clearing browsing data, which touches the list too.

use super::*;
use crate::download::{Action, News, Rule};
use crate::platform::Clear;
use skanpro_core::downloads::{Download, State};
use skanpro_ui::{DownloadBadge, DownloadRow, DownloadsInfo, DownloadsPart, RowState};
use std::path::{Path, PathBuf};

/// The downloads page hears of progress at most this often (of a change
/// of state, at once).
const PAGE_NEWS_EVERY: Duration = Duration::from_millis(400);
/// A tab opened to download a file again closes once the download has
/// started, if it started within this time and the tab shows no page.
const RETRY_TAB_WAIT: Duration = Duration::from_secs(30);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// `12,4 MB` (Vietnamese) or `12.4 MB`.
pub(super) fn human_bytes(n: u64, lang: &str) -> String {
    const UNITS: [(u64, &str); 3] = [(1 << 30, "GB"), (1 << 20, "MB"), (1 << 10, "KB")];
    let Some((size, unit)) = UNITS.into_iter().find(|(size, _)| n >= *size) else { return format!("{n} B") };
    let value = n as f64 / size as f64;
    let text = if value >= 100.0 { format!("{value:.0}") } else { format!("{value:.1}") };
    let text = if lang == "vi" { text.replace('.', ",") } else { text };
    format!("{text} {unit}")
}

fn row_state(state: State) -> RowState {
    match state {
        State::Running => RowState::Running,
        State::Paused => RowState::Paused,
        State::Done => RowState::Done,
        State::Failed => RowState::Failed,
        State::Cancelled => RowState::Cancelled,
    }
}

fn state_word(state: State) -> &'static str {
    match state {
        State::Running => "running",
        State::Paused => "paused",
        State::Done => "done",
        State::Failed => "failed",
        State::Cancelled => "cancelled",
    }
}

impl App {
    /// Where downloads go, as the settings say. Asking needs the system's
    /// dialogs, which not every system has here yet.
    pub(super) fn download_rule(&self) -> Rule {
        Rule { folder: PathBuf::from(&self.settings.downloads.folder), ask: self.settings.downloads.ask && platform::has_file_dialogs() }
    }

    pub(super) fn on_download(&mut self, news: News) {
        let now = now_secs();
        let mut done = false;
        let mut important = true;
        match news {
            News::Ask { key, suggested } => {
                let Some(ui) = &self.ui else { return };
                let proxy = self.proxy.clone();
                trace::note("download-ask");
                platform::save_as(
                    &ui.window,
                    &suggested,
                    Box::new(move |path| {
                        let _ = proxy.send_event(UserEvent::SavedAs(key, path));
                    }),
                );
                return;
            }
            News::Started { key, url, path, total } => {
                trace::note(&format!("download-started\t{total}"));
                let id = self.downloads.start(&url, &path, total, now);
                self.download_keys.insert(key, id);
                self.downloads_shown = true;
                self.close_retry_tabs();
            }
            News::Progress { key, received, total } => {
                let Some(&id) = self.download_keys.get(&key) else { return };
                self.downloads.progress(id, received, total, now_ms());
                important = false;
            }
            News::State { key, state, reason, path } => {
                let Some(&id) = self.download_keys.get(&key) else { return };
                if let Some(path) = path {
                    self.downloads.set_path(id, &path);
                }
                self.downloads.set_state(id, state, &reason, now);
                trace::note(&format!("download-{}\t{reason}", state_word(state)));
                done = state == State::Done;
                if matches!(state, State::Done | State::Cancelled) {
                    self.download_keys.remove(&key);
                }
            }
        }
        if important {
            self.touch();
        }
        self.downloads_changed(done, important);
    }

    /// The person said where a file goes, or (`None`) that it does not.
    pub(super) fn saved_as(&mut self, key: u64, path: Option<PathBuf>) {
        trace::note(if path.is_some() { "download-placed" } else { "download-declined" });
        if let Some(ui) = &self.ui {
            ui.host.answer_download(key, path);
        }
    }

    /// The list changed: the button, the panel and the page follow.
    pub(super) fn downloads_changed(&mut self, done: bool, important: bool) {
        let badge = DownloadBadge { shown: self.downloads_shown, active: self.downloads.active(), fraction: self.downloads.overall() };
        let panel_open = self.ui.as_ref().is_some_and(|ui| ui.shell.downloads_open());
        let info = panel_open.then(|| self.downloads_info());
        let Some(ui) = &mut self.ui else { return };
        ui.shell.set_downloads(badge);
        if done {
            ui.shell.download_done();
        }
        if let Some(info) = info {
            ui.shell.update_downloads(info);
        }
        let due = self.downloads_told_at.is_none_or(|at| at.elapsed() >= PAGE_NEWS_EVERY);
        if important || due {
            self.tell_downloads_pages();
        }
        self.paint(false);
    }

    /// Every tab showing the downloads page gets the list again.
    fn tell_downloads_pages(&mut self) {
        let Some(ui) = &self.ui else { return };
        let tabs: Vec<TabId> = self.tabs.tabs().iter().filter(|t| omnibox::internal_page(&t.url) == Some("downloads")).map(|t| t.id).collect();
        if tabs.is_empty() {
            return;
        }
        self.downloads_told_at = Some(Instant::now());
        for id in tabs {
            let data = self.downloads_view(ui.shell.theme(), &self.downloads_query);
            ui.host.eval(id, &format!("if (location.protocol === 'skanpro:') window.__skanproDownloads && window.__skanproDownloads({data});"));
        }
    }

    /// The file of a finished download is no longer where it was saved.
    fn is_missing(&self, d: &Download) -> bool {
        d.state == State::Done && self.downloads_missing.contains(&d.id)
    }

    /// How a download is going, in words.
    fn download_status(&self, d: &Download) -> String {
        let t = &self.i18n;
        let size = |n: u64| human_bytes(n, t.lang());
        let of = || if d.total > 0 { t.tf("downloads.of", &[("got", &size(d.received)), ("total", &size(d.total))]) } else { size(d.received) };
        match d.state {
            State::Running => match d.seconds_left() {
                Some(left) => {
                    let left = match left {
                        0..60 => t.tf("downloads.left.seconds", &[("n", &left.max(1).to_string())]),
                        60..3600 => t.tf("downloads.left.minutes", &[("n", &left.div_ceil(60).to_string())]),
                        _ => t.tf("downloads.left.hours", &[("n", &left.div_ceil(3600).to_string())]),
                    };
                    format!("{}, {left}", of())
                }
                None => of(),
            },
            State::Paused => format!("{}, {}", t.t("downloads.paused"), of()),
            State::Done if self.is_missing(d) => t.t("downloads.missing").to_string(),
            State::Done => size(d.total.max(d.received)),
            State::Cancelled => t.t("downloads.cancelled").to_string(),
            State::Failed => {
                let known = ["network", "disk_full", "denied", "file", "unsafe", "forbidden", "server", "interrupted", "video_format", "video_protected"];
                let reason = if known.contains(&d.reason.as_str()) { d.reason.as_str() } else { "failed" };
                t.t(&format!("downloads.failed.{reason}")).to_string()
            }
        }
    }

    /// The engine still has this download (it can be paused, resumed,
    /// cancelled).
    fn key_of(&self, id: u64) -> Option<u64> {
        self.download_keys.iter().find(|(_, v)| **v == id).map(|(k, _)| *k)
    }

    /// It can be paused and go on: SKANPro's own video downloads always,
    /// the engine's where the engine can.
    fn can_pause(&self, id: u64) -> bool {
        self.key_of(id).is_some_and(|key| cfg!(windows) || crate::video::is_ours(key))
    }

    /// What the panel shows: the latest downloads.
    pub(super) fn downloads_info(&self) -> DownloadsInfo {
        let t = &self.i18n;
        let rows = self
            .downloads
            .list("")
            .into_iter()
            .take(skanpro_ui::downloadspanel::MAX_ROWS)
            .map(|d| DownloadRow {
                id: d.id,
                name: d.name().to_string(),
                status: self.download_status(d),
                // A file that has gone can only be downloaded again.
                state: if self.is_missing(d) { RowState::Cancelled } else { row_state(d.state) },
                fraction: d.fraction(),
                can_pause: self.can_pause(d.id),
            })
            .collect();
        DownloadsInfo {
            title: t.t("downloads.title").to_string(),
            rows,
            empty: t.t("downloads.empty").to_string(),
            open_folder: t.t("downloads.open_folder").to_string(),
            show_all: t.t("downloads.show_all").to_string(),
            labels: ["downloads.pause", "downloads.resume", "downloads.cancel", "downloads.retry", "downloads.show_in_folder"].map(|k| t.t(k).to_string()),
        }
    }

    /// What the downloads page shows: the downloads matching `query`,
    /// newest first. The file's ending and its colour are the panel's.
    pub(super) fn downloads_view(&self, theme: &Theme, query: &str) -> Value {
        let items: Vec<Value> = self
            .downloads
            .list(query)
            .into_iter()
            .map(|d| {
                let ending = skanpro_ui::downloadspanel::ending(d.name());
                json!({
                    "id": d.id,
                    "name": d.name(),
                    "url": d.url,
                    "host": omnibox::host(&d.url).unwrap_or_default(),
                    "state": state_word(d.state),
                    "missing": self.is_missing(d),
                    "fraction": d.fraction(),
                    "status": self.download_status(d),
                    "started": d.started,
                    "can_pause": self.can_pause(d.id),
                    "ext": ending,
                    "tint": css(theme.tint_for(&ending)),
                })
            })
            .collect();
        json!({ "q": query, "items": items, "folder": self.download_rule().folder().to_string_lossy() })
    }

    /// Look for finished downloads whose files have gone (moved or deleted
    /// since), away from the main thread: a disk may be asleep, and waking
    /// it can take seconds. One look at a time.
    pub(super) fn look_for_missing(&mut self) {
        if self.looking_for_missing {
            return;
        }
        let done: Vec<(u64, PathBuf)> =
            self.downloads.list("").into_iter().filter(|d| d.state == State::Done).map(|d| (d.id, PathBuf::from(&d.path))).collect();
        if done.is_empty() {
            return;
        }
        let proxy = self.proxy.clone();
        let looking = std::thread::Builder::new().name("skanpro-files".into()).spawn(move || {
            let gone = done.into_iter().filter(|(_, path)| !path.exists()).map(|(id, _)| id).collect();
            let _ = proxy.send_event(UserEvent::Missing(gone));
        });
        self.looking_for_missing = looking.is_ok();
    }

    pub(super) fn found_missing(&mut self, ids: Vec<u64>) {
        self.looking_for_missing = false;
        let gone: HashSet<u64> = ids.into_iter().collect();
        if gone != self.downloads_missing {
            trace::note(&format!("downloads-missing\t{}", gone.len()));
            self.downloads_missing = gone;
            self.downloads_changed(false, true);
        }
    }

    /// The top bar's button: the panel where it can open, else the page.
    pub(super) fn downloads_button(&mut self) {
        let info = self.downloads_info();
        let opened = self.ui.as_mut().is_some_and(|ui| ui.shell.open_downloads(info));
        if opened {
            self.trace_downloads_panel();
            self.look_for_missing();
        } else {
            self.open_internal("downloads");
        }
    }

    pub(super) fn trace_downloads_panel(&self) {
        if !trace::on() {
            return;
        }
        let Some(ui) = &self.ui else { return };
        let parts: serde_json::Map<String, Value> = ui.shell.panel_parts().into_iter().map(|(name, r)| (name, json!([r.x, r.y, r.w, r.h]))).collect();
        trace::note(&format!("downloads-panel\topen\t{}", json!({ "rows": self.downloads.len().min(skanpro_ui::downloadspanel::MAX_ROWS), "parts": parts })));
    }

    /// A part of the panel was pressed.
    pub(super) fn downloads_part(&mut self, part: DownloadsPart) {
        trace::note(&format!("downloads-picked\t{}", format!("{part:?}").to_lowercase()));
        match part {
            DownloadsPart::Open(id) => {
                // A file that has gone: the panel stays, and its row says so.
                if self.open_download(id) {
                    self.close_panel();
                }
            }
            DownloadsPart::ShowInFolder(id) => {
                if let Some(d) = self.downloads.get(id) {
                    platform::show_in_folder(Path::new(&d.path));
                }
                self.close_panel();
            }
            DownloadsPart::Pause(id) => self.download_action(id, Action::Pause),
            DownloadsPart::Resume(id) => self.download_action(id, Action::Resume),
            DownloadsPart::Cancel(id) => self.download_action(id, Action::Cancel),
            DownloadsPart::Retry(id) => self.retry_download(id),
            DownloadsPart::OpenFolder => {
                platform::open_file(&self.download_rule().folder());
                self.close_panel();
            }
            DownloadsPart::ShowAll => {
                self.close_panel();
                self.open_internal("downloads");
            }
        }
    }

    /// Open a complete file. False when it is not there any more.
    /// Open a finished download's file. False (and the list says so) if
    /// the file has gone. One look on disk, as the person pressed it.
    fn open_download(&mut self, id: u64) -> bool {
        let Some(d) = self.downloads.get(id).filter(|d| d.state == State::Done) else { return false };
        let path = PathBuf::from(&d.path);
        if !path.exists() {
            if self.downloads_missing.insert(id) {
                self.downloads_changed(false, true);
            }
            return false;
        }
        platform::open_file(&path);
        true
    }

    fn download_action(&mut self, id: u64, action: Action) {
        let Some(key) = self.key_of(id) else { return };
        if self.video_action(key, action) {
            return;
        }
        let worked = self.ui.as_ref().is_some_and(|ui| ui.host.download_action(key, action));
        trace::note(&format!("download-action\t{action:?}\t{}", if worked { "done" } else { "refused" }));
    }

    /// Go on with a download that stopped, if the engine still can;
    /// otherwise download it again from its address, in a tab behind that
    /// closes again once the download has started.
    fn retry_download(&mut self, id: u64) {
        if let Some(key) = self.key_of(id) {
            if crate::video::is_ours(key) {
                if self.video.act(key, Action::Resume, &self.proxy) {
                    trace::note("download-action\tResume\tdone");
                    return;
                }
            } else if self.ui.as_ref().is_some_and(|ui| ui.host.download_action(key, Action::Resume)) {
                return;
            }
        }
        // A video download whose download is gone: its page finds it again.
        if self.video_again(id) {
            return;
        }
        let Some(url) = self.downloads.get(id).map(|d| d.url.clone()).filter(|u| is_web(u)) else { return };
        self.downloads.remove(id);
        self.touch();
        let tab = self.tabs.open(&url, "", Placement::End, false);
        self.retry_tabs.push((tab, Instant::now()));
        // It loads where it is, without waiting to be looked at.
        self.ensure_view(tab);
        self.sync();
        self.downloads_changed(false, true);
    }

    /// The download a retry tab was opened for has started: the tabs that
    /// show no page go.
    fn close_retry_tabs(&mut self) {
        self.retry_tabs.retain(|(_, at)| at.elapsed() < RETRY_TAB_WAIT);
        let Some(ui) = &self.ui else { return };
        let blank: Vec<TabId> = self.retry_tabs.iter().map(|(id, _)| *id).filter(|id| ui.host.url(*id).is_none_or(|u| !is_web(&u))).collect();
        for id in blank {
            self.retry_tabs.retain(|(t, _)| *t != id);
            self.drop_tab(id);
        }
    }

    /// What the downloads page asks for (it is one of ours).
    pub(super) fn downloads_page(&mut self, tab: TabId, kind: &str, message: &Value) {
        let id = message.get("id").and_then(Value::as_u64).unwrap_or(0);
        match kind {
            "downloads.search" => {
                self.downloads_query = message.get("q").and_then(Value::as_str).unwrap_or("").chars().take(200).collect();
                let Some(ui) = &self.ui else { return };
                let data = self.downloads_view(ui.shell.theme(), &self.downloads_query);
                ui.host.eval(tab, &format!("if (location.protocol === 'skanpro:') window.__skanproDownloads && window.__skanproDownloads({data});"));
            }
            "downloads.open" => {
                if !self.open_download(id) {
                    let Some(ui) = &self.ui else { return };
                    ui.host.eval(tab, "window.__skanproDone && window.__skanproDone('missing');");
                }
            }
            "downloads.show" => {
                if let Some(d) = self.downloads.get(id) {
                    platform::show_in_folder(Path::new(&d.path));
                }
            }
            "downloads.pause" => self.download_action(id, Action::Pause),
            "downloads.resume" => self.download_action(id, Action::Resume),
            "downloads.cancel" => self.download_action(id, Action::Cancel),
            "downloads.retry" => self.retry_download(id),
            "downloads.remove" => {
                self.forget_stopped_videos(Some(id));
                self.downloads.remove(id);
                self.touch();
                self.downloads_changed(false, true);
            }
            "downloads.clear" => {
                self.forget_stopped_videos(None);
                self.downloads.clear_since(0);
                self.touch();
                self.downloads_changed(false, true);
            }
            "downloads.folder" => platform::open_file(&self.download_rule().folder()),
            "downloads.look" => self.look_for_missing(),
            _ => {}
        }
    }

    /// Video downloads of ours that stopped short (failed) and leave the
    /// list (`id`, or all): what they had fetched goes too.
    fn forget_stopped_videos(&mut self, id: Option<u64>) {
        let keys: Vec<u64> = self
            .download_keys
            .iter()
            .filter(|(key, d)| crate::video::is_ours(**key) && id.is_none_or(|id| id == **d))
            .filter(|(_, d)| self.downloads.get(**d).is_some_and(|d| !d.state.active()))
            .map(|(key, _)| *key)
            .collect();
        for key in keys {
            self.download_keys.remove(&key);
            self.video_forget(key);
        }
    }

    /// The settings page's "Change…": the system's folder dialog.
    pub(super) fn pick_download_folder(&mut self) {
        let Some(ui) = &self.ui else { return };
        let proxy = self.proxy.clone();
        trace::note("folder-asked");
        platform::pick_folder(
            &ui.window,
            &self.download_rule().folder(),
            Box::new(move |path| {
                let _ = proxy.send_event(UserEvent::FolderPicked(path));
            }),
        );
    }

    pub(super) fn folder_picked(&mut self, path: Option<PathBuf>) {
        trace::note(if path.is_some() { "folder-picked" } else { "folder-kept" });
        if let Some(path) = path {
            self.change_setting("downloads.folder", Value::String(path.to_string_lossy().into_owned()));
        }
    }

    /// "Clear browsing data" from the settings page: `range` seconds back
    /// from now, 0 for all time. The browser's own lists are cleared at
    /// once; the engine's data takes it a moment, and the page hears when
    /// it is done.
    pub(super) fn clear_browsing_data(&mut self, what: Clear, range: u64) {
        let since = if range == 0 { 0 } else { now_secs().saturating_sub(range) };
        trace::note(&format!("privacy-clear\t{}{}{}{}\t{range}", what.history as u8, what.cookies as u8, what.cache as u8, what.downloads as u8));
        if what.history {
            self.history.clear_since(since);
            self.edit_history_archive(|visit| visit.last < since);
            let sites = self.history.sites();
            self.site_icons.retain(|host| sites.contains(host));
        }
        if what.downloads {
            self.downloads.clear_since(since);
        }
        self.touch();
        self.downloads_changed(false, true);
        let Some(ui) = &self.ui else { return };
        let proxy = self.proxy.clone();
        ui.host.clear_data(
            what,
            since,
            Box::new(move |ok| {
                let _ = proxy.send_event(UserEvent::Cleared(ok));
            }),
        );
    }

    /// The engine is done clearing.
    pub(super) fn cleared(&mut self, ok: bool) {
        trace::note(&format!("privacy-cleared\t{}", if ok { "ok" } else { "failed" }));
        self.boot_pages();
        let Some(ui) = &self.ui else { return };
        for tab in self.tabs.tabs().iter().filter(|t| omnibox::internal_page(&t.url) == Some("settings")) {
            ui.host.eval(tab.id, &format!("window.__skanproDone && window.__skanproDone('{}');", if ok { "cleared" } else { "clear-failed" }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::human_bytes;

    #[test]
    fn sizes_are_short_and_in_the_languages_way() {
        assert_eq!(human_bytes(512, "vi"), "512 B");
        assert_eq!(human_bytes(1536, "en"), "1.5 KB");
        assert_eq!(human_bytes(1536, "vi"), "1,5 KB");
        assert_eq!(human_bytes(13_002_342, "vi"), "12,4 MB");
        assert_eq!(human_bytes(250 << 20, "en"), "250 MB");
        assert_eq!(human_bytes(3 << 30, "en"), "3.0 GB");
    }
}
