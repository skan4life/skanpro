//! Firefox (and its relatives, which keep the same files): its profiles
//! (`profiles.ini`), its passwords (`logins.json`, sealed with a key kept
//! in `key4.db` by NSS) and its history (`places.sqlite`).
//!
//! How NSS seals them is not written down as a specification; what is here
//! follows NSS's sources as `firepwd` reads them
//! (<https://github.com/lclevy/firepwd>): the key in `key4.db` is sealed
//! with PBES2 (PBKDF2-HMAC-SHA256 over SHA-1 of the salt and the primary
//! password, then AES-256-CBC) or, in profiles from before 2020, with
//! NSS's SHA-1 PBE and triple DES; each login is sealed with that key in
//! triple DES or, since Firefox 144, in AES-256-CBC.

use super::crypt;
use super::der::{self, oid, Tlv};
use crate::sqlite::Db;
use crate::vault::Incoming;
use std::path::{Path, PathBuf};

/// The id NSS gives the key that seals the logins.
const KEY_ID: [u8; 16] = [0xf8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];

/// Why the logins cannot be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locked {
    /// The person set a primary password in Firefox.
    PrimaryPassword,
    /// `key4.db` is missing or not what it should be.
    NoKey,
}

/// The profiles in a `profiles.ini`: name and folder, in the file's order.
pub fn profiles(root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(text) = std::fs::read_to_string(root.join("profiles.ini")) else { return Vec::new() };
    let mut out = Vec::new();
    let mut section: Option<(String, Option<String>, bool)> = None;
    let push = |s: Option<(String, Option<String>, bool)>, out: &mut Vec<(String, PathBuf)>| {
        if let Some((name, Some(path), relative)) = s {
            let dir = if relative { root.join(path.replace('/', std::path::MAIN_SEPARATOR_STR)) } else { PathBuf::from(path) };
            if dir.is_dir() && !out.iter().any(|(_, d)| d == &dir) {
                out.push((name, dir));
            }
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            push(section.take(), &mut out);
            section = line.to_ascii_lowercase().starts_with("[profile").then(|| (String::new(), None, true));
        } else if let (Some(s), Some((key, value))) = (section.as_mut(), line.split_once('=')) {
            match key.trim().to_ascii_lowercase().as_str() {
                "name" => s.0 = value.trim().to_string(),
                "path" => s.1 = Some(value.trim().to_string()),
                "isrelative" => s.2 = value.trim() != "0",
                _ => {}
            }
        }
    }
    push(section, &mut out);
    out
}

/// A PBE-sealed item of `key4.db`: SEQUENCE { algorithm, OCTET STRING }.
fn open_pbe(item: &[u8], global_salt: &[u8], primary: &[u8]) -> Option<Vec<u8>> {
    let top = der::items(der::whole(item)?)?;
    let (alg, body) = (top.first()?, top.get(1)?);
    let alg = der::items(*alg)?;
    let (Some(Tlv { tag: der::OID, body: id }), Some(params)) = (alg.first(), alg.get(1)) else { return None };
    if *id == oid::PBES2 {
        // { { PBKDF2, { salt, rounds, length, { hmacWithSHA256 } } }, { aes256-CBC, iv } }
        let params = der::items(*params)?;
        let kdf = der::items(*params.first()?)?;
        let cipher = der::items(*params.get(1)?)?;
        if kdf.first()?.body != oid::PBKDF2 || cipher.first()?.body != oid::AES256_CBC {
            return None;
        }
        let kdf = der::items(*kdf.get(1)?)?;
        let salt = kdf.first()?.body;
        let rounds = u32::try_from(der::int(*kdf.get(1)?)?).ok().filter(|r| (1..=10_000_000).contains(r))?;
        if der::int(*kdf.get(2)?)? != 32 {
            return None;
        }
        if let Some(prf) = kdf.get(3) {
            if der::items(*prf)?.first()?.body != oid::HMAC_SHA256 {
                return None;
            }
        }
        let iv = cipher.get(1)?.body;
        // NSS takes the IV's DER encoding as the IV when it is 14 bytes
        // long (an old mistake kept for the files it wrote).
        let iv: Vec<u8> = if iv.len() == 14 { [&[der::OCTETS, 14][..], iv].concat() } else { iv.to_vec() };
        let mut key = [0u8; 32];
        crypt::pbkdf2_sha256(&crypt::sha1(&[global_salt, primary]), salt, rounds, &mut key);
        crypt::unpad(crypt::aes_cbc(&key, &iv, body.body)?, 16)
    } else if *id == oid::PBE_SHA1_3DES {
        let salt = der::items(*params)?.first()?.body;
        let hp = crypt::sha1(&[global_salt, primary]);
        let mut pes = salt.to_vec();
        pes.resize(20.max(salt.len()), 0);
        let chp = crypt::sha1(&[&hp, salt]);
        let k1 = crypt::hmac_sha1(&chp, &[&pes, salt]);
        let tk = crypt::hmac_sha1(&chp, &[&pes]);
        let k2 = crypt::hmac_sha1(&chp, &[&tk, salt]);
        let k: Vec<u8> = [k1, k2].concat();
        crypt::unpad(crypt::des3_cbc(&k[..24], &k[32..], body.body)?, 8)
    } else {
        None
    }
}

