//! The icons of the sites a person visits, for the new tab page's tiles and
//! the history page. One JSON file of host -> PNG, written with the history.
//! Only the most recently seen hosts are kept: the tiles never show more than
//! a dozen.
//!
//! Two pictures per site (D-131). The engine's favicon comes with every page
//! but is made for a tab strip: 16 or 32 pixels, blurred when a tile draws it
//! at 26 points on a screen at 125 % or more. So the site's own big icon is
//! looked for as well (its `apple-touch-icon`, a large `icon`, its web app
//! manifest's icons; `pick` and `manifest_icons` below), fetched away from
//! the main thread and kept at `BIG` pixels. A tile shows the big one when
//! there is one.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Hosts kept. Far more than the page shows, so that a site that drops off
/// the tiles for a while still has its icon when it comes back.
const CAP: usize = 96;
/// The engine's favicon is drawn at 32 px at most; anything bigger is
/// refused rather than stored (the app sends icons scaled to 64 px).
const MAX_PNG: usize = 24 * 1024;
/// The side of a site's big icon as kept: a tile draws 26 points, which is
/// 59 pixels at 225 %, so it stays sharp on any common screen.
pub const BIG: u32 = 64;
/// A big icon smaller than this is no better than the favicon.
pub const BIG_AT_LEAST: u32 = 48;
/// A big icon at `BIG` pixels, as PNG, is a few KB; this is the ceiling.
const MAX_BIG_PNG: usize = 48 * 1024;
/// How often a site's big icon is looked for again: a site that has one
/// rarely changes it; one that has none may get one.
const REFRESH_SECS: u64 = 30 * 86_400;
const RETRY_SECS: u64 = 3 * 86_400;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Entry {
    /// The engine's favicon, PNG in base64 (empty: none seen yet).
    #[serde(default)]
    png: String,
    /// Unix seconds when the site last showed an icon.
    #[serde(default)]
    seen: u64,
    /// The site's own big icon, PNG in base64, `BIG` pixels (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    big: String,
    /// Unix seconds when the big icon was last looked for (0: never).
    #[serde(default, skip_serializing_if = "is_zero")]
    looked: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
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
            Some(entry) => {
                entry.png = encoded;
                entry.seen = now;
                self.dirty = true;
            }
            None => {
                self.map.insert(host.to_string(), Entry { png: encoded, seen: now, ..Entry::default() });
                self.dirty = true;
            }
        }
        self.trim();
    }

    /// Whether the site's big icon should be looked for now: never looked
    /// for, or not for a month (for some days when there was none).
    pub fn wants_big(&self, host: &str, now: u64) -> bool {
        if host.is_empty() {
            return false;
        }
        match self.map.get(host) {
            None => true,
            Some(e) if e.looked == 0 => true,
            Some(e) => now.saturating_sub(e.looked) >= if e.big.is_empty() { RETRY_SECS } else { REFRESH_SECS },
        }
    }

    /// The site's big icon was looked for: this is what came of it (`None`:
    /// nothing usable). A found icon replaces the one before; nothing found
    /// keeps it.
    pub fn set_big(&mut self, host: &str, png: Option<&[u8]>, now: u64) {
        if host.is_empty() {
            return;
        }
        let png = png.filter(|p| !p.is_empty() && p.len() <= MAX_BIG_PNG && p.starts_with(b"\x89PNG"));
        let entry = self.map.entry(host.to_string()).or_insert_with(|| Entry { seen: now, ..Entry::default() });
        entry.looked = now;
        if let Some(png) = png {
            entry.big = base64(png);
            entry.seen = now;
        }
        self.dirty = true;
        self.trim();
    }

    pub fn has_big(&self, host: &str) -> bool {
        self.map.get(host).is_some_and(|e| !e.big.is_empty())
    }

    fn trim(&mut self) {
        if self.map.len() > CAP {
            let mut ages: Vec<(u64, String)> = self.map.iter().map(|(h, e)| (e.seen, h.clone())).collect();
            ages.sort();
            for (_, host) in ages.into_iter().take(self.map.len() - CAP) {
                self.map.remove(&host);
            }
        }
    }

    /// The icon as a `data:` address an `<img>` can show: the big one when
    /// there is one, else the favicon.
    pub fn data_url(&self, host: &str) -> Option<String> {
        let e = self.map.get(host)?;
        let png = if e.big.is_empty() { &e.png } else { &e.big };
        (!png.is_empty()).then(|| format!("data:image/png;base64,{png}"))
    }

    /// The favicon alone (small rows such as the history page's).
    pub fn small_data_url(&self, host: &str) -> Option<String> {
        let e = self.map.get(host)?;
        let png = if e.png.is_empty() { &e.big } else { &e.png };
        (!png.is_empty()).then(|| format!("data:image/png;base64,{png}"))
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

// ----- which of a site's icons is worth fetching -----

/// An icon a page names (`<link rel=... href=... sizes=... type=...>`, or an
/// entry of its manifest). Untrusted: it comes from the page.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Candidate {
    pub href: String,
    pub rel: String,
    pub sizes: String,
    pub kind: String,
    /// The manifest's `purpose` (empty for a link).
    pub purpose: String,
}

