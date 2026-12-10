//! Where extensions come from (D-079): the Chrome Web Store and Microsoft
//! Edge Add-ons, and a store on this machine for the tests. SKANPro reads
//! an extension's page address, fetches the package from the address the
//! store's own browser uses, and asks the store's update service about
//! newer versions the way Chrome and Edge do.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Store {
    Chrome,
    Edge,
    /// The tests' store (`--extension-store`, on 127.0.0.1 only).
    Local,
    /// None: the person's own, from a folder or a file on the computer
    /// (D-180). No store page, no package to fetch, no updates.
    Own,
}

/// Where the store's pages and files are.
#[derive(Clone, Debug, Default)]
pub struct Stores {
    /// The tests' store, `http://127.0.0.1:PORT/store/`.
    pub local: Option<String>,
}

impl Stores {
    /// Takes a tests' store only on this machine.
    pub fn with_local(address: Option<&str>) -> Self {
        let local = address.filter(|a| crate::update::is_loopback(a)).map(|a| if a.ends_with('/') { a.to_string() } else { format!("{a}/") });
        Self { local }
    }

    /// The store and the extension whose page `url` is.
    pub fn listing(&self, url: &str) -> Option<(Store, String)> {
        let parsed = url::Url::parse(url).ok()?;
        let segments: Vec<&str> = parsed.path_segments()?.filter(|s| !s.is_empty()).collect();
        // The id is the last part of `detail/<name>/<id>` (or `detail/<id>`).
        let after_detail = |from: usize| -> Option<String> {
            let rest = segments.get(from..)?;
            let at = rest.iter().position(|s| *s == "detail")?;
            let tail = &rest[at + 1..];
            let id = match tail {
                [id] | [_, id] | [_, id, _] => *id,
                _ => return None,
            };
            crate::ext::crx::is_id(id).then(|| id.to_string())
        };
        if let Some(base) = &self.local {
            if let Some(rest) = url.strip_prefix(base.as_str()) {
                let parts: Vec<&str> = rest.split(['?', '#']).next()?.split('/').filter(|s| !s.is_empty()).collect();
                return match parts.as_slice() {
                    ["detail", _, id] | ["detail", id] if crate::ext::crx::is_id(id) => Some((Store::Local, id.to_string())),
                    _ => None,
                };
            }
        }
        if parsed.scheme() != "https" {
            return None;
        }
        match parsed.host_str()? {
            "chromewebstore.google.com" => after_detail(0).map(|id| (Store::Chrome, id)),
            "chrome.google.com" if segments.first() == Some(&"webstore") => after_detail(1).map(|id| (Store::Chrome, id)),
            "microsoftedge.microsoft.com" if segments.first() == Some(&"addons") => after_detail(1).map(|id| (Store::Edge, id)),
            _ => None,
        }
    }

    /// The extension's page in its store.
    pub fn page(&self, store: Store, id: &str) -> Option<String> {
        Some(match store {
            Store::Chrome => format!("https://chromewebstore.google.com/detail/{id}"),
            Store::Edge => format!("https://microsoftedge.microsoft.com/addons/detail/{id}"),
            Store::Local => format!("{}detail/test/{id}", self.local.as_deref()?),
            Store::Own => return None,
        })
    }

    /// Where the package is fetched from. `engine`: the engine's version,
    /// which the store uses to pick a version of the extension that runs
    /// on it.
    pub fn package(&self, store: Store, id: &str, engine: &str) -> Option<String> {
        Some(match store {
            Store::Chrome => format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion={engine}&acceptformat=crx3&x=id%3D{id}%26uc"),
            Store::Edge => format!("https://edge.microsoft.com/extensionwebstorebase/v1/crx?response=redirect&x=id%3D{id}%26installsource%3Dondemand%26uc"),
            Store::Local => format!("{}crx/{id}.crx", self.local.as_deref()?),
            Store::Own => return None,
        })
    }

