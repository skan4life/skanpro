//! Updates (D-078), the way Discord and Chrome do them: SKANPro looks for a
//! newer release by itself, fetches it in the background, and when it is
//! ready a button in the top bar says so. One press puts it in place and
//! opens the browser again with its tabs.
//!
//! A release is announced by a feed, `latest.json` at the top of the public
//! repository `skan4life/skanpro-releases`, served by GitHub's file server
//! (the releases themselves are files of that repository too,
//! `tools/pack/publish-release.sh`):
//!
//! ```text
//! {"payload": "<JSON as text>", "signature": "<128 hex digits>"}
//! ```
//!
//! The payload is signed with Ed25519 by a key that never leaves the
//! project's files; the program carries the public half (`KEY`) and reads
//! nothing of a payload whose signature does not match. The payload says
//! what it is for (`"for": "skanpro-update"`), the version, and per system
//! (`"windows"`) the release's address, size and SHA-256. The release must
//! match both, so whoever serves the files can change nothing. A version
//! older than the running one, or the same, is never taken: an old feed
//! sent again takes nobody back.
//!
//! A worker looks 20 s after the start and every hour after; a newer
//! release is fetched to `update/` beside the program, checked, and
//! unpacked into `update/next` (`pack.rs`). Only then does the button show.
//! The press (`apply`) renames the running program (Windows lets a running
//! program be renamed, not replaced), moves the new one in, and starts it
//! with `--after-update --wait-for <pid>`; this one then closes as it
//! always does, saving the tabs. The new one waits for it to be gone
//! (`wait_until_gone`), finishes what could not be done while the old one
//! ran (`finish`), and opens the tabs again whatever the setting says.

use crate::pack;
use crate::trace;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

/// Where the newest release is announced.
pub const FEED: &str = "https://raw.githubusercontent.com/skan4life/skanpro-releases/main/latest.json";
/// The public half of the key that signs the feed
/// (`/mnt/project-files/keys/skanpro-update-ed25519.pub`).
pub const KEY: [u8; 32] = [
    0x10, 0x1d, 0xe2, 0x1f, 0x67, 0xfa, 0x8c, 0x74, 0x5b, 0x76, 0xec, 0xd2, 0xa7, 0x04, 0xef, 0x99, 0x6e, 0xb1, 0x54, 0x37, 0x8e, 0x52, 0x32, 0x1c, 0xce,
    0x8c, 0xd2, 0x52, 0xc4, 0x5a, 0xe3, 0xc5,
];
/// This program's version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// What a payload must say it is for.
const PURPOSE: &str = "skanpro-update";
/// The first look, a while after the start so that it never slows one.
const FIRST_LOOK: Duration = Duration::from_secs(20);
/// The first look when the feed was named on the command line (tests).
const FIRST_LOOK_NAMED: Duration = Duration::from_secs(3);
/// Then: a new version reaches everybody the day it is published.
const LOOK_EVERY: Duration = Duration::from_secs(3600);
const MOST_FEED: u64 = 64 * 1024;
const MOST_RELEASE: u64 = 400 * 1024 * 1024;
/// The folder beside the program where updates are made ready.
pub const FOLDER: &str = "update";

/// A newer release, as a signed feed describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
}

/// What the worker has to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Looking,
    /// Nothing newer than this program.
    Latest,
    /// A newer release is on its way: so many bytes of so many.
    Fetching { version: String, done: u64, size: u64 },
    /// A newer release is here, checked and unpacked: one press away.
    Ready(String),
    /// Why the last look came to nothing, in a few words (English: for the
    /// trace; the settings page says it in its own words).
    Failed(String),
}

/// Where the feed is and which key signs it.
#[derive(Clone, Debug)]
pub struct Source {
    pub feed: String,
    pub key: [u8; 32],
    /// The feed was named on the command line.
    pub named: bool,
}

impl Source {
    /// The feed and key the command line names, if any, else the real
    /// ones. Another key is only taken for a feed on this computer: a test
    /// may sign its own feed, nobody can sign one for the internet.
    pub fn new(feed: Option<String>, key: Option<String>) -> Result<Self, String> {
        let named = feed.is_some();
        let feed = feed.unwrap_or_else(|| FEED.to_string());
        let key = match key {
            None => KEY,
            Some(_) if !is_loopback(&feed) => return Err("--update-key is only for a feed on this computer (http://127.0.0.1)".into()),
            Some(hex) => from_hex(&hex).and_then(|k| k.try_into().ok()).ok_or("--update-key needs 64 hex digits")?,
        };
        Ok(Self { feed, key, named })
    }
}

