//! The new tab page's picture (D-081): none, one the person chose, Bing's
//! picture of the day, or the picture of a theme from the store (D-082).
//!
//! The picture is served to our own pages at an address nobody can guess
//! (`/wallpaper/<token>`, a fresh token for every picture), which only our
//! pages learn, through their boot data. So a web page cannot tell whether
//! there is one, let alone what it shows.
//!
//! The day's picture is asked of Bing only when the person chose it: Bing
//! then sees this computer's address every few hours. The person's own
//! picture never leaves the computer.

use crate::trace;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Where Bing tells of its picture of the day.
const BING: &str = "https://www.bing.com/HPImageArchive.aspx?format=js&idx=0&n=1";
/// How often the day's picture is looked for: Bing changes it once a day,
/// at a time that depends on the market.
const LOOK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failed look (no connection), the next one.
const RETRY: Duration = Duration::from_secs(30 * 60);
/// The first look waits a little: a start has better things to do.
const FIRST_LOOK: Duration = Duration::from_secs(3);
const MOST_FEED: u64 = 64 * 1024;
/// Bing's pictures are 0.3 MB (1920 × 1080) to 3 MB (UHD).
const MOST_PICTURE: u64 = 16 * 1024 * 1024;
/// The person's own picture, as the settings page made it: a JPEG at most
/// the size of the screen.
pub const MOST_OWN: usize = 12 * 1024 * 1024;

/// Which picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Daily,
    Own,
    /// A store theme's (D-082).
    Theme,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Own => "own",
            Self::Theme => "theme",
        }
    }
}

/// Who took the day's picture, and where to read about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Credit {
    pub text: String,
    /// Only one of Bing's own pages.
    pub link: Option<String>,
}

/// What the worker (or the disk) has for the window.
#[derive(Debug)]
pub enum News {
    /// A picture to show, and for the day's, its credit.
    Picture(Kind, Arc<[u8]>, Option<Credit>),
    /// There is no picture of this kind (the person's was never chosen,
    /// or its file has gone).
    None(Kind),
    /// A look for the day's picture failed, and why (for the trace).
    Failed(String),
}

// ----- serving it to our pages -----

struct Served {
    token: String,
    mime: &'static str,
    bytes: Arc<[u8]>,
}

static SERVED: Mutex<Option<Served>> = Mutex::new(None);

/// What kind of picture these bytes are, for the page that shows them;
/// None for anything else.
pub fn mime(bytes: &[u8]) -> Option<&'static str> {
    use image::ImageFormat::*;
    Some(match image::guess_format(bytes).ok()? {
        Jpeg => "image/jpeg",
        Png => "image/png",
        WebP => "image/webp",
        Gif => "image/gif",
        Bmp => "image/bmp",
        _ => return None,
    })
}

/// Serve this picture from now on, in place of any other (`None`, or not
/// a picture: no picture). The answer is the address our pages show it at.
pub fn serve(bytes: Option<Arc<[u8]>>) -> Option<String> {
    let served = bytes.and_then(|bytes| Some(Served { token: token(), mime: mime(&bytes)?, bytes }));
    let path = served.as_ref().map(|s| format!("/wallpaper/{}", s.token));
    *SERVED.lock().unwrap_or_else(|e| e.into_inner()) = served;
    path
}

/// The picture at this address (`/wallpaper/<token>`), if it is the one
/// being served, and what kind of picture it is.
pub fn served(path: &str) -> Option<(&'static str, Arc<[u8]>)> {
    let token = path.strip_prefix("/wallpaper/")?;
    let served = SERVED.lock().unwrap_or_else(|e| e.into_inner());
    served.as_ref().filter(|s| s.token == token).map(|s| (s.mime, s.bytes.clone()))
}

/// 128 bits nobody outside this process can foresee: the standard
/// library's hasher keys come from the system's random source.
pub(crate) fn token() -> String {
    use std::hash::{BuildHasher, Hasher};
    let state = std::collections::hash_map::RandomState::new();
    let half = |n: u64| {
        let mut h = state.build_hasher();
        h.write_u64(n);
        h.finish()
    };
    format!("{:016x}{:016x}", half(1), half(2))
}

// ----- the person's own picture -----

pub fn own_file(dir: &Path) -> PathBuf {
    dir.join("own.jpg")
}

