//! The blocker itself: the filter lists compiled into one engine
//! (Brave's `adblock`), and the three questions the browser asks it.
//!
//! - May this request go out? (`Shield::check`)
//! - What does this site get inside its pages? (`Shield::page`)
//! - Which general rules fit the classes and ids this page uses?
//!   (`Shield::generic`)

use crate::catalog::Format;
use crate::page::{self, Page};
use crate::preprocess::{part, preprocess, Target};
use adblock::lists::{FilterFormat, FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::resources::{PermissionMask, Resource};
use adblock::Engine;
use base64::Engine as _;
use std::collections::HashSet;

/// What a request is for, as the web engine classifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A page inside a page (`<iframe>`).
    Subdocument,
    Stylesheet,
    Image,
    Media,
    Font,
    Script,
    /// `XMLHttpRequest` and `fetch`: filter lists make no difference.
    Xhr,
    Websocket,
    Ping,
    Other,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Subdocument => "subdocument",
            Self::Stylesheet => "stylesheet",
            Self::Image => "image",
            Self::Media => "media",
            Self::Font => "font",
            Self::Script => "script",
            Self::Xhr => "xhr",
            Self::Websocket => "websocket",
            Self::Ping => "ping",
            Self::Other => "other",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Block,
    /// Blocked, but the page gets a harmless stand-in (an empty script, a
    /// transparent pixel), because it would break or complain without one.
    Replace { mime: String, body: Vec<u8> },
}

/// One list, as text.
pub struct Source {
    pub text: String,
    pub trusted: bool,
    pub format: Format,
    /// When set: of the list's rules, only those for these sites alone
    /// (`preprocess::part`).
    pub only: Option<&'static [&'static str]>,
}

/// The permission bit that lets a list use the scriptlets marked as
/// needing trust in the resource pack (`tools/shield-pack`).
const TRUSTED: u8 = 1;

pub struct Shield {
    engine: Engine,
    /// Problems met while building, for the diagnostics log.
    pub problems: Vec<String>,
    /// What answers cookie boxes, from the data pack (D-143).
    pub consent: Option<crate::consent::Consent>,
}

impl std::fmt::Debug for Shield {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shield").field("problems", &self.problems).finish_non_exhaustive()
    }
}

impl Shield {
    /// Compile the lists. `resources` is the resource pack
    /// (`resources.json`: scriptlets and stand-ins); without it requests
    /// are still blocked and elements hidden, but nothing runs inside
    /// pages. Takes around a tenth of a second for the default lists, so
    /// it belongs on a worker thread.
    pub fn build(sources: Vec<Source>, resources: Option<&str>, target: Target) -> Self {
        let mut problems = Vec::new();
        let mut set = FilterSet::new(false);
        for source in sources {
            let options = ParseOptions {
                format: match source.format {
                    Format::Adblock => FilterFormat::Standard,
                    Format::Hosts => FilterFormat::Hosts,
                },
                permissions: if source.trusted { PermissionMask::from_bits(TRUSTED) } else { PermissionMask::default() },
                ..ParseOptions::default()
            };
            // (A part is taken once the list's sections are settled: a rule
            // in a section for another browser is no rule here.)
            let text = preprocess(&source.text, target);
            let text = match source.only {
                Some(sites) => part(&text, sites),
                None => text,
            };
            set.add_filter_list(text, options);
        }
        let mut engine = Engine::new_with_filter_set(set);
        match resources.map(serde_json::from_str::<Vec<Resource>>) {
            Some(Ok(resources)) => engine.use_resources(resources),
            Some(Err(e)) => problems.push(format!("the resource pack could not be read: {e}")),
            None => problems.push("no resource pack: nothing runs inside pages".to_string()),
        }
        Self { engine, problems, consent: None }
    }

    /// May a page at `document` ask for `url`? Both are full addresses.
    pub fn check(&self, url: &str, document: &str, kind: Kind) -> Verdict {
        let Ok(request) = Request::new(url, document, kind.name(), "") else { return Verdict::Allow };
        let result = self.engine.check_network_request(&request);
        if !result.should_block() {
            return Verdict::Allow;
        }
        match result.redirect.as_deref().and_then(stand_in) {
            Some((mime, body)) => Verdict::Replace { mime, body },
            None => Verdict::Block,
        }
    }

    /// What the pages of the site at `url` get, or nothing when `url` is
    /// not a web address. `guard`: with the extra watch on YouTube's player.
    pub fn page(&self, url: &str, guard: bool) -> Option<Page> {
        let host = host_of(url)?;
        Some(page::assemble(&host, self.engine.url_cosmetic_resources(url), guard))
    }

    /// The selectors to hide for the classes and ids a page says it uses.
    pub fn generic(&self, classes: &[String], ids: &[String], exceptions: &HashSet<String>) -> Vec<String> {
        self.engine.hidden_class_id_selectors(classes, ids, exceptions)
    }
}

/// The host of a web address, lower case.
pub fn host_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    parsed.host_str().map(str::to_string)
}

