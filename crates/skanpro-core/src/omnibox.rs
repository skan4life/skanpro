//! The address bar's rules: is this text an address or a search, and how is
//! an address shown back to the user.

use url::Url;

/// The browser's own pages live here.
pub const INTERNAL_PREFIX: &str = "skanpro://localhost/";
/// WebView2 cannot serve a custom scheme directly, so on Windows the engine
/// reports the same pages under this address. It is accepted on Windows
/// only: there the engine answers it itself and nothing else can. Anywhere
/// else it is an ordinary web address that a program on the machine could
/// serve, and must not be mistaken for one of the browser's pages.
const WEBVIEW2_PREFIX: &str = "https://skanpro.localhost/";

fn internal_rest(url: &str, webview2: bool) -> Option<&str> {
    match url.strip_prefix(INTERNAL_PREFIX) {
        Some(rest) => Some(rest),
        None if webview2 => url.strip_prefix(WEBVIEW2_PREFIX),
        None => None,
    }
}

pub struct SearchEngine {
    pub id: &'static str,
    pub name: &'static str,
    /// `{q}` is replaced by the encoded query.
    pub template: &'static str,
}

/// Google first: it is the owner's required default.
pub const ENGINES: &[SearchEngine] = &[
    SearchEngine { id: "google", name: "Google", template: "https://www.google.com/search?q={q}" },
    SearchEngine { id: "coccoc", name: "Cốc Cốc", template: "https://coccoc.com/search?query={q}" },
    SearchEngine { id: "duckduckgo", name: "DuckDuckGo", template: "https://duckduckgo.com/?q={q}" },
    SearchEngine { id: "bing", name: "Bing", template: "https://www.bing.com/search?q={q}" },
];

pub fn engine(id: &str) -> &'static SearchEngine {
    ENGINES.iter().find(|e| e.id == id).unwrap_or(&ENGINES[0])
}

pub fn search_url(engine_id: &str, query: &str) -> String {
    let q: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
    engine(engine_id).template.replace("{q}", &q)
}

/// What the user meant by the text they typed.
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Target {
    Url(String),
    Search(String),
}

impl Target {
    pub fn into_url(self) -> String {
        match self {
            Target::Url(u) | Target::Search(u) => u,
        }
    }
}

/// Turn typed text into something to load. `None` for empty input.
pub fn resolve(input: &str, engine_id: &str) -> Option<Target> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    Some(match as_url(s) {
        Some(u) => Target::Url(u),
        None => Target::Search(search_url(engine_id, s)),
    })
}

/// Extensions people type as file names far more often than as domains.
const NOT_TLDS: &[&str] = &[
    "js", "ts", "rs", "py", "txt", "json", "html", "htm", "css", "png", "jpg", "jpeg", "gif", "pdf", "zip", "exe",
    "cpp", "php", "java", "xml", "yml", "yaml", "toml", "log", "doc", "docx", "xls", "xlsx", "mp3", "mp4",
];

fn as_url(s: &str) -> Option<String> {
    if s.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("skanpro://") {
        // "skanpro://settings" is how the browser's own pages are shown and
        // typed; the real address has a fixed host.
        let rest = &s["skanpro://".len()..];
        let page = rest.strip_prefix("localhost/").unwrap_or(rest).trim_matches('/');
        let page = if page.is_empty() || page == "localhost" { "newtab" } else { page };
        return page.chars().all(|c| c.is_ascii_alphanumeric() || c == '-').then(|| internal_url(page));
    }
    if ["http://", "https://", "file://"].iter().any(|p| lower.starts_with(p)) {
        return Url::parse(s).ok().map(String::from);
    }
    if lower == "about:blank" {
        return Some(lower);
    }
    // host[:port][/path]. Anything with userinfo (or an e-mail address) is
    // treated as a search: nobody types credentials into the address bar on
    // purpose, and "name@host" links are a classic phishing trick.
    let end = s.find(['/', '?', '#']).unwrap_or(s.len());
    let authority = &s[..end];
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rfind(':') {
        Some(i) if !authority.ends_with(']') => (&authority[..i], Some(&authority[i + 1..])),
        _ => (authority, None),
    };
    if let Some(p) = port {
        if p.is_empty() || p.parse::<u16>().is_err() {
            return None;
        }
    }
    let host_lower = host.to_ascii_lowercase();
    let local = host_lower == "localhost"
        || host_lower.parse::<std::net::Ipv4Addr>().is_ok()
        || (host.starts_with('[') && host.ends_with(']') && host[1..host.len() - 1].parse::<std::net::Ipv6Addr>().is_ok());
    let scheme = if local {
        "http"
    } else if looks_like_domain(&host_lower) {
        "https"
    } else {
        return None;
    };
    Url::parse(&format!("{scheme}://{s}")).ok().map(String::from)
}