/// Is this an address on this computer?
pub fn is_loopback(address: &str) -> bool {
    url::Url::parse(address).ok().is_some_and(|u| matches!(u.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")))
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok()).collect()
}

/// The offer in a feed for this system, if the signature is good. Nothing
/// of the payload is read before the signature is checked.
pub fn read_feed(text: &str, key: &[u8; 32], feed_is_local: bool) -> Result<Offer, String> {
    #[derive(serde::Deserialize)]
    struct Feed {
        payload: String,
        signature: String,
    }
    let feed: Feed = serde_json::from_str(text).map_err(|_| "the feed is not one")?;
    let signature = from_hex(&feed.signature).and_then(|s| ed25519_compact::Signature::from_slice(&s).ok()).ok_or("the feed's signature is not one")?;
    let public = ed25519_compact::PublicKey::from_slice(key).map_err(|_| "the key is not one")?;
    public.verify(feed.payload.as_bytes(), &signature).map_err(|_| "the feed's signature does not match")?;

    let payload: serde_json::Value = serde_json::from_str(&feed.payload).map_err(|_| "the signed payload is not JSON")?;
    if payload.get("for").and_then(|v| v.as_str()) != Some(PURPOSE) {
        return Err("the signed payload is not for SKANPro's updates".into());
    }
    let version = payload.get("version").and_then(|v| v.as_str()).filter(|v| numbers(v).is_some()).ok_or("the signed payload names no version")?;
    let release = payload.get(std::env::consts::OS).ok_or("no release for this system")?;
    let url = release.get("url").and_then(|v| v.as_str()).ok_or("the release has no address")?;
    let size = release.get("size").and_then(|v| v.as_u64()).filter(|s| *s > 0 && *s <= MOST_RELEASE).ok_or("the release has no size")?;
    let sha256 = release.get("sha256").and_then(|v| v.as_str()).and_then(from_hex).and_then(|h| h.try_into().ok()).ok_or("the release has no SHA-256")?;
    let fine = match url::Url::parse(url) {
        Ok(u) if u.scheme() == "https" => true,
        Ok(u) if u.scheme() == "http" => feed_is_local && is_loopback(url),
        _ => false,
    };
    if !fine {
        return Err("the release's address is not https".into());
    }
    Ok(Offer { version: version.to_string(), url: url.to_string(), size, sha256 })
}

/// A version's numbers, `0.4.0` → `[0, 4, 0]`. Anything else is none.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut out = [0u64; 3];
    let mut parts = version.split('.');
    for slot in &mut out {
        *slot = parts.next()?.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// Is `offered` newer than `current`?
pub fn newer(offered: &str, current: &str) -> bool {
    matches!((numbers(offered), numbers(current)), (Some(a), Some(b)) if a > b)
}

// ----- the worker -----

pub struct Updater {
    looks: Sender<()>,
}

impl Updater {
    /// Starts the worker for the program in the folder `dir`; `tell` hears
    /// what it finds, on the worker's thread.
    pub fn start(dir: PathBuf, source: Source, tell: impl Fn(News) + Send + 'static) -> Self {
        let (looks, orders) = channel::<()>();
        let _ = std::thread::Builder::new().name("updates".into()).spawn(move || {
            let mut wait = if source.named { FIRST_LOOK_NAMED } else { FIRST_LOOK };
            let mut ready: Option<String> = None;
            loop {
                match orders.recv_timeout(wait) {
                    Ok(()) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                while orders.try_recv().is_ok() {}
                wait = LOOK_EVERY;
                tell(News::Looking);
                let news = match look(&dir, &source, ready.as_deref(), &tell) {
                    Ok(news) => news,
                    Err(why) => News::Failed(why),
                };
                if let News::Ready(version) = &news {
                    ready = Some(version.clone());
                }
                trace::note(&match &news {
                    News::Ready(v) => format!("update-ready\t{v}"),
                    News::Latest => "update-latest".to_string(),
                    News::Failed(why) => format!("update-failed\t{why}"),
                    _ => "update-looked".to_string(),
                });
                tell(news);
            }
        });
        Self { looks }
    }

    /// Look now (the settings page's button).
    pub fn look(&self) {
        let _ = self.looks.send(());
    }
}

pub(crate) fn agent(timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(timeout))
        .tls_config(tls)
        .user_agent(format!("SKANPro/{VERSION}"))
        .http_status_as_error(true)
        .build();
    ureq::Agent::new_with_config(config)
}

/// Why a request failed, in a few words and without the address.
pub(crate) fn short(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(code) => format!("status {code}"),
        ureq::Error::Timeout(_) => "no answer in time".into(),
        ureq::Error::HostNotFound => "no connection (host not found)".into(),
        other => other.to_string().chars().take(100).collect(),
    }
}

/// One look: the feed, and a newer release if it names one.
fn look(dir: &Path, source: &Source, ready: Option<&str>, tell: &dyn Fn(News)) -> Result<News, String> {
    let text = agent(Duration::from_secs(30))
        .get(&source.feed)
        .call()
        .map_err(|e| format!("feed: {}", short(&e)))?
        .body_mut()
        .with_config()
        .limit(MOST_FEED)
        .read_to_string()
        .map_err(|e| format!("feed: {}", short(&e)))?;
    let offer = read_feed(&text, &source.key, is_loopback(&source.feed))?;
    let updates = dir.join(FOLDER);
    if !newer(&offer.version, VERSION) {
        // What an earlier look made ready and something newer than it
        // has since replaced.
        let _ = std::fs::remove_dir_all(updates.join("next"));
        return Ok(News::Latest);
    }
    if ready == Some(offer.version.as_str()) || staged(&updates).as_deref() == Some(offer.version.as_str()) {
        return Ok(News::Ready(offer.version));
    }
    std::fs::create_dir_all(&updates).map_err(|e| format!("the folder beside the program: {e}"))?;
    let release = updates.join("release.part");
    let fetched = fetch(&offer, &release, tell);
    let made = fetched.and_then(|()| stage(&release, &updates, &offer.version));
    let _ = std::fs::remove_file(&release);
    made.map(|()| News::Ready(offer.version))
}

/// The version unpacked into `update/next`, if one is, whole.
fn staged(updates: &Path) -> Option<String> {
    let next = updates.join("next");
    let version = std::fs::read_to_string(next.join("version")).ok()?;
    next.join(program_name()?).is_file().then(|| version.trim().to_string())
}

/// The running program's file name (`skanpro.exe`).
fn program_name() -> Option<OsString> {
    std::env::current_exe().ok()?.file_name().map(OsString::from)
}

/// Fetches the release to `to`, checking its size and SHA-256 on the way.
fn fetch(offer: &Offer, to: &Path, tell: &dyn Fn(News)) -> Result<(), String> {
    let mut answer = agent(Duration::from_secs(30 * 60)).get(&offer.url).call().map_err(|e| format!("release: {}", short(&e)))?;
    let mut body = answer.body_mut().with_config().limit(offer.size).reader();
    let mut out = std::fs::File::create(to).map_err(|e| format!("the folder beside the program: {e}"))?;
    let mut hash = Sha256::new();
    let mut done = 0u64;
    let mut told = Instant::now();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let n = body.read(&mut buffer).map_err(|e| format!("release: {}", e.to_string().chars().take(100).collect::<String>()))?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        out.write_all(&buffer[..n]).map_err(|e| format!("writing the release: {e}"))?;
        done += n as u64;
        if told.elapsed() > Duration::from_millis(250) {
            told = Instant::now();
            tell(News::Fetching { version: offer.version.clone(), done, size: offer.size });
        }
    }
    out.sync_all().map_err(|e| format!("writing the release: {e}"))?;
    if done != offer.size {
        return Err(format!("the release is {done} bytes, the feed says {}", offer.size));
    }
    if hash.finalize().as_slice() != offer.sha256 {
        return Err("the release's SHA-256 is not the feed's".into());
    }
    Ok(())
}

