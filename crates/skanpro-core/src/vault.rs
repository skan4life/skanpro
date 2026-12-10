//! Saved passwords (D-110): what SKANPro keeps to sign the person in to
//! sites, which saved sign-ins a page may be offered, what to ask after a
//! sign-in, how passwords from other browsers and from files come in and
//! go out (D-111), and how the whole is sealed before it touches the disk.
//!
//! The key that seals it is the platform's to keep (Windows' DPAPI, the
//! macOS keychain): this module only ever sees it as 32 bytes.

use crate::csv;
use serde::{Deserialize, Serialize};

/// One saved sign-in.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub id: u64,
    /// Where it is used: `https://accounts.google.com` (scheme, host and a
    /// port other than the scheme's own).
    pub origin: String,
    pub username: String,
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// Unix seconds.
    #[serde(default)]
    pub created: u64,
    /// When it was last filled into a page (0: never).
    #[serde(default)]
    pub used: u64,
    /// When its password last changed.
    #[serde(default)]
    pub changed: u64,
    /// How often it was filled in.
    #[serde(default)]
    pub uses: u32,
}

/// A sign-in as it comes from elsewhere (a file, another browser), before
/// it has a place in the vault.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Incoming {
    /// An address of the site, any form (`https://a.example/login?x`).
    pub url: String,
    pub username: String,
    pub password: String,
    pub note: String,
    /// Unix seconds, 0 when the source does not say.
    pub created: u64,
    pub used: u64,
    pub changed: u64,
}

/// What to ask after the person signed in on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Nothing: already saved as it is, never for this site, or nothing to save.
    Nothing,
    Save,
    /// The saved sign-in with this id has another password now.
    Update(u64),
}

/// What an import did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Merged {
    /// New sign-ins.
    pub added: usize,
    /// Already saved, the same password.
    pub same: usize,
    /// Saved here with another password: the newer of the two was kept.
    pub updated: usize,
    /// Saved here with another password, which is newer or of unknown
    /// age: what is here was kept.
    pub kept: usize,
    /// Not sign-ins for a web site (an app's, no address, no password).
    pub skipped: usize,
}

#[derive(Serialize, Deserialize, Default, Debug, PartialEq)]
pub struct Vault {
    #[serde(default)]
    logins: Vec<Login>,
    /// Sites where SKANPro never offers to save, by origin.
    #[serde(default)]
    never: Vec<String>,
    #[serde(default)]
    next: u64,
    /// What came from the browser SKANPro follows (D-113).
    #[serde(default, skip_serializing_if = "Followed::is_empty")]
    followed: Followed,
    #[serde(skip)]
    dirty: bool,
}

/// The sign-ins brought in by following another browser (D-113): which
/// browser, what each was when it came, and what the person took out here,
/// so that a removal there is followed here and a removal here is not
/// undone by the next look there.
#[derive(Serialize, Deserialize, Default, Debug, PartialEq, Clone)]
struct Followed {
    /// The profile followed (`edge/Default`).
    source: String,
    /// Id -> the sign-in's `changed` when it came. One changed here since is
    /// the person's own from then on.
    brought: std::collections::BTreeMap<u64, u64>,
    /// Taken out here: origin, name, and its `changed` then. Not brought
    /// again unless its password changes there.
    dropped: Vec<(String, String, u64)>,
    /// Gone from the other browser at the last look. Taken out here when
    /// still gone at the next one (a file caught half written is not a
    /// removal).
    #[serde(skip)]
    missing: std::collections::BTreeSet<u64>,
}

impl Followed {
    fn is_empty(&self) -> bool {
        self.source.is_empty() && self.brought.is_empty() && self.dropped.is_empty()
    }
}

/// What a look at the followed browser did (D-113).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Follow {
    #[serde(flatten)]
    pub merged: Merged,
    /// Gone there, so taken out here.
    pub removed: usize,
    /// Gone there at this look only: a second look settles them.
    pub waiting: usize,
}

/// Sign-ins taken out here that are remembered as such, at most.
const MAX_DROPPED: usize = 2000;

/// Saved sign-ins at most: far more than anyone has, small enough that a
/// file cannot make the browser crawl.
pub const CAP: usize = 20_000;
/// Longest username, password or note kept, in characters.
const MAX_FIELD: usize = 4096;

/// The origin of a web address: `https://Mail.Example.com:443/x` ->
/// `https://mail.example.com`. Only http and https have one here.
pub fn origin_of(url: &str) -> Option<String> {
    let url = url::Url::parse(url.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return None;
    }
    Some(url.origin().ascii_serialization())
}

