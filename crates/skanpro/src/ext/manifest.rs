//! An unpacked extension's `manifest.json`: what SKANPro shows of it, what
//! it asks to be allowed, and the developer's key written into it (D-079).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;

/// What the person is told an extension may do before it is added, after
/// Chrome's install warnings. Asking for nothing on this list (storage,
/// alarms, menus, ...) needs no warning.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Warning {
    /// Read and change everything on every site.
    AllSites,
    /// Read and change what is on these sites.
    Sites(Vec<String>),
    /// Read and change the browsing history.
    History,
    /// Read the browsing history (what tabs show), when not all sites.
    Tabs,
    Downloads,
    ClipboardRead,
    ClipboardWrite,
    Notifications,
    Location,
    /// Talk to programs on the computer.
    Native,
    Management,
    Privacy,
    /// Block content on any page.
    Block,
    Debugger,
    TopSites,
    ContentSettings,
    Capture,
    Bookmarks,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub description: String,
    /// The page of the extension's toolbar button, inside its folder.
    pub popup: Option<String>,
    /// Its settings page, inside its folder.
    pub options: Option<String>,
    /// Its icons, by size, smallest first.
    pub icons: Vec<(u32, String)>,
    pub warnings: Vec<Warning>,
    /// It uses something SKANPro has no place for (a button without a
    /// window, a side panel, the right-click menu, shortcuts, programs on
    /// the computer): the person is told that some of it may not work.
    pub partly: bool,
}

impl Manifest {
    /// The icon to draw at `px` pixels: the smallest that is at least that
    /// big, or the biggest there is.
    pub fn icon(&self, px: u32) -> Option<&str> {
        icon_for(&self.icons, px)
    }
}

pub fn icon_for(icons: &[(u32, String)], px: u32) -> Option<&str> {
    icons.iter().find(|(size, _)| *size >= px).or(icons.last()).map(|(_, path)| path.as_str())
}

/// JSON the way Chrome reads manifests: `//` and `/* */` comments and
/// commas before `}` or `]` are allowed, and so is a byte order mark.
pub fn lenient_json(text: &str) -> Result<Value, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut in_string = false;
    while i < bytes.len() {
        let c = bytes[i];
        if in_string {
            if c == b'\\' && i + 1 < bytes.len() {
                out.push_str(&text[i..i + 2]);
                i += 2;
                continue;
            }
            if c == b'"' {
                in_string = false;
            }
        } else if c == b'"' {
            in_string = true;
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let end = text[i + 2..].find("*/").map_or(bytes.len(), |at| i + 2 + at + 2);
            out.push(' ');
            i = end;
            continue;
        } else if c == b',' {
            let next = text[i + 1..].trim_start().chars().next();
            if next == Some('}') || next == Some(']') {
                i += 1;
                continue;
            }
        }
        // Whole characters: `i` only ever stops on a character's first byte.
        let len = text[i..].chars().next().map_or(1, char::len_utf8);
        out.push_str(&text[i..i + len]);
        i += len;
    }
    serde_json::from_str(&out).map_err(|e| format!("manifest.json cannot be read: {e}"))
}

/// A path inside the extension's folder, as the manifest gives it, made
/// plain (`/a/b.html` → `a/b.html`); None for one that leaves the folder.
pub fn inside(path: &str) -> Option<String> {
    let path = path.split(['?', '#']).next()?.trim_start_matches('/');
    let ok = !path.is_empty() && path.split('/').all(|part| !part.is_empty() && part != "." && part != "..") && !path.contains(['\\', ':']);
    ok.then(|| path.to_string())
}

/// The messages of one of the extension's languages, by lowercase name.
fn messages(dir: &Path, locale: &str) -> HashMap<String, String> {
    let Ok(text) = std::fs::read_to_string(dir.join("_locales").join(locale).join("messages.json")) else { return HashMap::new() };
    let Ok(Value::Object(all)) = lenient_json(&text) else { return HashMap::new() };
    all.into_iter()
        .filter_map(|(name, entry)| {
            let message = entry.get("message")?.as_str()?;
            let placeholders: HashMap<String, String> = entry
                .get("placeholders")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .filter_map(|(key, value)| Some((key.to_lowercase(), value.get("content")?.as_str()?.to_string())))
                .collect();
            Some((name.to_lowercase(), fill(message, &placeholders)))
        })
        .collect()
}

