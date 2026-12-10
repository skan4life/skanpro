//! User settings: one JSON file, tolerant of missing or unknown fields.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum DockSize {
    Small,
    #[default]
    Medium,
    Large,
}

/// The new tab page's picture (D-081).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Wallpaper {
    /// Bing's picture of the day, fetched every few hours. Off unless
    /// chosen: it asks Microsoft's server.
    Daily,
    /// A picture the person chose, kept in the profile.
    Own,
    /// The picture of the store theme in use (D-082), kept in the profile.
    Theme,
    /// None: the page has the theme's colour. Also what a value this
    /// version does not know becomes, so that a file written by a later
    /// version keeps the rest of its settings (serde wants it last).
    #[default]
    #[serde(other)]
    Off,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ShieldSettings {
    /// Master switch. On by default: the owner wants blocking out of the box.
    pub enabled: bool,
    /// The extra YouTube watchdog (skips an ad that slipped past the rules).
    pub youtube_guard: bool,
    /// Answer cookie boxes with "accept all" (D-143): the owner's choice of
    /// 2026-12-09, for every site, on by default, and this switch to undo
    /// it. SKANPro then agrees in the person's name to what the sites ask.
    pub accept_cookies: bool,
    /// Switches for the groups of filter lists, by group id (Shield's
    /// catalog). A group missing here has its default.
    pub lists: BTreeMap<String, bool>,
    /// Hostnames where Shield is paused.
    pub allowlist: Vec<String>,
    /// Keep the local diagnostics log.
    pub diagnostics: bool,
}

impl Default for ShieldSettings {
    fn default() -> Self {
        Self { enabled: true, youtube_guard: true, accept_cookies: true, lists: BTreeMap::new(), allowlist: Vec::new(), diagnostics: true }
    }
}

/// A theme from the Chrome Web Store in use (D-082): what SKANPro took of
/// it when the person chose it. Colours are `#RRGGBB`, or empty where the
/// theme says nothing.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct StoreTheme {
    /// Its id in the store: 32 letters from a to p.
    pub id: String,
    pub name: String,
    pub version: String,
    /// Chrome's frame, behind its tabs: SKANPro's dock.
    pub frame: String,
    /// Text on the frame (Chrome's tabs at the back).
    pub frame_text: String,
    /// Chrome's toolbar, the colour of the tab in front too: SKANPro's top
    /// bar and the dock's tab in front.
    pub toolbar: String,
    /// Text and icons on the toolbar.
    pub toolbar_text: String,
    /// The address field, and its text.
    pub omnibox: String,
    pub omnibox_text: String,
    /// The new tab page's colour, and its text.
    pub ntp: String,
    pub ntp_text: String,
    /// The theme's picture for the new tab page (the file is kept in the
    /// profile), and how Chrome places it.
    pub picture: Option<Placement>,
}

/// Where a store theme's picture goes on the new tab page, in the words of
/// CSS, as Chrome's new tab page places it: at its own size, against a
/// side or the middle, repeated or not.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Placement {
    /// `left`, `center` or `right`.
    pub x: String,
    /// `top`, `center` or `bottom`.
    pub y: String,
    /// `no-repeat`, `repeat-x`, `repeat-y` or `repeat`.
    pub repeat: String,
    /// 2 for a picture made for screens at 200 %: drawn at half its size.
    pub scale: u8,
}

impl Default for Placement {
    fn default() -> Self {
        Self { x: "center".into(), y: "center".into(), repeat: "no-repeat".into(), scale: 1 }
    }
}

impl Placement {
    fn normalize(&mut self) {
        let keep = |word: &mut String, allowed: &[&str], default: &str| {
            let lower = word.trim().to_ascii_lowercase();
            *word = if allowed.contains(&lower.as_str()) { lower } else { default.to_string() };
        };
        keep(&mut self.x, &["left", "center", "right"], "center");
        keep(&mut self.y, &["top", "center", "bottom"], "center");
        keep(&mut self.repeat, &["no-repeat", "repeat-x", "repeat-y", "repeat"], "no-repeat");
        if self.scale != 2 {
            self.scale = 1;
        }
    }
}

