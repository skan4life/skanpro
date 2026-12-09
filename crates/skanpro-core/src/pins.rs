//! Pinned shortcuts (D-093): the pages a person keeps at hand, as a
//! bookmarks bar keeps them. They wait out of sight in the top bar and come
//! out when the pointer comes to it. One JSON file, in the order they were
//! pinned. Nothing here touches the screen: the app shows them.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// More would not fit any top bar, and a list this long is a history.
pub const MAX: usize = 100;
/// A title is cut to this many characters.
const MAX_TITLE: usize = 200;
/// An address longer than this is not kept (a data: address, a search with
/// a whole page in it).
const MAX_URL: usize = 4096;
/// A site's icon as base64 PNG: the site icons' own limit (24 KB) in base64.
const MAX_ICON: usize = 32 * 1024 + 4;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    pub url: String,
    pub title: String,
    /// The site's icon when it was pinned (or last seen), PNG in base64;
    /// empty when the site had none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
}

/// What pinning the page in front came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toggled {
    Added(usize),
    Removed(usize),
    /// Already `MAX` pins.
    Full,
    /// Not a page that can be pinned (not http or https, too long), or the
    /// pins are only read here (an incognito window).
    Refused,
}

#[derive(Debug, Default)]
pub struct Pins {
    list: Vec<Pin>,
    /// Where they are kept; None in an incognito window, which reads the
    /// person's pins and changes nothing.
    path: Option<PathBuf>,
    unsaved: bool,
}

/// Only web pages are pinned: what a pin opens is typed into no address
/// bar, so it must be a page the person could have gone to.
fn pinnable(url: &str) -> bool {
    url.len() <= MAX_URL && (url.starts_with("https://") || url.starts_with("http://")) && crate::omnibox::host(url).is_some_and(|h| !h.is_empty())
}