/// A message with its `$name$` placeholders filled in (names in any case)
/// and `$$` made `$`; `$1` and the like stay as they are.
fn fill(message: &str, placeholders: &HashMap<String, String>) -> String {
    let mut out = String::new();
    let mut rest = message;
    while let Some(start) = rest.find('$') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(stripped) = after.strip_prefix('$') {
            out.push('$');
            rest = stripped;
            continue;
        }
        let named = after.find('$').map(|end| (&after[..end], &after[end + 1..]));
        if let Some((name, then)) = named {
            if let Some(content) = placeholders.get(&name.to_lowercase()).filter(|_| !name.is_empty()) {
                out.push_str(content);
                rest = then;
                continue;
            }
        }
        out.push('$');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// `__MSG_name__` replaced by the message in the first language that has
/// it.
fn localise(text: &str, tables: &[HashMap<String, String>]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("__MSG_") {
        let Some(len) = rest[start + 6..].find("__") else { break };
        let key = rest[start + 6..start + 6 + len].to_lowercase();
        out.push_str(&rest[..start]);
        match tables.iter().find_map(|t| t.get(&key)) {
            Some(message) => out.push_str(message),
            None => out.push_str(&rest[start..start + 6 + len + 2]),
        }
        rest = &rest[start + 6 + len + 2..];
    }
    out.push_str(rest);
    out
}

/// The site names a host pattern stands for; None for every site.
fn site_of(pattern: &str) -> Option<Option<String>> {
    if pattern == "<all_urls>" {
        return Some(None);
    }
    let (scheme, rest) = pattern.split_once("://")?;
    if !matches!(scheme, "*" | "http" | "https" | "ws" | "wss") {
        return None;
    }
    let host = rest.split('/').next()?.rsplit_once('@').map_or(rest.split('/').next()?, |(_, h)| h);
    let host = host.split(':').next()?.to_lowercase();
    if host == "*" || host.is_empty() {
        return Some(None);
    }
    match host.strip_prefix("*.") {
        // `*.com`: every site, as good as.
        Some(rest) if !rest.contains('.') => Some(None),
        Some(rest) => Some(Some(rest.to_string())),
        None => Some(Some(host)),
    }
}

fn strings(value: Option<&Value>) -> impl Iterator<Item = &str> {
    value.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str)
}