/// Unpacks a checked release into `update/next`, whole or not at all.
fn stage(release: &Path, updates: &Path, version: &str) -> Result<(), String> {
    let parts = pack::read_parts(release).ok().flatten().ok_or("the release is not one")?;
    let name = program_name().ok_or("the program has no name")?;
    let making = updates.join("next.new");
    let _ = std::fs::remove_dir_all(&making);
    std::fs::create_dir_all(&making).map_err(|e| format!("unpacking: {e}"))?;
    pack::write_program(release, parts, &making.join(&name)).map_err(|e| format!("unpacking the program: {e}"))?;
    pack::unpack(release, parts, &making.join("shield")).map_err(|e| format!("unpacking Shield's pack: {e}"))?;
    std::fs::write(making.join("version"), version).map_err(|e| format!("unpacking: {e}"))?;
    let next = updates.join("next");
    let _ = std::fs::remove_dir_all(&next);
    std::fs::rename(&making, &next).map_err(|e| format!("unpacking: {e}"))
}

// ----- putting it in place -----

/// What `apply` did, for the trace.
#[derive(Debug, PartialEq, Eq)]
pub struct Applied {
    pub version: String,
    /// Shield's pack could not be swapped while this program runs; the new
    /// one does it.
    pub shield_later: bool,
}