impl StoreTheme {
    /// A store id: 32 letters from a to p.
    pub fn is_id(id: &str) -> bool {
        id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
    }

    /// A colour of the theme as `0xRRGGBB` (`theme.toolbar` and the like).
    pub fn rgb(text: &str) -> Option<u32> {
        parse_hex(text)
    }

    /// Pulls what came from a file or a page back to what the rest of the
    /// program can use; false if nothing usable is left (no id, or no
    /// colour for the bars).
    fn normalize(&mut self) -> bool {
        for colour in [&mut self.frame, &mut self.frame_text, &mut self.toolbar, &mut self.toolbar_text, &mut self.omnibox, &mut self.omnibox_text, &mut self.ntp, &mut self.ntp_text] {
            *colour = match parse_hex(colour.trim()) {
                Some(rgb) => format!("#{rgb:06X}"),
                None => String::new(),
            };
        }
        self.name = self.name.trim().chars().filter(|c| !c.is_control()).take(100).collect();
        self.version = self.version.trim().chars().filter(|c| c.is_ascii_digit() || *c == '.').take(30).collect();
        if let Some(placement) = &mut self.picture {
            placement.normalize();
        }
        Self::is_id(&self.id) && !self.frame.is_empty() && !self.toolbar.is_empty()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct DownloadSettings {
    /// Where downloads are saved: an absolute path, or empty for the
    /// system's Downloads folder. Set by the folder picker, never typed.
    pub folder: String,
    /// Ask where to save each file, as Chrome and Edge can.
    pub ask: bool,
    /// The small "Download video" button on a video in a page (D-120).
    /// The top bar's button and the right-click menu stay either way.
    pub video_button: bool,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self { folder: String::new(), ask: false, video_button: true }
    }
}

/// Page zoom (D-090).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct ZoomSettings {
    /// The size every page starts at, in percent (one of
    /// `zoom::DEFAULTS`).
    pub default: u32,
    /// A size the person makes on a page is kept for its whole site, in
    /// every tab and next time, as in Chrome; otherwise it lasts while the
    /// page is shown.
    pub per_site: bool,
}

impl Default for ZoomSettings {
    fn default() -> Self {
        Self { default: 100, per_site: true }
    }
}

/// Saved passwords (D-110).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PasswordSettings {
    /// After a sign-in, offer to save the password (or its new one).
    pub offer: bool,
    /// Under a sign-in field, show the accounts saved for the site, one
    /// press away from being filled in.
    pub fill: bool,
    /// Bring in what is new in another browser each time SKANPro starts
    /// (D-113): sign-ins, pages visited, the bookmarks bar as pins.
    pub follow: bool,
    /// The profile followed (`edge/Default`), as `import::find` names it;
    /// empty: the one browsed in last, chosen at the next look.
    pub follow_from: String,
}

