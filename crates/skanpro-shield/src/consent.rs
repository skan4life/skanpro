//! Cookie boxes answered with "accept all" for the person (D-143). The owner
//! chose this on 2026-12-09 for every site, on by default, with a switch to
//! turn it off.
//!
//! The answering is DuckDuckGo's autoconsent (`consent/` in the data pack,
//! MPL-2.0, made by `tools/shield-pack/consent.mjs`): an engine that knows
//! about 1,800 kinds of cookie box and what to press in each. Run in every
//! page it costs too much: setting it up took 10 to 16 ms before the page
//! could start, and looking for 900 kinds of box over and over took up to
//! 3 s of the page's thread in 12 s on a page that keeps changing (measured
//! in Chromium, D-143). So it is only brought into a page that shows the
//! mark of a box it knows: an id or a class that a box's rule must find.
//! Shield's own script already tells the app which ids and classes a page
//! uses (for the lists' general rules), so looking costs the page nothing;
//! the app looks them up here, and runs the engine with only the rules of
//! the boxes whose marks it saw.

use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

/// The rules written as code inside the engine (autoconsent's `lib/cmps`),
/// with the ids and classes their boxes must have. The engine always
/// carries these; a mark of theirs is enough to bring it in. The pack names
/// them (`code`), and a test says when the two lists part.
const CODE: &[(&str, &[&str])] = &[
    ("Admiral", &[]),
    ("Cybotcookiebot", &["#CybotCookiebotDialog", "#dtcookie-container"]),
    ("Evidon", &["#_evidon_banner", "#_evidon-barrier-wrapper"]),
    ("Klaro", &[".klaro"]),
    ("Onetrust", &["#onetrust-banner-sdk", "#onetrust-pc-sdk", "#onetrust-consent-sdk"]),
    ("Sourcepoint-frame", &[]),
    ("TrustArc-top", &["#truste-show-consent", "#truste-consent-track"]),
    ("Uniconsent", &[".unic"]),
    ("consentmanager.net", &["#cmpbox", "#cmpwrapper"]),
    ("tiktok.com", &[]),
];

/// Stands for "one of the engine's own rules" among the rules found.
const OWN: usize = usize::MAX;

/// What the engine is told: answer with "accept all", in the page's own
/// world (where the rules' small checks run as they are), quietly.
const CONFIG: &str = r#"{"enabled":true,"autoAction":"optIn","disabledCmps":[],"enablePrehide":true,"enableCosmeticRules":true,"enableGeneratedRules":true,"detectRetries":20,"isMainWorld":true,"prehideTimeout":2000,"logs":{"lifecycle":false,"rulesteps":false,"detectionsteps":false,"evals":false,"errors":false,"messages":false,"waits":false}}"#;

#[derive(Deserialize)]
struct Pack {
    version: String,
    #[serde(default)]
    code: Vec<String>,
    rules: Vec<serde_json::Value>,
}

/// The parts of a rule the app reads itself.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct Head {
    #[serde(default)]
    detect_cmp: Vec<serde_json::Value>,
    #[serde(default)]
    run_context: RunContext,
}

#[derive(Deserialize)]
struct RunContext {
    #[serde(default = "yes")]
    main: bool,
    #[serde(default, rename = "urlPattern")]
    url_pattern: Option<String>,
}

impl Default for RunContext {
    fn default() -> Self {
        Self { main: true, url_pattern: None }
    }
}

fn yes() -> bool {
    true
}

/// A rule for some sites only: its address pattern, compiled when first
/// needed, and words of it that an address it fits must contain.
struct SiteRule {
    rule: usize,
    pattern: String,
    words: Vec<String>,
    compiled: OnceLock<Option<regex::Regex>>,
}

pub struct Consent {
    pub version: String,
    engine: String,
    /// Each rule as the pack has it (JSON).
    rules: Vec<String>,
    by_id: HashMap<String, Vec<usize>>,
    by_class: HashMap<String, Vec<usize>>,
    sites: Vec<SiteRule>,
    /// Rules for every site that the marks cover, and those they do not
    /// (left out: they would need the engine in every page).
    pub covered: usize,
    pub uncovered: usize,
    /// Names the pack gives to the engine's own rules that `CODE` does not
    /// know, or the other way round: the engine was updated.
    pub code_mismatch: Vec<String>,
    /// The engine for a box that lives in a frame of its own
    /// (`frame_script`), made when first needed.
    framed: OnceLock<String>,
}

