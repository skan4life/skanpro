//! The browser's three menus: what stands in them and what each line does.
//! Putting a menu on the screen is the system's part (`platform::popup_menu`);
//! nothing here knows how that is done.

use skanpro_core::i18n::I18n;
use skanpro_core::tabs::TabId;

use crate::keys::Command;

/// What picking a line does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Run(Command),
    Reload(TabId),
    Duplicate(TabId),
    Close(TabId),
    CloseOthers(TabId),
    /// Pause Shield on a site (`true`), or end the pause.
    Pause(String, bool),
    /// The settings, at Shield's part of them.
    OpenShield,
    /// The extensions page (D-079).
    OpenExtensions,
    /// The passwords page (D-110).
    OpenPasswords,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A line to pick. `keys` names the shortcut that does the same.
    Line { label: String, keys: &'static str, pick: Pick, enabled: bool },
    /// A line that only says something.
    Words(String),
    Rule,
}

fn line(label: &str, keys: &'static str, pick: Pick) -> Entry {
    Entry::Line { label: label.to_string(), keys, pick, enabled: true }
}

fn only_if(entry: Entry, on: bool) -> Entry {
    match entry {
        Entry::Line { label, keys, pick, .. } => Entry::Line { label, keys, pick, enabled: on },
        other => other,
    }
}

/// What the mini player's line can do for the tab in front (D-063).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiniLine {
    /// Nothing: no web page in front, or no such window on this system.
    Unavailable,
    /// Put the page's video into the window.
    Open,
    /// The page's video is in the window: bring it back.
    Back,
}

/// The menu behind the three dots. Only what the browser can do today
/// stands in it: a line that does nothing teaches people not to look.
/// `extensions`: this window runs them.
pub fn main(t: &I18n, can_reopen: bool, mini: MiniLine, extensions: bool) -> Vec<Entry> {
    let mini_label = t.t(if mini == MiniLine::Back { "menu.mini_player_back" } else { "menu.mini_player" });
    let mut entries = vec![
        line(t.t("menu.new_tab"), "Ctrl+T", Pick::Run(Command::NewTab)),
        line(t.t("menu.new_incognito"), "Ctrl+Shift+N", Pick::Run(Command::NewIncognito)),
        only_if(line(t.t("menu.reopen_tab"), "Ctrl+Shift+T", Pick::Run(Command::ReopenTab)), can_reopen),
        Entry::Rule,
        line(t.t("menu.history"), "Ctrl+H", Pick::Run(Command::History)),
        line(t.t("menu.downloads"), "Ctrl+J", Pick::Run(Command::Downloads)),
    ];
    if extensions {
        entries.push(line(t.t("menu.extensions"), "", Pick::OpenExtensions));
    }
    entries.push(line(t.t("menu.passwords"), "", Pick::OpenPasswords));
    entries.extend([
        Entry::Rule,
        only_if(line(mini_label, "Alt+P", Pick::Run(Command::MiniPlayer)), mini != MiniLine::Unavailable),
        Entry::Rule,
        line(t.t("menu.shield"), "", Pick::OpenShield),
        line(t.t("menu.tasks"), "Shift+Esc", Pick::Run(Command::TaskManager)),
        line(t.t("menu.settings"), "Ctrl+,", Pick::Run(Command::Settings)),
        Entry::Rule,
        line(t.t("menu.quit"), "Alt+F4", Pick::Run(Command::Quit)),
    ]);
    entries
}

/// A tab's own menu. `others` says whether there are other tabs to close.
pub fn tab(t: &I18n, id: TabId, others: bool) -> Vec<Entry> {
    vec![
        line(t.t("tabmenu.reload"), "", Pick::Reload(id)),
        line(t.t("tabmenu.duplicate"), "", Pick::Duplicate(id)),
        Entry::Rule,
        line(t.t("tabmenu.close"), "", Pick::Close(id)),
        only_if(line(t.t("tabmenu.close_others"), "", Pick::CloseOthers(id)), others),
    ]
}

/// The shield's menu for the page in front. `site` is the page's site if
/// it is one Shield can be paused on (a web page, with Shield on at all).
pub fn shield(t: &I18n, site: Option<&str>, paused: bool, blocked: u32) -> Vec<Entry> {
    let mut entries = Vec::new();
    if let Some(site) = site {
        if !paused {
            entries.push(Entry::Words(t.tf("shield.blocked_here", &[("n", &blocked.to_string())])));
        }
        let label = t.t(if paused { "shield.resume_site" } else { "shield.pause_site" });
        entries.push(line(label, "", Pick::Pause(site.to_string(), !paused)));
        entries.push(Entry::Rule);
    }
    entries.push(line(t.t("shield.open"), "", Pick::OpenShield));
    entries
}