impl Default for PasswordSettings {
    fn default() -> Self {
        Self { offer: true, fill: true, follow: false, follow_from: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// UI language code. Vietnamese is the shipped default.
    pub language: String,
    pub theme: ThemeMode,
    /// The accent colour as `#RRGGBB`; empty for the system's own. A
    /// colour of the person's also tints the bars and our pages (D-081).
    pub accent: String,
    /// The new tab page's picture.
    pub wallpaper: Wallpaper,
    /// A theme from the Chrome Web Store, in place of the colours above
    /// (D-082): only one at a time, as in Chrome.
    pub store_theme: Option<StoreTheme>,
    pub dock_size: DockSize,
    /// Compact dock: smaller strip, icons only.
    pub dock_compact: bool,
    /// Where the dock floats (Windows): it slides down out of the way
    /// while the person types in a page or scrolls down (D-070). The owner
    /// chose this on a card; the switch lets it be turned off (D-100).
    pub dock_tuck: bool,
    /// The new tab page shows the most visited sites under its search box.
    /// Off: only the eyes and the box (D-133).
    pub newtab_shortcuts: bool,
    /// The eyes on the new tab page, and the logo wherever it is on our
    /// pages, follow the pointer and the text, blink, doze and react
    /// (D-132, D-151). Off: they stay still, as with less motion.
    pub eyes_lively: bool,
    /// The eyes make a face for what is typed in the new tab page's box
    /// (D-150): read on this machine from a list of words, nothing sent.
    /// Off: they only follow the text.
    pub eyes_feelings: bool,
    /// The new tab page's tiles show each site's big icon, fetched from the
    /// site once a month (D-131). Off: the tab's small icon, and nothing
    /// fetched.
    pub sharp_site_icons: bool,
    pub reduce_motion: bool,
    /// The top bar's ground takes the colour at the top of the page, so
    /// that the page seems to run up to the window's edge (D-092). Off: it
    /// keeps the theme's colour. A theme from the store keeps its own.
    pub top_follows_page: bool,
    /// The pinned shortcuts stay out in the top bar, as a bookmarks bar
    /// does (D-093). Off: they wait out of sight and come out when the
    /// pointer comes to the bar. Ctrl+Shift+B turns it on and off, as in
    /// Chrome. On by default since the owner asked to see them without
    /// the pointer (D-161); a new name, so that a file that still holds
    /// the old switch (`pins_always`, off by default in 0.4.7) does not
    /// keep it.
    pub pins_shown: bool,
    /// Search engine id, see `omnibox::ENGINES`.
    pub search_engine: String,
    /// Bring the tabs of the last time back at the start (they load when
    /// they are shown). Off by default since the owner asked that closing
    /// SKANPro end everything (D-140): the next start is one new tab, and
    /// the tabs of the last time wait behind "Reopen closed tab". A new
    /// name, so that a file that still holds the old switch
    /// (`restore_session`, on by default until 0.4.6) does not keep it.
    pub reopen_tabs: bool,
    /// Put background tabs to sleep to give memory back.
    pub sleep_tabs: bool,
    /// Minutes in the background before a tab's page is discarded.
    pub discard_after_minutes: u32,
    /// A video that plays with sound goes into the mini player when the
    /// person leaves its tab, and back when they return (D-063). Off by
    /// default since the owner found it in the way (D-071); the button on
    /// the video is how a video goes there. A new name, so that a file that
    /// still holds the old switch (`auto_mini_player`, on) does not keep it.
    pub mini_on_tab_switch: bool,
    /// The mini player's button on a video (D-071). Off: no button; Alt+P
    /// and the menu still do it (D-100).
    pub mini_button: bool,
    /// Show the dislike count on YouTube, from the Return YouTube Dislike
    /// service (the owner asked for it; the video's id goes to that
    /// service, which the switch's hint says).
    pub youtube_dislikes: bool,
    /// When a server turns a page away because the cookies sent with it
    /// grew too big (400 or 431), drop as few of that site's cookies as
    /// it takes and load the page again (D-145): the cookies its scripts
    /// set, biggest first; all of them only if the server still refuses.
    pub fix_big_cookies: bool,
    /// The extensions page's developer mode, as Chrome's and Edge's
    /// (D-180): extensions of the person's own can be added from a folder
    /// or a .crx/.zip file, and each card shows its id and where it came
    /// from. Off by default, as there: a page that talks someone into
    /// adding a file would need it turned on first.
    pub ext_developer: bool,
    pub shield: ShieldSettings,
    pub downloads: DownloadSettings,
    pub passwords: PasswordSettings,
    pub zoom: ZoomSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "vi".into(),
            theme: ThemeMode::System,
            accent: String::new(),
            wallpaper: Wallpaper::Off,
            store_theme: None,
            dock_size: DockSize::Medium,
            dock_compact: false,
            dock_tuck: true,
            newtab_shortcuts: true,
            eyes_lively: true,
            eyes_feelings: true,
            sharp_site_icons: true,
            reduce_motion: false,
            top_follows_page: true,
            pins_shown: true,
            search_engine: "google".into(),
            reopen_tabs: false,
            sleep_tabs: true,
            discard_after_minutes: 30,
            mini_on_tab_switch: false,
            mini_button: true,
            youtube_dislikes: true,
            fix_big_cookies: true,
            ext_developer: false,
            shield: ShieldSettings::default(),
            downloads: DownloadSettings::default(),
            passwords: PasswordSettings::default(),
            zoom: ZoomSettings::default(),
        }
    }
}

