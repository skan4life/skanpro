//! What Shield puts inside a page: one script per site, registered with the
//! web engine to run before the page's own scripts (`assets/shield/content.js`
//! with the site's settings and scriptlets filled in).

use adblock::cosmetic_filter_cache::{ProceduralOrActionFilter, UrlSpecificResources};
use serde::Serialize;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::sync::LazyLock;

const CONTENT: &str = include_str!("../../../assets/shield/content.js");
const HOST_MARK: &str = "/*HOST*/";
const CONFIG_MARK: &str = "/*CONFIG*/";
const SCRIPTLETS_MARK: &str = "/*SCRIPTLETS*/";

/// The script around what is filled in: before the host, between it and
/// the settings, between those and the scriptlets, and after. Without its
/// comments and indentation, because every page of every site reads it.
static TEMPLATE: LazyLock<[String; 4]> = LazyLock::new(|| {
    let lean: String = CONTENT.lines().map(str::trim_start).filter(|line| !line.starts_with("//")).flat_map(|line| [line, "\n"]).collect();
    let (before, rest) = lean.split_once(HOST_MARK).unwrap_or((&lean, ""));
    let (comma, rest) = rest.split_once(CONFIG_MARK).unwrap_or((rest, ""));
    let (between, after) = rest.split_once(SCRIPTLETS_MARK).unwrap_or((rest, ""));
    [before.to_string(), comma.to_string(), between.to_string(), after.to_string()]
});

/// The settings of the script for one site.
#[derive(Serialize)]
struct Config<'a> {
    /// Selectors to hide.
    hide: Vec<&'a str>,
    /// `(selector, declarations)`: elements to restyle.
    css: Vec<(String, String)>,
    /// Filters that need script (see content.js, part 3), as the engine
    /// describes them.
    procedural: Vec<serde_json::Value>,
    /// Ask the app for the general rules that fit this page's classes and ids.
    generic: bool,
    /// The extra watch for one site's player: `"youtube"` or nothing.
    guard: Option<&'static str>,
}

/// What a site gets.
#[derive(Debug, Default)]
pub struct Page {
    pub host: String,
    /// Ready to be registered with the engine.
    pub script: String,
    /// Classes and ids the general rules must leave alone on this site.
    pub exceptions: HashSet<String>,
    /// The site takes part in the general rules.
    pub generic: bool,
    /// Tells this script from another one for the same site (a site's
    /// pages do not all get the same).
    pub stamp: u64,
}

/// YouTube's player lives on these hosts.
pub fn is_youtube(host: &str) -> bool {
    let host = host.strip_prefix("www.").unwrap_or(host);
    matches!(host, "youtube.com" | "m.youtube.com" | "music.youtube.com" | "youtube-nocookie.com" | "youtubekids.com")
}

/// A selector that could close the style rule it is put into and start
/// another is not a selector.
fn safe_css(text: &str) -> bool {
    !text.contains(['{', '}']) && !text.contains("</")
}

pub(crate) fn assemble(host: &str, resources: UrlSpecificResources, guard: bool) -> Page {
    let mut css = Vec::new();
    let mut procedural = Vec::new();
    for json in &resources.procedural_actions {
        let Ok(filter) = serde_json::from_str::<ProceduralOrActionFilter>(json) else { continue };
        match filter.as_css() {
            Some((selector, style)) if safe_css(&selector) && safe_css(&style) => css.push((selector, style)),
            Some(_) => {}
            None => {
                if let Ok(value) = serde_json::to_value(&filter) {
                    procedural.push(value);
                }
            }
        }
    }
    // The same script on every visit: the engine's sets have no order.
    let mut hide: Vec<&str> = resources.hide_selectors.iter().map(String::as_str).filter(|s| safe_css(s)).collect();
    hide.sort_unstable();
    css.sort();
    procedural.sort_by_key(|value| value.to_string());
    let config = Config { hide, css, procedural, generic: !resources.generichide, guard: (guard && is_youtube(host)).then_some("youtube") };
    // The settings travel as text inside the script (a string holding
    // JSON): a document of another site then steps over them unread, and
    // the site's own documents read them faster than they would read the
    // same thing written out as script.
    let text = |value: &str| serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into());
    let config = text(&serde_json::to_string(&config).unwrap_or_else(|_| "{}".into()));
    // The marks were looked for in our own file only, never in what is
    // filled in.
    let [before, comma, between, after] = &*TEMPLATE;
    let mut script = String::with_capacity(CONTENT.len() + config.len() + resources.injected_script.len());
    script.push_str(before);
    script.push_str(&text(host));
    script.push_str(comma);
    script.push_str(&config);
    script.push_str(between);
    script.push_str(&resources.injected_script);
    script.push_str(after);
    let stamp = stamp(host, &config, &resources.injected_script);
    Page { host: host.to_string(), script, exceptions: resources.exceptions, generic: !resources.generichide, stamp }
}