/// Reads the manifest of the extension unpacked in `dir`, in the language
/// `lang` (SKANPro's, `vi` or `en`) where the extension has it.
pub fn read(dir: &Path, lang: &str) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(dir.join("manifest.json")).map_err(|_| "the extension has no manifest.json".to_string())?;
    let Value::Object(m) = lenient_json(&text)? else { return Err("manifest.json is not an object".into()) };
    let default = m.get("default_locale").and_then(Value::as_str).unwrap_or("en");
    let tables: Vec<_> = [lang.to_string(), lang.split(['_', '-']).next().unwrap_or(lang).to_string(), default.to_string()]
        .into_iter()
        .map(|locale| messages(dir, &locale))
        .collect();
    let text_of = |key: &str| m.get(key).and_then(Value::as_str).map(|t| localise(t, &tables).trim().to_string());
    let name = text_of("name").filter(|n| !n.is_empty()).ok_or("the extension has no name")?;
    let version = m.get("version").and_then(Value::as_str).filter(|v| version_parts(v).is_some()).ok_or("the extension has no version")?.to_string();
    let action = m.get("action").or_else(|| m.get("browser_action")).or_else(|| m.get("page_action"));
    let popup = action.and_then(|a| a.get("default_popup")).and_then(Value::as_str).and_then(inside);
    let options = m
        .get("options_ui")
        .and_then(|o| o.get("page"))
        .or_else(|| m.get("options_page"))
        .and_then(Value::as_str)
        .and_then(inside);

    let mut icons: Vec<(u32, String)> = Vec::new();
    let mut add_icons = |value: Option<&Value>| match value {
        Some(Value::Object(sizes)) => {
            for (size, path) in sizes {
                if let (Ok(size), Some(path)) = (size.parse::<u32>(), path.as_str().and_then(inside)) {
                    if !icons.iter().any(|(s, _)| *s == size) {
                        icons.push((size, path));
                    }
                }
            }
        }
        Some(Value::String(path)) => {
            if let Some(path) = inside(path) {
                if icons.is_empty() {
                    icons.push((16, path));
                }
            }
        }
        _ => {}
    };
    add_icons(m.get("icons"));
    add_icons(action.and_then(|a| a.get("default_icon")));
    icons.sort();

    let permissions: BTreeSet<&str> = strings(m.get("permissions")).collect();
    let mut hosts: Vec<&str> = strings(m.get("host_permissions")).collect();
    hosts.extend(permissions.iter().copied().filter(|p| p.contains("://") || *p == "<all_urls>"));
    for script in m.get("content_scripts").and_then(Value::as_array).into_iter().flatten() {
        hosts.extend(strings(script.get("matches")));
    }
    let warnings = warnings(&permissions, &hosts);
    let partly = action.is_some() && popup.is_none()
        || ["nativeMessaging", "sidePanel", "contextMenus", "debugger"].iter().any(|p| permissions.contains(p))
        || m.contains_key("commands")
        || m.contains_key("side_panel")
        || m.contains_key("chrome_url_overrides")
        || m.contains_key("devtools_page");
    Ok(Manifest { name, version, description: text_of("description").unwrap_or_default(), popup, options, icons, warnings, partly })
}

fn warnings(permissions: &BTreeSet<&str>, hosts: &[&str]) -> Vec<Warning> {
    let mut all = permissions.contains("proxy");
    let mut sites = BTreeSet::new();
    for host in hosts {
        match site_of(host) {
            Some(None) => all = true,
            Some(Some(site)) => {
                sites.insert(site);
            }
            None => {}
        }
    }
    let mut out = Vec::new();
    if all {
        out.push(Warning::AllSites);
    } else if !sites.is_empty() {
        out.push(Warning::Sites(sites.into_iter().collect()));
    }
    let has = |name: &str| permissions.contains(name);
    if has("history") {
        out.push(Warning::History);
    } else if !all && (has("tabs") || has("webNavigation") || has("declarativeNetRequestFeedback")) {
        out.push(Warning::Tabs);
    }
    let rules: [(&[&str], Warning); 15] = [
        (&["bookmarks"], Warning::Bookmarks),
        (&["downloads"], Warning::Downloads),
        (&["clipboardRead"], Warning::ClipboardRead),
        (&["clipboardWrite"], Warning::ClipboardWrite),
        (&["notifications"], Warning::Notifications),
        (&["geolocation"], Warning::Location),
        (&["nativeMessaging"], Warning::Native),
        (&["management"], Warning::Management),
        (&["privacy"], Warning::Privacy),
        (&["declarativeNetRequest", "declarativeNetRequestWithHostAccess"], Warning::Block),
        (&["debugger"], Warning::Debugger),
        (&["topSites"], Warning::TopSites),
        (&["contentSettings"], Warning::ContentSettings),
        (&["desktopCapture", "tabCapture"], Warning::Capture),
        (&["pageCapture"], Warning::Tabs),
    ];
    for (names, warning) in rules {
        if names.iter().any(|n| has(n)) && !out.contains(&warning) && !(all && warning == Warning::Tabs) {
            out.push(warning);
        }
    }
    out
}

/// Does `after` ask for something `before` did not?
pub fn asks_more(before: &[Warning], after: &[Warning]) -> bool {
    let all_before = before.contains(&Warning::AllSites);
    let sites_before: BTreeSet<&String> = before.iter().filter_map(|w| if let Warning::Sites(s) = w { Some(s) } else { None }).flatten().collect();
    after.iter().any(|w| match w {
        Warning::Sites(sites) => !all_before && sites.iter().any(|s| !sites_before.contains(s)),
        Warning::Tabs => !before.contains(&Warning::Tabs) && !before.contains(&Warning::History) && !all_before,
        other => !before.contains(other),
    })
}

