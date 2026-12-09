//! Text catalogs. English is the source of truth, Vietnamese is the default
//! shipped language. The same catalogs serve the native shell and the
//! internal pages.

use std::collections::BTreeMap;

const EN: &str = include_str!("../../../assets/locales/en.json");
const VI: &str = include_str!("../../../assets/locales/vi.json");

/// Language code and its name in that language (for the settings page).
pub const LANGUAGES: &[(&str, &str)] = &[("vi", "Tiếng Việt"), ("en", "English")];

fn parse(text: &str) -> BTreeMap<String, String> {
    serde_json::from_str(text).expect("locale files are checked by the test suite")
}

/// The language tag (BCP 47) the web engine is given for one of our
/// languages: its own words (menus, dialogs, the PDF viewer) come in it, and
/// sites are told it is the one preferred (D-088).
pub fn engine_tag(lang: &str) -> &'static str {
    match lang {
        "en" => "en-US",
        _ => "vi-VN",
    }
}

pub struct I18n {
    lang: String,
    current: BTreeMap<String, String>,
    english: BTreeMap<String, String>,
}

impl I18n {
    /// An unknown language code falls back to Vietnamese, the default.
    pub fn new(lang: &str) -> Self {
        let (lang, current) = match lang {
            "en" => ("en", parse(EN)),
            _ => ("vi", parse(VI)),
        };
        Self { lang: lang.to_string(), current, english: parse(EN) }
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// Look up a string. Falls back to English, then to the key itself, so a
    /// missing translation is visible but never crashes anything.
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.current.get(key).or_else(|| self.english.get(key)).map_or(key, String::as_str)
    }

    /// Look up a string and fill `{name}` placeholders.
    pub fn tf(&self, key: &str, args: &[(&str, &str)]) -> String {
        let mut s = self.t(key).to_string();
        for (name, value) in args {
            s = s.replace(&format!("{{{name}}}"), value);
        }
        s
    }

    /// The whole catalog (English underneath, current language on top) as
    /// JSON, for the internal pages.
    pub fn json(&self) -> String {
        let mut all = self.english.clone();
        all.extend(self.current.clone());
        serde_json::to_string(&all).unwrap_or_else(|_| "{}".into())
    }
}

/// A setting's hint written as one sentence, "What it is. On: what on
/// does. Off: what off does." (either case first), split into what it is,
/// what on does and what off does. `on` and `off` are the words of the
/// language ("Bật", "Tắt"); each must start a word. None when either is
/// missing.
pub fn split_on_off(text: &str, on: &str, off: &str) -> Option<(String, String, String)> {
    let find = |word: &str| {
        let mark = format!("{word}:");
        text.match_indices(&mark).map(|(i, _)| i).find(|&i| i == 0 || text[..i].ends_with(char::is_whitespace)).map(|i| (i, mark.len()))
    };
    let (on_at, on_len) = find(on)?;
    let (off_at, off_len) = find(off)?;
    let part = |at: usize, len: usize, other: usize| text[at + len..if other > at { other } else { text.len() }].trim().to_string();
    Some((text[..on_at.min(off_at)].trim().to_string(), part(on_at, on_len, off_at), part(off_at, off_len, on_at)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(s: &str) -> Vec<String> {
        let mut out: Vec<String> = s.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(n, _)| n.to_string())).collect();
        out.sort();
        out
    }

    #[test]
    fn catalogs_have_the_same_keys_and_placeholders() {
        let (en, vi) = (parse(EN), parse(VI));
        for (k, v) in &en {
            let other = vi.get(k).unwrap_or_else(|| panic!("vi.json is missing `{k}`"));
            assert_eq!(placeholders(v), placeholders(other), "placeholders differ for `{k}`");
            assert!(!other.trim().is_empty(), "`{k}` is empty in vi.json");
        }
        for k in vi.keys() {
            assert!(en.contains_key(k), "en.json is missing `{k}`");
        }
    }

    #[test]
    fn vietnamese_is_the_default_and_english_the_fallback() {
        let vi = I18n::new("xx");
        assert_eq!(vi.lang(), "vi");
        assert_eq!(vi.t("tab.new"), "Thẻ mới");
        assert_eq!(I18n::new("en").t("tab.new"), "New tab");
        assert_eq!(vi.t("no.such.key"), "no.such.key");
    }

    #[test]
    fn the_engine_speaks_the_language_chosen_here() {
        assert_eq!(engine_tag("vi"), "vi-VN");
        assert_eq!(engine_tag("en"), "en-US");
        // An unknown code is Vietnamese, as for the catalogs.
        assert_eq!(engine_tag("tlh"), "vi-VN");
    }

    #[test]
    fn a_hint_with_on_and_off_in_it_splits() {
        let (what, on, off) = split_on_off("Thử. Tắt: như cũ. Bật: có thêm.", "Bật", "Tắt").unwrap();
        assert_eq!((what.as_str(), on.as_str(), off.as_str()), ("Thử.", "có thêm.", "như cũ."));
        let (what, on, off) = split_on_off("On: more. Off: as before.", "On", "Off").unwrap();
        assert_eq!((what.as_str(), on.as_str(), off.as_str()), ("", "more.", "as before."));
        // Only where a word starts, and only with both.
        assert_eq!(split_on_off("ReOn: never. Off: x", "On", "Off"), None);
        assert_eq!(split_on_off("Bật: chỉ một.", "Bật", "Tắt"), None);
    }

    #[test]
    fn placeholders_are_filled() {
        let s = I18n::new("en").tf("address.placeholder", &[("engine", "Google")]);
        assert_eq!(s, "Search Google or type an address");
    }
}
