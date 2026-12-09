//! Finding a page's video: what the page script found (`grab.js`) and what
//! the browser saw the page fetch, made into the qualities a person can
//! pick (D-120).

use super::fetch::{Client, Fail};
use serde::Deserialize;
use skanpro_media::offer::{self, Offer};
use skanpro_media::{dash, hls, Seen};
use std::collections::{HashMap, HashSet};
use url::Url;

/// What the page script found. Untrusted: every field is checked again.
#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct Scan {
    pub title: String,
    pub page: String,
    /// The engine's user agent, as the page sees it.
    pub ua: String,
    pub videos: Vec<Tag>,
    pub urls: Vec<Said>,
    pub mpds: Vec<String>,
    /// A video of the page plays under DRM (it holds media keys).
    pub eme: bool,
}

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct Tag {
    pub src: String,
    pub sources: Vec<String>,
    pub w: u32,
    pub h: u32,
    /// Seconds; -1 for a live stream.
    pub dur: f64,
    pub eme: bool,
    pub stream: bool,
    pub playing: bool,
    pub area: f64,
}

#[derive(Deserialize, Default, Debug, Clone)]
#[serde(default)]
pub struct Said {
    pub url: String,
    /// video, source, fetched, meta, script.
    pub how: String,
}

impl Scan {
    /// The page script's answer, as JSON. Kept within bounds whatever the
    /// page made of it.
    pub fn parse(json: &str) -> Option<Self> {
        if json.len() > 12 << 20 {
            return None;
        }
        let mut scan: Scan = serde_json::from_str(json).ok()?;
        scan.title = scan.title.chars().filter(|c| !c.is_control()).take(200).collect();
        // A header's worth: printable ASCII only.
        if scan.ua.len() > 400 || !scan.ua.bytes().all(|b| (0x20..0x7f).contains(&b)) {
            scan.ua.clear();
        }
        scan.videos.truncate(20);
        scan.urls.truncate(60);
        scan.mpds.truncate(4);
        scan.mpds.retain(|m| m.len() < 4 << 20);
        Some(scan)
    }

    /// The video a person means: the one that plays, else the largest.
    pub fn main_video(&self) -> Option<&Tag> {
        self.videos.iter().filter(|v| !v.stream).max_by(|a, b| (a.playing, a.area).partial_cmp(&(b.playing, b.area)).unwrap_or(std::cmp::Ordering::Equal))
    }
}

/// An address the browser saw the page fetch.
#[derive(Clone, Debug, PartialEq)]
pub struct Sighting {
    pub url: String,
    pub seen: Seen,
}

/// An address worth a look.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub url: String,
    pub seen: Seen,
    /// The picture's size and length, when it is the page's video.
    pub size: (u32, u32),
    pub seconds: f64,
}

/// What the person sees in the menu.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Offers(Vec<Offer>),
    /// Found, but under DRM or encrypted: never taken apart.
    Protected,
    /// A live broadcast.
    Live,
    /// YouTube, which is not downloaded (D-121).
    YouTube,
    Nothing,
}

fn web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// The page is YouTube's own.
pub fn on_youtube(page: &str) -> bool {
    Url::parse(page).ok().and_then(|u| u.host_str().map(skanpro_media::is_youtube_host)).unwrap_or(false)
}

/// The addresses to look at, manifests first, then files the page plays,
/// then files only named in its scripts.
pub fn candidates(scan: &Scan, sightings: &[Sighting]) -> Vec<Candidate> {
    let main = scan.main_video();
    let size_of = |url: &str| -> ((u32, u32), f64) {
        match main.filter(|m| m.src == url || m.sources.iter().any(|s| s == url)) {
            Some(m) => ((m.w, m.h), m.dur.max(0.0)),
            None => ((0, 0), 0.0),
        }
    };
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |url: &str, kind: Seen, out: &mut Vec<Candidate>| {
        if !web(url) || url.len() > 4096 || !seen.insert(url.to_string()) {
            return;
        }
        let (size, seconds) = size_of(url);
        out.push(Candidate { url: url.to_string(), seen: kind, size, seconds });
    };
    // Manifests: what the browser saw (newest first), what the page fetched or names.
    for s in sightings.iter().rev().filter(|s| matches!(s.seen, Seen::Hls | Seen::Dash)) {
        push(&s.url, s.seen, &mut out);
    }
    for said in &scan.urls {
        if let Some(kind @ (Seen::Hls | Seen::Dash)) = skanpro_media::classify(&said.url, false) {
            push(&said.url, kind, &mut out);
        }
    }
    // Files the page plays.
    for s in sightings.iter().rev().filter(|s| matches!(s.seen, Seen::File(_))) {
        push(&s.url, s.seen, &mut out);
    }
    for said in scan.urls.iter().filter(|s| matches!(s.how.as_str(), "video" | "source" | "meta")) {
        let kind = skanpro_media::classify(&said.url, true).unwrap_or(Seen::File(""));
        if kind != Seen::YouTube {
            push(&said.url, kind, &mut out);
        }
    }
    // Files named in scripts: a few.
    let named: Vec<&Said> = scan.urls.iter().filter(|s| s.how == "script").collect();
    for said in named.into_iter().take(4) {
        if let Some(kind @ Seen::File(_)) = skanpro_media::classify(&said.url, true) {
            push(&said.url, kind, &mut out);
        }
    }
    out.truncate(16);
    // A YouTube player in the page (an embedded video): said when nothing
    // else is found.
    if let Some(s) = sightings.iter().find(|s| s.seen == Seen::YouTube) {
        push(&s.url, Seen::YouTube, &mut out);
    }
    out
}