impl std::fmt::Debug for Consent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Consent").field("version", &self.version).field("rules", &self.rules.len()).field("covered", &self.covered).finish_non_exhaustive()
    }
}

impl Consent {
    /// From the pack's `engine.js` and `rules.json`.
    pub fn load(engine: String, rules: &str) -> Result<Self, String> {
        let pack: Pack = serde_json::from_str(rules).map_err(|e| format!("consent rules: {e}"))?;
        if !engine.contains("autoconsentSendMessage") {
            return Err("consent engine: not the engine the app knows".into());
        }
        let mut consent = Self {
            version: pack.version,
            engine,
            rules: Vec::with_capacity(pack.rules.len()),
            by_id: HashMap::new(),
            by_class: HashMap::new(),
            sites: Vec::new(),
            covered: 0,
            uncovered: 0,
            code_mismatch: Vec::new(),
            framed: OnceLock::new(),
        };
        for (name, marks) in CODE {
            for mark in *marks {
                consent.mark(mark, OWN);
            }
            if !pack.code.iter().any(|n| n == name) {
                consent.code_mismatch.push(format!("-{name}"));
            }
        }
        for name in &pack.code {
            if !CODE.iter().any(|(n, _)| n == name) {
                consent.code_mismatch.push(format!("+{name}"));
            }
        }
        for rule in pack.rules {
            let at = consent.rules.len();
            consent.rules.push(rule.to_string());
            let head: Head = serde_json::from_value(rule).unwrap_or_default();
            // Rules for frames inside a page are left for now: the engine
            // is run in the page itself.
            if !head.run_context.main {
                continue;
            }
            if let Some(pattern) = head.run_context.url_pattern {
                consent.sites.push(SiteRule { rule: at, words: words_of(&pattern), pattern, compiled: OnceLock::new() });
                continue;
            }
            match marks_of_rule(&head.detect_cmp) {
                Some(marks) => {
                    consent.covered += 1;
                    for mark in marks {
                        consent.mark(&mark, at);
                    }
                }
                None => consent.uncovered += 1,
            }
        }
        Ok(consent)
    }

    fn mark(&mut self, mark: &str, rule: usize) {
        let (map, name) = match mark.split_at(1) {
            ("#", name) => (&mut self.by_id, name),
            (".", name) => (&mut self.by_class, name),
            _ => return,
        };
        let rules = map.entry(name.to_string()).or_default();
        if !rules.contains(&rule) {
            rules.push(rule);
        }
    }

    /// Rules whose marks are among `ids` and `classes` (what a page said it
    /// uses). Empty: no box this engine knows.
    pub fn found(&self, ids: &[String], classes: &[String]) -> BTreeSet<usize> {
        let mut found = BTreeSet::new();
        for (map, names) in [(&self.by_id, ids), (&self.by_class, classes)] {
            for name in names {
                if let Some(rules) = map.get(name.as_str()) {
                    found.extend(rules.iter().copied());
                }
            }
        }
        found
    }

    /// Rules written for the site at `url`.
    pub fn for_site(&self, url: &str) -> BTreeSet<usize> {
        let lower = url.to_ascii_lowercase();
        let host = crate::host_of(url).unwrap_or_default();
        self.sites
            .iter()
            .filter(|site| site.words.is_empty() || site.words.iter().any(|word| host.contains(word.as_str())))
            .filter(|site| site.compiled.get_or_init(|| regex::Regex::new(&site.pattern).ok()).as_ref().is_some_and(|re| re.is_match(&lower) || re.is_match(url)))
            .map(|site| site.rule)
            .collect()
    }