/// The host of an origin: `https://a.example:8443` -> `a.example`.
pub fn host_of(origin: &str) -> &str {
    let rest = origin.split_once("://").map_or(origin, |(_, r)| r);
    if let Some(v6) = rest.strip_prefix('[') {
        return v6.split(']').next().unwrap_or(v6);
    }
    rest.rsplit_once(':').filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit())).map_or(rest, |(host, _)| host)
}

/// The site an origin belongs to, as a person names it: the registrable
/// domain (`accounts.google.com` -> `google.com`, `a.b.co.uk` -> `b.co.uk`),
/// or the host itself where there is none (an address, `localhost`).
pub fn site_of(origin: &str) -> String {
    let host = host_of(origin);
    match registrable(host) {
        Some(site) => site.to_string(),
        None => host.to_string(),
    }
}

/// The registrable domain of a host name; None for an address (`10.0.0.1`,
/// `::1`) or a name with nothing to register (`localhost`).
fn registrable(host: &str) -> Option<&str> {
    if host.parse::<std::net::IpAddr>().is_ok() {
        return None;
    }
    psl::domain_str(host)
}

fn is_https(origin: &str) -> bool {
    origin.starts_with("https://")
}

/// How well a sign-in saved for `saved` fits a page at `page`; None when it
/// must not be offered there at all.
/// 0: the same origin; 1: the same host saved over http, on an https page;
/// 2: another host of the same site.
fn fit(saved: &str, page: &str) -> Option<u8> {
    if saved == page {
        return Some(0);
    }
    // A password saved on a secure page never goes to an insecure one.
    if is_https(saved) && !is_https(page) {
        return None;
    }
    // The same site before it went to https.
    if saved.strip_prefix("http://").is_some_and(|rest| page.strip_prefix("https://") == Some(rest)) {
        return Some(1);
    }
    // An address or a name with nothing to register only fits itself.
    let site = registrable(host_of(page))?;
    (registrable(host_of(saved)) == Some(site)).then_some(2)
}

fn clip(text: &str) -> String {
    text.chars().take(MAX_FIELD).collect()
}

impl Vault {
    pub fn logins(&self) -> &[Login] {
        &self.logins
    }

    pub fn len(&self) -> usize {
        self.logins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.logins.is_empty()
    }

    pub fn get(&self, id: u64) -> Option<&Login> {
        self.logins.iter().find(|l| l.id == id)
    }