/// Puts the release made ready in `update/next` in place of the running
/// program `exe`, and starts it with `args` and `--after-update --wait-for
/// <pid>`. The caller then closes as it always does. Anything that fails
/// is undone, and this program goes on as it was.
pub fn apply(exe: &Path, args: &[String]) -> Result<Applied, String> {
    let dir = exe.parent().ok_or("the program is in no folder")?;
    let name = exe.file_name().ok_or("the program has no name")?;
    let updates = dir.join(FOLDER);
    let next = updates.join("next");
    let version = std::fs::read_to_string(next.join("version")).map_err(|_| "no update is ready")?.trim().to_string();
    let pid = std::process::id();
    let old = updates.join(format!("old-{pid}-{}", name.to_string_lossy()));
    std::fs::rename(exe, &old).map_err(|e| format!("moving the running program aside: {e}"))?;
    if let Err(e) = std::fs::rename(next.join(name), exe) {
        let _ = std::fs::rename(&old, exe);
        return Err(format!("moving the new program in: {e}"));
    }
    // Shield's pack is read at the start and not held open, but should
    // something hold a file of it, the new program swaps it.
    let shield = dir.join("shield");
    let old_shield = updates.join(format!("old-{pid}-shield"));
    let shield_later = !(swap_folder(&next.join("shield"), &shield, &old_shield));
    let _ = std::fs::write(updates.join("pending"), format!("{VERSION} {version}\n"));
    let mut command = std::process::Command::new(exe);
    command.args(args).arg("--after-update").arg("--wait-for").arg(pid.to_string());
    if let Some(dir) = exe.parent() {
        command.current_dir(dir);
    }
    if let Err(e) = command.spawn() {
        // Back as it was: the running program, its pack, nothing pending.
        if !shield_later {
            let _ = std::fs::rename(&shield, next.join("shield"));
            let _ = std::fs::rename(&old_shield, &shield);
        }
        let _ = std::fs::rename(exe, next.join(name));
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(updates.join("pending"));
        return Err(format!("starting the new program: {e}"));
    }
    Ok(Applied { version, shield_later })
}

/// Puts the folder `new` where `place` is, moving what was there to
/// `aside`. False if nothing changed.
fn swap_folder(new: &Path, place: &Path, aside: &Path) -> bool {
    if !new.is_dir() {
        return false;
    }
    let had = place.exists();
    if had && std::fs::rename(place, aside).is_err() {
        return false;
    }
    if std::fs::rename(new, place).is_err() {
        if had {
            let _ = std::fs::rename(aside, place);
        }
        return false;
    }
    true
}

/// The command line the new program is started with: this one's options,
/// without what it was asked to open (the tabs come back from the session)
/// and with a trace of its own.
pub fn relaunch_args(kept: &[String]) -> Vec<String> {
    let mut out = kept.to_vec();
    if let Some(i) = out.iter().position(|a| a == "--trace") {
        if let Some(file) = out.get_mut(i + 1) {
            let path = PathBuf::from(&*file);
            let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let named = match path.extension() {
                Some(ext) => format!("{stem}-after-update.{}", ext.to_string_lossy()),
                None => format!("{stem}-after-update"),
            };
            *file = path.with_file_name(named).to_string_lossy().into_owned();
        }
    }
    out
}