fn looks_like_domain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return false;
    }
    let label_ok = |l: &str| l.chars().all(|c| c.is_alphanumeric() || c == '-') && !l.starts_with('-') && !l.ends_with('-');
    let tld = labels[labels.len() - 1];
    let tld_ok = tld.starts_with("xn--") || (tld.chars().count() >= 2 && tld.chars().all(char::is_alphabetic));
    labels.iter().all(|l| label_ok(l)) && tld_ok && !NOT_TLDS.contains(&tld)
}

pub fn is_internal(url: &str) -> bool {
    internal_rest(url, cfg!(windows)).is_some()
}

/// The page name of an internal URL: `newtab`, `settings`, ...
pub fn internal_page(url: &str) -> Option<&str> {
    page_name(internal_rest(url, cfg!(windows))?)
}

fn page_name(rest: &str) -> Option<&str> {
    let end = rest.find(['?', '#', '/']).unwrap_or(rest.len());
    Some(&rest[..end])
}

/// An ordinary web address (as opposed to our own pages, `about:`, `data:`
/// and the rest).
pub fn is_web(url: &str) -> bool {
    web(url, cfg!(windows))
}

fn web(url: &str, webview2: bool) -> bool {
    (url.starts_with("http://") || url.starts_with("https://")) && internal_rest(url, webview2).is_none()
}

pub fn internal_url(page: &str) -> String {
    format!("{INTERNAL_PREFIX}{page}")
}

pub fn host(url: &str) -> Option<String> {
    Url::parse(url).ok()?.host_str().map(|h| h.trim_start_matches("www.").to_string())
}

/// How an address is shown while the field is not being edited: the site
/// first and prominent, the rest quieter. Returns `(site, rest)`.
pub fn display_parts(url: &str) -> (String, String) {
    if let Some(page) = internal_page(url) {
        return if page == "newtab" || page.is_empty() { (String::new(), String::new()) } else { (format!("skanpro://{page}"), String::new()) };
    }
    let Ok(u) = Url::parse(url) else { return (url.to_string(), String::new()) };
    let Some(h) = u.host_str() else { return (url.to_string(), String::new()) };
    let mut site = h.trim_start_matches("www.").to_string();
    if let Some(p) = u.port() {
        site.push_str(&format!(":{p}"));
    }
    let mut rest = u[url::Position::BeforePath..].to_string();
    if rest == "/" {
        rest.clear();
    }
    (site, rest)
}

/// What goes into the field when the user starts editing: the full address,
/// or nothing on the new tab page.
pub fn editable(url: &str) -> String {
    match internal_page(url) {
        Some("newtab") | Some("") => String::new(),
        Some(page) => format!("skanpro://{page}"),
        None => url.to_string(),
    }
}

/// How much the connection to a page can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Security {
    /// Encrypted, or one of the browser's own pages.
    Secure,
    /// This computer (localhost, a file): nothing travels over a network.
    Local,
    /// Plain HTTP to another machine: anyone on the way can read and change it.
    Insecure,
}

