//! The filter lists Shield uses, in the groups the settings page offers.
//!
//! The lists are other people's work under their own licences (GPLv3 and
//! CC BY-SA for most). They are fetched and stored as data and never become
//! part of the program (DECISIONS.md, D-006).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Adblock Plus / uBlock Origin syntax.
    Adblock,
    /// One `0.0.0.0 host` or `127.0.0.1 host` per line.
    Hosts,
}

#[derive(Debug)]
pub struct List {
    /// Also the name of its file.
    pub id: &'static str,
    pub group: &'static str,
    /// Where to fetch it, in the order to try.
    pub urls: &'static [&'static str],
    /// uBlock Origin's own lists may use the scriptlets that rewrite what a
    /// page receives (the YouTube rules need them); other lists may not.
    pub trusted: bool,
    /// Hours between checks for a newer copy.
    pub refresh_hours: u32,
    pub format: Format,
}

#[derive(Debug)]
pub struct Group {
    pub id: &'static str,
    /// Used unless the settings say otherwise.
    pub default_on: bool,
}

pub const GROUPS: [Group; 7] = [
    Group { id: "ads", default_on: true },
    Group { id: "privacy", default_on: true },
    Group { id: "malware", default_on: true },
    Group { id: "vietnamese", default_on: true },
    // No list of its own: a part of one (`PARTS`).
    Group { id: "youtube-cookies", default_on: true },
    Group { id: "cookies", default_on: false },
    Group { id: "annoyances", default_on: false },
];

/// uBlock Origin publishes its lists (and the copies of others' lists it
/// has checked) on several hosts.
macro_rules! ubo {
    ($path:literal) => {
        &[
            concat!("https://ublockorigin.github.io/uAssetsCDN/", $path),
            concat!("https://ublockorigin.pages.dev/", $path),
            concat!("https://cdn.jsdelivr.net/gh/uBlockOrigin/uAssetsCDN@main/", $path),
            concat!("https://raw.githubusercontent.com/uBlockOrigin/uAssetsCDN/main/", $path),
        ]
    };
}

pub const LISTS: [List; 13] = [
    List { id: "ublock-filters", group: "ads", urls: ubo!("filters/filters.min.txt"), trusted: true, refresh_hours: 24, format: Format::Adblock },
    List { id: "ublock-unbreak", group: "ads", urls: ubo!("filters/unbreak.min.txt"), trusted: true, refresh_hours: 24, format: Format::Adblock },
    // Where uBlock Origin answers a site's change within hours: YouTube
    // above all.
    List { id: "ublock-quick-fixes", group: "ads", urls: ubo!("filters/quick-fixes.min.txt"), trusted: true, refresh_hours: 6, format: Format::Adblock },
    List { id: "easylist", group: "ads", urls: ubo!("thirdparties/easylist.txt"), trusted: false, refresh_hours: 24, format: Format::Adblock },
    List {
        id: "peter-lowe",
        group: "ads",
        urls: &[
            "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=hosts&showintro=1&mimetype=plaintext",
            "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/thirdparties/pgl.yoyo.org/as/serverlist",
        ],
        trusted: false,
        refresh_hours: 96,
        format: Format::Hosts,
    },
    List { id: "ublock-privacy", group: "privacy", urls: ubo!("filters/privacy.min.txt"), trusted: true, refresh_hours: 24, format: Format::Adblock },
    List { id: "easyprivacy", group: "privacy", urls: ubo!("thirdparties/easyprivacy.txt"), trusted: false, refresh_hours: 24, format: Format::Adblock },
    List { id: "ublock-badware", group: "malware", urls: ubo!("filters/badware.min.txt"), trusted: true, refresh_hours: 24, format: Format::Adblock },
    List {
        id: "abpvn",
        group: "vietnamese",
        urls: &["https://raw.githubusercontent.com/abpvn/abpvn/master/filter/abpvn_ublock.txt"],
        trusted: false,
        refresh_hours: 24,
        format: Format::Adblock,
    },
    List { id: "easylist-cookies", group: "cookies", urls: ubo!("thirdparties/easylist-cookies.txt"), trusted: false, refresh_hours: 48, format: Format::Adblock },
    List { id: "ublock-cookies", group: "cookies", urls: ubo!("filters/annoyances-cookies.txt"), trusted: true, refresh_hours: 48, format: Format::Adblock },
    List { id: "ublock-annoyances", group: "annoyances", urls: ubo!("filters/annoyances.min.txt"), trusted: true, refresh_hours: 48, format: Format::Adblock },
    List { id: "easylist-annoyances", group: "annoyances", urls: ubo!("thirdparties/easylist-annoyances.txt"), trusted: false, refresh_hours: 48, format: Format::Adblock },
];

/// Is a group in use, given the switches the settings hold?
pub fn group_on(group: &str, switches: &std::collections::BTreeMap<String, bool>) -> bool {
    match switches.get(group) {
        Some(on) => *on,
        None => GROUPS.iter().any(|g| g.id == group && g.default_on),
    }
}