    /// Changed since `take_dirty` last said so.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// The sign-ins a page at `page` (an origin) may be offered, the
    /// closest first, then the most used, then the latest.
    pub fn for_page(&self, page: &str) -> Vec<&Login> {
        let mut found: Vec<(u8, &Login)> = self.logins.iter().filter_map(|l| fit(&l.origin, page).map(|f| (f, l))).collect();
        found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.uses.cmp(&a.1.uses)).then(b.1.used.max(b.1.changed).cmp(&a.1.used.max(a.1.changed))));
        found.into_iter().map(|(_, l)| l).collect()
    }

    /// Whether the page may be offered anything at all (cheap: no list).
    pub fn has_for(&self, page: &str) -> bool {
        self.logins.iter().any(|l| fit(&l.origin, page).is_some())
    }

    /// The person signed in on a page at `origin` with these: what to ask.
    pub fn offer(&self, origin: &str, username: &str, password: &str) -> Offer {
        if password.is_empty() || self.never.iter().any(|o| o == origin) || self.logins.len() >= CAP {
            return Offer::Nothing;
        }
        let same_user = self.logins.iter().find(|l| l.origin == origin && l.username == username);
        match same_user {
            Some(l) if l.password == password => Offer::Nothing,
            Some(l) => Offer::Update(l.id),
            // The same password under a name the page did not show (a
            // sign-in in two steps whose name was not seen): already saved.
            None if username.is_empty() && self.logins.iter().any(|l| l.origin == origin && l.password == password) => Offer::Nothing,
            None => Offer::Save,
        }
    }

    fn next_id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// Save a sign-in for `origin`: a new one, or the new password of the
    /// one with that username. Returns its id.
    pub fn save(&mut self, origin: &str, username: &str, password: &str, now: u64) -> u64 {
        let (username, password) = (clip(username), clip(password));
        self.dirty = true;
        if let Some(l) = self.logins.iter_mut().find(|l| l.origin == origin && l.username == username) {
            if l.password != password {
                l.password = password;
                l.changed = now;
            }
            return l.id;
        }
        let id = self.next_id();
        self.logins.push(Login { id, origin: origin.to_string(), username, password, note: String::new(), created: now, used: 0, changed: now, uses: 0 });
        id
    }

    /// Change a saved sign-in from the passwords page. False when there is
    /// no such sign-in, or another one of that site already has the name.
    pub fn edit(&mut self, id: u64, username: &str, password: &str, note: &str, now: u64) -> bool {
        let Some(origin) = self.get(id).map(|l| l.origin.clone()) else { return false };
        if password.is_empty() || self.logins.iter().any(|l| l.id != id && l.origin == origin && l.username == username) {
            return false;
        }
        let l = self.logins.iter_mut().find(|l| l.id == id).expect("found above");
        if l.password != password {
            l.changed = now;
        }
        l.username = clip(username);
        l.password = clip(password);
        l.note = clip(note);
        self.dirty = true;
        true
    }

    /// Add a sign-in typed in on the passwords page. None when the address
    /// is not a web site's, the password is empty or it is there already.
    pub fn add(&mut self, url: &str, username: &str, password: &str, note: &str, now: u64) -> Option<u64> {
        let url = url.trim();
        let origin = if url.contains("://") { origin_of(url) } else { origin_of(&format!("https://{url}")) }?;
        if password.is_empty() || self.logins.len() >= CAP || self.logins.iter().any(|l| l.origin == origin && l.username == username) {
            return None;
        }
        let id = self.save(&origin, username, password, now);
        if let Some(l) = self.logins.iter_mut().find(|l| l.id == id) {
            l.note = clip(note);
        }
        Some(id)
    }

    pub fn remove(&mut self, id: u64) -> bool {
        if let (Some(l), Some(_)) = (self.get(id).cloned(), self.followed.brought.remove(&id)) {
            // Brought from the browser followed: not brought again (D-113).
            self.followed.dropped.retain(|d| !(d.0 == l.origin && d.1 == l.username));
            self.followed.dropped.push((l.origin, l.username, l.changed));
            if self.followed.dropped.len() > MAX_DROPPED {
                self.followed.dropped.remove(0);
            }
        }
        let before = self.logins.len();
        self.logins.retain(|l| l.id != id);
        let gone = self.logins.len() != before;
        self.dirty |= gone;
        gone
    }

    /// A sign-in was filled into a page.
    pub fn used(&mut self, id: u64, now: u64) {
        if let Some(l) = self.logins.iter_mut().find(|l| l.id == id) {
            l.used = now;
            l.uses = l.uses.saturating_add(1);
            self.dirty = true;
        }
    }

    /// Never offer to save on this site again (or offer again).
    pub fn set_never(&mut self, origin: &str, never: bool) {
        let had = self.never.iter().any(|o| o == origin);
        if had != never {
            if never {
                self.never.push(origin.to_string());
            } else {
                self.never.retain(|o| o != origin);
            }
            self.dirty = true;
        }
    }

    pub fn never(&self) -> &[String] {
        &self.never
    }

    /// Take in sign-ins from elsewhere. Sign-ins that are already here are
    /// not doubled; where both have a password for the same name, the newer
    /// one stays (what is here, when the other's age is not known).
    pub fn merge(&mut self, incoming: Vec<Incoming>, now: u64) -> Merged {
        let mut report = Merged::default();
        for item in incoming {
            self.take_in(item, now, &mut report);
        }
        report
    }

    /// One sign-in from elsewhere, as `merge` takes it. Returns the id it
    /// has here and whether it is new, unless it was skipped.
    fn take_in(&mut self, item: Incoming, now: u64, report: &mut Merged) -> Option<(u64, bool)> {
        let Some(origin) = origin_of(&item.url) else {
            report.skipped += 1;
            return None;
        };
        if item.password.is_empty() || item.password.chars().count() > MAX_FIELD {
            report.skipped += 1;
            return None;
        }
        let username = clip(&item.username);
        let changed = item.changed.max(item.created);
        let full = self.logins.len() >= CAP;
        match self.logins.iter_mut().find(|l| l.origin == origin && l.username == username) {
            Some(l) if l.password == item.password => {
                if l.note.is_empty() && !item.note.is_empty() {
                    l.note = clip(&item.note);
                    self.dirty = true;
                }
                report.same += 1;
                Some((l.id, false))
            }
            Some(l) if changed > l.changed.max(l.created) => {
                l.password = item.password;
                l.changed = changed;
                self.dirty = true;
                report.updated += 1;
                Some((l.id, false))
            }
            Some(l) => {
                report.kept += 1;
                Some((l.id, false))
            }
            None if full => {
                report.skipped += 1;
                None
            }
            None => {
                let id = self.next_id();
                let created = if item.created > 0 { item.created } else { now };
                self.logins.push(Login {
                    id,
                    origin,
                    username,
                    password: item.password,
                    note: clip(&item.note),
                    created,
                    used: item.used,
                    changed: if changed > 0 { changed } else { now },
                    uses: 0,
                });
                self.dirty = true;
                report.added += 1;
                Some((id, true))
            }
        }
    }

    /// A look at the browser SKANPro follows (D-113): what is there now
    /// (`whole`: all of it was read). New sign-ins come in and are marked
    /// as brought; a brought one whose password changed there changes here;
    /// a brought one gone there at two looks in a row goes here, unless the
    /// person changed it here since. Nothing the person saved here, or took
    /// out here, is touched.
    pub fn follow(&mut self, source: &str, incoming: Vec<Incoming>, whole: bool, now: u64) -> Follow {
        if self.followed.source != source {
            self.followed = Followed { source: source.to_string(), ..Followed::default() };
            self.dirty = true;
        }
        let mut report = Follow::default();
        let mut seen = std::collections::BTreeSet::new();
        for item in incoming {
            let changed = item.changed.max(item.created);
            if let Some(origin) = origin_of(&item.url) {
                let user = clip(&item.username);
                let dropped = self.followed.dropped.iter().position(|d| d.0 == origin && d.1 == user);
                match dropped {
                    // Taken out here, and not changed there since.
                    Some(at) if changed <= self.followed.dropped[at].2 => continue,
                    Some(at) => {
                        self.followed.dropped.remove(at);
                    }
                    None => {}
                }
            }
            // Brought before and not changed here since: what is there now
            // is the newer, whatever dates the other browser kept.
            let untouched = origin_of(&item.url).and_then(|origin| {
                let user = clip(&item.username);
                self.logins.iter().position(|l| l.origin == origin && l.username == user && self.followed.brought.get(&l.id) == Some(&l.changed))
            });
            if let Some(at) = untouched {
                if self.logins[at].password != item.password && !item.password.is_empty() && item.password.chars().count() <= MAX_FIELD {
                    let l = &mut self.logins[at];
                    l.password = item.password;
                    l.changed = if changed > l.changed { changed } else { now };
                    let (id, here) = (l.id, l.changed);
                    self.followed.brought.insert(id, here);
                    self.dirty = true;
                    report.merged.updated += 1;
                    seen.insert(id);
                    continue;
                }
            }
            let Some((id, new)) = self.take_in(item, now, &mut report.merged) else { continue };
            let here = self.get(id).map_or(0, |l| l.changed);
            let follows = match self.followed.brought.get(&id) {
                _ if new => true,
                // As it came, or just changed by what came now.
                Some(&then) => here == then || here == changed,
                // The person's own, already here before.
                None => false,
            };
            if follows {
                if self.followed.brought.insert(id, here) != Some(here) {
                    self.dirty = true;
                }
                seen.insert(id);
            }
        }
        let followed = &mut self.followed;
        let mut gone = Vec::new();
        for (&id, &changed) in &followed.brought {
            if seen.contains(&id) {
                continue;
            }
            match self.logins.iter().find(|l| l.id == id) {
                // Changed here since it came, or no longer here: not followed.
                Some(l) if l.changed != changed => gone.push((id, false)),
                None => gone.push((id, false)),
                Some(_) if !whole => {}
                Some(_) if followed.missing.contains(&id) => gone.push((id, true)),
                Some(_) => {
                    followed.missing.insert(id);
                }
            }
        }
        followed.missing.retain(|id| !seen.contains(id));
        for (id, remove) in gone {
            followed.brought.remove(&id);
            followed.missing.remove(&id);
            self.dirty = true;
            if remove {
                self.logins.retain(|l| l.id != id);
                report.removed += 1;
            }
        }
        report.waiting = self.followed.missing.len();
        report
    }

    /// No browser is followed any more: what came from it stays, as the
    /// person's own.
    pub fn unfollow(&mut self) {
        if !self.followed.is_empty() {
            self.followed = Followed::default();
            self.dirty = true;
        }
    }

    /// Everything, as a file other password managers read: Chrome's
    /// columns, which Edge, Firefox, Bitwarden and 1Password take in.
    pub fn to_csv(&self) -> String {
        let mut out = csv::row(&["name", "url", "username", "password", "note"]);
        let mut sorted: Vec<&Login> = self.logins.iter().collect();
        sorted.sort_by(|a, b| a.origin.cmp(&b.origin).then(a.username.cmp(&b.username)));
        for l in sorted {
            let url = format!("{}/", l.origin);
            out.push_str(&csv::row(&[host_of(&l.origin), &url, &l.username, &l.password, &l.note]));
        }
        out
    }

    /// The vault as bytes, before sealing.
    pub fn to_bytes(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    /// The vault from its bytes, after opening. None when they are not one.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut vault: Self = serde_json::from_slice(bytes).ok()?;
        vault.next = vault.next.max(vault.logins.iter().map(|l| l.id).max().unwrap_or(0));
        Some(vault)
    }
}