/// What the new program finishes after an update, before anything reads
/// Shield's pack: the pack, if the old program could not swap it, then
/// the tidying of what the old program left. Also run at every start, for
/// what an earlier one could not delete. Says which version it came from,
/// if this start follows an update.
pub fn finish(dir: &Path) -> Option<String> {
    let updates = dir.join(FOLDER);
    if !updates.is_dir() {
        return None;
    }
    let pending = std::fs::read_to_string(updates.join("pending")).ok();
    if pending.is_some() {
        let aside = updates.join(format!("old-{}-shield", std::process::id()));
        swap_folder(&updates.join("next").join("shield"), &dir.join("shield"), &aside);
        let _ = std::fs::remove_dir_all(updates.join("next"));
        let _ = std::fs::remove_file(updates.join("pending"));
    }
    if let Ok(entries) = std::fs::read_dir(&updates) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("old-") || name == "next.new" || name == "release.part" {
                let path = entry.path();
                // One still in use (an incognito window of the old version
                // runs from it) stays, for a later start.
                let _ = if path.is_dir() { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
            }
        }
    }
    pending.and_then(|p| p.split_whitespace().next().map(str::to_string))
}

/// Waits, at most `most`, for the program with this process id to end,
/// then for the engine it started to let go of the profile in `webview`:
/// a new engine on a profile the old one still holds would not start.
/// Says how long it waited.
pub fn wait_until_gone(pid: u32, webview: &Path, most: Duration) -> Duration {
    let start = Instant::now();
    crate::platform::wait_for_exit(pid, most);
    wait_for_engine(webview, most.saturating_sub(start.elapsed()));
    start.elapsed()
}