    /// Script that runs the engine in a page with `rules` (from `found` and
    /// `for_site`). It says what it did through the page's line to the app:
    /// `consent.found` when a box is in sight, `consent.done` once answered.
    pub fn script(&self, rules: &BTreeSet<usize>) -> String {
        let mut list = String::from("[");
        for rule in rules.iter().filter_map(|&at| self.rules.get(at)) {
            if list.len() > 1 {
                list.push(',');
            }
            list.push_str(rule);
        }
        list.push(']');
        let mut script = String::with_capacity(self.engine.len() + list.len() + 1200);
        script.push_str("(function (RULES, CONFIG) {\n");
        script.push_str(WRAP_BEFORE);
        script.push_str(&self.engine);
        script.push_str(WRAP_AFTER);
        script.push_str("})(");
        script.push_str(&list);
        script.push(',');
        script.push_str(CONFIG);
        script.push_str(");\n");
        script
    }

    /// Script that runs the engine in a frame that `is_message_frame`
    /// found (D-148). It carries none of the pack's rules: the engine's own
    /// rule for that box knows it by its address and presses its "accept
    /// all" button. The frame cannot reach the app, so it reports nothing.
    pub fn frame_script(&self) -> &str {
        self.framed.get_or_init(|| self.script(&BTreeSet::new()))
    }
}

/// Is `url` the first question of Sourcepoint's cookie box? That box is a
/// frame of Sourcepoint's own site (or of a name the site lends it) inside
/// the page, so nothing in the page itself shows the marks the app looks
/// for; the engine's own rule "Sourcepoint-frame" knows the frame by its
/// address, as this does. Not its settings ("privacy manager"), which a
/// person opens to choose for themselves: pressing "accept all" there
/// would undo what they came to do.
pub fn is_message_frame(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url) else { return false };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let has = |name: &str| url.query_pairs().any(|(key, _)| key == name);
    if url.host_str() == Some("ccpa-notice.sp-prod.net") {
        return has("message_id");
    }
    url.path() == "/index.html" && (has("message_id") || has("requestUUID") || has("consentUUID"))
}

/// Around the engine: it asks for its settings and rules by a message and
/// reports by messages; both are answered here, inside the page, and the
/// names it is reached by are taken away again so that pages do not see
/// them.
const WRAP_BEFORE: &str = r#"var ipc = window.ipc, receive = null;
var tell = function (message) { try { if (ipc && ipc.postMessage) ipc.postMessage(JSON.stringify(message)); } catch (e) {} };
var name = function (value) { return String(value || '').slice(0, 100); };
window.autoconsentSendMessage = function (message) {
  switch (message && message.type) {
    case 'init':
      Promise.resolve().then(function () { if (receive) receive({ type: 'initResp', config: CONFIG, rules: { autoconsent: RULES } }); });
      break;
    case 'popupFound': tell({ t: 'consent.found', cmp: name(message.cmp) }); break;
    case 'optInResult': tell({ t: 'consent.done', cmp: name(message.cmp), ok: !!message.result }); break;
    case 'autoconsentError': tell({ t: 'consent.done', cmp: name(message.details && message.details.cmp), ok: false }); break;
  }
  return Promise.resolve();
};
try { delete window.autoconsentReceiveMessage; } catch (e) {}
"#;

const WRAP_AFTER: &str = r#"
receive = window.autoconsentReceiveMessage;
try { delete window.autoconsentSendMessage; delete window.autoconsentReceiveMessage; delete window.autoconsentHeuristics; } catch (e) {}
"#;

/// The marks of a rule: for each way its detection can succeed, an id or a
/// class that must be in the page for that. None when one of those ways
/// has no such mark (a test of attributes only, of text, of script).
fn marks_of_rule(detect: &[serde_json::Value]) -> Option<Vec<String>> {
    // The steps must all succeed: the first that has marks is enough.
    detect.iter().find_map(marks_of_step)
}

fn marks_of_step(step: &serde_json::Value) -> Option<Vec<String>> {
    if let Some(any) = step.get("any").and_then(|v| v.as_array()) {
        let mut all = Vec::new();
        for alternative in any {
            all.extend(marks_of_step(alternative)?);
        }
        return Some(all);
    }
    for key in ["exists", "visible", "waitFor", "waitForVisible"] {
        let Some(value) = step.get(key) else { continue };
        // A list goes into shadow roots: its first part is in the page.
        let selector = match value {
            serde_json::Value::String(s) => s.as_str(),
            serde_json::Value::Array(parts) => parts.first().and_then(|p| p.as_str())?,
            _ => return None,
        };
        return marks_of_selector(selector);
    }
    None
}