/// One line of text for the trace: which lines a menu had, `-` for a rule,
/// a line that cannot be picked in brackets.
pub fn outline(entries: &[Entry]) -> String {
    let words: Vec<String> = entries
        .iter()
        .map(|entry| match entry {
            Entry::Line { label, enabled: true, .. } => label.clone(),
            Entry::Line { label, .. } | Entry::Words(label) => format!("({label})"),
            Entry::Rule => "-".to_string(),
        })
        .collect();
    words.join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(entries: &[Entry]) -> Vec<&str> {
        entries
            .iter()
            .map(|entry| match entry {
                Entry::Line { label, .. } | Entry::Words(label) => label.as_str(),
                Entry::Rule => "-",
            })
            .collect()
    }

    #[test]
    fn the_main_menu_offers_what_works_and_names_the_shortcuts() {
        let t = I18n::new("en");
        let menu = main(&t, false, MiniLine::Open, false);
        assert_eq!(
            labels(&menu),
            ["New tab", "New incognito window", "Reopen closed tab", "-", "History", "Downloads", "Passwords", "-", "Mini player", "-", "SKANFkinAD (ad blocker)", "Task manager", "Settings", "-", "Quit SKANPro"]
        );
        assert_eq!(menu[0], Entry::Line { label: "New tab".into(), keys: "Ctrl+T", pick: Pick::Run(Command::NewTab), enabled: true });
        assert_eq!(menu[4], Entry::Line { label: "History".into(), keys: "Ctrl+H", pick: Pick::Run(Command::History), enabled: true });
        // Nothing to reopen: the line is there, and cannot be picked.
        assert!(matches!(&menu[2], Entry::Line { enabled: false, .. }));
        assert!(matches!(&main(&t, true, MiniLine::Open, false)[2], Entry::Line { enabled: true, pick: Pick::Run(Command::ReopenTab), .. }));
        // Where extensions run, their page is beside the downloads.
        let with = main(&t, false, MiniLine::Open, true);
        assert_eq!(labels(&with)[4..8], ["History", "Downloads", "Extensions", "Passwords"]);
        assert_eq!(with[6], Entry::Line { label: "Extensions".into(), keys: "", pick: Pick::OpenExtensions, enabled: true });
        assert_eq!(with[7], Entry::Line { label: "Passwords".into(), keys: "", pick: Pick::OpenPasswords, enabled: true });
    }

    #[test]
    fn the_mini_player_line_says_which_way_the_video_goes() {
        // Where the line stands: after the new tab, incognito and reopen
        // lines, a rule, history, downloads, passwords and a rule.
        const MINI: usize = 8;
        let t = I18n::new("en");
        assert_eq!(
            main(&t, false, MiniLine::Open, false)[MINI],
            Entry::Line { label: "Mini player".into(), keys: "Alt+P", pick: Pick::Run(Command::MiniPlayer), enabled: true }
        );
        assert_eq!(
            main(&t, false, MiniLine::Back, false)[MINI],
            Entry::Line { label: "Put the video back".into(), keys: "Alt+P", pick: Pick::Run(Command::MiniPlayer), enabled: true }
        );
        // No web page in front, or an engine without the window.
        assert!(matches!(&main(&t, false, MiniLine::Unavailable, false)[MINI], Entry::Line { enabled: false, pick: Pick::Run(Command::MiniPlayer), .. }));
        let vi = I18n::new("vi");
        assert_eq!(labels(&main(&vi, false, MiniLine::Open, false))[MINI], "Video thu nhỏ");
        assert_eq!(labels(&main(&vi, false, MiniLine::Back, false))[MINI], "Đưa video về trang");
    }

    #[test]
    fn menus_speak_the_language_of_the_browser() {
        let t = I18n::new("vi");
        assert_eq!(labels(&main(&t, true, MiniLine::Open, false))[0], "Thẻ mới");
        assert_eq!(labels(&tab(&t, TabId(1), true)), ["Tải lại", "Nhân đôi thẻ", "-", "Đóng thẻ", "Đóng các thẻ khác"]);
    }

    #[test]
    fn a_lone_tab_has_no_others_to_close() {
        let t = I18n::new("en");
        let menu = tab(&t, TabId(7), false);
        assert!(matches!(&menu[4], Entry::Line { enabled: false, pick: Pick::CloseOthers(TabId(7)), .. }));
        assert!(matches!(&menu[3], Entry::Line { enabled: true, pick: Pick::Close(TabId(7)), .. }));
    }

    #[test]
    fn the_shield_menu_pauses_and_resumes_the_site_in_front() {
        let t = I18n::new("en");
        let on = shield(&t, Some("news.example"), false, 12);
        assert_eq!(labels(&on), ["12 blocked on this page", "Pause SKANFkinAD on this site", "-", "Open SKANFkinAD"]);
        assert!(matches!(&on[0], Entry::Words(_)));
        assert!(matches!(&on[1], Entry::Line { pick: Pick::Pause(site, true), .. } if site == "news.example"));
        // Paused: no count (nothing is kept out there), and the way back.
        let paused = shield(&t, Some("news.example"), true, 0);
        assert_eq!(labels(&paused), ["Turn SKANFkinAD back on for this site", "-", "Open SKANFkinAD"]);
        assert!(matches!(&paused[0], Entry::Line { pick: Pick::Pause(site, false), .. } if site == "news.example"));
        // One of the browser's own pages, or Shield off: only the way in.
        assert_eq!(labels(&shield(&t, None, false, 0)), ["Open SKANFkinAD"]);
    }

    #[test]
    fn the_trace_shows_a_menu_in_one_line() {
        let t = I18n::new("en");
        assert_eq!(outline(&tab(&t, TabId(1), false)), "Reload | Duplicate | - | Close tab | (Close other tabs)");
        assert_eq!(outline(&shield(&t, Some("a.example"), false, 3)), "(3 blocked on this page) | Pause SKANFkinAD on this site | - | Open SKANFkinAD");
    }
}
