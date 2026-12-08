//! `!#if` blocks in filter lists.
//!
//! uBlock Origin's lists carry sections meant for one browser family or one
//! capability only (`!#if env_firefox`, `!#if !cap_html_filtering`, ...).
//! The filter engine we use does not know these directives and would apply
//! every section, so they are resolved here, before the engine sees the
//! text. The rules are uBlock Origin's own (`static-filtering-parser.js`,
//! `preparser`): conditions are read left to right without precedence, and a
//! condition that cannot be understood keeps its section.

/// The engine pages run in, as far as filter lists care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// WebView2 (Windows).
    Chromium,
    /// WKWebView (macOS) and WebKitGTK (development on Linux).
    WebKit,
}

impl Target {
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Chromium
        } else {
            Self::WebKit
        }
    }

    /// The names that are true for this target.
    fn env(self) -> &'static [&'static str] {
        match self {
            // WebView2 is Edge's engine and tells sites so.
            Self::Chromium => &["ublock", "chromium", "edge"],
            Self::WebKit => &["ublock", "safari"],
        }
    }
}

/// What a name in a condition stands for: a name of the environment, or
/// plainly false. `None` for a name nobody knows.
fn state_of(token: &str) -> Option<&'static str> {
    Some(match token {
        "ext_ublock" => "ublock",
        "ext_ubol" => "ubol",
        "ext_devbuild" => "devbuild",
        "env_brave" => "brave",
        "env_chromium" | "adguard_ext_chromium" | "adguard_ext_opera" => "chromium",
        "env_edge" | "adguard_ext_edge" => "edge",
        "env_firefox" | "adguard_ext_firefox" => "firefox",
        "env_legacy" => "legacy",
        "env_mobile" => "mobile",
        "env_mv3" | "adguard_ext_chromium_mv3" => "mv3",
        "env_safari" => "safari",
        "cap_html_filtering" => "html_filtering",
        "cap_ipaddress" => "ipaddress",
        "adguard" => "adguard",
        "false" | "ext_abp" | "adguard_app_android" | "adguard_app_cli" | "adguard_app_ios" | "adguard_app_mac"
        | "adguard_app_windows" | "adguard_ext_android_cb" | "adguard_ext_safari" => "false",
        _ => return None,
    })
}

fn token(token: &str, env: &[&str]) -> Option<bool> {
    let (not, name) = match token.strip_prefix('!') {
        Some(name) => (true, name),
        None => (false, token),
    };
    let state = state_of(name)?;
    Some((state == "false" && not) || (env.contains(&state) != not))
}

/// `None` when the condition is not one we understand.
fn condition(expr: &str, env: &[&str]) -> Option<bool> {
    let expr = expr.trim();
    let expr = expr.strip_prefix('(').and_then(|e| e.strip_suffix(')')).unwrap_or(expr);
    let mut words = expr.split_whitespace();
    let mut result = token(words.next()?, env)?;
    loop {
        let Some(operator) = words.next() else { return Some(result) };
        let state = token(words.next()?, env)?;
        match operator {
            "||" => result = result || state,
            "&&" => result = result && state,
            _ => return None,
        }
    }
}