/// One mark per selector of a list (`a, b`), each one an element with it
/// must exist for that selector to match anything.
pub(crate) fn marks_of_selector(selector: &str) -> Option<Vec<String>> {
    if selector.starts_with("xpath/") {
        return None;
    }
    split_top(selector).into_iter().map(best_mark).collect()
}

/// Splits at commas outside brackets, parentheses and quotes.
fn split_top(selector: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut quote, mut start, mut escaped) = (0i32, None, 0, false);
    for (at, c) in selector.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match (quote, c) {
            (_, '\\') => escaped = true,
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[') => depth += 1,
            (None, ')' | ']') => depth -= 1,
            (None, ',') if depth == 0 => {
                out.push(selector[start..at].trim());
                start = at + 1;
            }
            _ => {}
        }
    }
    out.push(selector[start..].trim());
    out.retain(|s| !s.is_empty());
    out
}

/// The best mark of one complex selector: an id if there is one, else the
/// longest class, taken only outside brackets, parentheses and quotes
/// (inside `:not(...)` a class is no mark). Names written with escapes are
/// passed over.
fn best_mark(selector: &str) -> Option<String> {
    let chars: Vec<char> = selector.chars().collect();
    let (mut depth, mut quote, mut at) = (0i32, None, 0);
    let (mut id, mut class): (Option<String>, Option<String>) = (None, None);
    while at < chars.len() {
        let c = chars[at];
        if let Some(q) = quote {
            if c == '\\' {
                at += 1;
            } else if c == q {
                quote = None;
            }
            at += 1;
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '\\' => at += 1,
            '#' | '.' if depth == 0 => {
                let mut end = at + 1;
                while end < chars.len() && (chars[end].is_alphanumeric() || chars[end] == '-' || chars[end] == '_' || !chars[end].is_ascii()) {
                    end += 1;
                }
                let escaped = chars.get(end) == Some(&'\\');
                let name: String = chars[at + 1..end].iter().collect();
                if !name.is_empty() && !escaped && !name.starts_with(|c: char| c.is_ascii_digit()) {
                    if c == '#' {
                        id = Some(name);
                    } else if class.as_ref().is_none_or(|old| name.len() > old.len()) {
                        class = Some(name);
                    }
                }
                at = end;
                continue;
            }
            _ => {}
        }
        at += 1;
    }
    id.map(|id| format!("#{id}")).or_else(|| class.map(|class| format!(".{class}")))
}

