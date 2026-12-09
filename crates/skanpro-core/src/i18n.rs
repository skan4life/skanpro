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
    fn placeholders_are_filled() {
        let s = I18n::new("en").tf("address.placeholder", &[("engine", "Google")]);
        assert_eq!(s, "Search Google or type an address");
    }
}