/// An extension's version, `1.2.3.4` → `[1, 2, 3, 4]`: one to four numbers.
pub fn version_parts(version: &str) -> Option<Vec<u32>> {
    let parts: Option<Vec<u32>> = version.split('.').map(|p| if p.is_empty() || p.len() > 9 { None } else { p.parse().ok() }).collect();
    parts.filter(|p| (1..=4).contains(&p.len()))
}

/// Is version `a` newer than `b`?
pub fn newer(a: &str, b: &str) -> bool {
    match (version_parts(a), version_parts(b)) {
        (Some(mut a), Some(mut b)) => {
            a.resize(4, 0);
            b.resize(4, 0);
            a > b
        }
        _ => false,
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(BASE64[(n >> (18 - 6 * i) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Writes the developer's key into the unpacked manifest, so that the
/// engine gives the folder the store's id (an unpacked extension without a
/// key gets an id made from its folder's path).
pub fn write_key(dir: &Path, key: &[u8]) -> Result<(), String> {
    let path = dir.join("manifest.json");
    let text = std::fs::read_to_string(&path).map_err(|_| "the extension has no manifest.json".to_string())?;
    let Value::Object(mut m) = lenient_json(&text)? else { return Err("manifest.json is not an object".into()) };
    m.insert("key".into(), Value::String(base64(key)));
    let text = serde_json::to_string_pretty(&Value::Object(m)).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("writing manifest.json: {e}"))
}

/// The manifest as JSON, for a test to look at.
#[cfg(test)]
pub fn raw(dir: &Path) -> serde_json::Map<String, Value> {
    match lenient_json(&std::fs::read_to_string(dir.join("manifest.json")).unwrap()).unwrap() {
        Value::Object(m) => m,
        _ => panic!("not an object"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn folder(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-manifest-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn lenient_json_reads_what_chrome_reads() {
        let v = lenient_json("\u{feff}{ // a comment\n \"a\": \"//not a comment\", /* another */ \"b\": [1, 2,], \"c\": \"x\\\"y,}\", }").unwrap();
        assert_eq!(v["a"], "//not a comment");
        assert_eq!(v["b"], serde_json::json!([1, 2]));
        assert_eq!(v["c"], "x\"y,}");
        assert_eq!(lenient_json("{\"tiếng\": \"Việt\"}").unwrap()["tiếng"], "Việt");
        assert!(lenient_json("{\"a\": }").is_err());
    }

    #[test]
    fn the_stores_package_reads_in_the_persons_language() {
        let dir = std::env::temp_dir().join(format!("skanpro-manifest-tiny-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let package = crate::ext::crx::open(include_bytes!("testdata/tiny.crx"), &crate::ext::tests::tiny_id()).unwrap();
        crate::ext::unzip::unpack(package.zip, &dir, |_| false).unwrap();
        let vi = read(&dir, "vi").unwrap();
        assert_eq!(vi.name, "Thử nhỏ", "message names are matched whatever their case");
        assert_eq!(vi.description, "Một tiện ích nhỏ để thử.");
        assert_eq!(vi.version, "2.5.1");
        assert_eq!(vi.popup.as_deref(), Some("popup.html"));
        assert_eq!(vi.options.as_deref(), Some("options.html"));
        assert_eq!(vi.icon(32), Some("img/48.png"));
        assert_eq!(vi.icon(200), Some("img/128.png"));
        assert_eq!(
            vi.warnings,
            vec![Warning::Sites(vec!["example.com".into(), "news.example.org".into()]), Warning::Tabs, Warning::ClipboardWrite]
        );
        assert!(!vi.partly);
        let en = read(&dir, "en").unwrap();
        assert_eq!(en.name, "Tiny Test");
        // A language it does not have: its default one.
        assert_eq!(read(&dir, "fr").unwrap().name, "Tiny Test");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn all_sites_cover_reading_the_tabs() {
        let dir = folder(
            "all",
            &[(
                "manifest.json",
                r#"{"name": "A", "version": "1", "permissions": ["tabs", "storage", "nativeMessaging"], "content_scripts": [{"matches": ["<all_urls>"]}], "action": {}}"#,
            )],
        );
        let m = read(&dir, "vi").unwrap();
        assert_eq!(m.warnings, vec![Warning::AllSites, Warning::Native]);
        assert!(m.partly, "a button without a window, and native messaging");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn host_patterns_become_site_names() {
        assert_eq!(site_of("<all_urls>"), Some(None));
        assert_eq!(site_of("*://*/*"), Some(None));
        assert_eq!(site_of("https://*.com/*"), Some(None));
        assert_eq!(site_of("https://*.youtube.com/*"), Some(Some("youtube.com".into())));
        assert_eq!(site_of("http://localhost:8080/*"), Some(Some("localhost".into())));
        assert_eq!(site_of("https://Docs.Google.com/document/*"), Some(Some("docs.google.com".into())));
        assert_eq!(site_of("file:///*"), None);
        assert_eq!(site_of("storage"), None);
    }

    #[test]
    fn an_update_that_asks_for_more_is_noticed() {
        let sites = |s: &[&str]| Warning::Sites(s.iter().map(|s| s.to_string()).collect());
        assert!(!asks_more(&[sites(&["a.com", "b.com"])], &[sites(&["a.com"])]));
        assert!(asks_more(&[sites(&["a.com"])], &[sites(&["a.com", "c.com"])]));
        assert!(!asks_more(&[Warning::AllSites], &[sites(&["c.com"])]));
        assert!(asks_more(&[sites(&["a.com"])], &[Warning::AllSites]));
        assert!(asks_more(&[], &[Warning::Downloads]));
        assert!(!asks_more(&[Warning::History], &[Warning::Tabs]));
        assert!(!asks_more(&[Warning::Downloads, Warning::Tabs], &[Warning::Downloads]));
    }

    #[test]
    fn paths_stay_inside_the_folder() {
        assert_eq!(inside("/popup.html").as_deref(), Some("popup.html"));
        assert_eq!(inside("ui/popup.html?x=1#top").as_deref(), Some("ui/popup.html"));
        assert_eq!(inside("../popup.html"), None);
        assert_eq!(inside("a/./b.html"), None);
        assert_eq!(inside("C:/x.html"), None);
        assert_eq!(inside("a\\b.html"), None);
        assert_eq!(inside(""), None);
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(newer("1.10", "1.9"));
        assert!(newer("2", "1.99.99.99"));
        assert!(!newer("1.0", "1"));
        assert!(!newer("1.0.0.0.1", "1"));
        assert!(!newer("1.x", "1"));
        assert_eq!(version_parts("4.2.0.17"), Some(vec![4, 2, 0, 17]));
        assert_eq!(version_parts("1..2"), None);
    }

    #[test]
    fn base64_is_the_standard_one() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn the_key_goes_into_the_manifest_and_the_rest_stays() {
        let dir = folder("key", &[("manifest.json", "{ // hi\n \"name\": \"K\", \"version\": \"1\", \"key\": \"old\", }")]);
        write_key(&dir, b"foobar").unwrap();
        let m = raw(&dir);
        assert_eq!(m["key"], "Zm9vYmFy");
        assert_eq!(m["name"], "K");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn messages_may_have_placeholders() {
        let dir = folder(
            "msg",
            &[
                ("manifest.json", r#"{"name": "__MSG_n__ Pro", "version": "1", "default_locale": "en"}"#),
                ("_locales/en/messages.json", r#"{"n": {"message": "$WHO$ costs $$5", "placeholders": {"who": {"content": "Tool"}}}}"#),
            ],
        );
        assert_eq!(read(&dir, "vi").unwrap().name, "Tool costs $5 Pro");
        fs::remove_dir_all(&dir).unwrap();
    }
}