/// The longest address that is fetched.
const MAX_HREF: usize = 2048;
/// At most this many of a page's icons are tried.
pub const MAX_TRIES: usize = 3;

/// The side in pixels a candidate says it has, 0 when it does not say.
fn side(c: &Candidate) -> u32 {
    let said = c
        .sizes
        .split_ascii_whitespace()
        .filter_map(|s| {
            let (w, h) = s.to_ascii_lowercase().split_once('x').map(|(w, h)| (w.to_string(), h.to_string()))?;
            Some(w.parse::<u32>().ok()?.min(h.parse::<u32>().ok()?))
        })
        .max();
    let rel = c.rel.to_ascii_lowercase();
    match said {
        Some(n) => n,
        // Apple's touch icons are 180 px unless they say otherwise; GitHub's
        // "fluid-icon" is 512.
        None if rel.split_ascii_whitespace().any(|r| r.starts_with("apple-touch-icon")) => 180,
        None if rel.split_ascii_whitespace().any(|r| r == "fluid-icon") => 512,
        None => 0,
    }
}

/// Whether the candidate is a picture this program can read (no SVG: the
/// picture library has no vector renderer; mask icons are one-colour SVGs).
fn readable(c: &Candidate) -> bool {
    let kind = c.kind.to_ascii_lowercase();
    let path = c.href.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    let rel = c.rel.to_ascii_lowercase();
    let purpose = c.purpose.to_ascii_lowercase();
    !kind.contains("svg")
        && !path.ends_with(".svg")
        && !rel.split_ascii_whitespace().any(|r| r == "mask-icon")
        && !(purpose.split_ascii_whitespace().any(|p| p == "monochrome") && !purpose.split_ascii_whitespace().any(|p| p == "any"))
        && (c.href.starts_with("https://") || c.href.starts_with("http://"))
        && c.href.len() <= MAX_HREF
        && !c.href.contains(char::is_whitespace)
}

/// The addresses worth fetching, best first, at most `MAX_TRIES`: the
/// smallest that is at least 96 px (sharp, and not a big download), then
/// those of 64 to 95, then those that do not say their size (often a
/// `favicon.ico` with a 48 or 64 px picture inside). Smaller ones are no
/// better than the engine's favicon. Icons a manifest made "maskable" only
/// (a full-bleed square with a margin) come after the others of their size.
pub fn pick(candidates: &[Candidate]) -> Vec<String> {
    let mut ranked: Vec<(u8, u32, bool, &str)> = candidates
        .iter()
        .filter(|c| readable(c))
        .filter_map(|c| {
            let s = side(c);
            let band = match s {
                96.. => 0,
                64..=95 => 1,
                0 => 2,
                _ => return None,
            };
            let purpose = c.purpose.to_ascii_lowercase();
            let maskable_only = !purpose.is_empty() && !purpose.split_ascii_whitespace().any(|p| p == "any");
            // Within the first band the smallest is best; below it the biggest.
            let order = if band == 0 { s } else { u32::MAX - s };
            Some((band, order, maskable_only, c.href.as_str()))
        })
        .collect();
    ranked.sort_by_key(|r| (r.2, r.0, r.1));
    let mut out: Vec<String> = Vec::new();
    for (.., href) in ranked {
        if !out.iter().any(|h| h == href) {
            out.push(href.to_string());
        }
        if out.len() == MAX_TRIES {
            break;
        }
    }
    out
}