/// The picture the settings page made of the file the person chose: a
/// `data:image/jpeg;base64,...` address. Only a JPEG, and not too big.
pub fn from_data_address(text: &str) -> Result<Vec<u8>, String> {
    use base64::Engine;
    let data = text.strip_prefix("data:image/jpeg;base64,").ok_or("not a JPEG data address")?;
    if data.len() > MOST_OWN / 3 * 4 + 4 {
        return Err("too big".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| format!("not base64: {e}"))?;
    if !is_jpeg(&bytes) {
        return Err("not a JPEG".into());
    }
    Ok(bytes)
}

fn is_jpeg(bytes: &[u8]) -> bool {
    bytes.len() > 128 && bytes.starts_with(&[0xFF, 0xD8, 0xFF])
}

/// Keep the person's picture, on a thread of its own (a disk may be
/// asleep).
pub fn keep_own(dir: PathBuf, bytes: Arc<[u8]>) {
    std::thread::spawn(move || {
        if let Err(e) = skanpro_core::paths::write_atomic(&own_file(&dir), &bytes) {
            trace::note(&format!("wallpaper-failed\tkeeping the picture: {e}"));
        }
    });
}

/// Read the person's picture, on a thread of its own; `tell` hears it.
pub fn read_own(dir: PathBuf, tell: impl FnOnce(News) + Send + 'static) {
    std::thread::spawn(move || {
        tell(match std::fs::read(own_file(&dir)) {
            Ok(bytes) if is_jpeg(&bytes) && bytes.len() <= MOST_OWN => News::Picture(Kind::Own, bytes.into(), None),
            _ => News::None(Kind::Own),
        });
    });
}

// ----- a store theme's picture (D-082) -----

/// Kept without a name for its kind: it is whatever picture the theme had.
pub fn theme_file(dir: &Path) -> PathBuf {
    dir.join("theme")
}

/// A theme's picture as SKANPro takes it: a picture a page can show, not
/// too big.
fn theme_picture(bytes: Vec<u8>) -> Option<Vec<u8>> {
    (bytes.len() as u64 <= crate::ext::theme::MOST_PICTURE && mime(&bytes).is_some()).then_some(bytes)
}

/// Keep the picture of the theme just chosen (`from`, in its unpacked
/// package; None: it has none), on a thread of its own, then show it, and
/// take the package's folder away: SKANPro keeps nothing else of a theme.
pub fn keep_theme(dir: PathBuf, from: Option<PathBuf>, package: PathBuf, tell: impl FnOnce(News) + Send + 'static) {
    std::thread::spawn(move || {
        let file = theme_file(&dir);
        let bytes = from.and_then(|from| std::fs::read(from).ok()).and_then(theme_picture);
        let news = match bytes {
            Some(bytes) => {
                let _ = std::fs::create_dir_all(&dir);
                match skanpro_core::paths::write_atomic(&file, &bytes) {
                    Ok(()) => News::Picture(Kind::Theme, bytes.into(), None),
                    Err(e) => {
                        trace::note(&format!("wallpaper-failed\tkeeping the theme's picture: {e}"));
                        News::None(Kind::Theme)
                    }
                }
            }
            None => {
                let _ = std::fs::remove_file(&file);
                News::None(Kind::Theme)
            }
        };
        // The package goes, and so does the theme's folder of packages
        // when that leaves it empty (`remove_dir` takes only an empty one).
        let _ = std::fs::remove_dir_all(&package);
        if let Some(home) = package.parent() {
            let _ = std::fs::remove_dir(home);
        }
        tell(news);
    });
}

/// Read the store theme's picture, on a thread of its own.
pub fn read_theme(dir: PathBuf, tell: impl FnOnce(News) + Send + 'static) {
    std::thread::spawn(move || {
        tell(match std::fs::read(theme_file(&dir)).ok().and_then(theme_picture) {
            Some(bytes) => News::Picture(Kind::Theme, bytes.into(), None),
            None => News::None(Kind::Theme),
        });
    });
}

/// The theme is no longer used: its picture goes.
pub fn drop_theme(dir: PathBuf) {
    std::thread::spawn(move || {
        let _ = std::fs::remove_file(theme_file(&dir));
    });
}

// ----- the day's picture -----

/// What Bing says of today's picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Day {
    /// `20261208`.
    pub day: String,
    /// The picture's address.
    pub image: String,
    pub credit: Credit,
}

/// What is kept beside the picture: the day it is of, and when Bing was
/// last asked.
#[derive(Debug, Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    day: Day,
    /// Seconds since 1970.
    asked: u64,
}

/// The address of Bing's feed for a language of ours. Bing has no
/// Vietnamese market: it answers with its "rest of the world" picture,
/// with words in English.
pub fn feed_for(lang: &str) -> String {
    let market = match lang {
        "vi" => "vi-VN",
        _ => "en-US",
    };
    format!("{BING}&mkt={market}")
}

