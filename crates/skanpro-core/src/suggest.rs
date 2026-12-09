//! What the address bar suggests under itself while the user types: at
//! most three rows (the owner's wish: other browsers show too many).
//!
//! Pages the user has visited come first, because they are known and
//! instant; the search engine's suggestions fill the rest when they arrive.
//! The engine is asked only for what looks like a search, never for
//! something that looks like an address or a browser page, and never for
//! more than a short line of text.

use crate::history::History;
use crate::omnibox;

/// The owner asked for three rows.
pub const MAX_ROWS: usize = 3;
/// Longer text is not sent to the search engine.
const MAX_QUERY: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// A page from history: its title and where it is.
    Visit { title: String, url: String },
    /// Something to search for.
    Search(String),
}

impl Row {
    /// What a pick of this row loads, as the address bar would resolve it.
    pub fn target(&self, engine_id: &str) -> String {
        match self {
            Row::Visit { url, .. } => url.clone(),
            Row::Search(q) => omnibox::search_url(engine_id, q),
        }
    }
}

fn bare(url: &str) -> &str {
    let s = url.split_once("://").map_or(url, |(_, rest)| rest);
    s.strip_prefix("www.").unwrap_or(s)
}

/// Pages from history for what was typed: those whose address starts with
/// it first, then those whose title or address contains it; the most
/// visited first within each.
pub fn visits(history: &History, typed: &str, limit: usize) -> Vec<Row> {
    let t = typed.trim().to_lowercase();
    if t.is_empty() || limit == 0 {
        return Vec::new();
    }
    let mut found: Vec<(u8, u32, u64, Row)> = history
        .recent("", usize::MAX)
        .into_iter()
        .filter(|v| omnibox::is_web(&v.url))
        .filter_map(|v| {
            let address = bare(&v.url).to_lowercase();
            let rank = if address.starts_with(&t) {
                0
            } else if v.title.to_lowercase().contains(&t) || address.contains(&t) {
                1
            } else {
                return None;
            };
            Some((rank, v.visits, v.last, Row::Visit { title: v.title.clone(), url: v.url.clone() }))
        })
        .collect();
    found.sort_by_key(|a| (a.0, std::cmp::Reverse(a.1), std::cmp::Reverse(a.2)));
    found.into_iter().map(|f| f.3).take(limit).collect()
}

/// The rows to show: up to two pages from history, then searches (the
/// engine's, or failing those the typed text itself), three in all, no
/// row twice.
pub fn rows(typed: &str, visits: Vec<Row>, searches: &[String]) -> Vec<Row> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Row> = visits.into_iter().take(MAX_ROWS - 1).collect();
    let add = |q: &str, out: &mut Vec<Row>| {
        let q = q.trim();
        if out.len() < MAX_ROWS && !q.is_empty() && !out.iter().any(|r| matches!(r, Row::Search(s) if s.eq_ignore_ascii_case(q))) {
            out.push(Row::Search(q.to_string()));
        }
    };
    if !wants_engine(typed) {
        return out;
    }
    for q in searches {
        add(q, &mut out);
    }
    if searches.is_empty() {
        add(typed, &mut out);
    }
    out
}

/// Whether the search engine may be asked about this text: it looks like a
/// search, not like an address, and it is short.
pub fn wants_engine(typed: &str) -> bool {
    let t = typed.trim();
    !t.is_empty() && t.chars().count() <= MAX_QUERY && !matches!(omnibox::resolve(t, "google"), Some(omnibox::Target::Url(_)))
}

/// Where to ask the search engine for suggestions, if it has a place for
/// that and the text may be sent.
pub fn engine_url(engine_id: &str, typed: &str) -> Option<String> {
    if !wants_engine(typed) {
        return None;
    }
    let q: String = url::form_urlencoded::byte_serialize(typed.trim().as_bytes()).collect();
    let base = match omnibox::engine(engine_id).id {
        "google" => "https://suggestqueries.google.com/complete/search?client=firefox&q=",
        "duckduckgo" => "https://duckduckgo.com/ac/?type=list&q=",
        "bing" => "https://api.bing.com/osjson.aspx?query=",
        _ => return None,
    };
    Some(format!("{base}{q}"))
}