/// Words that any address an address pattern fits has in its host: the
/// longest literal run of each part of the pattern before its first `/`
/// after the scheme. Empty when no word is sure (the pattern is then tried
/// on every address).
fn words_of(pattern: &str) -> Vec<String> {
    let rest = pattern.trim_start_matches('^');
    let rest = match (rest.find("://"), rest.find(":\\/\\/")) {
        (Some(at), _) => &rest[at + 3..],
        (None, Some(at)) => &rest[at + 5..],
        // No scheme written: no word is sure.
        (None, None) => return Vec::new(),
    };
    let host = rest.split(['/']).next().unwrap_or("");
    // Alternatives at the top level of the host make no word sure.
    let mut depth = 0;
    for c in host.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            '|' if depth == 0 => return Vec::new(),
            _ => {}
        }
    }
    // Literal runs outside groups and classes; the longest one counts.
    let mut runs: Vec<String> = Vec::new();
    let (mut run, mut depth, mut chars) = (String::new(), 0, host.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '(' | '[' => {
                depth += 1;
                runs.push(std::mem::take(&mut run));
            }
            ')' | ']' => {
                depth -= 1;
                // A group may be left out (`(...)?`) or repeated: the run
                // around it breaks.
                runs.push(std::mem::take(&mut run));
            }
            '\\' if depth == 0 => match chars.next() {
                Some('.') => run.push('.'),
                Some('-') => run.push('-'),
                _ => runs.push(std::mem::take(&mut run)),
            },
            c if depth == 0 && (c.is_ascii_alphanumeric() || c == '-') => run.push(c.to_ascii_lowercase()),
            '?' | '*' | '+' | '{' if depth == 0 => {
                // The letter before is optional or repeated.
                run.pop();
                runs.push(std::mem::take(&mut run));
            }
            _ if depth == 0 => runs.push(std::mem::take(&mut run)),
            _ => {}
        }
    }
    runs.push(run);
    runs.into_iter()
        .map(|run| run.trim_matches('.').to_string())
        .filter(|run| run.len() >= 4)
        .max_by_key(String::len)
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(rules: &str) -> Consent {
        let code = CODE.iter().map(|(n, _)| format!("\"{n}\"")).collect::<Vec<_>>().join(",");
        Consent::load("/* engine */ window.autoconsentSendMessage; window.autoconsentReceiveMessage = function () {};".into(), &format!(r#"{{"version":"1.0","code":[{code}],"rules":{rules}}}"#)).unwrap()
    }

    #[test]
    fn a_selector_gives_the_marks_an_element_must_have() {
        assert_eq!(marks_of_selector("#cbPopupWrap #cbRefuseTrigger"), Some(vec!["#cbRefuseTrigger".into()]));
        assert_eq!(marks_of_selector(".cookie-bar .accept-all-btn"), Some(vec![".accept-all-btn".into()]));
        assert_eq!(marks_of_selector("div.cookie > button"), Some(vec![".cookie".into()]));
        assert_eq!(marks_of_selector("#a, .bb"), Some(vec!["#a".into(), ".bb".into()]));
        // One part of a list without a mark: the list has none.
        assert_eq!(marks_of_selector("#a, [data-x=y]"), None);
        // Nothing inside brackets, parentheses or quotes counts.
        assert_eq!(marks_of_selector("div:not(.hidden) [data-x='.no']"), None);
        assert_eq!(marks_of_selector(".box:has(> #inner)"), Some(vec![".box".into()]));
        assert_eq!(marks_of_selector("button[onclick=\"a.b()\"]"), None);
        assert_eq!(marks_of_selector("xpath///div[@id='x']"), None);
        // Escaped names are passed over.
        assert_eq!(marks_of_selector(".z-\\[70\\] .ok"), Some(vec![".ok".into()]));
    }

    #[test]
    fn a_rule_is_found_by_its_mark_and_only_then() {
        let c = pack(r##"[
            {"name":"one","detectCmp":[{"exists":"#one-banner .x"}],"detectPopup":[],"optIn":[{"click":"#yes"}]},
            {"name":"two","detectCmp":[{"any":[{"exists":".two-bar"},{"visible":["#two-host",".inner"]}]}],"detectPopup":[],"optIn":[{"click":"#yes"}]},
            {"name":"attrs","detectCmp":[{"exists":"[data-cookie]"}],"detectPopup":[],"optIn":[{"click":"#yes"}]},
            {"name":"site","runContext":{"urlPattern":"^https?://(www\\.)?example\\.com/"},"detectCmp":[{"exists":"[data-cookie]"}],"detectPopup":[],"optIn":[{"click":"#yes"}]}
        ]"##);
        assert_eq!((c.covered, c.uncovered), (2, 1));
        assert!(c.code_mismatch.is_empty(), "{:?}", c.code_mismatch);
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(c.found(&s(&["one-banner"]), &[]), BTreeSet::from([0]));
        assert_eq!(c.found(&s(&["two-host"]), &s(&["two-bar"])), BTreeSet::from([1]));
        assert!(c.found(&s(&["x"]), &s(&["one-banner", "cookie"])).is_empty());
        // The engine's own rules.
        assert_eq!(c.found(&s(&["onetrust-banner-sdk"]), &[]), BTreeSet::from([OWN]));
        // A rule for one site.
        assert_eq!(c.for_site("https://www.example.com/page"), BTreeSet::from([3]));
        assert!(c.for_site("https://example.org/").is_empty());
        assert!(c.for_site("https://notexample.com.evil/").is_empty());
    }

    #[test]
    fn the_script_carries_only_the_rules_found() {
        let c = pack(r##"[{"name":"one","detectCmp":[{"exists":"#one"}],"detectPopup":[],"optIn":[{"click":"#yes"}]},{"name":"two","detectCmp":[{"exists":"#two"}],"detectPopup":[],"optIn":[{"click":"#yes"}]}]"##);
        let script = c.script(&BTreeSet::from([1, OWN]));
        assert!(script.contains(r#""name":"two""#) && !script.contains(r#""name":"one""#));
        assert!(script.contains("\"autoAction\":\"optIn\""));
        assert!(script.contains("/* engine */"));
    }

    #[test]
    fn sourcepoint_frames_are_known_by_their_address() {
        for url in [
            "https://cdn.privacy-mgmt.com/index.html?message_id=1185329&consentUUID=abc&preload_message=true",
            "https://sourcepoint.theguardian.com/index.html?message_id=1&requestUUID=x",
            "https://ccpa-notice.sp-prod.net/?message_id=2",
        ] {
            assert!(is_message_frame(url), "{url}");
        }
        for url in [
            // The settings a person opened to choose themselves.
            "https://cdn.privacy-mgmt.com/privacy-manager/index.html?message_id=1",
            "https://ccpa-pm.sp-prod.net/?privacy_manager_id=3",
            // A page of a site, not the box.
            "https://www.example.com/index.html",
            "https://www.example.com/news/index.html?message_id=1",
            "file:///index.html?message_id=1",
            "not an address",
        ] {
            assert!(!is_message_frame(url), "{url}");
        }
    }

    #[test]
    fn the_frame_script_carries_no_rules_of_the_pack() {
        let consent = pack(r##"[{"name":"a","detectCmp":[{"exists":"#box-a"}]}]"##);
        let script = consent.frame_script();
        assert!(script.contains("})([],"), "{script}");
        assert!(std::ptr::eq(script, consent.frame_script()));
    }

    #[test]
    fn words_of_an_address_pattern() {
        assert_eq!(words_of("^https?://(www\\.)?example\\.com/"), ["example.com"]);
        assert_eq!(words_of("^https?://(\\w+\\.)?1pmobile\\.com/"), ["1pmobile.com"]);
        assert_eq!(words_of("^https?://(www\\.)?adjarabet\\.(am|com)/"), ["adjarabet"]);
        assert_eq!(words_of("^https://(accurx\\.nhs\\.uk|patient\\.accurx\\.com)/"), Vec::<String>::new());
        assert_eq!(words_of("^https?://([a-z-]+\\.)?airbnb\\.[a-z.]+/"), ["airbnb"]);
        assert_eq!(words_of("^https?://(www\\.)?aquaphor(pro)?\\.com/"), ["aquaphor"]);
        assert_eq!(words_of("^https://(www\\.)?(giorni-festivi\\.it|feiertag\\.co)/"), Vec::<String>::new());
        assert_eq!(words_of("^https?:\\/\\/(www\\.)?example\\.com\\/"), ["example.com"]);
        assert_eq!(words_of("example"), Vec::<String>::new());
    }

    /// The pack as `tools/shield-pack` makes it, where there is one
    /// (`SKANPRO_CONSENT=<consent folder> cargo test`).
    #[test]
    fn the_real_pack_loads() {
        let Some(dir) = std::env::var_os("SKANPRO_CONSENT").map(std::path::PathBuf::from) else { return };
        let engine = std::fs::read_to_string(dir.join("engine.js")).unwrap();
        let rules = std::fs::read_to_string(dir.join("rules.json")).unwrap();
        let c = Consent::load(engine, &rules).unwrap();
        assert!(c.code_mismatch.is_empty(), "the engine's own rules changed: {:?}", c.code_mismatch);
        assert!(c.covered > 700, "{} covered, {} not", c.covered, c.uncovered);
        eprintln!("autoconsent {}: {} rules for every site covered by marks, {} not; {} for some sites", c.version, c.covered, c.uncovered, c.sites.len());
        assert_eq!(c.found(&["onetrust-banner-sdk".into()], &[]), BTreeSet::from([OWN]));
    }
}
