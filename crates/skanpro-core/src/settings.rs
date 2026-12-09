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
        Self { enabled: true, youtube_guard: true, lists: BTreeMap::new(), allowlist: Vec::new(), diagnostics: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct DownloadSettings {
    /// Where downloads are saved: an absolute path, or empty for the
    /// system's Downloads folder. Set by the folder picker, never typed.
    pub folder: String,
    /// Ask where to save each file, as Chrome and Edge can.
    pub ask: bool,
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
    pub dock_size: DockSize,
    /// Compact dock: smaller strip, icons only.
    pub dock_compact: bool,
    pub reduce_motion: bool,
    /// Search engine id, see `omnibox::ENGINES`.
    pub search_engine: String,
    /// Reopen the previous tabs at startup.
    pub restore_session: bool,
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
    /// Show the dislike count on YouTube, from the Return YouTube Dislike
    /// service (the owner asked for it; the video's id goes to that
    /// service, which the switch's hint says).
    pub youtube_dislikes: bool,
    pub shield: ShieldSettings,
    pub downloads: DownloadSettings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "vi".into(),
            theme: ThemeMode::System,
            accent: String::new(),
            wallpaper: Wallpaper::Off,
            dock_size: DockSize::Medium,
            dock_compact: false,
            reduce_motion: false,
            search_engine: "google".into(),
            restore_session: true,
            sleep_tabs: true,
            discard_after_minutes: 30,
            mini_on_tab_switch: false,
            youtube_dislikes: true,
            shield: ShieldSettings::default(),
            downloads: DownloadSettings::default(),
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
        self.accent = match parse_hex(self.accent.trim()) {
            Some(rgb) => format!("#{rgb:06X}"),
            None => String::new(),
        };
        if !Path::new(&self.downloads.folder).is_absolute() {
            self.downloads.folder.clear();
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

    #[test]
    fn the_download_folder_is_absolute_or_the_default() {
        let mut s = Settings::default();
        assert_eq!(s.downloads, DownloadSettings::default());
        s.set("downloads.ask", json!(true)).unwrap();
        assert!(s.downloads.ask);
        s.set("downloads.folder", json!("relative/dir")).unwrap();
        assert_eq!(s.downloads.folder, "");
        let absolute = if cfg!(windows) { r"E:\Downloads" } else { "/data/downloads" };
        s.set("downloads.folder", json!(absolute)).unwrap();
        assert_eq!(s.downloads.folder, absolute);
    }
}