/// Read Bing's answer (`feed`: where it came from, which the picture's
/// address must stay on). `wide`: the screen is bigger than 1920 × 1080,
/// and gets the UHD picture.
pub fn read_feed(text: &str, feed: &str, wide: bool) -> Result<Day, String> {
    let answer: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("feed: {e}"))?;
    let first = answer.get("images").and_then(|i| i.get(0)).ok_or("feed: no picture")?;
    let field = |name: &str| first.get(name).and_then(serde_json::Value::as_str).unwrap_or("").trim();
    let day = field("startdate");
    if day.len() != 8 || !day.bytes().all(|b| b.is_ascii_digit()) {
        return Err("feed: no date".into());
    }
    // A path on the feed's own server: `/th?id=OHR.Name_ROW123`.
    let base = field("urlbase");
    if !base.starts_with('/') || base.starts_with("//") || base.len() > 300 || base.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return Err("feed: the picture's address is not Bing's".into());
    }
    let feed = url::Url::parse(feed).map_err(|e| format!("feed: {e}"))?;
    let size = if wide { "UHD" } else { "1920x1080" };
    let image = feed.join(&format!("{base}_{size}.jpg")).map_err(|e| format!("feed: {e}"))?;
    if image.scheme() != feed.scheme() || image.host_str() != feed.host_str() || image.port() != feed.port() {
        return Err("feed: the picture's address is not Bing's".into());
    }
    let text: String = field("copyright").chars().filter(|c| !c.is_control()).take(300).collect();
    let link = url::Url::parse(field("copyrightlink")).ok().filter(|link| {
        let bing = link.scheme() == "https" && matches!(link.host_str(), Some("www.bing.com" | "bing.com"));
        let local = crate::update::is_loopback(feed.as_str()) && link.host_str() == feed.host_str();
        bing || local
    });
    Ok(Day { day: day.to_string(), image: image.to_string(), credit: Credit { text, link: link.map(String::from) } })
}

pub struct Daily {
    /// Dropped with the worker: the thread ends at its next wake.
    _stop: Sender<()>,
}