    /// Where the store is asked whether there is a version newer than
    /// `version`.
    pub fn update_check(&self, store: Store, id: &str, version: &str, engine: &str) -> Option<String> {
        Some(match store {
            Store::Chrome => format!("https://clients2.google.com/service/update2/crx?response=updatecheck&prodversion={engine}&acceptformat=crx3&x=id%3D{id}%26v%3D{version}%26uc"),
            Store::Edge => format!("https://edge.microsoft.com/extensionwebstorebase/v1/crx?response=updatecheck&x=id%3D{id}%26v%3D{version}%26uc"),
            Store::Local => format!("{}update/{id}.xml", self.local.as_deref()?),
            Store::Own => return None,
        })
    }

    /// May a package be fetched from `url` (an update service's answer)?
    pub fn may_fetch(&self, store: Store, url: &str) -> bool {
        match store {
            Store::Local => self.local.as_deref().is_some_and(|base| url.starts_with(base)),
            Store::Own => false,
            _ => url::Url::parse(url).is_ok_and(|u| u.scheme() == "https"),
        }
    }
}

/// What an update service said about one extension: the newer version and
/// where its package is, or None when there is none.
pub fn read_update(xml: &str, id: &str) -> Result<Option<(String, String)>, String> {
    // The answer is small and of one known shape (Omaha's "gupdate"): the
    // `app` element of this id and its `updatecheck`.
    let app = elements(xml, "app").into_iter().find(|attrs| attr(attrs, "appid").as_deref() == Some(id)).ok_or("the store's answer does not mention the extension")?;
    // Where that element is in the answer: its update check comes after it.
    let start = app.as_ptr() as usize - xml.as_ptr() as usize;
    let check = elements(&xml[start..], "updatecheck").into_iter().next().ok_or("the store's answer has no update check")?;
    match attr(check, "status").as_deref() {
        Some("ok") => {}
        Some("noupdate") => return Ok(None),
        Some(other) => return Err(format!("the store says {other}")),
        None => return Err("the store's answer has no status".into()),
    }
    let version = attr(check, "version").ok_or("the store's answer has no version")?;
    let codebase = attr(check, "codebase").ok_or("the store's answer has no address")?;
    Ok(Some((version, codebase)))
}

/// The attributes text of every `<name ...>` element.
fn elements<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    let open = format!("<{name}");
    xml.match_indices(open.as_str())
        .filter_map(|(at, _)| {
            let rest = &xml[at + open.len()..];
            let boundary = rest.chars().next()?;
            if !(boundary.is_whitespace() || boundary == '/' || boundary == '>') {
                return None;
            }
            let end = rest.find('>')?;
            Some(&rest[..end])
        })
        .collect()
}

