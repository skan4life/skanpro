//! The browser's own pages (new tab, settings, ...): static files compiled
//! into the binary and served at `skanpro://localhost/<name>`.
//!
//! The protocol handler is stateless on purpose. Anything dynamic (strings
//! in the current language, settings, history) travels over IPC, where the
//! sender can be checked. A web page can at most fetch these static files,
//! which contain nothing private.

use std::borrow::Cow;
use wry::http::{header, Request, Response, StatusCode};

const CSP: &str = "default-src 'none'; script-src skanpro: https://skanpro.localhost; \
style-src skanpro: https://skanpro.localhost 'unsafe-inline'; img-src skanpro: https://skanpro.localhost data:; \
frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// The page that sends a picture to Google Lens (`lens.rs`, D-089): its
/// script and the picture it carries, and a form to Google and nowhere
/// else. The engine holds the redirects of a form's answer to this too:
/// Lens answers from google.com.
const LENS_CSP: &str = "default-src 'none'; script-src skanpro: https://skanpro.localhost; style-src 'unsafe-inline'; \
frame-ancestors 'none'; base-uri 'none'; form-action https://lens.google.com https://*.google.com https://google.com";

fn asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    const HTML: &str = "text/html; charset=utf-8";
    const WEBP: &str = "image/webp";
    Some(match path {
        "/newtab" | "/" => (HTML, include_bytes!("../../../assets/pages/newtab.html")),
        "/settings" => (HTML, include_bytes!("../../../assets/pages/settings.html")),
        "/tasks" => (HTML, include_bytes!("../../../assets/pages/tasks.html")),
        "/history" => (HTML, include_bytes!("../../../assets/pages/history.html")),
        "/downloads" => (HTML, include_bytes!("../../../assets/pages/downloads.html")),
        "/extensions" => (HTML, include_bytes!("../../../assets/pages/extensions.html")),
        "/passwords" => (HTML, include_bytes!("../../../assets/pages/passwords.html")),
        // The installer's window (`setup.rs`); never a tab's.
        "/setup" => (HTML, include_bytes!("../../../assets/pages/setup.html")),
        "/pages.css" => ("text/css; charset=utf-8", include_bytes!("../../../assets/pages/pages.css")),
        "/pages.js" => ("text/javascript; charset=utf-8", include_bytes!("../../../assets/pages/pages.js")),
        // The passwords page's own part (D-110).
        "/passwords.js" => ("text/javascript; charset=utf-8", include_bytes!("../../../assets/pages/passwords.js")),
        "/passwords.css" => ("text/css; charset=utf-8", include_bytes!("../../../assets/pages/passwords.css")),
        "/lens.js" => ("text/javascript; charset=utf-8", include_bytes!("../../../assets/pages/lens.js")),
        // The logo (tools/icon/make.py): whole, and in the two layers of the
        // new tab page's moving eyes.
        "/logo.webp" => (WEBP, include_bytes!("../../../assets/pages/logo.webp")),
        "/logo-lens.webp" => (WEBP, include_bytes!("../../../assets/pages/logo-lens.webp")),
        "/logo-pupils.webp" => (WEBP, include_bytes!("../../../assets/pages/logo-pupils.webp")),
        _ => return None,
    })
}