/// The icons a web app manifest names, with their addresses made whole
/// against the manifest's own. Anything that is not a manifest is none.
pub fn manifest_icons(json: &str, manifest_url: &str) -> Vec<Candidate> {
    let Ok(base) = url::Url::parse(manifest_url) else { return Vec::new() };
    let Ok(serde_json::Value::Object(doc)) = serde_json::from_str::<serde_json::Value>(json) else { return Vec::new() };
    let Some(serde_json::Value::Array(icons)) = doc.get("icons") else { return Vec::new() };
    let field = |icon: &serde_json::Value, name: &str| icon.get(name).and_then(|v| v.as_str()).unwrap_or("").chars().take(200).collect::<String>();
    icons
        .iter()
        .take(32)
        .filter_map(|icon| {
            let src = icon.get("src")?.as_str()?;
            let href = base.join(src).ok()?.to_string();
            Some(Candidate { href, rel: "manifest".into(), sizes: field(icon, "sizes"), kind: field(icon, "type"), purpose: field(icon, "purpose") })
        })
        .collect()
}

/// Where a site keeps its touch icon by convention when no page names one
/// (`/apple-touch-icon.png`, as Safari looks for it), for a page at `page`.
pub fn conventional(page: &str) -> Option<String> {
    let url = url::Url::parse(page).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(())?;
    url.join("/apple-touch-icon.png").ok().map(|u| u.to_string())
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

    #[test]
    fn a_big_icon_wins_over_the_favicon_and_a_new_favicon_keeps_it() {
        let mut icons = SiteIcons::default();
        icons.set("example.com", PNG, 1);
        let small = icons.data_url("example.com").unwrap();
        icons.set_big("example.com", Some(b"\x89PNG big one"), 2);
        let big = icons.data_url("example.com").unwrap();
        assert_ne!(small, big);
        assert!(icons.has_big("example.com"));
        // The engine sends the favicon again with every page: the big one stays.
        icons.set("example.com", b"\x89PNG newer favicon", 3);
        assert_eq!(icons.data_url("example.com").unwrap(), big);
        // Small rows still get the favicon.
        assert!(icons.small_data_url("example.com").unwrap().ends_with(&base64(b"\x89PNG newer favicon")));
        // Nothing found later keeps what was found before; junk is nothing.
        icons.set_big("example.com", None, 4);
        icons.set_big("example.com", Some(b"GIF89a"), 5);
        assert_eq!(icons.data_url("example.com").unwrap(), big);
    }

    #[test]
    fn a_site_with_a_big_icon_only_has_one_too() {
        let mut icons = SiteIcons::default();
        icons.set_big("new.com", Some(b"\x89PNG big"), 1);
        assert!(icons.data_url("new.com").is_some());
        assert!(icons.small_data_url("new.com").is_some());
        icons.set_big("none.com", None, 1);
        assert!(icons.data_url("none.com").is_none());
    }

    #[test]
    fn big_icons_are_looked_for_once_a_month_or_after_some_days_when_there_was_none() {
        let mut icons = SiteIcons::default();
        let day = 86_400;
        assert!(icons.wants_big("a.com", 10));
        assert!(!icons.wants_big("", 10));
        icons.set("a.com", PNG, 10);
        assert!(icons.wants_big("a.com", 10), "a favicon alone is not a look");
        icons.set_big("a.com", None, 10);
        assert!(!icons.wants_big("a.com", 10 + 2 * day));
        assert!(icons.wants_big("a.com", 10 + 3 * day));
        icons.set_big("a.com", Some(b"\x89PNG big"), 20);
        assert!(!icons.wants_big("a.com", 20 + 29 * day));
        assert!(icons.wants_big("a.com", 20 + 30 * day));
    }

    #[test]
    fn files_written_before_big_icons_are_still_read() {
        let dir = std::env::temp_dir().join(format!("skanpro-icons-old-{}", std::process::id()));
        let path = dir.join("site-icons.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"example.com":{"png":"iVBORw0K","seen":5}}"#).unwrap();
        let icons = SiteIcons::load(&path);
        assert_eq!(icons.data_url("example.com").as_deref(), Some("data:image/png;base64,iVBORw0K"));
        assert!(icons.wants_big("example.com", 6));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn link(href: &str, rel: &str, sizes: &str, kind: &str) -> Candidate {
        Candidate { href: href.into(), rel: rel.into(), sizes: sizes.into(), kind: kind.into(), purpose: String::new() }
    }

    #[test]
    fn the_smallest_icon_of_96_px_or_more_goes_first() {
        let page = [
            link("https://a.vn/favicon.ico", "icon", "", ""),
            link("https://a.vn/16.png", "icon", "16x16", "image/png"),
            link("https://a.vn/32.png", "icon", "32x32", "image/png"),
            link("https://a.vn/512.png", "icon", "512x512", "image/png"),
            link("https://a.vn/touch.png", "apple-touch-icon", "", ""),
            link("https://a.vn/72.png", "icon", "72x72", "image/png"),
        ];
        assert_eq!(pick(&page), vec!["https://a.vn/touch.png", "https://a.vn/512.png", "https://a.vn/72.png"]);
    }

    #[test]
    fn vector_and_mask_icons_and_strange_addresses_are_left_alone() {
        let page = [
            link("https://a.vn/icon.svg", "icon", "any", "image/svg+xml"),
            link("https://a.vn/logo.SVG?v=2", "icon", "192x192", ""),
            link("https://a.vn/mask.png", "mask-icon", "192x192", ""),
            link("javascript:alert(1)", "apple-touch-icon", "", ""),
            link("data:image/png;base64,AAAA", "apple-touch-icon", "", ""),
            link("file:///C:/x.png", "apple-touch-icon", "", ""),
            link("https://a.vn/a b.png", "apple-touch-icon", "", ""),
            link(&format!("https://a.vn/{}", "x".repeat(MAX_HREF)), "apple-touch-icon", "", ""),
        ];
        assert!(pick(&page).is_empty(), "{:?}", pick(&page));
        // The same address twice is tried once.
        let twice = [link("https://a.vn/t.png", "apple-touch-icon", "", ""), link("https://a.vn/t.png", "apple-touch-icon-precomposed", "", "")];
        assert_eq!(pick(&twice), vec!["https://a.vn/t.png"]);
    }

    #[test]
    fn manifests_are_read_and_maskable_only_icons_come_last() {
        let json = r#"{"name":"A","icons":[
            {"src":"/m/192.png","sizes":"192x192","type":"image/png","purpose":"maskable"},
            {"src":"icons/256.png","sizes":"256x256","type":"image/png"},
            {"src":"icons/mono.png","sizes":"256x256","purpose":"monochrome"},
            {"src":"https://cdn.a.vn/1024.png","sizes":"1024x1024","purpose":"any maskable"}
        ]}"#;
        let found = manifest_icons(json, "https://a.vn/app/manifest.json");
        assert_eq!(found.len(), 4);
        assert_eq!(found[1].href, "https://a.vn/app/icons/256.png");
        assert_eq!(pick(&found), vec!["https://a.vn/app/icons/256.png", "https://cdn.a.vn/1024.png", "https://a.vn/m/192.png"]);
        assert!(manifest_icons("<html>", "https://a.vn/m.json").is_empty());
        assert!(manifest_icons(r#"{"icons":"no"}"#, "https://a.vn/m.json").is_empty());
        assert!(manifest_icons(r#"{"icons":[]}"#, "not a url").is_empty());
    }

    #[test]
    fn the_conventional_touch_icon_is_at_the_root() {
        assert_eq!(conventional("https://www.a.vn/x/y?z").as_deref(), Some("https://www.a.vn/apple-touch-icon.png"));
        assert_eq!(conventional("http://127.0.0.1:8017/p.html").as_deref(), Some("http://127.0.0.1:8017/apple-touch-icon.png"));
        assert!(conventional("skanpro://localhost/newtab").is_none());
        assert!(conventional("nonsense").is_none());
    }
}