fn icon_ok(icon: &str) -> bool {
    icon.len() <= MAX_ICON && icon.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

fn tidy_title(title: &str, url: &str) -> String {
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title: String = title.chars().take(MAX_TITLE).collect();
    if title.is_empty() {
        crate::omnibox::host(url).unwrap_or_default()
    } else {
        title
    }
}

impl Pins {
    /// The pins kept at `path`. `keep`: false in an incognito window, which
    /// reads them and never writes. A missing or broken file is no pins; a
    /// broken one is set aside as `.bad`, as the settings are.
    pub fn load(path: &Path, keep: bool) -> Self {
        let list = match std::fs::read_to_string(path) {
            Ok(text) => match serde_json::from_str::<Vec<Pin>>(&text) {
                Ok(list) => list,
                Err(_) => {
                    if keep {
                        let _ = std::fs::rename(path, path.with_extension("json.bad"));
                    }
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };
        let mut pins = Self { list: Vec::new(), path: keep.then(|| path.to_path_buf()), unsaved: false };
        for pin in list {
            if pins.list.len() < MAX && pinnable(&pin.url) && pins.find(&pin.url).is_none() {
                let icon = if icon_ok(&pin.icon) { pin.icon } else { String::new() };
                pins.list.push(Pin { title: tidy_title(&pin.title, &pin.url), url: pin.url, icon });
            }
        }
        pins
    }

    pub fn list(&self) -> &[Pin] {
        &self.list
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Whether changes are kept (not in an incognito window).
    pub fn kept(&self) -> bool {
        self.path.is_some()
    }

    /// Whether the page at `url` can be pinned (or unpinned) here.
    pub fn can_pin(&self, url: &str) -> bool {
        self.kept() && pinnable(url)
    }

    /// Where the page at `url` is pinned.
    pub fn find(&self, url: &str) -> Option<usize> {
        self.list.iter().position(|p| p.url == url)
    }

    /// Pin the page at the end, or take its pin away if it has one.
    pub fn toggle(&mut self, url: &str, title: &str, icon: &str) -> Toggled {
        if !self.kept() || !pinnable(url) {
            return Toggled::Refused;
        }
        if let Some(at) = self.find(url) {
            self.list.remove(at);
            self.unsaved = true;
            return Toggled::Removed(at);
        }
        if self.list.len() >= MAX {
            return Toggled::Full;
        }
        let icon = if icon_ok(icon) { icon.to_string() } else { String::new() };
        self.list.push(Pin { url: url.to_string(), title: tidy_title(title, url), icon });
        self.unsaved = true;
        Toggled::Added(self.list.len() - 1)
    }

    /// Take away the pin at `at`.
    pub fn remove(&mut self, at: usize) -> Option<Pin> {
        if !self.kept() || at >= self.list.len() {
            return None;
        }
        self.unsaved = true;
        Some(self.list.remove(at))
    }

    /// Move the pin at `from` to `to` (both counted before the move).
    pub fn move_to(&mut self, from: usize, to: usize) -> bool {
        if !self.kept() || from >= self.list.len() || to >= self.list.len() || from == to {
            return false;
        }
        let pin = self.list.remove(from);
        self.list.insert(to, pin);
        self.unsaved = true;
        true
    }

    /// A page showed its icon: the pins of that very page take it, so a pin
    /// made before the icon came, or a site that changed its icon, shows the
    /// one it has now. Returns whether any pin changed.
    pub fn saw_icon(&mut self, url: &str, icon: &str) -> bool {
        if !self.kept() || icon.is_empty() || !icon_ok(icon) {
            return false;
        }
        let mut changed = false;
        for pin in self.list.iter_mut().filter(|p| p.url == url && p.icon != icon) {
            pin.icon = icon.to_string();
            changed = true;
        }
        self.unsaved |= changed;
        changed
    }

    pub fn unsaved(&self) -> bool {
        self.unsaved
    }

    pub fn save(&mut self) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        if !self.unsaved {
            return Ok(());
        }
        let text = serde_json::to_string_pretty(&self.list).map_err(std::io::Error::other)?;
        crate::paths::write_atomic(path, text.as_bytes())?;
        self.unsaved = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-pins-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("pins.json")
    }

    #[test]
    fn a_page_is_pinned_at_the_end_and_a_second_press_takes_it_away() {
        let path = temp("toggle");
        let mut pins = Pins::load(&path, true);
        assert!(pins.is_empty());
        assert_eq!(pins.toggle("https://vnexpress.net/", "VnExpress", ""), Toggled::Added(0));
        assert_eq!(pins.toggle("https://www.youtube.com/", "  YouTube \n ", "iVBORw0KGgo="), Toggled::Added(1));
        assert_eq!(pins.list()[1].title, "YouTube");
        assert_eq!(pins.find("https://www.youtube.com/"), Some(1));
        assert_eq!(pins.toggle("https://vnexpress.net/", "VnExpress", ""), Toggled::Removed(0));
        assert_eq!(pins.find("https://www.youtube.com/"), Some(0));
        pins.save().unwrap();
        let again = Pins::load(&path, true);
        assert_eq!(again.list(), pins.list());
        assert!(!again.unsaved());
    }

    #[test]
    fn only_web_pages_are_pinned() {
        let mut pins = Pins::load(&temp("web"), true);
        for url in ["skanpro://settings", "javascript:alert(1)", "file:///C:/x.html", "data:text/html,x", "https://", "ftp://x.vn/"] {
            assert_eq!(pins.toggle(url, "x", ""), Toggled::Refused, "{url}");
        }
        let long = format!("https://x.vn/?q={}", "a".repeat(MAX_URL));
        assert_eq!(pins.toggle(&long, "x", ""), Toggled::Refused);
        assert!(pins.is_empty());
    }

    #[test]
    fn a_page_without_a_title_is_called_by_its_site_and_a_long_title_is_cut() {
        let mut pins = Pins::load(&temp("titles"), true);
        pins.toggle("https://www.google.com/maps", "", "");
        assert_eq!(pins.list()[0].title, "google.com");
        pins.toggle("https://x.vn/", &"ă".repeat(500), "");
        assert_eq!(pins.list()[1].title.chars().count(), MAX_TITLE);
    }

    #[test]
    fn no_more_than_max() {
        let mut pins = Pins::load(&temp("full"), true);
        for i in 0..MAX {
            assert_eq!(pins.toggle(&format!("https://site{i}.vn/"), "s", ""), Toggled::Added(i));
        }
        assert_eq!(pins.toggle("https://one-more.vn/", "s", ""), Toggled::Full);
        // Taking one away still works when full.
        assert_eq!(pins.toggle("https://site3.vn/", "s", ""), Toggled::Removed(3));
    }

    #[test]
    fn an_incognito_window_reads_the_pins_and_changes_nothing() {
        let path = temp("incognito");
        let mut mine = Pins::load(&path, true);
        mine.toggle("https://vnexpress.net/", "VnExpress", "");
        mine.save().unwrap();
        let mut private = Pins::load(&path, false);
        assert_eq!(private.len(), 1);
        assert_eq!(private.toggle("https://vnexpress.net/", "VnExpress", ""), Toggled::Refused);
        assert_eq!(private.toggle("https://other.vn/", "Other", ""), Toggled::Refused);
        assert!(private.remove(0).is_none() && !private.move_to(0, 0) && !private.saw_icon("https://vnexpress.net/", "AAAA"));
        private.save().unwrap();
        assert_eq!(Pins::load(&path, true).len(), 1);
    }

    #[test]
    fn a_broken_file_is_set_aside_and_bad_entries_are_dropped() {
        let path = temp("broken");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(Pins::load(&path, true).is_empty());
        assert!(path.with_extension("json.bad").exists());
        let entries = r#"[
            {"url": "https://a.vn/", "title": "A"},
            {"url": "https://a.vn/", "title": "A again"},
            {"url": "javascript:alert(1)", "title": "bad"},
            {"url": "https://b.vn/", "title": "B", "icon": "<svg onload=x>"}
        ]"#;
        std::fs::write(&path, entries).unwrap();
        let pins = Pins::load(&path, true);
        assert_eq!(pins.list().iter().map(|p| p.url.as_str()).collect::<Vec<_>>(), ["https://a.vn/", "https://b.vn/"]);
        assert_eq!(pins.list()[1].icon, "", "only base64 is kept as an icon");
    }

    #[test]
    fn a_pin_takes_the_icon_its_page_shows_and_moves_where_it_is_put() {
        let mut pins = Pins::load(&temp("icon"), true);
        pins.toggle("https://a.vn/", "A", "");
        pins.toggle("https://b.vn/", "B", "");
        pins.toggle("https://c.vn/", "C", "");
        pins.save().unwrap();
        assert!(pins.saw_icon("https://b.vn/", "iVBORw0KGgo="));
        assert!(!pins.saw_icon("https://b.vn/", "iVBORw0KGgo="), "the same icon again is no change");
        assert!(!pins.saw_icon("https://b.vn/other", "iVBORw0KGgo="), "another page of the site keeps its own");
        assert!(pins.unsaved());
        assert!(pins.move_to(2, 0));
        assert_eq!(pins.list().iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), ["C", "A", "B"]);
        assert!(!pins.move_to(0, 3));
        assert_eq!(pins.remove(1).map(|p| p.title), Some("A".into()));
    }
}