impl Daily {
    /// Starts the worker that keeps the day's picture in `dir`; `tell`
    /// hears of it, on the worker's thread. What `dir` holds already is
    /// told first.
    pub fn start(dir: PathBuf, feed: String, wide: bool, tell: impl Fn(News) + Send + 'static) -> Self {
        let (stop, stopped) = channel::<()>();
        let _ = std::thread::Builder::new().name("wallpaper".into()).spawn(move || {
            let mut kept = read_kept(&dir);
            if let Some((day, bytes)) = &kept {
                tell(News::Picture(Kind::Daily, bytes.clone(), Some(day.day.credit.clone())));
            }
            let since = kept.as_ref().map_or(LOOK_EVERY, |(day, _)| Duration::from_secs(now().saturating_sub(day.asked)));
            let mut wait = LOOK_EVERY.saturating_sub(since).max(FIRST_LOOK);
            loop {
                match stopped.recv_timeout(wait) {
                    Err(RecvTimeoutError::Timeout) => {}
                    _ => return,
                }
                wait = match look(&dir, &feed, wide, kept.as_ref().map(|(k, _)| &k.day)) {
                    Ok(Some((day, bytes))) => {
                        trace::note(&format!("wallpaper-daily\t{}\t{}", day.day, bytes.len()));
                        tell(News::Picture(Kind::Daily, bytes.clone(), Some(day.credit.clone())));
                        kept = Some((Kept { day, asked: now() }, bytes));
                        LOOK_EVERY
                    }
                    Ok(None) => {
                        trace::note("wallpaper-same");
                        LOOK_EVERY
                    }
                    Err(why) => {
                        trace::note(&format!("wallpaper-failed\t{why}"));
                        tell(News::Failed(why));
                        RETRY
                    }
                };
            }
        });
        Self { _stop: stop }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn read_kept(dir: &Path) -> Option<(Kept, Arc<[u8]>)> {
    let kept: Kept = serde_json::from_slice(&std::fs::read(dir.join("daily.json")).ok()?).ok()?;
    let bytes = std::fs::read(dir.join("daily.jpg")).ok().filter(|b| is_jpeg(b))?;
    Some((kept, bytes.into()))
}

/// A new day's picture: what Bing says of it, and the picture.
type NewDay = Option<(Day, Arc<[u8]>)>;

/// One look: Bing's feed, and the picture if it is not the one kept.
fn look(dir: &Path, feed: &str, wide: bool, kept: Option<&Day>) -> Result<NewDay, String> {
    let agent = crate::update::agent(Duration::from_secs(60));
    let text = agent
        .get(feed)
        .call()
        .map_err(|e| format!("feed: {}", crate::update::short(&e)))?
        .body_mut()
        .with_config()
        .limit(MOST_FEED)
        .read_to_string()
        .map_err(|e| format!("feed: {}", crate::update::short(&e)))?;
    let day = read_feed(&text, feed, wide)?;
    let save_asked = |day: &Day| {
        let kept = Kept { day: day.clone(), asked: now() };
        let _ = skanpro_core::paths::write_atomic(&dir.join("daily.json"), serde_json::to_string(&kept).unwrap_or_default().as_bytes());
    };
    if kept.is_some_and(|k| k.image == day.image) {
        save_asked(&day);
        return Ok(None);
    }
    let bytes = agent
        .get(&day.image)
        .call()
        .map_err(|e| format!("picture: {}", crate::update::short(&e)))?
        .body_mut()
        .with_config()
        .limit(MOST_PICTURE)
        .read_to_vec()
        .map_err(|e| format!("picture: {}", crate::update::short(&e)))?;
    if !is_jpeg(&bytes) {
        return Err("picture: not a JPEG".into());
    }
    skanpro_core::paths::write_atomic(&dir.join("daily.jpg"), &bytes).map_err(|e| format!("keeping the picture: {e}"))?;
    save_asked(&day);
    Ok(Some((day, bytes.into())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"{"images":[{"startdate":"20261208","fullstartdate":"202612080800","enddate":"20261209",
        "url":"/th?id=OHR.LaplandTree_ROW9085813836_1920x1080.jpg&rf=LaDigue_1920x1080.jpg&pid=hp",
        "urlbase":"/th?id=OHR.LaplandTree_ROW9085813836",
        "copyright":"Snow-covered forest under the Northern Lights, Levi, Lapland, Finland (© Roberto Moiola/Getty Images)",
        "copyrightlink":"https://www.bing.com/search?q=Finnish+Lapland&form=hpcapt","title":"Info","hsh":"62a69b69e111e36572d1074b233bbb10"}],
        "tooltips":{"loading":"Loading..."}}"#;

    #[test]
    fn bings_answer_gives_the_picture_its_credit_and_its_day() {
        let day = read_feed(ANSWER, &feed_for("vi"), false).unwrap();
        assert_eq!(day.day, "20261208");
        assert_eq!(day.image, "https://www.bing.com/th?id=OHR.LaplandTree_ROW9085813836_1920x1080.jpg");
        assert!(day.credit.text.starts_with("Snow-covered forest"), "{}", day.credit.text);
        assert_eq!(day.credit.link.as_deref(), Some("https://www.bing.com/search?q=Finnish+Lapland&form=hpcapt"));
        let wide = read_feed(ANSWER, &feed_for("en"), true).unwrap();
        assert_eq!(wide.image, "https://www.bing.com/th?id=OHR.LaplandTree_ROW9085813836_UHD.jpg");
        assert!(feed_for("vi").ends_with("&mkt=vi-VN") && feed_for("en").ends_with("&mkt=en-US"));
    }

    #[test]
    fn the_picture_comes_from_bing_and_the_credit_leads_only_to_bing() {
        for base in ["//evil.example/x", "https://evil.example/x", "/x y", "/x\\y", "th?id=x", ""] {
            let answer = ANSWER.replace("/th?id=OHR.LaplandTree_ROW9085813836\"", &format!("{base}\""));
            assert!(read_feed(&answer, &feed_for("vi"), false).is_err(), "{base}");
        }
        for link in ["http://www.bing.com/search?q=x", "https://evil.example/", "javascript:alert(1)", "https://bing.com.evil.example/"] {
            let answer = ANSWER.replace("https://www.bing.com/search?q=Finnish+Lapland&form=hpcapt", link);
            assert_eq!(read_feed(&answer, &feed_for("vi"), false).unwrap().credit.link, None, "{link}");
        }
        assert!(read_feed(&ANSWER.replace("20261208", "today"), &feed_for("vi"), false).is_err());
        assert!(read_feed("{}", &feed_for("vi"), false).is_err());
        assert!(read_feed("<html>", &feed_for("vi"), false).is_err());
        // A feed for the tests, on this computer: its pictures are there too.
        let local = read_feed(&ANSWER.replace("https://www.bing.com/search", "http://127.0.0.1:8123/search"), "http://127.0.0.1:8123/feed", false).unwrap();
        assert_eq!(local.image, "http://127.0.0.1:8123/th?id=OHR.LaplandTree_ROW9085813836_1920x1080.jpg");
        assert!(local.credit.link.is_some());
    }

    #[test]
    fn only_the_picture_being_served_is_served_and_only_at_its_own_address() {
        let one: Arc<[u8]> = vec![0xFF, 0xD8, 0xFF, 1].into();
        let path = serve(Some(one.clone())).unwrap();
        assert!(path.starts_with("/wallpaper/") && path.len() == "/wallpaper/".len() + 32, "{path}");
        assert_eq!(served(&path), Some(("image/jpeg", one.clone())));
        assert_eq!(served("/wallpaper/0000000000000000000000000000000"), None);
        assert_eq!(served(&format!("{path}.jpg")), None);
        assert_eq!(served("/wallpaper/"), None);
        let next = serve(Some(one)).unwrap();
        assert_ne!(next, path, "a new picture, a new address");
        assert_eq!(served(&path), None);
        assert_eq!(serve(None), None);
        assert_eq!(served(&next), None);
        // A store theme's picture is served as what it is; what is not a
        // picture is not served at all.
        let png: Arc<[u8]> = b"\x89PNG\r\n\x1a\n0000".to_vec().into();
        let at = serve(Some(png)).unwrap();
        assert_eq!(served(&at).map(|(mime, _)| mime), Some("image/png"));
        assert_eq!(serve(Some(b"<svg onload=alert(1)>".to_vec().into())), None);
        assert_eq!(served(&at), None);
    }

    #[test]
    fn the_settings_page_hands_over_a_jpeg_and_nothing_else() {
        use base64::Engine;
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0];
        jpeg.resize(400, 7);
        let address = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(&jpeg));
        assert_eq!(from_data_address(&address).unwrap(), jpeg);
        let png = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&jpeg));
        assert!(from_data_address(&png).is_err());
        let not_jpeg = format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode([7u8; 400]));
        assert!(from_data_address(&not_jpeg).is_err());
        assert!(from_data_address("data:image/jpeg;base64,!!!").is_err());
        assert!(from_data_address(&format!("data:image/jpeg;base64,{}", "A".repeat(MOST_OWN / 3 * 4 + 8))).is_err());
    }

    #[test]
    fn what_is_kept_is_read_back_and_a_broken_picture_is_not() {
        let dir = std::env::temp_dir().join(format!("skanpro-wallpaper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let day = read_feed(ANSWER, &feed_for("vi"), false).unwrap();
        std::fs::write(dir.join("daily.json"), serde_json::to_string(&Kept { day: day.clone(), asked: 5 }).unwrap()).unwrap();
        assert!(read_kept(&dir).is_none(), "no picture yet");
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpeg.resize(1000, 0);
        std::fs::write(dir.join("daily.jpg"), &jpeg).unwrap();
        let (kept, bytes) = read_kept(&dir).unwrap();
        assert_eq!((kept.day, kept.asked, bytes.len()), (day, 5, 1000));
        std::fs::write(dir.join("daily.jpg"), b"<html>not a picture</html>").unwrap();
        assert!(read_kept(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_themes_picture_is_kept_and_the_rest_of_its_package_goes() {
        let root = std::env::temp_dir().join(format!("skanpro-theme-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (dir, home) = (root.join("wallpaper"), root.join("extensions").join("abcdefghijklmnopabcdefghijklmnop"));
        let keep = |from: Option<PathBuf>, package: PathBuf| {
            let (said, heard) = std::sync::mpsc::channel();
            keep_theme(dir.clone(), from, package, move |news| said.send(news).unwrap());
            heard.recv_timeout(std::time::Duration::from_secs(10)).unwrap()
        };
        // A package with a picture: the picture is kept, the package and
        // the folder it leaves empty go.
        let package = home.join("1.0");
        std::fs::create_dir_all(package.join("images")).unwrap();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.resize(500, 7);
        std::fs::write(package.join("images/ntp.png"), &png).unwrap();
        let news = keep(Some(package.join("images/ntp.png")), package.clone());
        assert!(matches!(news, News::Picture(Kind::Theme, ref bytes, None) if bytes.len() == 500));
        assert_eq!(std::fs::read(theme_file(&dir)).unwrap(), png);
        assert!(!home.exists(), "the package and its emptied folder are gone");
        // Another version still there keeps the folder.
        let (old, new) = (home.join("0.9"), home.join("1.1"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(new.join("ntp.svg"), b"<svg/>").unwrap();
        // A picture that is none (SVG) is not kept, and the one before goes.
        let news = keep(Some(new.join("ntp.svg")), new.clone());
        assert!(matches!(news, News::None(Kind::Theme)));
        assert!(!theme_file(&dir).exists() && !new.exists() && old.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
