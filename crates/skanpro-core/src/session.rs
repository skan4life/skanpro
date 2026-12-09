//! The tabs and window placement to bring back at the next start.

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct SessionTab {
    pub url: String,
    pub title: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
pub struct WindowGeometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Session {
    pub tabs: Vec<SessionTab>,
    pub active: usize,
    pub window: Option<WindowGeometry>,
}

impl Session {
    pub fn load(path: &Path) -> Self {
        let mut session: Self = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        // Our pages as Windows builds before 0.4.1 spelled them (D-080).
        for tab in &mut session.tabs {
            if let std::borrow::Cow::Owned(url) = crate::omnibox::current_spelling(&tab.url) {
                tab.url = url;
            }
        }
        session
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::paths::write_atomic(path, &self.bytes())
    }

    /// The file's content.
    pub fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garbage_gives_empty_session() {
        let p = std::env::temp_dir().join(format!("skanpro-session-{}.json", std::process::id()));
        std::fs::write(&p, "{not json").unwrap();
        assert_eq!(Session::load(&p), Session::default());
        let s = Session { tabs: vec![SessionTab { url: "https://a.vn/".into(), title: "A".into() }], active: 0, window: None };
        s.save(&p).unwrap();
        assert_eq!(Session::load(&p), s);
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn our_pages_come_back_at_their_current_address() {
        let p = std::env::temp_dir().join(format!("skanpro-session-old-{}.json", std::process::id()));
        std::fs::write(&p, r#"{"tabs": [{"url": "https://skanpro.localhost/settings", "title": "Cài đặt"}, {"url": "https://a.vn/", "title": "A"}]}"#).unwrap();
        let s = Session::load(&p);
        assert_eq!(s.tabs[0].url, "skanpro://localhost/settings");
        assert_eq!(s.tabs[1].url, "https://a.vn/");
        let _ = std::fs::remove_file(p);
    }
}