/// The list with its `!#if` sections resolved for `target`. Lines keep
/// their order; directive lines themselves are dropped.
pub fn preprocess(text: &str, target: Target) -> String {
    let env = target.env();
    let mut out = String::with_capacity(text.len());
    // One entry per open `!#if`: is its current branch left out?
    let mut dropping: Vec<bool> = Vec::new();
    for line in text.lines() {
        if let Some(directive) = line.strip_prefix("!#") {
            let (name, rest) = directive.split_once(|c: char| c.is_whitespace()).unwrap_or((directive, ""));
            match name {
                "if" => dropping.push(condition(rest, env) == Some(false)),
                "else" => {
                    if let Some(top) = dropping.last_mut() {
                        *top = !*top;
                    }
                }
                "endif" => {
                    dropping.pop();
                }
                // `!#include` pulls in another file; the lists we fetch are
                // already whole.
                _ => {}
            }
            continue;
        }
        if !dropping.iter().any(|d| *d) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// The rules of a list that are for `sites` alone: the rules for what is
/// inside a page (`host##...`) whose every host is one of the sites or
/// below one. What the list says about other sites, about every site or
/// about requests is left out.
pub fn part(text: &str, sites: &[&str]) -> String {
    let within = |host: &str| {
        // (A name with anything else in it is `~not.here`, `any.*`, an
        // expression or a comment.)
        host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
            && sites.iter().any(|site| host.strip_suffix(site).is_some_and(|rest| rest.is_empty() || rest.ends_with('.')))
    };
    let mut out = String::new();
    for line in text.lines() {
        let Some((hosts, rule)) = line.split_once('#') else { continue };
        // The four ways such a rule is written: `##`, `#@#`, `#?#`, `#@?#`.
        let rule = rule.strip_prefix('@').unwrap_or(rule);
        let rule = rule.strip_prefix('?').unwrap_or(rule);
        if rule.starts_with('#') && hosts.split(',').all(within) {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(text: &str, target: Target) -> Vec<String> {
        preprocess(text, target).lines().map(str::to_string).collect()
    }

    #[test]
    fn sections_for_another_browser_are_left_out() {
        let list = "a\n!#if env_firefox\nfirefox-only\n!#endif\n!#if env_chromium\nchromium-only\n!#endif\nz\n";
        assert_eq!(kept(list, Target::Chromium), ["a", "chromium-only", "z"]);
        assert_eq!(kept(list, Target::WebKit), ["a", "z"]);
    }

    #[test]
    fn else_takes_the_other_branch() {
        let list = "!#if cap_html_filtering\nhtml\n!#else\nfallback\n!#endif\n";
        assert_eq!(kept(list, Target::Chromium), ["fallback"]);
    }

    #[test]
    fn negation_and_operators() {
        let env = Target::Chromium.env();
        assert_eq!(condition("!env_firefox", env), Some(true));
        assert_eq!(condition("!ext_ubol", env), Some(true));
        assert_eq!(condition("env_mobile", env), Some(false));
        assert_eq!(condition("(ext_ublock || adguard)", env), Some(true));
        assert_eq!(condition("env_chromium && env_mobile", env), Some(false));
        assert_eq!(condition("env_firefox || env_chromium && !env_mobile", env), Some(true));
        // `false` stays false, and "not false" is true.
        assert_eq!(condition("false", env), Some(false));
        assert_eq!(condition("!false", env), Some(true));
        assert_eq!(condition("!ext_abp", env), Some(true));
    }

    #[test]
    fn a_condition_nobody_understands_keeps_its_section() {
        let list = "!#if env_quantum\nkept\n!#else\ndropped\n!#endif\n!#if env_chromium &\nkept too\n!#endif\n";
        assert_eq!(kept(list, Target::Chromium), ["kept", "kept too"]);
    }

    #[test]
    fn nested_sections() {
        let list = "!#if env_chromium\nc\n!#if env_mobile\ncm\n!#else\ncd\n!#endif\n!#endif\n!#if env_firefox\n!#if !env_mobile\nfd\n!#endif\nf\n!#endif\nend\n";
        assert_eq!(kept(list, Target::Chromium), ["c", "cd", "end"]);
    }

    #[test]
    fn stray_directives_do_no_harm() {
        let list = "!#endif\n!#else\na\n!#include other.txt\nb\n!#if env_firefox\nnever closed\n";
        assert_eq!(kept(list, Target::Chromium), ["a", "b"]);
    }

    #[test]
    fn a_part_of_a_list_is_the_rules_for_its_sites_alone() {
        let list = "\
! Title: a list
[Adblock Plus 2.0]
||ads.example^
##.cookie-banner
youtube.com##.yt-consent
www.youtube.com##+js(trusted-click-element, button[aria-label], , 1000)
consent.youtube.com,m.youtube.com#@#.box
youtube.com#?#.box:has-text(Cookies)
! youtube.com##+js(trusted-set-cookie, SOCS, switched-off-by-its-authors)
youtube.com,google.com##.both
notyoutube.com##.other
youtube.com.evil.example##.other
~youtube.com##.everywhere-else
example.com,~www.youtube.com##.not-there
youtube.*##.any-ending
pcgamer.com>>,~facebook.com,~youtube.com##+js(trusted-click-element, button)
||youtube.com/consent^$xhr
@@||youtube.com^$generichide
youtube.com#notarule
example.com##a[href=\"https://youtube.com##x\"]
";
        let kept = |sites: &[&str]| part(list, sites).lines().map(str::to_string).collect::<Vec<_>>();
        assert_eq!(
            kept(&["youtube.com"]),
            [
                "youtube.com##.yt-consent",
                "www.youtube.com##+js(trusted-click-element, button[aria-label], , 1000)",
                "consent.youtube.com,m.youtube.com#@#.box",
                "youtube.com#?#.box:has-text(Cookies)",
            ]
        );
        // A rule for two sites belongs to the part that has both.
        assert_eq!(kept(&["google.com", "youtube.com"]).len(), 5);
        assert_eq!(kept(&["example.com"]), ["example.com##a[href=\"https://youtube.com##x\"]"]);
        assert!(kept(&["tube.com"]).is_empty());
        assert!(kept(&[]).is_empty());
    }

    #[test]
    fn ordinary_comments_stay() {
        assert_eq!(kept("! Title: x\n!# not a directive\n||ads.example^\n", Target::Chromium), ["! Title: x", "||ads.example^"]);
    }
}
