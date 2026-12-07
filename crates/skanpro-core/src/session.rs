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
        std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = serde_json::to_string(self).map_err(std::io::Error::other)?;
        crate::paths::write_atomic(path, text.as_bytes())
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
}
