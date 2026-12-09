//! The small icons of the sites a person visits, for the new tab page's
//! tiles. One JSON file of host -> PNG, written with the history. Only the
//! most recently seen hosts are kept: the tiles never show more than a dozen.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Hosts kept. Far more than the page shows, so that a site that drops off
/// the tiles for a while still has its icon when it comes back.
const CAP: usize = 96;
/// A tile's icon is drawn at 32 px at most; anything bigger is refused
/// rather than stored (the app sends icons scaled to 64 px).
const MAX_PNG: usize = 24 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Entry {
    /// The PNG, base64.
    png: String,
    /// Unix seconds when the site last showed this icon.
    seen: u64,
}

#[derive(Default)]
pub struct SiteIcons {
    map: HashMap<String, Entry>,
    dirty: bool,
}

impl SiteIcons {
    pub fn load(path: &Path) -> Self {
        let map = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { map, dirty: false }
    }

    pub fn save_if_dirty(&mut self, path: &Path) -> std::io::Result<()> {
        match self.to_save() {
            Some(bytes) => crate::paths::write_atomic(path, &bytes),
            None => Ok(()),
        }
    }

    /// The file's new content if anything changed since the last time it
    /// was asked for, for the writer thread (D-142).
    pub fn to_save(&mut self) -> Option<Vec<u8>> {
        if !self.dirty {
            return None;
        }
        let bytes = serde_json::to_vec(&self.map).ok()?;
        self.dirty = false;
        Some(bytes)
    }

    /// A site showed this icon. Seeing the same icon again only refreshes
    /// its age in memory: the file is not rewritten for that alone.
    pub fn set(&mut self, host: &str, png: &[u8], now: u64) {
        if host.is_empty() || png.is_empty() || png.len() > MAX_PNG || !png.starts_with(b"\x89PNG") {
            return;
        }
        let encoded = base64(png);
        match self.map.get_mut(host) {
            Some(entry) if entry.png == encoded => entry.seen = now,
            _ => {
                self.map.insert(host.to_string(), Entry { png: encoded, seen: now });
                self.dirty = true;
            }
        }
        if self.map.len() > CAP {
            let mut ages: Vec<(u64, String)> = self.map.iter().map(|(h, e)| (e.seen, h.clone())).collect();
            ages.sort();
            for (_, host) in ages.into_iter().take(self.map.len() - CAP) {
                self.map.remove(&host);
            }
        }
    }

    /// The icon as a `data:` address an `<img>` can show.
    pub fn data_url(&self, host: &str) -> Option<String> {
        self.map.get(host).map(|e| format!("data:image/png;base64,{}", e.png))
    }

    pub fn forget(&mut self, host: &str) {
        if self.map.remove(host).is_some() {
            self.dirty = true;
        }
    }

    pub fn clear(&mut self) {
        if !self.map.is_empty() {
            self.map.clear();
            self.dirty = true;
        }
    }

    /// Keep only the icons of the hosts `keep` says yes to.
    pub fn retain(&mut self, mut keep: impl FnMut(&str) -> bool) {
        let before = self.map.len();
        self.map.retain(|host, _| keep(host));
        self.dirty |= self.map.len() != before;
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16) | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8) | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\nrest";

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xFF, 0xEE, 0xDD, 0x00]), "/+7dAA==");
    }

    #[test]
    fn icons_are_kept_per_host_and_only_real_pngs() {
        let mut icons = SiteIcons::default();
        icons.set("example.com", PNG, 1);
        icons.set("bad.com", b"GIF89a", 1);
        icons.set("", PNG, 1);
        icons.set("big.com", &[b"\x89PNG".as_slice(), &vec![0; MAX_PNG]].concat(), 1);
        assert_eq!(icons.len(), 1);
        assert!(icons.data_url("example.com").unwrap().starts_with("data:image/png;base64,iVBORw0K"));
        assert!(icons.data_url("bad.com").is_none());
    }

    #[test]
    fn the_same_icon_again_does_not_rewrite_the_file() {
        let mut icons = SiteIcons::default();
        icons.set("example.com", PNG, 1);
        icons.dirty = false;
        icons.set("example.com", PNG, 2);
        assert!(!icons.dirty);
        icons.set("example.com", b"\x89PNG other", 3);
        assert!(icons.dirty);
    }

    #[test]
    fn the_stalest_hosts_go_first() {
        let mut icons = SiteIcons::default();
        for i in 0..CAP + 5 {
            icons.set(&format!("site{i}.com"), PNG, i as u64);
        }
        assert_eq!(icons.len(), CAP);
        assert!(icons.data_url("site0.com").is_none());
        assert!(icons.data_url(&format!("site{}.com", CAP + 4)).is_some());
    }

    #[test]
    fn icons_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("skanpro-icons-{}", std::process::id()));
        let path = dir.join("site-icons.json");
        let mut icons = SiteIcons::default();
        icons.set("example.com", PNG, 1);
        icons.save_if_dirty(&path).unwrap();
        let back = SiteIcons::load(&path);
        assert_eq!(back.data_url("example.com"), icons.data_url("example.com"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