impl Settings {
    /// Load settings. A missing file gives defaults; a corrupt file is kept
    /// beside the original as `.bad` (so nothing is silently lost) and
    /// defaults are used.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else { return Self::default() };
        match serde_json::from_str::<Self>(&text) {
            Ok(mut s) => {
                s.normalize();
                s
            }
            Err(_) => {
                let _ = std::fs::rename(path, path.with_extension("json.bad"));
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::paths::write_atomic(path, text.as_bytes())
    }

    /// Change one field by its JSON path (`dock_size`, `shield.enabled`).
    /// The settings page sends these; the value is validated by
    /// round-tripping through the typed struct, so a bad value changes
    /// nothing and returns an error.
    pub fn set(&mut self, key: &str, value: serde_json::Value) -> Result<(), String> {
        let mut tree = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        let mut node = &mut tree;
        let mut parts = key.split('.').peekable();
        while let Some(part) = parts.next() {
            let obj = node.as_object_mut().ok_or_else(|| format!("{key}: not an object"))?;
            if parts.peek().is_none() {
                if !obj.contains_key(part) {
                    return Err(format!("{key}: unknown setting"));
                }
                obj.insert(part.to_string(), value);
                break;
            }
            node = obj.get_mut(part).ok_or_else(|| format!("{key}: unknown setting"))?;
        }
        let mut changed: Self = serde_json::from_value(tree).map_err(|e| format!("{key}: {e}"))?;
        changed.normalize();
        *self = changed;
        Ok(())
    }

    /// Values the type system cannot check (they come from a file or from a
    /// page) are pulled back to something the rest of the program knows.
    fn normalize(&mut self) {
        if !crate::i18n::LANGUAGES.iter().any(|(code, _)| *code == self.language) {
            self.language = Self::default().language;
        }
        if !crate::omnibox::ENGINES.iter().any(|e| e.id == self.search_engine) {
            self.search_engine = Self::default().search_engine;
        }
        self.discard_after_minutes = self.discard_after_minutes.clamp(5, 24 * 60);
        if self.passwords.follow_from.len() > 300 {
            self.passwords.follow_from.clear();
        }
        self.zoom.default = crate::zoom::normal_default(self.zoom.default);
        self.accent = match parse_hex(self.accent.trim()) {
            Some(rgb) => format!("#{rgb:06X}"),
            None => String::new(),
        };
        if !Path::new(&self.downloads.folder).is_absolute() {
            self.downloads.folder.clear();
        }
        if self.store_theme.as_mut().is_some_and(|t| !t.normalize()) {
            self.store_theme = None;
        }
        // The theme's picture only while there is a theme with one.
        if self.wallpaper == Wallpaper::Theme && self.store_theme.as_ref().is_none_or(|t| t.picture.is_none()) {
            self.wallpaper = Wallpaper::Off;
        }
    }

    /// The chosen accent colour as `0xRRGGBB`, if one is chosen.
    pub fn accent_rgb(&self) -> Option<u32> {
        parse_hex(&self.accent)
    }
}

/// `#RRGGBB` (any case) as `0xRRGGBB`.
fn parse_hex(text: &str) -> Option<u32> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_match_the_brief() {
        let s = Settings::default();
        assert_eq!(s.language, "vi");
        assert_eq!(s.search_engine, "google");
        assert!(s.shield.enabled);
        assert_eq!(s.dock_size, DockSize::Medium);
        // "qua trang khác nó tự động mở thì phiền lắm" (2026-12-08)
        assert!(!s.mini_on_tab_switch);
        // "Hiện lại nút dislike youtube"
        assert!(s.youtube_dislikes);
        // Lively eyes and sharp tiles (2026-12-09, asks 10 and 11), faces
        // for what is typed ("khi gõ gì đó sẽ có hiệu ứng dễ thương, hoặc
        // tức giận...", 2026-12-09 23:40).
        assert!(s.eyes_lively && s.sharp_site_icons && s.eyes_feelings);
        // Shortcuts shown unless he turns them off (2026-12-09 18:16).
        assert!(s.newtab_shortcuts);
        // "nếu tắt thì tắt hết luôn, tại sao mấy tab tôi mở, khi đóng trình
        // duyệt bật lên lại thì nó hiện lại?" (2026-12-09)
        assert!(!s.reopen_tabs);
    }