/// The engine hands a stand-in over as a `data:` address.
fn stand_in(data_url: &str) -> Option<(String, Vec<u8>)> {
    let (mime, encoded) = data_url.strip_prefix("data:")?.split_once(";base64,")?;
    let body = base64::engine::general_purpose::STANDARD.decode(encoded).ok()?;
    Some((mime.to_string(), body))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "\
! Title: test
||ads.example^
||tracker.example^$third-party
@@||ads.example/allowed.js
/banner-*.png$image
||metrics.example/collect.js$script,redirect=noop.js
news.example##.sponsored
news.example##.promo:has-text(Advert)
news.example##.wide:style(width: 10px !important)
news.example#@#.house-ad
##.ad-banner
##.house-ad
###taboola-below
video.example##+js(set-constant, adsEnabled, false)
video.example##+js(trusted-set, secret, 1)
many.example##+js(set-constant, one, 1)
many.example##+js(set-constant, two, 2)
many.example##+js(set-constant, three, 3)
many.example##+js(set-constant, four, 4)
many.example##+js(set-constant, five, 5)
many.example##+js(set-constant, six, 6)
!#if env_firefox
||firefox-only.example^
!#endif
";

    /// A pack in the shape `tools/shield-pack` makes, with scriptlets small
    /// enough to read.
    fn pack() -> String {
        let b64 = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
        serde_json::json!([
            { "name": "set-constant.js", "aliases": ["set-constant", "set"], "kind": { "mime": "application/javascript" },
              "content": b64("function setConstant(name, value) { window[name] = value === 'false' ? false : value; }") },
            { "name": "trusted-set.js", "aliases": ["trusted-set"], "kind": { "mime": "application/javascript" },
              "content": b64("function trustedSet(name, value) { window[name] = value; }"), "permission": 1 },
            { "name": "noop.js", "aliases": [], "kind": { "mime": "application/javascript" }, "content": b64("(function() {})()") },
        ])
        .to_string()
    }

    fn shield(trusted: bool) -> Shield {
        let source = Source { text: LIST.to_string(), trusted, format: Format::Adblock, only: None };
        Shield::build(vec![source], Some(&pack()), Target::Chromium)
    }

    #[test]
    fn requests() {
        let s = shield(true);
        assert!(s.problems.is_empty(), "{:?}", s.problems);
        let page = "https://news.example/story";
        assert_eq!(s.check("https://ads.example/show.js", page, Kind::Script), Verdict::Block);
        assert_eq!(s.check("https://cdn.ads.example/x.gif", page, Kind::Image), Verdict::Block);
        assert_eq!(s.check("https://ads.example/allowed.js", page, Kind::Script), Verdict::Allow);
        assert_eq!(s.check("https://news.example/app.js", page, Kind::Script), Verdict::Allow);
        // Third party only.
        assert_eq!(s.check("https://tracker.example/t.js", page, Kind::Script), Verdict::Block);
        assert_eq!(s.check("https://tracker.example/t.js", "https://tracker.example/", Kind::Script), Verdict::Allow);
        // By kind.
        assert_eq!(s.check("https://news.example/banner-1.png", page, Kind::Image), Verdict::Block);
        assert_eq!(s.check("https://news.example/banner-1.png", page, Kind::Xhr), Verdict::Allow);
        // Left out for this engine by the list's own condition.
        assert_eq!(s.check("https://firefox-only.example/a.js", page, Kind::Script), Verdict::Allow);
        // Nonsense in, nothing blocked.
        assert_eq!(s.check("not an address", page, Kind::Script), Verdict::Allow);
        assert_eq!(s.check("https://ads.example/show.js", "", Kind::Script), Verdict::Block);
    }

    #[test]
    fn a_blocked_script_can_get_a_stand_in() {
        let verdict = shield(true).check("https://metrics.example/collect.js", "https://news.example/", Kind::Script);
        assert_eq!(verdict, Verdict::Replace { mime: "application/javascript".to_string(), body: b"(function() {})()".to_vec() });
    }

    #[test]
    fn what_a_site_gets() {
        let s = shield(true);
        let page = s.page("https://news.example/story?x=1", true).unwrap();
        assert_eq!(page.host, "news.example");
        let (host, settings) = crate::page::filled_in(&page.script);
        assert_eq!(host, "news.example");
        assert_eq!(settings["hide"], serde_json::json!([".sponsored"]));
        assert_eq!(settings["css"], serde_json::json!([[".wide", "width: 10px !important"]]));
        assert!(settings["procedural"].to_string().contains(r#"{"arg":"Advert","type":"has-text"}"#), "{settings}");
        assert!(page.exceptions.contains(".house-ad"), "{:?}", page.exceptions);
        assert!(page.generic);
        // The same site gets the same script every time.
        assert_eq!(page.script, s.page("https://news.example/other", true).unwrap().script);
        assert!(s.page("skanpro://localhost/settings", true).is_none());
        assert!(s.page("about:blank", true).is_none());
    }

    #[test]
    fn scriptlets_and_who_may_use_which() {
        let page = shield(true).page("https://video.example/watch", true).unwrap();
        assert!(page.script.contains(r#"setConstant("adsEnabled", "false")"#), "{}", page.script);
        assert!(page.script.contains(r#"trustedSet("secret", "1")"#), "{}", page.script);
        // A list that is not trusted does not get the scriptlets that are.
        let page = shield(false).page("https://video.example/watch", true).unwrap();
        assert!(page.script.contains("setConstant("), "{}", page.script);
        assert!(!page.script.contains("trustedSet("), "{}", page.script);
    }

    #[test]
    fn a_site_is_stamped_the_same_on_every_visit() {
        let s = shield(true);
        // The engine keeps a site's scriptlets in a map, and hands them
        // over in whatever order that map has this time.
        let first = s.page("https://many.example/one", true).unwrap();
        assert_eq!(first.script.matches("setConstant(\"").count(), 6, "{}", first.script);
        for _ in 0..20 {
            assert_eq!(s.page("https://many.example/another", true).unwrap().stamp, first.stamp);
        }
        // Other scriptlets, another site, other settings: another stamp.
        let stamp = |url: &str, guard: bool| s.page(url, guard).unwrap().stamp;
        assert_ne!(stamp("https://video.example/", true), first.stamp);
        assert_ne!(stamp("https://news.example/", true), stamp("https://other.example/", true));
        assert_ne!(stamp("https://www.youtube.com/", true), stamp("https://www.youtube.com/", false));
        assert_eq!(stamp("https://news.example/a", true), stamp("https://news.example/b", false));
    }

    #[test]
    fn the_youtube_watch_goes_to_youtube_only() {
        let s = shield(true);
        let guard = |url: &str, on: bool| crate::page::filled_in(&s.page(url, on).unwrap().script).1["guard"].clone();
        assert_eq!(guard("https://www.youtube.com/watch?v=x", true), "youtube");
        assert_eq!(guard("https://news.example/", true), serde_json::Value::Null);
        assert_eq!(guard("https://www.youtube.com/watch?v=x", false), serde_json::Value::Null);
    }

    #[test]
    fn general_rules_by_class_and_id() {
        let s = shield(true);
        let none = HashSet::new();
        let classes = ["ad-banner".to_string(), "house-ad".to_string(), "article".to_string()];
        let ids = ["taboola-below".to_string()];
        let mut found = s.generic(&classes, &ids, &none);
        found.sort();
        assert_eq!(found, ["#taboola-below", ".ad-banner", ".house-ad"]);
        // The site that asked for an exception keeps its own element.
        let page = s.page("https://news.example/", true).unwrap();
        let mut found = s.generic(&classes, &ids, &page.exceptions);
        found.sort();
        assert_eq!(found, ["#taboola-below", ".ad-banner"]);
    }

    #[test]
    fn a_list_can_be_used_for_some_sites_alone() {
        let text = "\
||ads.example^
news.example##.sponsored
##.ad-banner
video.example##+js(set-constant, adsEnabled, false)
www.video.example##.box
!#if env_firefox
video.example##.for-another-browser
!#endif
";
        let source = Source { text: text.to_string(), trusted: true, format: Format::Adblock, only: Some(&["video.example"]) };
        let s = Shield::build(vec![source], Some(&pack()), Target::Chromium);
        assert!(s.problems.is_empty(), "{:?}", s.problems);
        // What the list says about those sites is in use ...
        let page = s.page("https://www.video.example/watch", true).unwrap();
        assert!(page.script.contains(r#"setConstant("adsEnabled", "false")"#), "{}", page.script);
        assert_eq!(crate::page::filled_in(&page.script).1["hide"], serde_json::json!([".box"]));
        // ... and nothing else of it: no request is kept back, no other
        // site's page is touched, no general rule applies.
        assert_eq!(s.check("https://ads.example/show.js", "https://news.example/", Kind::Script), Verdict::Allow);
        let news = s.page("https://news.example/", true).unwrap();
        assert_eq!(crate::page::filled_in(&news.script).1["hide"], serde_json::json!([]));
        assert!(s.generic(&["ad-banner".to_string()], &[], &HashSet::new()).is_empty());
    }

    #[test]
    fn a_hosts_file_is_a_list_too() {
        let source = Source { text: "# comment\n127.0.0.1 ads.example\n0.0.0.0 tracker.example\n".to_string(), trusted: false, format: Format::Hosts, only: None };
        let s = Shield::build(vec![source], None, Target::Chromium);
        assert_eq!(s.check("https://ads.example/a.js", "https://news.example/", Kind::Script), Verdict::Block);
        assert_eq!(s.check("https://news.example/a.js", "https://news.example/", Kind::Script), Verdict::Allow);
        assert_eq!(s.problems.len(), 1);
    }

    #[test]
    fn a_broken_pack_is_reported_and_blocking_goes_on() {
        let source = Source { text: LIST.to_string(), trusted: true, format: Format::Adblock, only: None };
        let s = Shield::build(vec![source], Some("{ not json"), Target::Chromium);
        assert_eq!(s.problems.len(), 1);
        assert_eq!(s.check("https://ads.example/show.js", "https://news.example/", Kind::Script), Verdict::Block);
    }

    #[test]
    fn the_engine_can_change_threads() {
        fn sendable<T: Send>() {}
        sendable::<Shield>();
    }
}