/// The lists in use, whole or in part, given the switches the settings
/// hold: the ones to keep fresh.
pub fn enabled(switches: &std::collections::BTreeMap<String, bool>) -> Vec<&'static List> {
    let mut lists: Vec<&'static List> = Vec::new();
    for one in in_use(switches) {
        if !lists.iter().any(|list| list.id == one.list.id) {
            lists.push(one.list);
        }
    }
    lists
}

/// Some of a list's rules with a switch of their own: the rules of `list`
/// that are for `sites` alone are in use when `group` is on, even while the
/// list's own group is off.
#[derive(Debug)]
pub struct Part {
    pub group: &'static str,
    pub list: &'static str,
    pub sites: &'static [&'static str],
}

pub const PARTS: [Part; 1] = [
    // YouTube asks people in Europe about cookies before it plays anything.
    // The owner's choice (DECISIONS.md, D-057): the browser says yes for
    // them, with the rules uBlock Origin keeps for that question.
    Part { group: "youtube-cookies", list: "ublock-cookies", sites: &["youtube.com"] },
];

/// A list in use, and how much of it.
#[derive(Clone, Copy, Debug)]
pub struct Use {
    pub list: &'static List,
    /// When set: of the list's rules, only those for these sites alone.
    pub only: Option<&'static [&'static str]>,
}

/// The lists in use and how much of each, given the switches the settings
/// hold.
pub fn in_use(switches: &std::collections::BTreeMap<String, bool>) -> Vec<Use> {
    let mut uses = Vec::new();
    for list in &LISTS {
        if group_on(list.group, switches) {
            uses.push(Use { list, only: None });
            continue;
        }
        let parts = PARTS.iter().filter(|part| part.list == list.id && group_on(part.group, switches));
        uses.extend(parts.map(|part| Use { list, only: Some(part.sites) }));
    }
    uses
}

pub fn find(id: &str) -> Option<&'static List> {
    LISTS.iter().find(|list| list.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, HashSet};

    #[test]
    fn every_list_belongs_to_a_group_and_has_a_secure_address() {
        let mut ids = HashSet::new();
        for list in &LISTS {
            assert!(ids.insert(list.id), "{} twice", list.id);
            assert!(GROUPS.iter().any(|g| g.id == list.group), "{}: group {}", list.id, list.group);
            assert!(!list.urls.is_empty());
            assert!(list.urls.iter().all(|u| u.starts_with("https://")), "{}", list.id);
            // Ids become file names.
            assert!(list.id.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'), "{}", list.id);
        }
    }

    #[test]
    fn switches_override_the_defaults() {
        let mut switches = BTreeMap::new();
        let ids = |s: &BTreeMap<String, bool>| enabled(s).iter().map(|l| l.id).collect::<Vec<_>>();
        assert!(ids(&switches).contains(&"easylist"));
        assert!(ids(&switches).contains(&"abpvn"));
        assert!(!ids(&switches).contains(&"easylist-cookies"));
        switches.insert("cookies".to_string(), true);
        switches.insert("ads".to_string(), false);
        assert!(ids(&switches).contains(&"easylist-cookies"));
        assert!(!ids(&switches).contains(&"easylist"));
        // A switch for a group that no longer exists changes nothing.
        switches.insert("gone".to_string(), true);
        assert_eq!(ids(&switches).len(), 2 + 2 + 1 + 1);
    }

    #[test]
    fn a_part_of_a_list_has_a_switch_of_its_own() {
        let cookies = |s: &BTreeMap<String, bool>| in_use(s).iter().filter(|u| u.list.id == "ublock-cookies").map(|u| u.only).collect::<Vec<_>>();
        let youtube: &[&str] = &["youtube.com"];
        let mut switches = BTreeMap::new();
        // As the browser ships: of the list against cookie notices, what
        // answers YouTube's question, and nothing else.
        assert_eq!(cookies(&switches), [Some(youtube)]);
        assert!(!enabled(&switches).iter().any(|l| l.id == "easylist-cookies"));
        assert!(enabled(&switches).iter().any(|l| l.id == "ublock-cookies"), "a list used in part is kept fresh too");
        // The whole list takes the place of its part.
        switches.insert("cookies".to_string(), true);
        assert_eq!(cookies(&switches), [None]);
        // With its own switch off the part is not used, whatever else is.
        switches.insert("cookies".to_string(), false);
        switches.insert("youtube-cookies".to_string(), false);
        assert_eq!(cookies(&switches), []);
        switches.insert("cookies".to_string(), true);
        assert_eq!(cookies(&switches), [None]);
        // Every part names a list and a group that exist, and a group of
        // its own.
        for part in &PARTS {
            assert!(find(part.list).is_some(), "{}", part.list);
            assert!(GROUPS.iter().any(|g| g.id == part.group), "{}", part.group);
            assert_ne!(find(part.list).unwrap().group, part.group);
            assert!(!part.sites.is_empty());
        }
    }
}