    #[test]
    fn a_file_from_before_the_eyes_and_icons_switches_has_them_on() {
        let older: Settings = serde_json::from_str(r#"{"dock_size":"small","reduce_motion":false}"#).unwrap();
        assert!(older.eyes_lively && older.sharp_site_icons && older.newtab_shortcuts && older.eyes_feelings);
        let mut s = older;
        s.set("eyes_lively", json!(false)).unwrap();
        s.set("sharp_site_icons", json!(false)).unwrap();
        assert!(!s.eyes_lively && !s.sharp_site_icons);
        assert!(s.set("eyes_lively", json!("a bit")).is_err());
    }

    #[test]
    fn the_tabs_of_the_last_time_stay_closed_also_for_a_file_with_the_old_switch_on() {
        let older: Settings = serde_json::from_str(r#"{"dock_size":"small","restore_session":true}"#).unwrap();
        assert!(!older.reopen_tabs);
        assert_eq!(older.dock_size, DockSize::Small);
        let mut s = Settings::default();
        s.set("reopen_tabs", json!(true)).unwrap();
        assert!(s.reopen_tabs);
        assert!(s.set("restore_session", json!(true)).is_err(), "the old name is gone");
    }

    #[test]
    fn the_mini_player_on_tab_switch_is_off_also_for_a_file_with_the_old_switch_on() {
        let mut s = Settings::default();
        s.set("mini_on_tab_switch", json!(true)).unwrap();
        assert!(s.mini_on_tab_switch);
        assert!(s.set("mini_on_tab_switch", json!("sometimes")).is_err());
        let older: Settings = serde_json::from_str(r#"{"dock_size":"small","auto_mini_player":true}"#).unwrap();
        assert!(!older.mini_on_tab_switch);
    }

    #[test]
    fn a_file_from_before_the_two_new_switches_keeps_both_on() {
        // Both did their thing before they had a switch (D-100).
        let older: Settings = serde_json::from_str(r#"{"dock_size":"small","dock_compact":true}"#).unwrap();
        assert!(older.dock_tuck && older.mini_button);
        let mut s = Settings::default();
        s.set("dock_tuck", json!(false)).unwrap();
        s.set("mini_button", json!(false)).unwrap();
        assert!(!s.dock_tuck && !s.mini_button);
    }

    #[test]
    fn developer_mode_for_extensions_starts_off_and_turns_on() {
        let older: Settings = serde_json::from_str(r#"{"dock_size":"small"}"#).unwrap();
        assert!(!older.ext_developer && !Settings::default().ext_developer);
        let mut s = Settings::default();
        s.set("ext_developer", json!(true)).unwrap();
        assert!(s.ext_developer);
        assert!(s.set("ext_developer", json!("yes")).is_err());
    }

    #[test]
    fn the_top_bar_follows_the_page_also_for_a_file_from_before() {
        let older: Settings = serde_json::from_str(r#"{"dock_size":"small"}"#).unwrap();
        assert!(older.top_follows_page);
        let mut s = Settings::default();
        s.set("top_follows_page", json!(false)).unwrap();
        assert!(!s.top_follows_page);
        assert!(s.set("top_follows_page", json!("#fff")).is_err());
    }

    #[test]
    fn the_pins_are_shown_even_where_the_old_switch_said_otherwise() {
        let older: Settings = serde_json::from_str(r#"{"top_follows_page":false,"pins_always":false}"#).unwrap();
        assert!(older.pins_shown);
        let mut s = Settings::default();
        s.set("pins_shown", json!(false)).unwrap();
        assert!(!s.pins_shown);
        assert!(s.set("pins_shown", json!(1)).is_err());
    }

    #[test]
    fn partial_file_keeps_other_defaults() {
        let s: Settings = serde_json::from_str(r#"{"dock_size":"large","unknown":1}"#).unwrap();
        assert_eq!(s.dock_size, DockSize::Large);
        assert_eq!(s.language, "vi");
    }

    #[test]
    fn set_by_path_validates() {
        let mut s = Settings::default();
        s.set("dock_size", json!("small")).unwrap();
        s.set("shield.enabled", json!(false)).unwrap();
        assert_eq!(s.dock_size, DockSize::Small);
        assert!(!s.shield.enabled);
        assert!(s.set("dock_size", json!("huge")).is_err());
        assert!(s.set("nope", json!(1)).is_err());
        assert_eq!(s.dock_size, DockSize::Small, "a rejected value changes nothing");
    }

    #[test]
    fn unknown_choices_fall_back_to_the_defaults() {
        let mut s = Settings::default();
        s.set("language", json!("en")).unwrap();
        assert_eq!(s.language, "en");
        s.set("language", json!("tlh")).unwrap();
        assert_eq!(s.language, "vi");
        s.set("search_engine", json!("https://evil.example/?q=")).unwrap();
        assert_eq!(s.search_engine, "google");
        s.set("discard_after_minutes", json!(0)).unwrap();
        assert_eq!(s.discard_after_minutes, 5);
    }

    #[test]
    fn the_default_zoom_is_one_the_settings_offer() {
        let mut s = Settings::default();
        assert_eq!(s.zoom, ZoomSettings { default: 100, per_site: true });
        s.set("zoom.default", json!(125)).unwrap();
        assert_eq!(s.zoom.default, 125);
        s.set("zoom.default", json!(123)).unwrap();
        assert_eq!(s.zoom.default, 125, "pulled to the nearest offered");
        s.set("zoom.default", json!(0)).unwrap();
        assert_eq!(s.zoom.default, 50);
        assert!(s.set("zoom.default", json!("big")).is_err());
        s.set("zoom.per_site", json!(false)).unwrap();
        assert!(!s.zoom.per_site);
        let older: Settings = serde_json::from_str(r#"{"dock_size":"large"}"#).unwrap();
        assert_eq!(older.zoom, ZoomSettings::default(), "a file from before keeps the defaults");
    }

    #[test]
    fn the_accent_is_a_colour_or_the_systems() {
        let mut s = Settings::default();
        assert_eq!(s.accent_rgb(), None, "the system's own by default");
        s.set("accent", json!("#30a46c")).unwrap();
        assert_eq!(s.accent, "#30A46C");
        assert_eq!(s.accent_rgb(), Some(0x30A46C));
        for bad in ["30A46C", "#30A46", "#30A46CFF", "#GGGGGG", "red", "url(x)"] {
            s.set("accent", json!(bad)).unwrap();
            assert_eq!(s.accent, "", "{bad}");
        }
        assert!(s.set("accent", json!(5)).is_err());
    }

    #[test]
    fn the_new_tab_picture_is_off_until_chosen_and_survives_a_later_version() {
        let mut s = Settings::default();
        assert_eq!(s.wallpaper, Wallpaper::Off, "Bing is asked only once the person chooses it");
        s.set("wallpaper", json!("daily")).unwrap();
        assert_eq!(s.wallpaper, Wallpaper::Daily);
        s.set("wallpaper", json!("own")).unwrap();
        assert_eq!(s.wallpaper, Wallpaper::Own);
        // A choice from a later version is "off" here, and the rest stays.
        let later: Settings = serde_json::from_str(r#"{"wallpaper":"store","dock_size":"large"}"#).unwrap();
        assert_eq!((later.wallpaper, later.dock_size), (Wallpaper::Off, DockSize::Large));
        assert_eq!(serde_json::to_value(Wallpaper::Daily).unwrap(), json!("daily"));
    }

    fn a_store_theme() -> serde_json::Value {
        json!({
            "id": "abcdefghijklmnopabcdefghijklmnop", "name": " Night  Sky\u{7} ", "version": "1.2",
            "frame": "#1a2b3c", "toolbar": "#2B3C4D", "toolbar_text": "white", "ntp": "#000000",
            "picture": { "x": "LEFT", "y": "middle", "repeat": "repeat-x", "scale": 3 }
        })
    }

    #[test]
    fn a_store_theme_is_kept_as_colours_and_a_placement_that_make_sense() {
        let mut s = Settings::default();
        assert_eq!(s.store_theme, None, "none until the person chooses one");
        s.set("store_theme", a_store_theme()).unwrap();
        let t = s.store_theme.clone().unwrap();
        assert_eq!((t.name.as_str(), t.frame.as_str(), t.toolbar.as_str()), ("Night  Sky", "#1A2B3C", "#2B3C4D"));
        assert_eq!(t.toolbar_text, "", "not a colour: as if the theme said nothing");
        assert_eq!(StoreTheme::rgb(&t.ntp), Some(0));
        assert_eq!(t.picture, Some(Placement { x: "left".into(), y: "center".into(), repeat: "repeat-x".into(), scale: 1 }));
        // Its picture can be chosen while it has one...
        s.set("wallpaper", json!("theme")).unwrap();
        assert_eq!(s.wallpaper, Wallpaper::Theme);
        // ... and goes with it.
        s.set("store_theme", json!(null)).unwrap();
        assert_eq!((s.store_theme.clone(), s.wallpaper), (None, Wallpaper::Off));
        // No id, or no colour for the bars: nothing to use.
        for (key, bad) in [("id", "not-a-store-id"), ("id", "ABCDEFGHIJKLMNOPABCDEFGHIJKLMNOP"), ("frame", "nope"), ("toolbar", "")] {
            let mut theme = a_store_theme();
            theme[key] = json!(bad);
            s.set("store_theme", theme).unwrap();
            assert_eq!(s.store_theme, None, "{key} = {bad}");
        }
        // A theme without a picture leaves none to choose.
        let mut plain = a_store_theme();
        plain["picture"] = json!(null);
        s.set("store_theme", plain).unwrap();
        s.set("wallpaper", json!("theme")).unwrap();
        assert_eq!(s.wallpaper, Wallpaper::Off);
        // A file of a version without themes from the store reads as none.
        let older: Settings = serde_json::from_str(r#"{"wallpaper":"own"}"#).unwrap();
        assert_eq!((older.store_theme, older.wallpaper), (None, Wallpaper::Own));
    }

    #[test]
    fn the_download_folder_is_absolute_or_the_default() {
        let mut s = Settings::default();
        assert_eq!(s.downloads, DownloadSettings::default());
        s.set("downloads.ask", json!(true)).unwrap();
        assert!(s.downloads.ask);
        assert!(s.downloads.video_button, "on by default");
        s.set("downloads.video_button", json!(false)).unwrap();
        assert!(!s.downloads.video_button);
        s.set("downloads.folder", json!("relative/dir")).unwrap();
        assert_eq!(s.downloads.folder, "");
        let absolute = if cfg!(windows) { r"E:\Downloads" } else { "/data/downloads" };
        s.set("downloads.folder", json!(absolute)).unwrap();
        assert_eq!(s.downloads.folder, absolute);
    }

    #[test]
    fn saved_passwords_are_offered_and_filled_unless_turned_off() {
        let mut s = Settings::default();
        assert!(s.passwords.offer && s.passwords.fill);
        s.set("passwords.offer", json!(false)).unwrap();
        assert!(!s.passwords.offer && s.passwords.fill);
        assert!(s.set("passwords.fill", json!("yes")).is_err());
        // Following another browser is off until asked for (D-113).
        assert!(!s.passwords.follow && s.passwords.follow_from.is_empty());
        s.set("passwords.follow", json!(true)).unwrap();
        assert!(s.passwords.follow);
        // A file from before has none: both on.
        let old: Settings = serde_json::from_str(r#"{"language":"vi"}"#).unwrap();
        assert_eq!(old.passwords, PasswordSettings::default());
    }
}
