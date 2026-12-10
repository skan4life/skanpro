//! History and downloads in small panels beside the top bar instead of tabs
//! of their own (D-170, D-171), as Edge does: Ctrl+H and Ctrl+J, and the
//! main menu's lines, open them under their buttons; a press anywhere else,
//! Escape, a change of tab or the window losing the keyboard puts them
//! away. Where panels cannot hang over the page (Linux, the Mac for now)
//! the pages open as before.

use super::*;
use skanpro_core::clock;
use skanpro_ui::{HistoryDay, HistoryInfo, HistoryPart, HistoryRow, Pixmap};

/// Pages the history panel holds at most; the history page has the rest.
pub(super) const HISTORY_PANEL_ROWS: usize = 80;

/// What the history panel shows, and what its rows stand for.
#[derive(Default)]
pub(super) struct HistoryPanelState {
    /// The address behind each row, in the panel's order.
    urls: Vec<String>,
    /// Sites' icons, decoded once while the panel is open.
    icons: HashMap<String, Option<Rc<Pixmap>>>,
}

impl App {
    /// Ctrl+H, or the menu's line: the history panel, or the page where no
    /// panel can open. Asked again while it is open, it closes.
    pub(super) fn history_flyout(&mut self) {
        if self.ui.as_ref().is_some_and(|ui| ui.shell.history_open()) {
            self.close_panel();
            self.give_keyboard();
            return;
        }
        self.history_panel = HistoryPanelState::default();
        let info = self.history_info("");
        let opened = self.ui.as_mut().is_some_and(|ui| ui.shell.open_history(info));
        if !opened {
            self.open_internal("history");
            return;
        }
        // The search box has the keyboard: typing narrows the list at once,
        // and a press on the page (which takes it) puts the panel away.
        self.take_keyboard();
        self.trace_history_panel("open");
        self.paint(false);
    }

    /// Ctrl+J, or the menu's line: the downloads panel under its button
    /// (which shows for it), or the page where no panel can open. Asked
    /// again while it is open, it closes.
    pub(super) fn downloads_flyout(&mut self) {
        if self.ui.as_ref().is_some_and(|ui| ui.shell.downloads_open()) {
            self.close_panel();
            self.give_keyboard();
            return;
        }
        let floats = self.ui.as_ref().is_some_and(|ui| ui.shell.dock_floats());
        if !floats {
            self.open_internal("downloads");
            return;
        }
        if !self.downloads_shown {
            // The button arrives with its little hop, the panel under it.
            self.downloads_shown = true;
            self.downloads_changed(false, false);
        }
        let info = self.downloads_info();
        let opened = self.ui.as_mut().is_some_and(|ui| ui.shell.open_downloads(info));
        if !opened {
            self.open_internal("downloads");
            return;
        }
        // Opened by a key: the keyboard comes to the panel, so that Escape
        // reaches it and a press on the page (which takes the keyboard)
        // puts it away.
        if let Some(ui) = &mut self.ui {
            ui.host.focus_shell();
            ui.shell.panel_takes_keyboard();
        }
        trace::note("keyboard\tshell");
        self.trace_downloads_panel();
        self.look_for_missing();
        self.paint(false);
    }

    /// What the history panel shows for `query`: the newest matching pages,
    /// by day.
    pub(super) fn history_info(&mut self, query: &str) -> HistoryInfo {
        let offset = platform::utc_offset();
        let today = clock::day(now_secs(), offset);
        let found: Vec<skanpro_core::history::Visit> = self.history.recent(query, HISTORY_PANEL_ROWS).into_iter().cloned().collect();
        let mut days: Vec<HistoryDay> = Vec::new();
        let mut last_day = None;
        let mut urls = Vec::with_capacity(found.len());
        for visit in found {
            let day = clock::day(visit.last, offset);
            if last_day != Some(day) {
                last_day = Some(day);
                days.push(HistoryDay { label: day_label(&self.i18n, day, today), rows: Vec::new() });
            }
            let site = skanpro_core::history::site_of(&visit.url).unwrap_or_else(|| omnibox::host(&visit.url).unwrap_or_default());
            let icon = self.history_panel_icon(&site);
            let (h, m) = clock::hour_minute(visit.last, offset);
            let letter: String = site.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
            if let Some(day) = days.last_mut() {
                day.rows.push(HistoryRow { title: visit.title.clone(), site, time: format!("{h:02}:{m:02}"), icon, letter });
            }
            urls.push(visit.url);
        }
        self.history_panel.urls = urls;
        let t = &self.i18n;
        let empty = if query.trim().is_empty() { t.t("history.empty").to_string() } else { t.tf("history.none_found", &[("q", query.trim())]) };
        HistoryInfo {
            title: t.t("history.title").to_string(),
            placeholder: t.t("history.search").to_string(),
            empty,
            show_all: t.t("history.show_all").to_string(),
            days,
        }
    }