/// An attribute's value, with XML's five entities read.
fn attr(attrs: &str, name: &str) -> Option<String> {
    let mut rest = attrs;
    loop {
        let at = rest.find(name)?;
        let before_ok = at == 0 || rest[..at].ends_with(char::is_whitespace);
        let after = rest[at + name.len()..].trim_start();
        if before_ok {
            if let Some(value) = after.strip_prefix('=') {
                let value = value.trim_start();
                let quote = value.chars().next().filter(|q| *q == '"' || *q == '\'')?;
                let end = value[1..].find(quote)?;
                let raw = &value[1..1 + end];
                return Some(raw.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&"));
            }
        }
        rest = &rest[at + name.len()..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "eimadpbcbfnmbkopoojfekhnkhdbieeh";

    #[test]
    fn extension_pages_of_the_stores_are_known() {
        let s = Stores::default();
        for url in [
            format!("https://chromewebstore.google.com/detail/dark-reader/{ID}"),
            format!("https://chromewebstore.google.com/detail/dark-reader/{ID}?hl=vi"),
            format!("https://chromewebstore.google.com/detail/dark-reader/{ID}/reviews"),
            format!("https://chromewebstore.google.com/detail/{ID}"),
            format!("https://chrome.google.com/webstore/detail/dark-reader/{ID}"),
        ] {
            assert_eq!(s.listing(&url), Some((Store::Chrome, ID.to_string())), "{url}");
        }
        assert_eq!(s.listing(&format!("https://microsoftedge.microsoft.com/addons/detail/dark-reader/{ID}")), Some((Store::Edge, ID.to_string())));
        for url in [
            "https://chromewebstore.google.com/".to_string(),
            "https://chromewebstore.google.com/category/extensions".to_string(),
            format!("http://chromewebstore.google.com/detail/x/{ID}"),
            format!("https://chromewebstore.google.com.evil.example/detail/x/{ID}"),
            format!("https://evil.example/chromewebstore.google.com/detail/x/{ID}"),
            "https://chromewebstore.google.com/detail/x/notanid".to_string(),
            format!("https://microsoftedge.microsoft.com/detail/x/{ID}"),
            format!("http://127.0.0.1:8017/store/detail/x/{ID}"),
        ] {
            assert_eq!(s.listing(&url), None, "{url}");
        }
    }

    #[test]
    fn the_tests_store_is_taken_on_this_machine_only() {
        let local = Stores::with_local(Some("http://127.0.0.1:8017/store"));
        assert_eq!(local.listing(&format!("http://127.0.0.1:8017/store/detail/test/{ID}")), Some((Store::Local, ID.to_string())));
        assert_eq!(local.package(Store::Local, ID, "1").unwrap(), format!("http://127.0.0.1:8017/store/crx/{ID}.crx"));
        assert!(local.may_fetch(Store::Local, &format!("http://127.0.0.1:8017/store/crx/{ID}-1.1.crx")));
        assert!(!local.may_fetch(Store::Local, "http://127.0.0.1:9999/evil.crx"));
        assert!(Stores::with_local(Some("http://example.com/store/")).local.is_none());
        assert!(Stores::default().package(Store::Local, ID, "1").is_none());
    }

    #[test]
    fn addresses_are_the_ones_the_stores_browsers_use() {
        let s = Stores::default();
        assert_eq!(
            s.package(Store::Chrome, ID, "143.0.3650.75").unwrap(),
            format!("https://clients2.google.com/service/update2/crx?response=redirect&prodversion=143.0.3650.75&acceptformat=crx3&x=id%3D{ID}%26uc")
        );
        assert!(s.update_check(Store::Edge, ID, "4.9.1", "143").unwrap().contains("%26v%3D4.9.1%26uc"));
        assert!(s.may_fetch(Store::Chrome, "https://clients2.googleusercontent.com/crx/blobs/x.crx"));
        assert!(!s.may_fetch(Store::Chrome, "http://clients2.googleusercontent.com/crx/blobs/x.crx"));
    }

    #[test]
    fn update_answers_are_read() {
        let ok = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><gupdate xmlns="http://www.google.com/update2/response" protocol="2.0" server="prod"><daystart elapsed_days="7000"/><app appid="other" status="ok"><updatecheck status="ok" version="9" codebase="https://x/other.crx"/></app><app appid="{ID}" cohort="1::" status="ok"><updatecheck codebase="https://clients2.googleusercontent.com/crx/blobs/A?x=1&amp;y=2" fp="1.x" size="5" status="ok" version="4.9.110"/></app></gupdate>"#
        );
        assert_eq!(
            read_update(&ok, ID).unwrap(),
            Some(("4.9.110".to_string(), "https://clients2.googleusercontent.com/crx/blobs/A?x=1&y=2".to_string()))
        );
        let none = format!(r#"<gupdate><app appid='{ID}' status='ok'><updatecheck status='noupdate'/></app></gupdate>"#);
        assert_eq!(read_update(&none, ID).unwrap(), None);
        let gone = format!(r#"<gupdate><app appid="{ID}" status="error-unknownApplication"><updatecheck status="error-unknownApplication"/></app></gupdate>"#);
        assert!(read_update(&gone, ID).is_err());
        assert!(read_update("<html>not xml</html>", ID).is_err());
        assert!(read_update("", ID).is_err());
    }
}