/// The key that seals the logins, from `key4.db`, with the primary
/// password (empty when there is none).
pub fn key(profile: &Path, primary: &[u8]) -> Result<Vec<u8>, Locked> {
    let db = Db::open(&profile.join("key4.db")).map_err(|_| Locked::NoKey)?;
    let mut meta = None;
    db.rows("metaData", &["id", "item1", "item2"], |row| {
        if row[0].text() == "password" {
            meta = Some((row[1].bytes().to_vec(), row[2].bytes().to_vec()));
        }
        meta.is_none()
    })
    .map_err(|_| Locked::NoKey)?;
    let (salt, check) = meta.ok_or(Locked::NoKey)?;
    if open_pbe(&check, &salt, primary).as_deref() != Some(b"password-check") {
        return Err(Locked::PrimaryPassword);
    }
    let mut sealed = None;
    db.rows("nssPrivate", &["a11", "a102"], |row| {
        if row[1].bytes() == KEY_ID && !row[0].bytes().is_empty() {
            sealed = Some(row[0].bytes().to_vec());
        }
        sealed.is_none()
    })
    .map_err(|_| Locked::NoKey)?;
    open_pbe(&sealed.ok_or(Locked::NoKey)?, &salt, primary).ok_or(Locked::NoKey)
}

/// One sealed field of `logins.json`: base64 of SEQUENCE { key id,
/// { cipher, iv }, sealed text }.
fn open_field(field: &str, key: &[u8]) -> Option<String> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(field.trim()).ok()?;
    let top = der::items(der::whole(&bytes)?)?;
    if top.first()?.body != KEY_ID {
        return None;
    }
    let cipher = der::items(*top.get(1)?)?;
    let (alg, iv, body) = (cipher.first()?.body, cipher.get(1)?.body, top.get(2)?.body);
    let plain = if alg == oid::DES_EDE3_CBC {
        crypt::unpad(crypt::des3_cbc(key.get(..24)?, iv, body)?, 8)?
    } else if alg == oid::AES256_CBC {
        crypt::unpad(crypt::aes_cbc(key.get(..32)?, iv, body)?, 16)?
    } else {
        return None;
    };
    String::from_utf8(plain).ok()
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct LoginsFile {
    #[serde(default)]
    logins: Vec<StoredLogin>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredLogin {
    #[serde(default)]
    hostname: String,
    #[serde(default)]
    encrypted_username: String,
    #[serde(default)]
    encrypted_password: String,
    #[serde(default)]
    time_created: u64,
    #[serde(default)]
    time_last_used: u64,
    #[serde(default)]
    time_password_changed: u64,
}

fn logins_file(profile: &Path) -> Vec<StoredLogin> {
    std::fs::read(profile.join("logins.json")).ok().and_then(|b| serde_json::from_slice::<LoginsFile>(&b).ok()).map(|f| f.logins).unwrap_or_default()
}

/// The profile's file of logins is absent or reads as one: a login not
/// in it is not in Firefox.
pub fn logins_whole(profile: &Path) -> bool {
    match std::fs::read(profile.join("logins.json")) {
        Ok(b) => serde_json::from_slice::<LoginsFile>(&b).is_ok(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

/// How many logins the profile has, without opening them.
pub fn count_logins(profile: &Path) -> usize {
    logins_file(profile).iter().filter(|l| l.hostname.starts_with("http")).count()
}

/// The profile's logins, opened with `key`, and how many could not be.
pub fn logins(profile: &Path, key: &[u8]) -> (Vec<Incoming>, usize) {
    let mut failed = 0;
    let mut out = Vec::new();
    for l in logins_file(profile) {
        if !l.hostname.starts_with("http") {
            continue;
        }
        match (open_field(&l.encrypted_username, key), open_field(&l.encrypted_password, key)) {
            (Some(username), Some(password)) => out.push(Incoming {
                url: l.hostname,
                username,
                password,
                note: String::new(),
                created: l.time_created / 1000,
                used: l.time_last_used / 1000,
                changed: l.time_password_changed / 1000,
            }),
            _ => failed += 1,
        }
    }
    (out, failed)
}

/// Pages visited, from `places.sqlite`: (address, title, visits, last
/// visit in Unix seconds), the latest `limit` of those visited after
/// `since` (Unix seconds).
pub fn history(profile: &Path, limit: usize, since: u64) -> Vec<(String, String, u32, u64)> {
    let Ok(db) = Db::open(&profile.join("places.sqlite")) else { return Vec::new() };
    let mut out = Vec::new();
    let _ = db.rows("moz_places", &["url", "title", "visit_count", "last_visit_date", "hidden"], |row| {
        let url = row[0].text();
        if row[2].int() > 0 && row[4].int() == 0 && (url.starts_with("https://") || url.starts_with("http://")) && (row[3].int().max(0) / 1_000_000) as u64 > since {
            out.push((url.to_string(), row[1].text().to_string(), row[2].int().clamp(1, i64::from(u32::MAX)) as u32, (row[3].int().max(0) / 1_000_000) as u64));
        }
        true
    });
    super::latest(out, limit)
}

/// The bookmarks toolbar's own links, in its order: (address, title).
/// Folders on it are left out. None when `places.sqlite` cannot be read.
pub fn bookmarks(profile: &Path) -> Option<Vec<(String, String)>> {
    let db = Db::open(&profile.join("places.sqlite")).ok()?;
    // The toolbar is the folder with this fixed id (Firefox's
    // `PlacesUtils.bookmarks.toolbarGuid`).
    let mut toolbar = None;
    let mut marks: Vec<(i64, i64, i64, i64, String)> = Vec::new();
    db.rows("moz_bookmarks", &["id", "type", "fk", "parent", "position", "title", "guid"], |row| {
        if row[6].text() == "toolbar_____" {
            toolbar = Some(row[0].int());
        }
        if row[1].int() == 1 {
            marks.push((row[3].int(), row[4].int(), row[2].int(), row[0].int(), row[5].text().to_string()));
        }
        true
    })
    .ok()?;
    let toolbar = toolbar?;
    let mut on_bar: Vec<(i64, i64, String)> = marks.into_iter().filter(|m| m.0 == toolbar).map(|m| (m.1, m.2, m.4)).collect();
    on_bar.sort_by_key(|m| m.0);
    let wanted: std::collections::HashSet<i64> = on_bar.iter().map(|m| m.1).collect();
    let mut urls = std::collections::HashMap::new();
    db.rows("moz_places", &["id", "url"], |row| {
        if wanted.contains(&row[0].int()) {
            urls.insert(row[0].int(), row[1].text().to_string());
        }
        true
    })
    .ok()?;
    Some(
        on_bar
            .into_iter()
            .filter_map(|(_, fk, title)| urls.get(&fk).map(|u| (u.clone(), title)))
            .filter(|(url, _)| url.starts_with("https://") || url.starts_with("http://"))
            .collect(),
    )
}

/// The files that change when the profile's passwords, history or
/// bookmarks change.
pub fn watched(profile: &Path) -> Vec<PathBuf> {
    ["logins.json", "key4.db", "places.sqlite", "places.sqlite-wal"].iter().map(|f| profile.join(f)).collect()
}

/// How many pages `history` would find.
pub fn count_history(profile: &Path) -> usize {
    let Ok(db) = Db::open(&profile.join("places.sqlite")) else { return 0 };
    let mut n = 0;
    let _ = db.rows("moz_places", &["visit_count", "hidden"], |row| {
        n += usize::from(row[0].int() > 0 && row[1].int() == 0);
        true
    });
    n
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::import::crypt::seal;

    /// DER of a value.
    pub fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        if body.len() < 0x80 {
            out.push(body.len() as u8);
        } else {
            out.extend_from_slice(&[0x82, (body.len() >> 8) as u8, body.len() as u8]);
        }
        out.extend_from_slice(body);
        out
    }

    pub fn seq(parts: &[Vec<u8>]) -> Vec<u8> {
        tlv(der::SEQUENCE, &parts.concat())
    }

    /// An item sealed as NSS seals with PBES2.
    pub fn pbes2(plain: &[u8], global_salt: &[u8], primary: &[u8]) -> Vec<u8> {
        let salt = [5u8; 32];
        let iv14 = [6u8; 14];
        let mut key = [0u8; 32];
        crypt::pbkdf2_sha256(&crypt::sha1(&[global_salt, primary]), &salt, 1000, &mut key);
        let iv: Vec<u8> = [&[4u8, 14][..], &iv14].concat();
        let body = seal::aes_cbc(&key, &iv, plain);
        seq(&[
            seq(&[
                tlv(der::OID, oid::PBES2),
                seq(&[
                    seq(&[tlv(der::OID, oid::PBKDF2), seq(&[tlv(der::OCTETS, &salt), tlv(der::INTEGER, &[0x03, 0xe8]), tlv(der::INTEGER, &[32]), seq(&[tlv(der::OID, oid::HMAC_SHA256)])])]),
                    seq(&[tlv(der::OID, oid::AES256_CBC), tlv(der::OCTETS, &iv14)]),
                ]),
            ]),
            tlv(der::OCTETS, &body),
        ])
    }

    /// An item sealed with NSS's older SHA-1 PBE and triple DES.
    fn pbe_3des(plain: &[u8], global_salt: &[u8], primary: &[u8]) -> Vec<u8> {
        let salt = [8u8; 20];
        let hp = crypt::sha1(&[global_salt, primary]);
        let chp = crypt::sha1(&[&hp, &salt]);
        let k1 = crypt::hmac_sha1(&chp, &[&salt, &salt]);
        let tk = crypt::hmac_sha1(&chp, &[&salt]);
        let k2 = crypt::hmac_sha1(&chp, &[&tk, &salt]);
        let k: Vec<u8> = [k1, k2].concat();
        let body = seal::des3_cbc(&k[..24], &k[32..], plain);
        seq(&[seq(&[tlv(der::OID, oid::PBE_SHA1_3DES), seq(&[tlv(der::OCTETS, &salt), tlv(der::INTEGER, &[1])])]), tlv(der::OCTETS, &body)])
    }

    /// A login field as Firefox writes it.
    pub fn field(plain: &str, key: &[u8], aes: bool) -> String {
        use base64::Engine;
        let (alg, iv, body) = if aes {
            (oid::AES256_CBC, vec![3u8; 16], seal::aes_cbc(&key[..32], &[3u8; 16], plain.as_bytes()))
        } else {
            (oid::DES_EDE3_CBC, vec![3u8; 8], seal::des3_cbc(&key[..24], &[3u8; 8], plain.as_bytes()))
        };
        let der = seq(&[tlv(der::OCTETS, &KEY_ID), seq(&[tlv(der::OID, alg), tlv(der::OCTETS, &iv)]), tlv(der::OCTETS, &body)]);
        base64::engine::general_purpose::STANDARD.encode(der)
    }

    /// A Firefox profile with two logins (one in triple DES, one in AES)
    /// and a little history, under `dir`.
    pub fn make_profile(dir: &Path, primary: &str, old_kind: bool, aes_key: bool) -> Option<()> {
        std::fs::create_dir_all(dir).ok()?;
        let global_salt = [1u8; 20];
        let key: Vec<u8> = if aes_key { vec![0x42; 32] } else { vec![0x24; 24] };
        let seal_item = |plain: &[u8]| if old_kind { pbe_3des(plain, &global_salt, primary.as_bytes()) } else { pbes2(plain, &global_salt, primary.as_bytes()) };
        let check = seal_item(b"password-check");
        let sealed_key = seal_item(&key);
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let script = format!(
            "import sqlite3,sys\ncon=sqlite3.connect(sys.argv[1]+'/key4.db')\n\
             con.execute('CREATE TABLE metaData (id PRIMARY KEY UNIQUE ON CONFLICT REPLACE, item1, item2)')\n\
             con.execute('CREATE TABLE nssPrivate (id PRIMARY KEY UNIQUE ON CONFLICT ABORT, a0, a1, a2, a3, a10, a11, a12, a102)')\n\
             con.execute(\"INSERT INTO metaData VALUES ('password', ?, ?)\", (bytes.fromhex('{}'), bytes.fromhex('{}')))\n\
             con.execute('INSERT INTO nssPrivate (id, a11, a102) VALUES (1, ?, ?)', (bytes.fromhex('{}'), bytes.fromhex('{}')))\n\
             con.commit()\n\
             p=sqlite3.connect(sys.argv[1]+'/places.sqlite')\n\
             p.execute('CREATE TABLE moz_places (id INTEGER PRIMARY KEY, url LONGVARCHAR, title LONGVARCHAR, rev_host LONGVARCHAR, visit_count INTEGER DEFAULT 0, hidden INTEGER DEFAULT 0 NOT NULL, typed INTEGER DEFAULT 0 NOT NULL, frecency INTEGER DEFAULT -1 NOT NULL, last_visit_date INTEGER)')\n\
             p.execute(\"INSERT INTO moz_places (url, title, visit_count, hidden, last_visit_date) VALUES ('https://news.example/', 'News', 4, 0, 1700000000000000)\")\n\
             p.execute(\"INSERT INTO moz_places (url, title, visit_count, hidden, last_visit_date) VALUES ('https://hidden.example/', 'H', 1, 1, 1700000000000000)\")\n\
             p.execute(\"INSERT INTO moz_places (url, title, visit_count, hidden, last_visit_date) VALUES ('place:sort=8', 'Q', 1, 0, 1)\")\n\
             p.execute(\"INSERT INTO moz_places (url, title, visit_count, hidden, last_visit_date) VALUES ('https://bar.example/', 'Bar', 0, 0, 0)\")\n\
             p.execute('CREATE TABLE moz_bookmarks (id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER DEFAULT NULL, parent INTEGER, position INTEGER, title LONGVARCHAR, keyword_id INTEGER, folder_type TEXT, dateAdded INTEGER, lastModified INTEGER, guid TEXT, syncStatus INTEGER NOT NULL DEFAULT 0, syncChangeCounter INTEGER NOT NULL DEFAULT 1)')\n\
             p.executemany('INSERT INTO moz_bookmarks (id, type, fk, parent, position, title, guid) VALUES (?,?,?,?,?,?,?)', [(1, 2, None, 0, 0, '', 'root________'), (2, 2, None, 1, 0, 'menu', 'menu________'), (3, 2, None, 1, 1, 'toolbar', 'toolbar_____'), (10, 1, 4, 3, 1, 'On the bar', 'aaaaaaaaaaaa'), (11, 1, 1, 3, 0, 'News first', 'bbbbbbbbbbbb'), (12, 1, 3, 3, 2, 'A query', 'cccccccccccc'), (13, 1, 2, 2, 0, 'In the menu', 'dddddddddddd'), (14, 2, None, 3, 3, 'A folder', 'eeeeeeeeeeee')])\n\
             p.commit()\n",
            hex(&global_salt),
            hex(&check),
            hex(&sealed_key),
            hex(&KEY_ID)
        );
        let ok = std::process::Command::new("python3").arg("-I").arg("-c").arg(&script).arg(dir).status().ok()?.success();
        if !ok {
            return None;
        }
        let logins = serde_json::json!({
            "nextId": 3,
            "logins": [
                { "id": 1, "hostname": "https://a.example", "httpRealm": null, "formSubmitURL": "https://a.example",
                  "encryptedUsername": field("ann", &key, aes_key), "encryptedPassword": field("pässwörd 1", &key, aes_key),
                  "timeCreated": 1_600_000_000_000u64, "timeLastUsed": 1_650_000_000_000u64, "timePasswordChanged": 1_610_000_000_000u64 },
                { "id": 2, "hostname": "chrome://FirefoxAccounts", "encryptedUsername": "", "encryptedPassword": "" },
                { "id": 3, "hostname": "https://b.example:8443", "encryptedUsername": field("", &key, aes_key), "encryptedPassword": field("p2", &key, aes_key) },
            ]
        });
        std::fs::write(dir.join("logins.json"), logins.to_string()).ok()?;
        Some(())
    }

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-ff-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn opens_logins_of_every_kind_of_profile() {
        for (old_kind, aes_key) in [(false, false), (false, true), (true, false)] {
            let dir = temp(&format!("p{old_kind}{aes_key}"));
            if make_profile(&dir, "", old_kind, aes_key).is_none() {
                eprintln!("no python3 with sqlite3 here: skipped");
                return;
            }
            let key = key(&dir, b"").unwrap();
            assert_eq!(count_logins(&dir), 2);
            let (logins, failed) = logins(&dir, &key);
            assert_eq!(failed, 0);
            assert_eq!(logins.len(), 2, "{old_kind} {aes_key}");
            assert_eq!(logins[0].username, "ann");
            assert_eq!(logins[0].password, "pässwörd 1");
            assert_eq!((logins[0].created, logins[0].used, logins[0].changed), (1_600_000_000, 1_650_000_000, 1_610_000_000));
            assert_eq!((logins[1].url.as_str(), logins[1].username.as_str(), logins[1].password.as_str()), ("https://b.example:8443", "", "p2"));
        }
    }

    #[test]
    fn a_primary_password_locks_them() {
        let dir = temp("primary");
        if make_profile(&dir, "s3cret", false, true).is_none() {
            return;
        }
        assert_eq!(key(&dir, b""), Err(Locked::PrimaryPassword));
        assert!(key(&dir, b"s3cret").is_ok());
        assert_eq!(key(&temp("none"), b""), Err(Locked::NoKey));
    }

    #[test]
    fn history_skips_hidden_and_internal_places() {
        let dir = temp("history");
        if make_profile(&dir, "", false, false).is_none() {
            return;
        }
        assert_eq!(
            bookmarks(&dir),
            Some(vec![("https://news.example/".to_string(), "News first".to_string()), ("https://bar.example/".to_string(), "On the bar".to_string())]),
            "the toolbar's links in its order, not the menu's, not a query, not a folder"
        );
        assert!(history(&dir, 10, 1_700_000_000).is_empty(), "nothing after the last visit");
        assert_eq!(history(&dir, 10, 0), vec![("https://news.example/".to_string(), "News".to_string(), 4, 1_700_000_000)]);
        assert_eq!(count_history(&dir), 2, "counted before the address is looked at");
    }

    #[test]
    fn profiles_ini_names_its_folders() {
        let root = temp("ini");
        std::fs::create_dir_all(root.join("Profiles/abc.default-release")).unwrap();
        let elsewhere = root.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(
            root.join("profiles.ini"),
            format!("[Install123]\nDefault=Profiles/abc.default-release\n\n[Profile1]\nName=default-release\nIsRelative=1\nPath=Profiles/abc.default-release\n\n[Profile0]\nName=work\nIsRelative=0\nPath={}\n\n[Profile2]\nName=gone\nIsRelative=1\nPath=Profiles/missing\n[General]\nVersion=2\n", elsewhere.display()),
        )
        .unwrap();
        let found = profiles(&root);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].0, "default-release");
        assert!(found[0].1.ends_with("abc.default-release"));
        assert_eq!(found[1], ("work".to_string(), elsewhere));
    }
}
