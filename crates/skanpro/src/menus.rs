//! The browser's menus: what stands in them and what each line does. The
//! main menu, a tab's, the shield's, and since D-089 a page's own right-click
//! menu. Putting a menu on the screen is the shell's part (or the system's,
//! `platform::popup_menu`, where the shell has no window over the page);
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
    /// One of the engine's own commands for the page's menu, by its number
    /// (D-089): Back, Copy, Save image as...
    Engine(i32),
    /// A link of the page, in a new tab behind this one, or in a new
    /// incognito window.
    OpenLink { url: String, incognito: bool },
    /// The picture (or the video's frame) the page's menu was opened on, to
    /// Google Lens (D-089).
    SearchImage,
    /// The words selected in the page, to the search engine.
    SearchText(String),
    /// Look at the page in front for its video, with the video panel open
    /// (D-120), as the top bar's video button does.
    DownloadVideo,
    /// Go to a pinned shortcut's page in the tab in front (D-093).
    GoTo(String),
    /// Take away the pin of the page at this address (D-093).
    Unpin(String),
    /// The settings, at the part with the pins.
    OpenPins,
    /// More lines in place of these (the engine's submenus).
    Open(Vec<Entry>),
    /// Back to the lines a submenu was opened from.
    Up,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A line to pick. `keys` names the shortcut that does the same.
    /// `checked`: a tick before it (the engine's "Loop" on a video).
    Line { label: String, keys: String, pick: Pick, enabled: bool, checked: bool },
    /// A line that only says something.
    Words(String),
    Rule,
}

fn line(label: &str, keys: &str, pick: Pick) -> Entry {
    Entry::Line { label: label.to_string(), keys: keys.to_string(), pick, enabled: true, checked: false }
}