/// Tells one script for a site from another. The engine keeps a site's
/// scriptlets in a map and hands them over in whatever order that map has
/// this time, so their lines are weighed without their order: the same
/// scriptlets are the same script.
fn stamp(host: &str, config: &str, scriptlets: &str) -> u64 {
    let weigh = |text: &str| {
        let mut hasher = DefaultHasher::new();
        text.hash(&mut hasher);
        hasher.finish()
    };
    scriptlets.lines().map(weigh).fold(weigh(host) ^ weigh(config).rotate_left(1), u64::wrapping_add)
}

/// Script that hides `selectors` in the document it is run in. The app
/// runs it in answer to the classes and ids a page reported.
pub fn hide_script(selectors: &[String]) -> Option<String> {
    let selectors: Vec<&str> = selectors.iter().map(String::as_str).filter(|s| safe_css(s)).collect();
    if selectors.is_empty() {
        return None;
    }
    let list = serde_json::to_string(&selectors).ok()?;
    Some(format!(
        "(function(s){{try{{var c=new CSSStyleSheet();for(var i=0;i<s.length;i++){{try{{c.insertRule(s[i]+'{{display:none!important}}',c.cssRules.length)}}catch(e){{}}}}\
document.adoptedStyleSheets=document.adoptedStyleSheets.concat(c)}}catch(e){{}}}})({list});"
    ))
}

/// The host and the settings filled into a script, for tests.
#[cfg(test)]
pub(crate) fn filled_in(script: &str) -> (String, serde_json::Value) {
    let [before, comma, ..] = &*TEMPLATE;
    let rest = script.strip_prefix(before.as_str()).expect("the script starts as the template does");
    let mut values = serde_json::Deserializer::from_str(rest).into_iter::<String>();
    let host = values.next().expect("a host").expect("the host is a string");
    let rest = rest[values.byte_offset()..].strip_prefix(comma.as_str()).expect("the settings follow the host");
    let settings = serde_json::Deserializer::from_str(rest).into_iter::<String>().next().expect("settings").expect("the settings are a string");
    (host, serde_json::from_str(&settings).expect("the settings are JSON"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_has_its_marks_once_and_in_order() {
        for mark in [HOST_MARK, CONFIG_MARK, SCRIPTLETS_MARK] {
            assert_eq!(CONTENT.matches(mark).count(), 1, "{mark}");
        }
        assert!(CONTENT.find(HOST_MARK) < CONTENT.find(CONFIG_MARK) && CONTENT.find(CONFIG_MARK) < CONTENT.find(SCRIPTLETS_MARK));
        let [before, comma, between, after] = &*TEMPLATE;
        assert!(before.ends_with('(') && comma == ", " && between.starts_with(", function ()") && after.contains("});"), "{comma:?} {between:?} {after:?}");
        assert!(!before.contains("//"), "a comment is left, or a `//` inside a string would have been cut");
    }

    #[test]
    fn youtube_hosts() {
        for host in ["www.youtube.com", "youtube.com", "m.youtube.com", "music.youtube.com", "www.youtube-nocookie.com"] {
            assert!(is_youtube(host), "{host}");
        }
        for host in ["youtube.com.evil.example", "notyoutube.com", "accounts.google.com", ""] {
            assert!(!is_youtube(host), "{host}");
        }
    }

    #[test]
    fn selectors_cannot_break_out_of_their_rule() {
        let script = hide_script(&[".ad".to_string(), "a{}body{display:none}".to_string(), "#x".to_string()]).unwrap();
        assert!(script.contains(r##"[".ad","#x"]"##), "{script}");
        assert!(hide_script(&["}".to_string()]).is_none());
        assert!(hide_script(&[]).is_none());
    }

    #[test]
    fn what_is_filled_in_is_never_searched_for_marks() {
        let resources = UrlSpecificResources {
            hide_selectors: [format!(".a{SCRIPTLETS_MARK}"), "a[title=\"it's\\\"]".to_string()].into_iter().collect(),
            injected_script: format!("var x = '{CONFIG_MARK}{HOST_MARK}';"),
            ..Default::default()
        };
        let page = assemble("example.com", resources, true);
        assert!(page.script.contains(&format!("var x = '{CONFIG_MARK}{HOST_MARK}';")));
        let (host, settings) = filled_in(&page.script);
        assert_eq!(host, "example.com");
        // Quotes and backslashes in a selector arrive as they were.
        assert_eq!(settings["hide"], serde_json::json!([format!(".a{SCRIPTLETS_MARK}"), "a[title=\"it's\\\"]"]));
        assert_eq!(settings["guard"], serde_json::Value::Null);
        assert_eq!(settings["generic"], true);
        assert!(page.generic);
    }
}