/// What is wrong with a file that was to bring passwords in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CsvProblem {
    /// No row, or no column that says where, or none with a password.
    NotPasswords,
}

/// The sign-ins in a password file, whichever program wrote it: Chrome,
/// Edge, Google Password Manager and Opera (`name,url,username,password,
/// note`), Firefox (`url,username,password,httpRealm,formActionOrigin,
/// guid,timeCreated,...`), Safari and Apple's Passwords (`Title,URL,
/// Username,Password,Notes,OTPAuth`), Bitwarden (`login_uri,
/// login_username,login_password`), 1Password, LastPass, Dashlane,
/// Proton Pass... Columns are known by their names, in any order and case.
pub fn from_csv(text: &str) -> Result<Vec<Incoming>, CsvProblem> {
    let mut rows = csv::parse(text).into_iter();
    let head: Vec<String> = rows.next().ok_or(CsvProblem::NotPasswords)?.iter().map(|h| h.trim().to_ascii_lowercase()).collect();
    let column = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    let url = column(&["url", "login_uri", "login uri", "website", "web site", "login url", "uri", "address", "origin", "hostname", "web address", "domain"]).ok_or(CsvProblem::NotPasswords)?;
    let password = column(&["password", "login_password", "login password", "pass"]).ok_or(CsvProblem::NotPasswords)?;
    let username = column(&["username", "login_username", "login username", "user name", "user", "login", "email", "e-mail", "login name", "username or email"]);
    let note = column(&["note", "notes", "comment", "comments", "extra"]);
    // Firefox: milliseconds since 1970.
    let millis = |names: &[&str]| column(names);
    let (created, used, changed) = (millis(&["timecreated"]), millis(&["timelastused"]), millis(&["timepasswordchanged"]));
    // Bitwarden puts cards and notes in the same file: only its logins.
    let kind = column(&["type"]);
    fn cell(row: &[String], i: Option<usize>) -> &str {
        i.and_then(|i| row.get(i)).map_or("", |s| s.as_str())
    }
    let seconds = |row: &[String], i: Option<usize>| cell(row, i).trim().parse::<u64>().map(|ms| ms / 1000).unwrap_or(0);
    let mut found = Vec::new();
    for row in rows {
        if row.iter().all(|f| f.trim().is_empty()) {
            continue;
        }
        if kind.is_some() && !matches!(cell(&row, kind).trim().to_ascii_lowercase().as_str(), "" | "login" | "password") {
            continue;
        }
        let address = cell(&row, Some(url)).trim();
        // Some managers keep several addresses in one cell.
        let address = address.split([',', '\n']).next().unwrap_or("").trim();
        let address = if address.contains("://") || address.is_empty() { address.to_string() } else { format!("https://{address}") };
        found.push(Incoming {
            url: address,
            username: cell(&row, username).to_string(),
            password: cell(&row, Some(password)).to_string(),
            note: cell(&row, note).to_string(),
            created: seconds(&row, created),
            used: seconds(&row, used),
            changed: seconds(&row, changed),
        });
    }
    if found.iter().all(|i| i.password.is_empty()) {
        return Err(CsvProblem::NotPasswords);
    }
    Ok(found)
}