fn only_if(entry: Entry, on: bool) -> Entry {
    match entry {
        Entry::Line { label, keys, pick, checked, .. } => Entry::Line { label, keys, pick, enabled: on, checked },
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

/// What the main menu's pin lines can do for the page in front (D-093).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PinLines {
    /// The page in front can be pinned: a web page, in a window that keeps
    /// what it is given (not an incognito one).
    pub can: bool,
    /// It is pinned already: the line takes the pin away.
    pub pinned: bool,
    /// The pins stay out (Ctrl+Shift+B): the line has a tick.
    pub always: bool,
}

/// The menu behind the three dots. Only what the browser can do today
/// stands in it: a line that does nothing teaches people not to look.
/// `extensions`: this window runs them. `video`: whether the page in front
/// can be looked at for its video (D-120); None where the window has no
/// panels over the page to show what is found (macOS, Linux).
pub fn main(t: &I18n, can_reopen: bool, mini: MiniLine, extensions: bool, video: Option<bool>, pins: PinLines) -> Vec<Entry> {
    let mini_label = t.t(if mini == MiniLine::Back { "menu.mini_player_back" } else { "menu.mini_player" });
    let mut entries = vec![
        line(t.t("menu.new_tab"), "Ctrl+T", Pick::Run(Command::NewTab)),
        line(t.t("menu.new_incognito"), "Ctrl+Shift+N", Pick::Run(Command::NewIncognito)),
        only_if(line(t.t("menu.reopen_tab"), "Ctrl+Shift+T", Pick::Run(Command::ReopenTab)), can_reopen),
        Entry::Rule,
        line(t.t("menu.history"), "Ctrl+H", Pick::Run(Command::History)),
        line(t.t("menu.downloads"), "Ctrl+J", Pick::Run(Command::Downloads)),
        only_if(line(t.t(if pins.pinned { "menu.unpin" } else { "menu.pin" }), "Ctrl+D", Pick::Run(Command::Pin)), pins.can),
        Entry::Line { label: t.t("menu.pins_always").to_string(), keys: "Ctrl+Shift+B".to_string(), pick: Pick::Run(Command::PinsBar), enabled: true, checked: pins.always },
    ];
    if extensions {
        entries.push(line(t.t("menu.extensions"), "", Pick::OpenExtensions));
    }
    entries.push(line(t.t("menu.passwords"), "", Pick::OpenPasswords));
    entries.extend([Entry::Rule, only_if(line(mini_label, "Alt+P", Pick::Run(Command::MiniPlayer)), mini != MiniLine::Unavailable)]);
    if let Some(on) = video {
        entries.push(only_if(line(t.t("video.title"), "", Pick::DownloadVideo), on));
    }
    entries.extend([
        Entry::Rule,
        line(t.t("menu.shield"), "", Pick::OpenShield),
        line(t.t("menu.tasks"), "Shift+Esc", Pick::Run(Command::TaskManager)),
        line(t.t("menu.settings"), "Ctrl+,", Pick::Run(Command::Settings)),
        // The feedback corner (D-190), with Chrome's "Report an issue" keys.
        line(t.t("menu.feedback"), if cfg!(target_os = "macos") { "" } else { "Alt+Shift+I" }, Pick::Run(Command::Feedback)),
        Entry::Rule,
        line(t.t("menu.quit"), "Alt+F4", Pick::Run(Command::Quit)),
    ]);
    entries
}

/// A pinned shortcut's own menu (D-093), for the pin of the page at `url`.
/// `kept`: pins can be changed here (not in an incognito window, which
/// only shows them).
pub fn pin(t: &I18n, url: &str, kept: bool) -> Vec<Entry> {
    vec![
        line(t.t("pinmenu.open_tab"), "", Pick::OpenLink { url: url.to_string(), incognito: false }),
        line(t.t("pinmenu.open_incognito"), "", Pick::OpenLink { url: url.to_string(), incognito: true }),
        Entry::Rule,
        only_if(line(t.t("pinmenu.unpin"), "", Pick::Unpin(url.to_string())), kept),
    ]
}

/// The pins that did not fit in the top bar (D-093), by their titles, as
/// many as a menu shows; the rest are on the settings page.
pub fn more_pins(t: &I18n, pins: &[(String, String)]) -> Vec<Entry> {
    /// More rows than this would not fit a window's height.
    const ROWS: usize = 14;
    let mut entries: Vec<Entry> = pins.iter().take(ROWS).map(|(title, url)| line(&cut_words(title, 48), "", Pick::GoTo(url.clone()))).collect();
    if pins.len() > ROWS {
        entries.push(Entry::Rule);
        entries.push(line(&t.tf("pinmenu.all", &[("n", &pins.len().to_string())]), "", Pick::OpenPins));
    }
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

/// What a page was right-clicked on, as the engine tells it (D-089).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    Page,
    Image,
    Video,
    Audio,
    Selection,
}

/// One line of the engine's own menu for a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineItem {
    /// The engine's number for it, to hand back when it is picked.
    pub id: i32,
    /// Its English name in lower camel case (`saveImageAs`): never shown.
    pub name: String,
    /// Its words, in the engine's language (D-088); `&` marks a key.
    pub label: String,
    /// Its shortcut, as the engine words it.
    pub keys: String,
    pub enabled: bool,
    pub checked: bool,
    pub kind: ItemKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Command,
    Separator,
    Submenu(Vec<EngineItem>),
}

/// What the page's menu is about. Everything but the engine's names comes
/// from the page and is untrusted: it is only ever shown, searched for or
/// opened, never kept and never written to the trace.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageMenu {
    pub target: Target,
    /// A link under the pointer (http or https only).
    pub link: Option<String>,
    /// The address of the picture, video or sound under the pointer.
    pub source: Option<String>,
    /// The words selected.
    pub selection: Option<String>,
    pub editable: bool,
    /// Where the menu was asked for, in the view's pixels.
    pub at: (f32, f32),
    pub items: Vec<EngineItem>,
    /// The engine's request, by number: what the menu's close answers.
    pub serial: u64,
}

/// The engine's lines SKANPro says in its own way, or leaves out.
fn dropped(name: &str) -> bool {
    // A link opens in a tab here, from our own line above.
    matches!(name, "openLinkInNewWindow")
}

/// The engine's line that puts the video that was clicked into its window,
/// the one the mini player is (D-063), by its names: the WebView2 runtime
/// spells it "pictureInPciture" (seen in Windows run 42, runtime 158);
/// the right spelling is there should a later runtime mend it.
const PICTURE_IN_PICTURE: &[&str] = &["pictureInPciture", "pictureInPicture"];