    /// A site's icon for the panel, decoded once while it is open.
    fn history_panel_icon(&mut self, site: &str) -> Option<Rc<Pixmap>> {
        if let Some(icon) = self.history_panel.icons.get(site) {
            return icon.clone();
        }
        use base64::Engine as _;
        let png = self.site_icons.small_data_url(site).and_then(|url| url.strip_prefix("data:image/png;base64,").and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()));
        let icon = png.and_then(|png| skanpro_ui::decode_icon(&png)).map(Rc::new);
        self.history_panel.icons.insert(site.to_string(), icon.clone());
        icon
    }

    /// The history panel's search box changed.
    pub(super) fn history_query(&mut self, query: String) {
        let query: String = query.chars().take(200).collect();
        let info = self.history_info(&query);
        if let Some(ui) = &mut self.ui {
            ui.shell.update_history(info);
        }
        self.trace_history_panel("list");
        self.paint(false);
    }

    /// A part of the history panel was pressed.
    pub(super) fn history_part(&mut self, part: HistoryPart, middle: bool) {
        let name = match part {
            HistoryPart::Row(i) => format!("row{i}"),
            HistoryPart::Remove(i) => format!("remove{i}"),
            other => format!("{other:?}").to_lowercase(),
        };
        trace::note(&format!("history-picked\t{name}\t{}", if middle { "middle" } else { "left" }));
        match part {
            HistoryPart::Row(i) => {
                let Some(url) = self.history_panel.urls.get(i).cloned() else { return };
                // As a link opens: the middle button, or Ctrl held (Command
                // on a Mac), puts it in a new tab behind this one, and the
                // panel stays for the next.
                let held = if cfg!(target_os = "macos") { self.mods.super_key() } else { self.mods.control_key() };
                if middle || held {
                    if let Some(from) = self.tabs.active() {
                        let new = self.tabs.open_from(from, &url, "", true);
                        self.ensure_view(new);
                        self.sync();
                        self.touch();
                        return;
                    }
                }
                self.close_panel();
                match self.tabs.active() {
                    Some(id) => {
                        self.load(id, &url);
                        self.give_keyboard();
                    }
                    None => {
                        self.tabs.open(&url, "", Placement::End, true);
                        self.show_active();
                    }
                }
            }
            HistoryPart::Remove(i) => {
                let Some(url) = self.history_panel.urls.get(i).cloned() else { return };
                self.history.remove(&url);
                let gone = url.clone();
                self.edit_history_archive(move |visit| visit.url != gone);
                self.touch();
                let query = self.ui.as_ref().and_then(|ui| ui.shell.history_query()).unwrap_or("").to_string();
                let info = self.history_info(&query);
                if let Some(ui) = &mut self.ui {
                    ui.shell.history_removed(info);
                }
                // An open history page shows the same list.
                self.boot_pages_named("history");
                self.trace_history_panel("list");
            }
            HistoryPart::ShowAll => {
                self.close_panel();
                self.open_internal("history");
            }
            HistoryPart::Field | HistoryPart::Clear => {}
        }
        self.paint(false);
    }

    /// For the trace: the panel's rows and parts, by place, never by what
    /// they say.
    fn trace_history_panel(&self, what: &str) {
        if !trace::on() {
            return;
        }
        let Some(ui) = &self.ui else { return };
        let parts: serde_json::Map<String, Value> = ui.shell.panel_parts().into_iter().map(|(name, r)| (name, json!([r.x, r.y, r.w, r.h]))).collect();
        trace::note(&format!("history-panel\t{what}\t{}", json!({ "rows": self.history_panel.urls.len(), "parts": parts })));
    }
}

/// A day's name in the panel: today, yesterday, a weekday within the week,
/// else its date.
fn day_label(t: &skanpro_core::i18n::I18n, day: i64, today: i64) -> String {
    match today - day {
        0 => t.t("history.today").to_string(),
        1 => t.t("history.yesterday").to_string(),
        2..=6 => t.t(&format!("history.weekday.{}", clock::weekday(day))).to_string(),
        _ => {
            let (y, m, d) = clock::civil(day);
            t.tf("history.date", &[("d", &d.to_string()), ("m", &m.to_string()), ("y", &y.to_string())])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_named_as_people_say_them() {
        let t = I18n::new("vi");
        let today = clock::days_from_civil(2026, 12, 9);
        assert_eq!(day_label(&t, today, today), "Hôm nay");
        assert_eq!(day_label(&t, today - 1, today), "Hôm qua");
        assert_eq!(day_label(&t, today - 2, today), "Thứ Hai");
        assert_eq!(day_label(&t, today - 3, today), "Chủ nhật");
        assert_eq!(day_label(&t, today - 30, today), "9/11/2026");
        let en = I18n::new("en");
        assert_eq!(day_label(&en, today - 2, today), "Monday");
        assert_eq!(day_label(&en, today - 30, today), "11/9/2026");
    }
}