/// What was found where: offers, and whether something was protected or live.
#[derive(Default)]
struct Tally {
    offers: Vec<Offer>,
    protected: bool,
    live: bool,
}

/// Fetch and read what the candidates are, in parallel, and say what can be
/// downloaded. `page`: the page's address (inline manifests are relative
/// to it).
pub fn resolve(client: &Client, scan: &Scan, candidates: &[Candidate]) -> Outcome {
    if on_youtube(&scan.page) {
        return Outcome::YouTube;
    }
    // A page whose video holds media keys plays under DRM: nothing of it
    // is taken, whatever else is found.
    if scan.eme || scan.videos.iter().any(|v| v.eme) {
        return Outcome::Protected;
    }
    let main_size = scan.main_video().map_or((0, 0), |m| (m.w, m.h));
    let tallies: Vec<Tally> = std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for c in candidates.iter().take(12) {
            handles.push(scope.spawn(move || look(client, c, main_size)));
        }
        let page = Url::parse(&scan.page).ok();
        let mut inline = Tally::default();
        if let Some(page) = page {
            for text in &scan.mpds {
                if let Ok(m) = dash::parse(text, &page) {
                    take_dash(&mut inline, &m);
                }
            }
        }
        let mut all: Vec<Tally> = handles.into_iter().filter_map(|h| h.join().ok()).collect();
        all.push(inline);
        all
    });
    let mut offers = Vec::new();
    let (mut protected, mut live) = (false, false);
    for t in tallies {
        offers.extend(t.offers);
        protected |= t.protected;
        live |= t.live;
    }
    // Only what is downloaded from the web, never what a manifest points
    // elsewhere (`data:`, `file:`).
    offers.retain(|o| o.urls().all(web));
    if !offers.is_empty() {
        let mut offers = offer::tidy(offers);
        // The menu stays short: the eight largest pictures and the sound.
        let sound = offers.iter().position(Offer::audio_only).map(|i| offers.remove(i));
        offers.truncate(8);
        offers.extend(sound);
        return Outcome::Offers(offers);
    }
    if protected {
        Outcome::Protected
    } else if live {
        Outcome::Live
    } else if candidates.iter().any(|c| c.seen == Seen::YouTube) {
        Outcome::YouTube
    } else {
        Outcome::Nothing
    }
}

fn take_dash(t: &mut Tally, m: &dash::Manifest) {
    if m.live {
        t.live = true;
        return;
    }
    let videos: Vec<&dash::Representation> = m.representations.iter().filter(|r| r.kind == dash::Kind::Video).collect();
    if !videos.is_empty() && videos.iter().all(|r| r.protected) {
        t.protected = true;
    }
    t.offers.extend(offer::from_dash(m));
}