/// The suggestions in an answer in the OpenSearch form that these engines
/// share: `["query", ["one", "two", ...], ...]`.
pub fn parse_answer(body: &str) -> Vec<String> {
    let Ok(serde_json::Value::Array(parts)) = serde_json::from_str::<serde_json::Value>(body) else { return Vec::new() };
    let Some(serde_json::Value::Array(list)) = parts.get(1) else { return Vec::new() };
    list.iter().filter_map(|v| v.as_str()).filter(|s| !s.trim().is_empty()).take(8).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history() -> History {
        let mut h = History::default();
        for _ in 0..5 {
            h.record("https://www.youtube.com/", "YouTube", 100);
        }
        h.record("https://www.youtube.com/watch?v=1", "Nhạc lofi chill", 110);
        h.record("https://vnexpress.net/", "VnExpress", 120);
        h.record("https://example.com/you-know", "Something", 130);
        h
    }

    #[test]
    fn visits_rank_address_starts_before_contains() {
        let h = history();
        let rows = visits(&h, "you", 5);
        assert_eq!(rows[0], Row::Visit { title: "YouTube".into(), url: "https://www.youtube.com/".into() });
        assert!(matches!(&rows[1], Row::Visit { url, .. } if url == "https://www.youtube.com/watch?v=1"));
        assert!(matches!(&rows[2], Row::Visit { url, .. } if url == "https://example.com/you-know"));
        // A title counts too.
        assert!(matches!(&visits(&h, "lofi", 5)[..], [Row::Visit { title, .. }] if title == "Nhạc lofi chill"));
        assert!(visits(&h, "", 5).is_empty());
        assert!(visits(&h, "zzz", 5).is_empty());
    }

    #[test]
    fn never_more_than_three_rows_and_no_row_twice() {
        let h = history();
        let r = rows("you", visits(&h, "you", 5), &["youtube".into(), "YouTube".into(), "you tube music".into(), "your".into()]);
        assert_eq!(r.len(), MAX_ROWS);
        // Two from history at most, so the engine always has a say.
        assert_eq!(r.iter().filter(|r| matches!(r, Row::Visit { .. })).count(), 2);
        assert_eq!(r[2], Row::Search("youtube".into()));
        let r = rows("lofi", Vec::new(), &["lofi".into(), "LOFI".into(), "lofi girl".into()]);
        assert_eq!(r, vec![Row::Search("lofi".into()), Row::Search("lofi girl".into())]);
    }

    #[test]
    fn the_typed_text_stands_in_until_the_engine_answers() {
        assert_eq!(rows("thời tiết", Vec::new(), &[]), vec![Row::Search("thời tiết".into())]);
        assert!(rows("   ", Vec::new(), &[]).is_empty());
    }

    #[test]
    fn addresses_are_not_sent_to_the_engine() {
        assert!(engine_url("google", "youtube.com").is_none());
        assert!(engine_url("google", "https://example.com/a?b").is_none());
        assert!(engine_url("google", "skanpro://settings").is_none());
        assert!(engine_url("google", "localhost:8080").is_none());
        assert!(engine_url("google", &"a ".repeat(100)).is_none());
        assert!(engine_url("google", "").is_none());
        // An address typed gets no search rows either.
        assert!(rows("youtube.com", Vec::new(), &["x".into()]).is_empty());
        assert_eq!(
            engine_url("google", "thời tiết hà nội").as_deref(),
            Some("https://suggestqueries.google.com/complete/search?client=firefox&q=th%E1%BB%9Di+ti%E1%BA%BFt+h%C3%A0+n%E1%BB%99i")
        );
        assert!(engine_url("coccoc", "abc").is_none());
    }

    #[test]
    fn answers_are_read_and_anything_else_is_nothing() {
        assert_eq!(parse_answer(r#"["you",["youtube","you tube"," "],[],{}]"#), vec!["youtube".to_string(), "you tube".to_string()]);
        assert!(parse_answer("<html>").is_empty());
        assert!(parse_answer(r#"{"a":1}"#).is_empty());
        assert!(parse_answer(r#"["q", "not a list"]"#).is_empty());
    }

    #[test]
    fn a_pick_loads_the_page_or_the_search() {
        assert_eq!(Row::Visit { title: String::new(), url: "https://a.vn/".into() }.target("google"), "https://a.vn/");
        assert_eq!(Row::Search("a b".into()).target("google"), "https://www.google.com/search?q=a+b");
    }
}