/// One of the engine's lines, by any of its names, in its submenus too.
fn engine_line<'a>(items: &'a [EngineItem], names: &[&str]) -> Option<&'a EngineItem> {
    items.iter().find_map(|item| match &item.kind {
        ItemKind::Command if names.contains(&item.name.as_str()) => Some(item),
        ItemKind::Submenu(children) => engine_line(children, names),
        _ => None,
    })
}

/// The engine's words for a line, without its `&` key marks.
fn plain(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '&' {
            // "&&" is a real "&".
            if chars.peek() == Some(&'&') {
                out.push('&');
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The engine's lines as ours: its rules where it has them (never two in a
/// row, none at either end), its submenus as lines that open them. Those
/// named in `taken` are said by a line of ours already.
fn engine_entries(items: &[EngineItem], taken: &[&str]) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::new();
    for item in items {
        match &item.kind {
            ItemKind::Separator => out.push(Entry::Rule),
            _ if dropped(&item.name) || taken.contains(&item.name.as_str()) => {}
            ItemKind::Command => out.push(Entry::Line { label: plain(&item.label), keys: item.keys.clone(), pick: Pick::Engine(item.id), enabled: item.enabled, checked: item.checked }),
            ItemKind::Submenu(children) => {
                let inner = engine_entries(children, taken);
                if !inner.is_empty() {
                    out.push(Entry::Line { label: plain(&item.label), keys: String::new(), pick: Pick::Open(inner), enabled: item.enabled, checked: false });
                }
            }
        }
    }
    tidy(out)
}

/// No rule first, last, or after another.
fn tidy(entries: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry == Entry::Rule && out.last().is_none_or(|last| *last == Entry::Rule) {
            continue;
        }
        out.push(entry);
    }
    while out.last() == Some(&Entry::Rule) {
        out.pop();
    }
    out
}

/// The words of a selection as a line can show them: one line, at most
/// `MOST` characters.
fn quoted(text: &str) -> String {
    cut_words(text, 32)
}

/// `text` on one line, at most `most` characters, cut where a word ends.
fn cut_words(text: &str, most: usize) -> String {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= most {
        return one;
    }
    let cut: String = one.chars().take(most - 1).collect();
    // Not in the middle of a word, where a word ends not too far back.
    let cut = match cut.rfind(' ') {
        Some(space) if space >= most / 2 && !one[cut.len()..].starts_with(' ') => &cut[..space],
        _ => cut.as_str(),
    };
    format!("{}…", cut.trim_end())
}

/// A page's own right-click menu (D-089): SKANPro's lines for what was
/// clicked first (open a link in a tab, search a picture with Google Lens,
/// search the selected words), then the engine's own lines, in its order.
/// `engine`: the search engine's name ("Google"). `mini`: the mini player
/// can take this page's video.
pub fn page(t: &I18n, menu: &PageMenu, engine: &str, mini: bool) -> Vec<Entry> {
    let mut ours = Vec::new();
    let mut taken: &[&str] = &[];
    if let Some(url) = &menu.link {
        ours.push(line(t.t("ctx.open_link_tab"), "", Pick::OpenLink { url: url.clone(), incognito: false }));
        ours.push(line(t.t("ctx.open_link_incognito"), "", Pick::OpenLink { url: url.clone(), incognito: true }));
    }
    match menu.target {
        Target::Image => ours.push(line(t.t("ctx.search_image"), "", Pick::SearchImage)),
        Target::Video => {
            ours.push(line(t.t("ctx.search_frame"), "", Pick::SearchImage));
            // The mini player takes the video that was clicked: the engine's
            // own line does that, said here in SKANPro's words, in its
            // place. With the video in the window already, the engine's line
            // (ticked) is the way back, and stays as it is.
            let engines = engine_line(&menu.items, PICTURE_IN_PICTURE);
            if mini && !engines.is_some_and(|item| item.checked) {
                let label = t.t("menu.mini_player");
                ours.push(match engines {
                    Some(item) => only_if(line(label, "Alt+P", Pick::Engine(item.id)), item.enabled),
                    None => line(label, "Alt+P", Pick::Run(Command::MiniPlayer)),
                });
                taken = PICTURE_IN_PICTURE;
            }
            // Its file, with the qualities the site has (D-120): the panel
            // looks at the page as the top bar's button does.
            ours.push(line(t.t("video.title"), "", Pick::DownloadVideo));
        }
        _ => {}
    }
    if let Some(words) = menu.selection.as_deref().map(quoted).filter(|words| !words.is_empty()) {
        let label = t.tf("ctx.search_text", &[("engine", engine), ("text", &words)]);
        ours.push(line(&label, "", Pick::SearchText(menu.selection.clone().unwrap_or_default())));
    }
    let mut entries = ours;
    entries.push(Entry::Rule);
    entries.extend(engine_entries(&menu.items, taken));
    tidy(entries)
}

/// One line of text for the trace: which lines a menu had, `-` for a rule,
/// a line that cannot be picked in brackets.
pub fn outline(entries: &[Entry]) -> String {
    let words: Vec<String> = entries
        .iter()
        .map(|entry| match entry {
            // A pin's title is a page's words: it stays out of the trace.
            Entry::Line { pick: Pick::GoTo(_), .. } => "pin".to_string(),
            Entry::Line { label, enabled: true, .. } => label.clone(),
            Entry::Line { label, .. } | Entry::Words(label) => format!("({label})"),
            Entry::Rule => "-".to_string(),
        })
        .collect();
    words.join(" | ")
}

/// A page's menu in one line for the trace (D-089), with nothing of the
/// page in it: SKANPro's lines by what they do, the engine's by its names
/// for them (`copy`, `saveImageAs`), `-` for a rule, a line that cannot be
/// picked in brackets.
pub fn page_outline(entries: &[Entry], items: &[EngineItem]) -> String {
    fn name_of(items: &[EngineItem], id: i32) -> Option<&str> {
        items.iter().find_map(|item| match &item.kind {
            ItemKind::Command if item.id == id => Some(item.name.as_str()),
            ItemKind::Submenu(children) => name_of(children, id),
            _ => None,
        })
    }
    let words: Vec<String> = entries
        .iter()
        .map(|entry| match entry {
            Entry::Line { pick, enabled, .. } => {
                let word = match pick {
                    Pick::Engine(id) => name_of(items, *id).filter(|name| !name.is_empty()).unwrap_or("?").to_string(),
                    Pick::OpenLink { incognito: false, .. } => "open-link-tab".to_string(),
                    Pick::OpenLink { incognito: true, .. } => "open-link-incognito".to_string(),
                    Pick::SearchImage => "lens".to_string(),
                    Pick::SearchText(_) => "search-text".to_string(),
                    Pick::DownloadVideo => "download-video".to_string(),
                    Pick::Run(command) => format!("{command:?}"),
                    Pick::Open(_) => "more".to_string(),
                    Pick::Up => "up".to_string(),
                    _ => "?".to_string(),
                };
                if *enabled { word } else { format!("({word})") }
            }
            Entry::Words(_) => "(words)".to_string(),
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

    /// A web page in front, not pinned, the pins out of sight.
    const CAN_PIN: PinLines = PinLines { can: true, pinned: false, always: false };

    #[test]
    fn the_main_menu_offers_what_works_and_names_the_shortcuts() {
        let t = I18n::new("en");
        let menu = main(&t, false, MiniLine::Open, false, None, CAN_PIN);
        assert_eq!(
            labels(&menu),
            [
                "New tab",
                "New incognito window",
                "Reopen closed tab",
                "-",
                "History",
                "Downloads",
                "Pin this page",
                "Always show pinned shortcuts",
                "Passwords",
                "-",
                "Mini player",
                "-",
                "SKANFkinAD (ad blocker)",
                "Task manager",
                "Settings",
                "Send feedback",
                "-",
                "Quit SKANPro"
            ]
        );
        let feedback = menu.iter().find(|e| matches!(e, Entry::Line { pick: Pick::Run(Command::Feedback), .. })).unwrap();
        assert!(matches!(feedback, Entry::Line { enabled: true, .. }));
        #[cfg(not(target_os = "macos"))]
        assert!(matches!(feedback, Entry::Line { keys, .. } if keys == "Alt+Shift+I"));
        assert_eq!(menu[0], Entry::Line { label: "New tab".into(), keys: "Ctrl+T".into(), pick: Pick::Run(Command::NewTab), enabled: true, checked: false });
        assert_eq!(menu[4], Entry::Line { label: "History".into(), keys: "Ctrl+H".into(), pick: Pick::Run(Command::History), enabled: true, checked: false });
        // Nothing to reopen: the line is there, and cannot be picked.
        assert!(matches!(&menu[2], Entry::Line { enabled: false, .. }));
        assert!(matches!(&main(&t, true, MiniLine::Open, false, None, CAN_PIN)[2], Entry::Line { enabled: true, pick: Pick::Run(Command::ReopenTab), .. }));
        // Where extensions run, their page is beside the downloads.
        let with = main(&t, false, MiniLine::Open, true, None, CAN_PIN);
        assert_eq!(labels(&with)[4..10], ["History", "Downloads", "Pin this page", "Always show pinned shortcuts", "Extensions", "Passwords"]);
        assert_eq!(with[8], Entry::Line { label: "Extensions".into(), keys: "".into(), pick: Pick::OpenExtensions, enabled: true, checked: false });
        assert_eq!(with[9], Entry::Line { label: "Passwords".into(), keys: "".into(), pick: Pick::OpenPasswords, enabled: true, checked: false });
    }

    #[test]
    fn the_main_menu_pins_the_page_and_keeps_the_pins_out() {
        // After the downloads, as Chrome has its bookmarks under them.
        const PIN: usize = 6;
        const ALWAYS: usize = 7;
        let t = I18n::new("en");
        let menu = main(&t, false, MiniLine::Open, false, None, CAN_PIN);
        assert_eq!(menu[PIN], Entry::Line { label: "Pin this page".into(), keys: "Ctrl+D".into(), pick: Pick::Run(Command::Pin), enabled: true, checked: false });
        assert_eq!(
            menu[ALWAYS],
            Entry::Line { label: "Always show pinned shortcuts".into(), keys: "Ctrl+Shift+B".into(), pick: Pick::Run(Command::PinsBar), enabled: true, checked: false }
        );
        // Pinned already: the same line takes the pin away. Kept out: a tick.
        let pinned = main(&t, false, MiniLine::Open, false, None, PinLines { can: true, pinned: true, always: true });
        assert_eq!(labels(&pinned)[PIN], "Unpin this page");
        assert!(matches!(&pinned[ALWAYS], Entry::Line { checked: true, enabled: true, .. }));
        // Not a web page in front, or an incognito window: no pinning, but
        // the pins can still be kept out.
        let cannot = main(&t, false, MiniLine::Open, false, None, PinLines::default());
        assert!(matches!(&cannot[PIN], Entry::Line { enabled: false, pick: Pick::Run(Command::Pin), .. }));
        assert!(matches!(&cannot[ALWAYS], Entry::Line { enabled: true, .. }));
        let vi = I18n::new("vi");
        assert_eq!(labels(&main(&vi, false, MiniLine::Open, false, None, CAN_PIN))[PIN..=ALWAYS], ["Ghim trang này", "Luôn hiện lối tắt đã ghim"]);
    }

    #[test]
    fn a_pin_has_a_menu_of_its_own() {
        let t = I18n::new("en");
        let url = "https://news.example/today";
        let menu = pin(&t, url, true);
        assert_eq!(labels(&menu), ["Open in new tab", "Open in incognito window", "-", "Unpin"]);
        assert_eq!(menu[0], Entry::Line { label: "Open in new tab".into(), keys: "".into(), pick: Pick::OpenLink { url: url.into(), incognito: false }, enabled: true, checked: false });
        assert!(matches!(&menu[1], Entry::Line { pick: Pick::OpenLink { incognito: true, .. }, enabled: true, .. }));
        assert!(matches!(&menu[3], Entry::Line { pick: Pick::Unpin(u), enabled: true, .. } if u == url));
        // An incognito window shows the pins and changes nothing.
        assert!(matches!(&pin(&t, url, false)[3], Entry::Line { enabled: false, .. }));
        assert_eq!(labels(&pin(&I18n::new("vi"), url, true)), ["Mở trong thẻ mới", "Mở trong cửa sổ ẩn danh", "-", "Bỏ ghim"]);
    }

    #[test]
    fn the_pins_that_do_not_fit_are_in_a_menu_without_their_titles_in_the_trace() {
        let t = I18n::new("en");
        let pins: Vec<(String, String)> = (0..3).map(|i| (format!("Page {i}"), format!("https://site{i}.example/"))).collect();
        let menu = more_pins(&t, &pins);
        assert_eq!(labels(&menu), ["Page 0", "Page 1", "Page 2"]);
        assert!(matches!(&menu[1], Entry::Line { pick: Pick::GoTo(url), .. } if url == "https://site1.example/"));
        // A page's title is its own words: the trace says "pin" in its place.
        assert_eq!(outline(&menu), "pin | pin | pin");
        // A long title is cut; too many for a menu send the rest to the
        // settings page.
        let many: Vec<(String, String)> = (0..20).map(|i| (format!("A rather long title of a page that goes on and on {i}"), format!("https://s{i}.example/"))).collect();
        let menu = more_pins(&t, &many);
        assert_eq!(menu.len(), 14 + 2);
        assert!(labels(&menu)[0].chars().count() <= 48 && labels(&menu)[0].ends_with('…'));
        assert_eq!(menu[14], Entry::Rule);
        assert_eq!(menu[15], Entry::Line { label: "All 20 pinned shortcuts…".into(), keys: "".into(), pick: Pick::OpenPins, enabled: true, checked: false });
    }

    #[test]
    fn the_mini_player_line_says_which_way_the_video_goes() {
        // Where the line stands: after the new tab, incognito and reopen
        // lines, a rule, history, downloads, the two pin lines, passwords and
        // a rule.
        const MINI: usize = 10;
        let t = I18n::new("en");
        assert_eq!(
            main(&t, false, MiniLine::Open, false, None, CAN_PIN)[MINI],
            Entry::Line { label: "Mini player".into(), keys: "Alt+P".into(), pick: Pick::Run(Command::MiniPlayer), enabled: true, checked: false }
        );
        assert_eq!(
            main(&t, false, MiniLine::Back, false, None, CAN_PIN)[MINI],
            Entry::Line { label: "Put the video back".into(), keys: "Alt+P".into(), pick: Pick::Run(Command::MiniPlayer), enabled: true, checked: false }
        );
        // No web page in front, or an engine without the window.
        assert!(matches!(&main(&t, false, MiniLine::Unavailable, false, None, CAN_PIN)[MINI], Entry::Line { enabled: false, pick: Pick::Run(Command::MiniPlayer), .. }));
        let vi = I18n::new("vi");
        assert_eq!(labels(&main(&vi, false, MiniLine::Open, false, None, CAN_PIN))[MINI], "Video thu nhỏ");
        assert_eq!(labels(&main(&vi, false, MiniLine::Back, false, None, CAN_PIN))[MINI], "Đưa video về trang");
    }

    #[test]
    fn the_main_menu_downloads_the_video_where_panels_show_it() {
        // Beside the mini player: the panel looks at the page in front for
        // its video (D-120). (After the passwords line, D-110.)
        const VIDEO: usize = 11;
        let t = I18n::new("en");
        let menu = main(&t, false, MiniLine::Open, false, Some(true), CAN_PIN);
        assert_eq!(labels(&menu)[8..13], ["Passwords", "-", "Mini player", "Download video", "-"]);
        assert_eq!(menu[VIDEO], Entry::Line { label: "Download video".into(), keys: "".into(), pick: Pick::DownloadVideo, enabled: true, checked: false });
        // Not a web page in front: there, and cannot be picked.
        assert!(matches!(&main(&t, false, MiniLine::Open, false, Some(false), CAN_PIN)[VIDEO], Entry::Line { enabled: false, pick: Pick::DownloadVideo, .. }));
        // No panels over the page on this system: no line at all.
        assert!(!main(&t, false, MiniLine::Open, false, None, CAN_PIN).iter().any(|entry| matches!(entry, Entry::Line { pick: Pick::DownloadVideo, .. })));
        assert_eq!(labels(&main(&I18n::new("vi"), false, MiniLine::Open, false, Some(true), CAN_PIN))[VIDEO], "Tải video");
    }

    #[test]
    fn menus_speak_the_language_of_the_browser() {
        let t = I18n::new("vi");
        assert_eq!(labels(&main(&t, true, MiniLine::Open, false, None, CAN_PIN))[0], "Thẻ mới");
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

    fn engine(id: i32, name: &str, label: &str) -> EngineItem {
        EngineItem { id, name: name.into(), label: label.into(), keys: String::new(), enabled: true, checked: false, kind: ItemKind::Command }
    }

    fn rule() -> EngineItem {
        EngineItem { kind: ItemKind::Separator, ..engine(0, "", "") }
    }

    #[test]
    fn a_page_menu_puts_skanpros_lines_first_then_the_engines() {
        let t = I18n::new("vi");
        let menu = PageMenu {
            target: Target::Image,
            link: Some("https://a.example/next".into()),
            source: Some("https://a.example/cat.jpg".into()),
            items: vec![
                engine(1, "openLinkInNewWindow", "Mở liên kết trong cửa sổ &mới"),
                engine(2, "copyLinkLocation", "Sao chép địa chỉ liên &kết"),
                rule(),
                rule(),
                engine(3, "saveImageAs", "&Lưu ảnh thành..."),
                engine(4, "copyImage", "Sao chép ả&nh"),
                rule(),
            ],
            ..PageMenu::default()
        };
        let entries = page(&t, &menu, "Google", false);
        assert_eq!(
            labels(&entries),
            [
                "Mở liên kết trong thẻ mới",
                "Mở liên kết trong cửa sổ ẩn danh",
                "Tìm bằng hình ảnh với Google Lens",
                "-",
                "Sao chép địa chỉ liên kết",
                "-",
                "Lưu ảnh thành...",
                "Sao chép ảnh"
            ]
        );
        assert!(matches!(&entries[0], Entry::Line { pick: Pick::OpenLink { url, incognito: false }, .. } if url == "https://a.example/next"));
        assert!(matches!(&entries[2], Entry::Line { pick: Pick::SearchImage, .. }));
        assert!(matches!(&entries[6], Entry::Line { pick: Pick::Engine(3), .. }));
    }

    #[test]
    fn a_page_menu_searches_the_selected_words_and_opens_submenus_in_place() {
        let t = I18n::new("en");
        let more = EngineItem { kind: ItemKind::Submenu(vec![engine(7, "createQrCode", "Create &QR code"), rule()]), ..engine(6, "moreTools", "More &tools") };
        let menu = PageMenu {
            target: Target::Selection,
            selection: Some("  a  rather\nlong selection of words that goes on and on  ".into()),
            items: vec![engine(5, "copy", "&Copy"), rule(), more, EngineItem { kind: ItemKind::Submenu(vec![rule()]), ..engine(8, "empty", "Empty") }],
            ..PageMenu::default()
        };
        let entries = page(&t, &menu, "Google", false);
        assert_eq!(labels(&entries), ["Search Google for \u{201c}a rather long selection of…\u{201d}", "-", "Copy", "-", "More tools"]);
        assert_eq!(quoted("one-very-long-word-with-no-room-to-break-it-anywhere"), "one-very-long-word-with-no-room…");
        assert!(matches!(&entries[0], Entry::Line { pick: Pick::SearchText(text), .. } if text.contains("rather")));
        // A submenu opens in place; an empty one is no line at all.
        assert!(matches!(&entries[4], Entry::Line { pick: Pick::Open(inner), .. } if labels(inner) == ["Create QR code"]));
        // A video: its frame to Lens, the mini player where it can take it,
        // and its file (D-120).
        let video = PageMenu { target: Target::Video, ..PageMenu::default() };
        assert_eq!(labels(&page(&t, &video, "Google", true)), ["Search this frame with Google Lens", "Mini player", "Download video"]);
        // A plain page: only the engine's lines.
        let plain_page = PageMenu { items: vec![engine(9, "back", "&Back")], ..PageMenu::default() };
        assert_eq!(labels(&page(&t, &plain_page, "Google", false)), ["Back"]);
        assert_eq!(plain("Fish && &Chips"), "Fish & Chips");
    }

    #[test]
    fn the_trace_says_a_page_menu_without_the_pages_words() {
        let t = I18n::new("en");
        let more = EngineItem { kind: ItemKind::Submenu(vec![engine(7, "createQrCode", "Create &QR code")]), ..engine(6, "moreTools", "More &tools") };
        let menu = PageMenu {
            target: Target::Image,
            link: Some("https://a.example/secret-path".into()),
            selection: Some("private words".into()),
            items: vec![engine(5, "copy", "&Copy"), EngineItem { enabled: false, ..engine(8, "paste", "&Paste") }, rule(), more],
            ..PageMenu::default()
        };
        let entries = page(&t, &menu, "Google", false);
        let said = page_outline(&entries, &menu.items);
        assert_eq!(said, "open-link-tab | open-link-incognito | lens | search-text | - | copy | (paste) | - | more");
        assert!(!said.contains("secret") && !said.contains("private"));
    }

    #[test]
    fn the_mini_player_line_takes_the_video_that_was_clicked() {
        let t = I18n::new("en");
        let pip = engine(11, "pictureInPicture", "&Picture in picture");
        let video = PageMenu {
            target: Target::Video,
            items: vec![engine(10, "loop", "&Loop"), pip.clone(), rule(), engine(12, "saveMediaAs", "Sa&ve video as...")],
            ..PageMenu::default()
        };
        // The engine's own line, in SKANPro's words and in its place.
        let entries = page(&t, &video, "Google", true);
        assert_eq!(labels(&entries), ["Search this frame with Google Lens", "Mini player", "Download video", "-", "Loop", "-", "Save video as..."]);
        assert!(matches!(&entries[1], Entry::Line { pick: Pick::Engine(11), enabled: true, .. }));
        assert!(matches!(&entries[2], Entry::Line { pick: Pick::DownloadVideo, enabled: true, .. }));
        assert_eq!(page_outline(&entries, &video.items), "lens | pictureInPicture | download-video | - | loop | - | saveMediaAs");
        // A video the page keeps out of the window: the line, greyed.
        let kept_out = PageMenu { items: vec![EngineItem { enabled: false, ..pip.clone() }], ..video.clone() };
        assert!(matches!(&page(&t, &kept_out, "Google", true)[1], Entry::Line { pick: Pick::Engine(11), enabled: false, .. }));
        // In the window already: the engine's ticked line brings it back.
        let inside = PageMenu { items: vec![EngineItem { checked: true, ..pip }], ..video.clone() };
        assert_eq!(labels(&page(&t, &inside, "Google", true)), ["Search this frame with Google Lens", "Download video", "-", "Picture in picture"]);
        // No mini player here: the engine's lines as they are.
        assert_eq!(labels(&page(&t, &video, "Google", false)), ["Search this frame with Google Lens", "Download video", "-", "Loop", "Picture in picture", "-", "Save video as..."]);
        // The runtime's own spelling of the line's name (run 42): the same,
        // never the engine's line beside ours.
        let spelt = PageMenu { items: vec![engine(11, "pictureInPciture", "&Picture in picture")], ..video.clone() };
        assert_eq!(labels(&page(&t, &spelt, "Google", true)), ["Search this frame with Google Lens", "Mini player", "Download video"]);
        assert!(matches!(&page(&t, &spelt, "Google", true)[1], Entry::Line { pick: Pick::Engine(11), .. }));
    }

    #[test]
    fn the_trace_shows_a_menu_in_one_line() {
        let t = I18n::new("en");
        assert_eq!(outline(&tab(&t, TabId(1), false)), "Reload | Duplicate | - | Close tab | (Close other tabs)");
        assert_eq!(outline(&shield(&t, Some("a.example"), false, 3)), "(3 blocked on this page) | Pause SKANFkinAD on this site | - | Open SKANFkinAD");
    }
}