/// Waits, at most `most`, until no engine holds the profile's web folder
/// `webview` any more: one of a SKANPro that has just ended may still be
/// winding down. A SKANPro that starts meanwhile would be handed that
/// engine, which is then nobody's child (D-144). How long it waited.
pub fn wait_for_engine(webview: &Path, most: Duration) -> Duration {
    let start = Instant::now();
    // The engine keeps this file open while it runs, and the system deletes
    // it when the engine lets go (Chromium's ProcessSingleton). If nobody
    // holds it, deleting it does no harm: the engine makes a new one.
    let lock = webview.join("EBWebView").join("lockfile");
    while lock.exists() && std::fs::remove_file(&lock).is_err() && start.elapsed() < most {
        std::thread::sleep(Duration::from_millis(50));
    }
    start.elapsed()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A feed as `tools/pack/sign-feed.py` writes one.
    fn feed(key: &ed25519_compact::KeyPair, payload: &str) -> String {
        let signature = key.sk.sign(payload.as_bytes(), None);
        let hex: String = signature.iter().map(|b| format!("{b:02x}")).collect();
        serde_json::json!({ "payload": payload, "signature": hex }).to_string()
    }

    fn key() -> ed25519_compact::KeyPair {
        ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([7u8; 32]))
    }

    fn payload(version: &str, url: &str) -> String {
        let release = serde_json::json!({ "url": url, "size": 1234, "sha256": "ab".repeat(32) });
        serde_json::json!({ "for": "skanpro-update", "version": version, (std::env::consts::OS): release }).to_string()
    }

    #[test]
    fn a_signed_feed_names_its_release() {
        let key = key();
        let public: [u8; 32] = *key.pk;
        let offer = read_feed(&feed(&key, &payload("0.5.0", "https://github.com/a/b/releases/download/v0.5.0/SKANPro-Setup.exe")), &public, false).unwrap();
        assert_eq!(offer.version, "0.5.0");
        assert_eq!(offer.size, 1234);
        assert_eq!(offer.sha256, [0xab; 32]);
    }

    #[test]
    fn a_feed_changed_after_signing_or_signed_by_another_key_is_refused() {
        let key = key();
        let public: [u8; 32] = *key.pk;
        let good = feed(&key, &payload("0.5.0", "https://example.com/r.exe"));
        let changed = good.replace("0.5.0", "9.9.9");
        assert!(read_feed(&changed, &public, false).unwrap_err().contains("does not match"));
        assert!(read_feed(&good, &KEY, false).unwrap_err().contains("does not match"));
        assert!(read_feed("{\"payload\":\"{}\",\"signature\":\"00\"}", &public, false).is_err());
        assert!(read_feed("not json", &public, false).is_err());
    }

    #[test]
    fn a_signed_payload_must_be_for_updates_and_name_a_safe_address() {
        let key = key();
        let public: [u8; 32] = *key.pk;
        let other = serde_json::json!({ "for": "something-else", "version": "0.5.0" }).to_string();
        assert!(read_feed(&feed(&key, &other), &public, false).is_err());
        assert!(read_feed(&feed(&key, &payload("0.5.0", "http://example.com/r.exe")), &public, false).is_err());
        // Plain http only on this computer, and only from a feed on it.
        assert!(read_feed(&feed(&key, &payload("0.5.0", "http://127.0.0.1:8017/r.exe")), &public, false).is_err());
        assert!(read_feed(&feed(&key, &payload("0.5.0", "http://127.0.0.1:8017/r.exe")), &public, true).is_ok());
        assert!(read_feed(&feed(&key, &payload("0.5.0-beta", "https://example.com/r.exe")), &public, false).is_err());
    }

    #[test]
    fn only_a_newer_version_is_taken() {
        assert!(newer("0.4.1", "0.4.0"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0.0", "0.99.99"));
        assert!(!newer("0.4.0", "0.4.0"));
        assert!(!newer("0.3.9", "0.4.0"));
        assert!(!newer("0.5", "0.4.0"));
        assert!(!newer("0.5.0.1", "0.4.0"));
        assert!(!newer("garbage", "0.4.0"));
    }

    #[test]
    fn a_test_key_only_for_a_feed_on_this_computer() {
        let hex = "07".repeat(32);
        assert!(Source::new(Some("http://127.0.0.1:8017/latest.json".into()), Some(hex.clone())).is_ok());
        assert!(Source::new(Some("https://example.com/latest.json".into()), Some(hex.clone())).is_err());
        assert!(Source::new(None, Some(hex)).is_err());
        assert!(Source::new(Some("http://127.0.0.1:8017/latest.json".into()), Some("12".into())).is_err());
        let real = Source::new(None, None).unwrap();
        assert_eq!((real.feed.as_str(), real.key, real.named), (FEED, KEY, false));
    }

    #[test]
    fn the_new_program_gets_a_trace_of_its_own() {
        let kept: Vec<String> = ["--data-dir", "C:/p", "--trace", "out/trace.txt", "--no-updates"].iter().map(|s| s.to_string()).collect();
        let args = relaunch_args(&kept);
        assert_eq!(args[3], PathBuf::from("out").join("trace-after-update.txt").to_string_lossy());
        assert_eq!(args[..3], kept[..3]);
        assert_eq!(args[4], "--no-updates");
    }

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-update-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_release_is_unpacked_whole_and_finished_after_the_swap() {
        let dir = folder("stage");
        let updates = dir.join(FOLDER);
        std::fs::create_dir_all(&updates).unwrap();
        let release = updates.join("release.part");
        std::fs::write(&release, pack::build(b"new program", &[("resources.json", b"{\"new\":1}")])).unwrap();
        stage(&release, &updates, "0.5.0").unwrap();
        assert_eq!(staged(&updates).as_deref(), Some("0.5.0"));
        assert_eq!(std::fs::read(updates.join("next/shield/resources.json")).unwrap(), b"{\"new\":1}");

        // The old program could not swap the pack; the new one does.
        std::fs::create_dir_all(dir.join("shield")).unwrap();
        std::fs::write(dir.join("shield/resources.json"), b"{\"old\":1}").unwrap();
        std::fs::write(updates.join("pending"), "0.4.0 0.5.0\n").unwrap();
        std::fs::write(updates.join("old-1-skanpro.exe"), b"old program").unwrap();
        assert_eq!(finish(&dir).as_deref(), Some("0.4.0"));
        assert_eq!(std::fs::read(dir.join("shield/resources.json")).unwrap(), b"{\"new\":1}");
        assert!(!updates.join("next").exists());
        assert!(!updates.join("pending").exists());
        assert!(!updates.join("old-1-skanpro.exe").exists());
        assert_eq!(finish(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn something_that_is_no_release_is_not_made_ready() {
        let dir = folder("junk");
        let release = dir.join("release.part");
        std::fs::write(&release, b"just some bytes, not a release at all").unwrap();
        assert!(stage(&release, &dir, "0.5.0").is_err());
        assert_eq!(staged(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