/// One candidate: fetched and read.
fn look(client: &Client, c: &Candidate, main_size: (u32, u32)) -> Tally {
    let mut t = Tally::default();
    match c.seen {
        Seen::YouTube => {}
        Seen::Hls => {
            let Ok((at, text)) = client.text(&c.url, 4 << 20) else { return t };
            let Ok(base) = Url::parse(&at) else { return t };
            match hls::parse(&text, &base) {
                Some(hls::Playlist::Master(master)) => {
                    if master.protected {
                        t.protected = true;
                        return t;
                    }
                    let mut wanted: Vec<String> = master.variants.iter().map(|v| v.uri.clone()).collect();
                    wanted.extend(master.renditions.iter().filter_map(|r| r.uri.clone()));
                    wanted.dedup();
                    wanted.truncate(32);
                    let medias: HashMap<String, hls::Media> = std::thread::scope(|scope| {
                        let chunks: Vec<Vec<String>> = wanted.chunks(wanted.len().div_ceil(6).max(1)).map(<[String]>::to_vec).collect();
                        let handles: Vec<_> = chunks
                            .into_iter()
                            .map(|chunk| {
                                scope.spawn(move || {
                                    chunk
                                        .into_iter()
                                        .filter_map(|uri| {
                                            let (at, text) = client.text(&uri, 8 << 20).ok()?;
                                            match hls::parse(&text, &Url::parse(&at).ok()?)? {
                                                hls::Playlist::Media(m) => Some((uri, m)),
                                                hls::Playlist::Master(_) => None,
                                            }
                                        })
                                        .collect::<Vec<_>>()
                                })
                            })
                            .collect();
                        handles.into_iter().filter_map(|h| h.join().ok()).flatten().collect()
                    });
                    t.protected = medias.values().any(|m| m.protected);
                    t.live = medias.values().any(|m| m.live);
                    t.offers = offer::from_hls(&master, &medias);
                }
                Some(hls::Playlist::Media(media)) => {
                    t.protected = media.protected;
                    t.live = media.live;
                    let size = if c.size != (0, 0) { c.size } else { main_size };
                    t.offers.extend(offer::from_media(&media, size));
                }
                None => {}
            }
        }
        Seen::Dash => {
            let Ok((at, text)) = client.text(&c.url, 16 << 20) else { return t };
            let Ok(base) = Url::parse(&at) else { return t };
            if let Ok(m) = dash::parse(&text, &base) {
                take_dash(&mut t, &m);
            }
        }
        Seen::File(ending) => {
            let probe = match client.probe(&c.url) {
                Ok(p) => p,
                Err(Fail::Forbidden) | Err(_) => return t,
            };
            let ending = match probe.mime.as_str() {
                "video/mp4" => "mp4",
                "video/webm" => "webm",
                "video/quicktime" => "mov",
                "video/x-matroska" => "mkv",
                "video/ogg" => "ogv",
                "video/x-m4v" => "m4v",
                // A server that does not say what it sends: the address does.
                "" | "application/octet-stream" | "binary/octet-stream" if !ending.is_empty() => ending,
                _ => return t,
            };
            // A file of a few kilobytes is an icon or an advertisement's
            // pixel, not a video.
            if probe.length != 0 && probe.length < 64 << 10 {
                return t;
            }
            t.offers.push(offer::file(&c.url, probe.length, ending, c.size, c.seconds));
        }
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_scripts_answer_is_kept_within_bounds() {
        let json = format!(
            r#"{{"title":"A\u0007 video","page":"https://example.com/v","videos":[{{"src":"blob:https://example.com/x","w":1920,"h":1080,"dur":60,"playing":true,"area":5000}}],"urls":[{}],"mpds":[],"eme":false,"extra":1}}"#,
            (0..100).map(|i| format!(r#"{{"url":"https://example.com/{i}.m3u8","how":"fetched"}}"#)).collect::<Vec<_>>().join(",")
        );
        let scan = Scan::parse(&json).expect("parses");
        assert_eq!(scan.title, "A video");
        assert_eq!(scan.urls.len(), 60);
        assert_eq!(scan.main_video().map(|v| v.h), Some(1080));
        assert!(Scan::parse("[1,2]").is_none());
    }

    #[test]
    fn manifests_come_first_then_files_and_no_address_twice() {
        let scan = Scan {
            page: "https://news.example.com/a".into(),
            videos: vec![Tag { src: "https://cdn.example.com/clip.mp4".into(), w: 1280, h: 720, dur: 30.0, playing: true, area: 1.0, ..Tag::default() }],
            urls: vec![
                Said { url: "https://cdn.example.com/clip.mp4".into(), how: "video".into() },
                Said { url: "https://cdn.example.com/hls/master.m3u8".into(), how: "fetched".into() },
                Said { url: "javascript:alert(1)".into(), how: "meta".into() },
                Said { url: "https://ads.example.com/a.mp4".into(), how: "script".into() },
            ],
            ..Scan::default()
        };
        let sightings = vec![
            Sighting { url: "https://cdn.example.com/hls/master.m3u8".into(), seen: Seen::Hls },
            Sighting { url: "https://frame.example.net/v.mpd".into(), seen: Seen::Dash },
        ];
        let c = candidates(&scan, &sightings);
        let urls: Vec<&str> = c.iter().map(|c| c.url.as_str()).collect();
        assert_eq!(urls, ["https://frame.example.net/v.mpd", "https://cdn.example.com/hls/master.m3u8", "https://cdn.example.com/clip.mp4", "https://ads.example.com/a.mp4"]);
        assert_eq!(c[2].size, (1280, 720));
        assert_eq!(c[2].seconds, 30.0);
    }

    #[test]
    fn youtube_and_drm_are_answered_without_fetching_anything() {
        let client = Client::new(Default::default());
        let scan = Scan { page: "https://www.youtube.com/watch?v=x".into(), ..Scan::default() };
        assert_eq!(resolve(&client, &scan, &[]), Outcome::YouTube);
        let scan = Scan { page: "https://tv.example.com/film".into(), eme: true, ..Scan::default() };
        let c = vec![Candidate { url: "https://tv.example.com/m.mpd".into(), seen: Seen::Dash, size: (0, 0), seconds: 0.0 }];
        assert_eq!(resolve(&client, &scan, &c), Outcome::Protected);
        let scan = Scan { page: "https://blog.example.com/".into(), ..Scan::default() };
        let c = vec![Candidate { url: "https://www.youtube.com/embed/x".into(), seen: Seen::YouTube, size: (0, 0), seconds: 0.0 }];
        assert_eq!(resolve(&client, &scan, &c), Outcome::YouTube);
    }
}