pub fn respond(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    // On Windows the engine hands over every `https://skanpro.*` request;
    // only the internal host gets an answer.
    let ours = request.uri().host() == Some("localhost");
    let path = request.uri().path();
    let found = if ours { asset(path).map(|(mime, body)| (mime, Cow::Borrowed(body))) } else { None };
    // The new tab page's picture, at the address only our pages are told
    // (`wallpaper.rs`, D-081).
    let found = found.or_else(|| ours.then(|| crate::wallpaper::served(path)).flatten().map(|(mime, bytes)| (mime, Cow::Owned(bytes.to_vec()))));
    // The page that sends a picture to Lens (`lens.rs`, D-089).
    let lens = ours && path.starts_with("/lens/");
    let found = found.or_else(|| lens.then(|| ("text/html; charset=utf-8", Cow::Owned(crate::lens::page(path).into_bytes()))));
    let (status, mime, body) = match found {
        Some((mime, body)) => (StatusCode::OK, mime, body),
        None => (StatusCode::NOT_FOUND, "text/plain; charset=utf-8", Cow::Borrowed(&b"Not found"[..])),
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header("Content-Security-Policy", if lens { LENS_CSP } else { CSP })
        .header("X-Content-Type-Options", "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        .body(body)
        .expect("static response")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(path: &str) -> Response<Cow<'static, [u8]>> {
        respond(&Request::builder().uri(format!("skanpro://localhost{path}")).body(Vec::new()).unwrap())
    }

    #[test]
    fn serves_known_pages_and_nothing_else() {
        assert_eq!(get("/newtab").status(), StatusCode::OK);
        assert_eq!(get("/pages.css").headers()[header::CONTENT_TYPE], "text/css; charset=utf-8");
        for logo in ["/logo.webp", "/logo-lens.webp", "/logo-pupils.webp"] {
            let answer = get(logo);
            assert_eq!(answer.headers()[header::CONTENT_TYPE], "image/webp", "{logo}");
            assert_eq!(&answer.body()[8..12], b"WEBP", "{logo}");
        }
        assert_eq!(get("/../../etc/passwd").status(), StatusCode::NOT_FOUND);
        assert_eq!(get("/nope").status(), StatusCode::NOT_FOUND);
    }

    /// Every address the new tab page asks for is one this handler answers.
    #[test]
    fn the_new_tab_page_finds_its_pictures() {
        let page = get("/newtab");
        let page = std::str::from_utf8(page.body()).unwrap();
        for part in page.split("href=\"").skip(1) {
            let address = &part[..part.find('"').unwrap()];
            if address.starts_with('/') {
                assert_eq!(get(address).status(), StatusCode::OK, "{address}");
            }
        }
    }

    /// Every page the app opens (skanpro://<name>) is there.
    #[test]
    fn every_page_of_ours_is_served() {
        for name in crate::app::INTERNAL_PAGES {
            let answer = get(&format!("/{name}"));
            assert_eq!(answer.status(), StatusCode::OK, "{name}");
            let page = std::str::from_utf8(answer.body()).unwrap();
            assert!(page.contains(&format!(r#"data-page="{name}""#)), "{name} does not say which page it is");
        }
    }

    /// Every string a page shows has words in every language.
    #[test]
    fn every_string_of_the_pages_is_translated() {
        let languages: Vec<_> = ["en", "vi"].into_iter().map(skanpro_core::i18n::I18n::new).collect();
        for name in crate::app::INTERNAL_PAGES.into_iter().chain(["setup"]) {
            let answer = get(&format!("/{name}"));
            let page = std::str::from_utf8(answer.body()).unwrap();
            for attribute in ["data-i18n", "data-i18n-label", "data-i18n-placeholder", "data-title"] {
                for part in page.split(&format!(r#" {attribute}=""#)).skip(1) {
                    let key = &part[..part.find('"').unwrap()];
                    for words in &languages {
                        assert_ne!(words.t(key), key, "{name}: no words for `{key}` in {}", words.lang());
                    }
                }
            }
        }
    }

    /// The passwords page's script asks for words by name: each has them.
    #[test]
    fn every_string_of_the_passwords_script_is_translated() {
        let script = std::str::from_utf8(get("/passwords.js").body()).unwrap().to_string();
        let languages: Vec<_> = ["en", "vi"].into_iter().map(skanpro_core::i18n::I18n::new).collect();
        let mut seen = 0;
        for (at, _) in script.match_indices("t('") {
            // `t(` itself, not the end of another name (`createElement(`).
            if script[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            let part = &script[at + 3..];
            let key = &part[..part.find('\'').unwrap()];
            seen += 1;
            for words in &languages {
                assert_ne!(words.t(key), key, "passwords.js: no words for `{key}` in {}", words.lang());
            }
        }
        assert!(seen > 30, "found {seen}");
        // Its stylesheet is served too.
        assert_eq!(get("/passwords.css").status(), StatusCode::OK);
    }

    /// The new tab page's picture is only at the address our pages are
    /// told (`wallpaper.rs` checks the address itself).
    #[test]
    fn a_picture_is_not_found_at_a_guessed_address() {
        for path in ["/wallpaper/", "/wallpaper/0123456789abcdef0123456789abcdef", "/wallpaper/own.jpg", "/wallpaper/daily.jpg", "/wallpaper/theme"] {
            assert_eq!(get(path).status(), StatusCode::NOT_FOUND, "{path}");
        }
    }

    /// The Lens page may send a form to Lens and to nowhere else; the other
    /// pages send none.
    #[test]
    fn only_the_lens_page_sends_a_form_and_only_to_google() {
        let page = get("/lens/0123456789abcdef0123456789abcdef");
        assert_eq!(page.status(), StatusCode::OK);
        let csp = page.headers()["Content-Security-Policy"].to_str().unwrap();
        assert!(csp.contains("form-action https://lens.google.com https://*.google.com https://google.com") && csp.contains("frame-ancestors 'none'"), "{csp}");
        // Nothing held at a guessed address: the page sends nothing.
        assert!(!std::str::from_utf8(page.body()).unwrap().contains("encoded_image"));
        assert_eq!(get("/lens.js").status(), StatusCode::OK);
        let settings = get("/settings");
        assert!(settings.headers()["Content-Security-Policy"].to_str().unwrap().contains("form-action 'none'"));
        // Only at our own host.
        let request = Request::builder().uri("skanpro://evil.example/lens/x").body(Vec::new()).unwrap();
        assert_eq!(respond(&request).status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn other_hosts_get_nothing() {
        let request = Request::builder().uri("skanpro://evil.example/newtab").body(Vec::new()).unwrap();
        assert_eq!(respond(&request).status(), StatusCode::NOT_FOUND);
    }

    /// A switch nobody can see is a choice nobody can undo.
    #[test]
    fn every_switch_of_the_shield_has_a_row_in_settings() {
        let page = get("/settings");
        let page = std::str::from_utf8(page.body()).unwrap();
        for group in &skanpro_shield::catalog::GROUPS {
            let id = group.id;
            assert!(page.contains(&format!(r#"data-group="{id}""#)), "no switch for `{id}`");
            for key in [format!("settings.shield.group.{id}"), format!("settings.shield.group.{id}.hint")] {
                assert!(page.contains(&format!(r#"data-i18n="{key}""#)), "the page does not show `{key}`");
                for lang in ["en", "vi"] {
                    assert_ne!(skanpro_core::i18n::I18n::new(lang).t(&key), key, "no words for `{key}` in {lang}");
                }
            }
        }
    }

    #[test]
    fn every_response_forbids_framing() {
        for path in ["/newtab", "/settings", "/nope"] {
            let csp = get(path).headers()["Content-Security-Policy"].to_str().unwrap().to_string();
            assert!(csp.contains("frame-ancestors 'none'"), "{path}");
        }
    }
}