pub fn security(url: &str) -> Security {
    if url.starts_with("https://") || is_internal(url) {
        return Security::Secure;
    }
    let local = Url::parse(url).is_ok_and(|u| match u.host() {
        Some(url::Host::Domain(d)) => d == "localhost" || d.ends_with(".localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => u.scheme() == "file" || u.scheme() == "about",
    });
    if local {
        Security::Local
    } else {
        Security::Insecure
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Option<String> {
        match resolve(s, "google") {
            Some(Target::Url(u)) => Some(u),
            _ => None,
        }
    }

    #[test]
    fn plain_domains_get_https() {
        assert_eq!(url("youtube.com").as_deref(), Some("https://youtube.com/"));
        assert_eq!(url("  vnexpress.net/the-thao ").as_deref(), Some("https://vnexpress.net/the-thao"));
        assert_eq!(url("example.com:8080/a?b=1").as_deref(), Some("https://example.com:8080/a?b=1"));
    }

    #[test]
    fn local_hosts_get_http() {
        assert_eq!(url("localhost:3000").as_deref(), Some("http://localhost:3000/"));
        assert_eq!(url("192.168.1.1").as_deref(), Some("http://192.168.1.1/"));
        assert_eq!(url("[::1]:8080").as_deref(), Some("http://[::1]:8080/"));
    }

    #[test]
    fn explicit_schemes_pass_through() {
        assert_eq!(url("http://a.vn").as_deref(), Some("http://a.vn/"));
        assert_eq!(url("skanpro://localhost/settings").as_deref(), Some("skanpro://localhost/settings"));
    }

    #[test]
    fn internal_pages_can_be_typed_the_way_they_are_shown() {
        assert_eq!(url("skanpro://settings").as_deref(), Some("skanpro://localhost/settings"));
        assert_eq!(url("skanpro://settings/").as_deref(), Some("skanpro://localhost/settings"));
        assert_eq!(url("skanpro://").as_deref(), Some("skanpro://localhost/newtab"));
        assert_eq!(url("SKANPRO://Settings").as_deref(), Some("skanpro://localhost/Settings"));
        assert_eq!(url("skanpro://a/b"), None);
        assert_eq!(url("skanpro://x?y=<script>"), None);
    }

    #[test]
    fn words_and_questions_are_searches() {
        for q in ["thời tiết hà nội", "rust", "what is 1.5", "main.rs", "node.js", "me@example.com", "javascript:alert(1)", "1.5"] {
            match resolve(q, "google") {
                Some(Target::Search(u)) => assert!(u.starts_with("https://www.google.com/search?q="), "{q} -> {u}"),
                other => panic!("{q} should be a search, got {other:?}"),
            }
        }
        assert_eq!(resolve("   ", "google"), None);
    }

    #[test]
    fn search_query_is_encoded() {
        assert_eq!(search_url("google", "cà phê & trà"), "https://www.google.com/search?q=c%C3%A0+ph%C3%AA+%26+tr%C3%A0");
        assert!(search_url("nonexistent", "x").starts_with("https://www.google.com/"), "unknown engine falls back to Google");
    }

    #[test]
    fn internal_urls() {
        assert!(is_internal("skanpro://localhost/settings"));
        assert_eq!(internal_page("skanpro://localhost/newtab"), Some("newtab"));
        assert_eq!(internal_page("skanpro://localhost/shield?x=1"), Some("shield"));
        assert_eq!(internal_page("https://evil.example/skanpro://localhost/"), None);
        assert!(!is_internal("skanpro://evil.example/settings"));
    }

    #[test]
    fn the_webview2_spelling_counts_on_windows_only() {
        let page = |url, webview2| internal_rest(url, webview2).and_then(page_name);
        assert_eq!(page("https://skanpro.localhost/settings", true), Some("settings"));
        assert_eq!(page("https://skanpro.localhost/settings", false), None);
        assert_eq!(page("http://skanpro.localhost/settings", true), None, "the engine only ever uses https");
        assert_eq!(page("https://skanpro.localhost.evil.example/", true), None);
        assert_eq!(page("https://evil.example/skanpro.localhost/", true), None);
        assert_eq!(is_internal("https://skanpro.localhost/settings"), cfg!(windows));
    }

    #[test]
    fn the_browsers_own_pages_are_not_the_web() {
        // On Windows the engine spells our pages like any https address.
        assert!(!web("https://skanpro.localhost/settings", true));
        assert!(!web("https://skanpro.localhost/", true));
        assert!(web("https://skanpro.localhost/settings", false), "elsewhere a program on the machine could serve it");
        assert!(web("http://skanpro.localhost/settings", true), "the engine only ever uses https");
        assert!(web("https://skanpro.localhost.evil.example/", true));
        assert!(web("https://example.com/", true));
        assert!(web("http://localhost:3000/", false));
        for webview2 in [true, false] {
            assert!(!web("skanpro://localhost/settings", webview2));
            assert!(!web("about:blank", webview2));
            assert!(!web("data:text/html,x", webview2));
            assert!(!web("", webview2));
        }
        assert_eq!(is_web("https://skanpro.localhost/settings"), !cfg!(windows));
    }

    #[test]
    fn only_plain_http_to_another_machine_is_insecure() {
        assert_eq!(security("https://vnexpress.net/"), Security::Secure);
        assert_eq!(security("skanpro://localhost/settings"), Security::Secure);
        assert_eq!(security("http://localhost:3000/"), Security::Local);
        assert_eq!(security("http://127.0.0.1:8000/a"), Security::Local);
        assert_eq!(security("http://[::1]/"), Security::Local);
        assert_eq!(security("file:///home/a.html"), Security::Local);
        assert_eq!(security("http://example.com/"), Security::Insecure);
        assert_eq!(security("http://localhost.evil.example/"), Security::Insecure);
        assert_eq!(security("http://192.168.1.1/"), Security::Insecure);
    }

    #[test]
    fn display_splits_site_from_rest() {
        assert_eq!(display_parts("https://www.youtube.com/watch?v=1"), ("youtube.com".into(), "/watch?v=1".into()));
        assert_eq!(display_parts("https://vnexpress.net/"), ("vnexpress.net".into(), String::new()));
        assert_eq!(display_parts("skanpro://localhost/newtab"), (String::new(), String::new()));
        assert_eq!(display_parts("skanpro://localhost/settings").0, "skanpro://settings");
        assert_eq!(editable("skanpro://localhost/newtab"), "");
    }
}