// ----- sealing -----

/// The first bytes of a sealed vault, with the format's number.
const MAGIC: &[u8; 5] = b"SKPV1";
const NONCE: usize = 12;

/// A fresh key: 32 random bytes from the system.
pub fn new_key() -> Option<[u8; 32]> {
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).ok()?;
    Some(key)
}

/// `plain` sealed with `key` (AES-256-GCM, a fresh nonce each time): no one
/// without the key reads it, and no change to it goes unnoticed.
pub fn seal(key: &[u8; 32], plain: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit};
    let mut nonce = [0u8; NONCE];
    getrandom::fill(&mut nonce).ok()?;
    let cipher = aes_gcm::Aes256Gcm::new(&(*key).into());
    let body = cipher.encrypt(&nonce.into(), plain).ok()?;
    let mut out = Vec::with_capacity(MAGIC.len() + NONCE + body.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&body);
    Some(out)
}

/// What `seal` sealed, if `key` is the key and nothing was changed.
pub fn open(key: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit};
    let rest = sealed.strip_prefix(MAGIC.as_slice())?;
    if rest.len() < NONCE + 16 {
        return None;
    }
    let (nonce, body) = rest.split_at(NONCE);
    let nonce: [u8; NONCE] = nonce.try_into().ok()?;
    let cipher = aes_gcm::Aes256Gcm::new(&(*key).into());
    cipher.decrypt(&nonce.into(), body).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn incoming(url: &str, user: &str, pass: &str) -> Incoming {
        Incoming { url: url.into(), username: user.into(), password: pass.into(), ..Default::default() }
    }

    #[test]
    fn origins_are_scheme_host_and_a_port_of_their_own() {
        assert_eq!(origin_of("https://Mail.Example.com:443/login?x=1#y").as_deref(), Some("https://mail.example.com"));
        assert_eq!(origin_of("http://a.example:8080/").as_deref(), Some("http://a.example:8080"));
        assert_eq!(origin_of("android://hash@com.example.app/"), None);
        assert_eq!(origin_of("skanpro://localhost/passwords"), None);
        assert_eq!(origin_of("not an address"), None);
        assert_eq!(host_of("https://a.example:8443"), "a.example");
        assert_eq!(host_of("http://[::1]:80"), "::1");
        assert_eq!(site_of("https://accounts.google.com"), "google.com");
        assert_eq!(site_of("https://a.b.co.uk"), "b.co.uk");
        assert_eq!(site_of("http://192.168.1.1"), "192.168.1.1");
    }

    #[test]
    fn a_page_is_offered_its_own_first_and_never_a_secure_password_over_http() {
        let mut v = Vault::default();
        let own = v.save("https://accounts.example.com", "ann", "1", 10);
        let other_host = v.save("https://www.example.com", "bob", "2", 10);
        let plain = v.save("http://accounts.example.com", "cy", "3", 10);
        v.save("https://example.org", "dan", "4", 10);
        let ids: Vec<u64> = v.for_page("https://accounts.example.com").iter().map(|l| l.id).collect();
        assert_eq!(ids, vec![own, plain, other_host]);
        let ids: Vec<u64> = v.for_page("http://accounts.example.com").iter().map(|l| l.id).collect();
        assert_eq!(ids, vec![plain], "https passwords stay off an http page");
        assert!(v.for_page("https://example.net").is_empty());
        assert!(!v.has_for("https://example.net"));
        // An address only fits itself.
        v.save("http://192.168.1.1", "admin", "5", 10);
        assert_eq!(v.for_page("http://192.168.1.2").len(), 0);
        assert_eq!(v.for_page("http://192.168.1.1").len(), 1);
        v.save("http://10.0.1.1", "root", "6", 10);
        assert_eq!(v.for_page("http://10.0.1.1").len(), 1, "two addresses ending alike are not one site");
        v.save("http://localhost:3000", "dev", "7", 10);
        assert_eq!(v.for_page("http://localhost:4000").len(), 0);
    }

    #[test]
    fn the_most_used_comes_first_among_equals() {
        let mut v = Vault::default();
        let a = v.save("https://a.example", "a", "1", 10);
        let b = v.save("https://a.example", "b", "2", 10);
        v.used(b, 20);
        let ids: Vec<u64> = v.for_page("https://a.example").iter().map(|l| l.id).collect();
        assert_eq!(ids, vec![b, a]);
    }

    #[test]
    fn after_a_sign_in_it_asks_only_what_is_new() {
        let mut v = Vault::default();
        let o = "https://a.example";
        assert_eq!(v.offer(o, "ann", "pw"), Offer::Save);
        let id = v.save(o, "ann", "pw", 1);
        assert_eq!(v.offer(o, "ann", "pw"), Offer::Nothing);
        assert_eq!(v.offer(o, "ann", "new"), Offer::Update(id));
        assert_eq!(v.offer(o, "", "pw"), Offer::Nothing, "the password step of a two-step sign-in");
        assert_eq!(v.offer(o, "bob", ""), Offer::Nothing);
        v.set_never("https://b.example", true);
        assert_eq!(v.offer("https://b.example", "x", "y"), Offer::Nothing);
        v.set_never("https://b.example", false);
        assert_eq!(v.offer("https://b.example", "x", "y"), Offer::Save);
        // Saving the same name again changes its password.
        assert_eq!(v.save(o, "ann", "new", 5), id);
        assert_eq!(v.get(id).unwrap().password, "new");
        assert_eq!(v.get(id).unwrap().changed, 5);
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn editing_keeps_one_sign_in_per_name_and_site() {
        let mut v = Vault::default();
        let a = v.save("https://a.example", "a", "1", 1);
        let b = v.save("https://a.example", "b", "2", 1);
        assert!(!v.edit(b, "a", "2", "", 2), "two sign-ins of one site under one name");
        assert!(!v.edit(b, "b", "", "", 2), "no empty password");
        assert!(v.edit(b, "b2", "3", "note", 2));
        assert_eq!(v.get(b).unwrap().username, "b2");
        assert_eq!(v.get(b).unwrap().changed, 2);
        assert!(v.remove(a));
        assert!(!v.remove(a));
        assert_eq!(v.add("example.net", "x", "y", "", 3).map(|id| v.get(id).unwrap().origin.clone()).as_deref(), Some("https://example.net"));
        assert_eq!(v.add("example.net", "x", "z", "", 3), None, "already there");
        assert_eq!(v.add("ftp://x", "x", "z", "", 3), None);
    }

    #[test]
    fn merging_doubles_nothing_and_keeps_the_newer_password() {
        let mut v = Vault::default();
        let id = v.save("https://a.example", "ann", "old", 100);
        let mut newer = incoming("https://a.example/login", "ann", "new");
        newer.changed = 200;
        let mut older = incoming("https://b.example", "bob", "x");
        older.changed = 50;
        let report = v.merge(
            vec![
                incoming("https://a.example/", "ann", "old"),
                newer,
                incoming("https://a.example", "ann", "unknown-age"),
                older.clone(),
                older,
                incoming("android://x@com.app/", "c", "d"),
                incoming("https://c.example", "c", ""),
            ],
            1000,
        );
        assert_eq!(report, Merged { added: 1, same: 2, updated: 1, kept: 1, skipped: 2 });
        assert_eq!(v.get(id).unwrap().password, "new");
        assert_eq!(v.len(), 2);
        let bob = v.logins().iter().find(|l| l.username == "bob").unwrap();
        assert_eq!((bob.created, bob.changed), (1000, 50));
    }

    #[test]
    fn files_of_every_kind_come_in() {
        let chrome = "name,url,username,password,note\nexample.com,https://example.com/,ann,pw1,hi\n,android://h@com.x/,z,z,\n";
        let got = from_csv(chrome).unwrap();
        assert_eq!(got[0], Incoming { url: "https://example.com/".into(), username: "ann".into(), password: "pw1".into(), note: "hi".into(), ..Default::default() });
        assert_eq!(got.len(), 2, "the app's row is skipped when merged, not here");

        let firefox = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\n\"https://a.example\",\"bob\",\"p\",,\"https://a.example\",\"{x}\",\"1700000000000\",\"1700000500000\",\"1700000100000\"\n";
        let got = from_csv(firefox).unwrap();
        assert_eq!((got[0].created, got[0].used, got[0].changed), (1_700_000_000, 1_700_000_500, 1_700_000_100));

        let safari = "Title,URL,Username,Password,Notes,OTPAuth\nA,https://b.example/,cy,p2,n,\n";
        assert_eq!(from_csv(safari).unwrap()[0].username, "cy");

        let bitwarden = "folder,favorite,type,name,notes,fields,reprompt,login_uri,login_username,login_password,login_totp\n,,login,B,,,,https://c.example,dan,p3,\n,,note,N,secret,,,,,,\n";
        let got = from_csv(bitwarden).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].url.as_str(), got[0].username.as_str()), ("https://c.example", "dan"));

        let bare = "Website,Login,Password\nd.example,eve,p4\n";
        assert_eq!(from_csv(bare).unwrap()[0].url, "https://d.example");

        assert_eq!(from_csv("a,b,c\n1,2,3\n"), Err(CsvProblem::NotPasswords));
        assert_eq!(from_csv("url,password\nhttps://x,\n"), Err(CsvProblem::NotPasswords));
        assert_eq!(from_csv(""), Err(CsvProblem::NotPasswords));
    }

    #[test]
    fn what_goes_out_comes_back_in() {
        let mut v = Vault::default();
        v.save("https://a.example", "ann", "p,\"1\"", 1);
        v.save("http://b.example:8080", "", "p2", 1);
        let text = v.to_csv();
        assert!(text.starts_with("name,url,username,password,note\r\n"));
        let mut again = Vault::default();
        let report = again.merge(from_csv(&text).unwrap(), 5);
        assert_eq!(report.added, 2);
        let origins: Vec<_> = again.logins().iter().map(|l| (l.origin.as_str(), l.password.as_str())).collect();
        assert!(origins.contains(&("https://a.example", "p,\"1\"")));
        assert!(origins.contains(&("http://b.example:8080", "p2")));
    }

    #[test]
    fn a_sealed_vault_opens_only_with_its_key_and_untouched() {
        let mut v = Vault::default();
        v.save("https://a.example", "ann", "secret-password", 1);
        let key = new_key().unwrap();
        let sealed = seal(&key, &v.to_bytes()).unwrap();
        assert!(!sealed.windows(15).any(|w| w == b"secret-password"));
        assert_ne!(sealed, seal(&key, &v.to_bytes()).unwrap(), "a fresh nonce each time");
        let back = Vault::from_bytes(&open(&key, &sealed).unwrap()).unwrap();
        assert_eq!(back.logins(), v.logins());
        let other = new_key().unwrap();
        assert_eq!(open(&other, &sealed), None);
        let mut changed = sealed.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        assert_eq!(open(&key, &changed), None);
        assert_eq!(open(&key, b"SKPV1short"), None);
        assert_eq!(open(&key, b"nonsense"), None);
    }

    #[test]
    fn ids_go_on_after_a_load() {
        let mut v = Vault::default();
        v.save("https://a.example", "a", "1", 1);
        v.save("https://a.example", "b", "1", 1);
        let mut back = Vault::from_bytes(&v.to_bytes()).unwrap();
        let id = back.save("https://a.example", "c", "1", 1);
        assert_eq!(id, 3);
    }

    #[test]
    fn following_a_browser_brings_what_is_new_and_follows_removals_there_only() {
        let at = |url: &str, user: &str, pass: &str, changed: u64| Incoming { changed, ..incoming(url, user, pass) };
        let mut v = Vault::default();
        let own = v.save("https://own.example", "me", "mine", 10);
        let edge = "edge/Default";
        let look = |v: &mut Vault, items: Vec<Incoming>, whole: bool| v.follow(edge, items, whole, 1000);
        let first = look(&mut v, vec![at("https://a.example/login", "ann", "1", 100), at("https://b.example", "bob", "2", 100), at("https://own.example", "me", "mine", 5)], true);
        assert_eq!((first.merged.added, first.merged.same, first.removed), (2, 1, 0));
        assert_eq!(v.len(), 3);
        let id_of = |v: &Vault, origin: &str| v.logins().iter().find(|l| l.origin == origin).map(|l| l.id);
        // b leaves the other browser: gone here at the second look without
        // it, not at the first (a file caught half written).
        let later = || vec![at("https://a.example", "ann", "1", 100), at("https://own.example", "me", "mine", 5)];
        let once = look(&mut v, later(), true);
        assert_eq!((once.removed, once.waiting), (0, 1), "one waits for a second look");
        assert!(id_of(&v, "https://b.example").is_some());
        // Not all read: nothing goes.
        assert_eq!(look(&mut v, later(), false).removed, 0);
        let twice = look(&mut v, later(), true);
        assert_eq!((twice.removed, twice.waiting), (1, 0));
        assert!(id_of(&v, "https://b.example").is_none());
        // The person's own sign-in is never taken out, though gone there.
        for _ in 0..2 {
            assert_eq!(look(&mut v, vec![at("https://a.example", "ann", "1", 100)], true).removed, 0);
        }
        assert!(v.get(own).is_some());
        // a's password changes there: it changes here, and is still followed.
        let changed = look(&mut v, vec![at("https://a.example", "ann", "1b", 200)], true);
        assert_eq!(changed.merged.updated, 1);
        let a = id_of(&v, "https://a.example").unwrap();
        assert_eq!(v.get(a).unwrap().password, "1b");
        // The person takes a out here: the next look does not bring it back...
        assert!(v.remove(a));
        assert_eq!(look(&mut v, vec![at("https://a.example", "ann", "1b", 200)], true).merged.added, 0);
        assert!(id_of(&v, "https://a.example").is_none());
        // ...unless its password changes there again.
        assert_eq!(look(&mut v, vec![at("https://a.example", "ann", "1c", 300)], true).merged.added, 1);
        // Changed here by the person: their own from then on, kept though
        // it leaves the other browser.
        let a = id_of(&v, "https://a.example").unwrap();
        assert!(v.edit(a, "ann", "my own now", "", 2000));
        for _ in 0..2 {
            assert_eq!(look(&mut v, vec![], true).removed, 0);
        }
        assert_eq!(v.get(a).unwrap().password, "my own now");
        // Kept through the seal.
        let c = look(&mut v, vec![at("https://c.example", "cy", "3", 100), at("https://d.example", "di", "4", 100)], true);
        assert_eq!(c.merged.added, 2);
        assert!(v.remove(id_of(&v, "https://d.example").unwrap()));
        assert_eq!(v.followed.dropped.len(), 1);
        let mut back = Vault::from_bytes(&v.to_bytes()).unwrap();
        assert_eq!(back.followed.brought, v.followed.brought);
        assert_eq!(back.followed.dropped, v.followed.dropped);
        for _ in 0..2 {
            back.follow(edge, vec![], true, 3000);
        }
        assert!(back.logins().iter().all(|l| l.origin != "https://c.example"), "followed after a restart too");
        // Another browser followed: what came from the first stays, unfollowed.
        let mut other = Vault::from_bytes(&v.to_bytes()).unwrap();
        for _ in 0..2 {
            other.follow("chrome/Default", vec![], true, 3000);
        }
        assert!(other.logins().iter().any(|l| l.origin == "https://c.example"));
        v.unfollow();
        assert!(v.followed.is_empty());
        assert!(!String::from_utf8(Vault::default().to_bytes()).unwrap().contains("followed"), "nothing written for those who follow nothing");
    }
}
