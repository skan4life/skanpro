//! HLS playlists (RFC 8216 and its second edition): a master playlist
//! lists the qualities (variants) and the separate sound tracks
//! (renditions); a media playlist lists one track's pieces.

use crate::{Part, Track, Wrapping};
use url::Url;

#[derive(Clone, Debug, PartialEq)]
pub struct Variant {
    pub uri: String,
    /// Peak bits a second, and the average when the playlist says.
    pub bandwidth: u64,
    pub average: Option<u64>,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f32>,
    pub codecs: String,
    /// The sound renditions' group.
    pub audio: Option<String>,
    /// `PQ` or `HLG`: high dynamic range.
    pub hdr: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rendition {
    pub audio: bool,
    pub group: String,
    pub name: String,
    pub language: Option<String>,
    pub default: bool,
    /// None: the sound is inside the variant's own pieces.
    pub uri: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Master {
    pub variants: Vec<Variant>,
    pub renditions: Vec<Rendition>,
    /// A session key: every variant is encrypted.
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub part: Part,
    pub seconds: f64,
    /// Which init piece (`EXT-X-MAP`) goes with it.
    pub map: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub segments: Vec<Segment>,
    pub maps: Vec<Part>,
    /// Still being broadcast: no end yet.
    pub live: bool,
    /// Encrypted (any `EXT-X-KEY` but `METHOD=NONE`).
    pub protected: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Playlist {
    Master(Master),
    Media(Media),
}

/// The attributes of a tag: `KEY=VALUE,KEY="quoted, value"`.
pub fn attributes(list: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = list.trim();
    while !rest.is_empty() {
        let Some(eq) = rest.find('=') else { break };
        let key = rest[..eq].trim().to_ascii_uppercase();
        rest = &rest[eq + 1..];
        let value;
        if let Some(stripped) = rest.strip_prefix('"') {
            let end = stripped.find('"').unwrap_or(stripped.len());
            value = stripped[..end].to_string();
            rest = stripped.get(end + 1..).unwrap_or("");
            rest = rest.trim_start_matches(|c: char| c != ',');
        } else {
            let end = rest.find(',').unwrap_or(rest.len());
            value = rest[..end].trim().to_string();
            rest = &rest[end..];
        }
        rest = rest.strip_prefix(',').unwrap_or(rest).trim_start();
        out.push((key, value));
    }
    out
}

fn get<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn resolve(base: &Url, uri: &str) -> Option<String> {
    let u = base.join(uri.trim()).ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.to_string())
}

/// `n[@o]`: a length, and where it starts (else where the last ended).
fn byte_range(value: &str, previous_end: Option<u64>) -> Option<(u64, u64)> {
    let (length, start) = match value.split_once('@') {
        Some((l, o)) => (l.trim().parse().ok()?, o.trim().parse().ok()?),
        None => (value.trim().parse().ok()?, previous_end.unwrap_or(0)),
    };
    Some((start, length))
}

/// Read a playlist that came from `base`. None: not a playlist.
pub fn parse(text: &str, base: &Url) -> Option<Playlist> {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    if lines.next()? != "#EXTM3U" {
        return None;
    }
    let mut master = Master::default();
    let mut media = Media::default();
    let mut is_master = false;
    let mut ended = false;
    let mut vod = false;
    let mut pending_variant: Option<Variant> = None;
    let mut seconds = None::<f64>;
    let mut range: Option<String> = None;
    let mut last_end: Option<(String, u64)> = None;
    let mut map: Option<usize> = None;
    let mut gap = false;
    for line in lines {
        if let Some(tag) = line.strip_prefix('#') {
            let (name, value) = tag.split_once(':').unwrap_or((tag, ""));
            match name {
                "EXT-X-STREAM-INF" => {
                    is_master = true;
                    let a = attributes(value);
                    let (width, height) = get(&a, "RESOLUTION").and_then(|r| r.split_once(['x', 'X'])).map_or((0, 0), |(w, h)| (w.parse().unwrap_or(0), h.parse().unwrap_or(0)));
                    pending_variant = Some(Variant {
                        uri: String::new(),
                        bandwidth: get(&a, "BANDWIDTH").and_then(|v| v.parse().ok()).unwrap_or(0),
                        average: get(&a, "AVERAGE-BANDWIDTH").and_then(|v| v.parse().ok()),
                        width,
                        height,
                        fps: get(&a, "FRAME-RATE").and_then(|v| v.parse().ok()),
                        codecs: get(&a, "CODECS").unwrap_or("").to_string(),
                        audio: get(&a, "AUDIO").map(str::to_string),
                        hdr: matches!(get(&a, "VIDEO-RANGE"), Some("PQ" | "HLG")),
                    });
                }
                "EXT-X-MEDIA" => {
                    is_master = true;
                    let a = attributes(value);
                    let kind = get(&a, "TYPE").unwrap_or("");
                    if kind == "AUDIO" {
                        master.renditions.push(Rendition {
                            audio: true,
                            group: get(&a, "GROUP-ID").unwrap_or("").to_string(),
                            name: get(&a, "NAME").unwrap_or("").to_string(),
                            language: get(&a, "LANGUAGE").map(str::to_string),
                            default: get(&a, "DEFAULT") == Some("YES"),
                            uri: get(&a, "URI").and_then(|u| resolve(base, u)),
                        });
                    }
                }
                "EXT-X-SESSION-KEY" => {
                    if get(&attributes(value), "METHOD").is_some_and(|m| m != "NONE") {
                        master.protected = true;
                    }
                }
                "EXT-X-KEY" => {
                    if get(&attributes(value), "METHOD").is_some_and(|m| m != "NONE") {
                        media.protected = true;
                    }
                }
                "EXTINF" => {
                    seconds = value.split(',').next().and_then(|s| s.trim().parse().ok()).or(Some(0.0));
                }
                "EXT-X-BYTERANGE" => range = Some(value.to_string()),
                "EXT-X-MAP" => {
                    let a = attributes(value);
                    if let Some(uri) = get(&a, "URI").and_then(|u| resolve(base, u)) {
                        let range = get(&a, "BYTERANGE").and_then(|r| byte_range(r, None));
                        let part = Part { url: uri, range };
                        map = Some(match media.maps.iter().position(|m| *m == part) {
                            Some(i) => i,
                            None => {
                                media.maps.push(part);
                                media.maps.len() - 1
                            }
                        });
                    }
                }
                "EXT-X-GAP" => gap = true,
                "EXT-X-ENDLIST" => ended = true,
                "EXT-X-PLAYLIST-TYPE" => vod = value.trim() == "VOD",
                _ => {}
            }
            continue;
        }
        // An address.
        if let Some(mut variant) = pending_variant.take() {
            if let Some(uri) = resolve(base, line) {
                variant.uri = uri;
                master.variants.push(variant);
            }
            continue;
        }
        if let Some(s) = seconds.take() {
            let Some(url) = resolve(base, line) else { continue };
            let previous = last_end.as_ref().filter(|(u, _)| *u == url).map(|(_, e)| *e);
            let r = range.take().and_then(|r| byte_range(&r, previous));
            last_end = r.map(|(start, length)| (url.clone(), start + length));
            if std::mem::take(&mut gap) {
                continue;
            }
            media.segments.push(Segment { part: Part { url, range: r }, seconds: s, map });
        }
    }
    if is_master {
        Some(Playlist::Master(master))
    } else {
        media.live = !ended && !vod;
        Some(Playlist::Media(media))
    }
}

impl Media {
    pub fn seconds(&self) -> f64 {
        self.segments.iter().map(|s| s.seconds).sum()
    }

    /// The pieces to fetch. Where the init piece changes along the way
    /// (an advertisement put between the pieces of the programme), only
    /// the pieces of the init piece that covers most of the time are kept:
    /// the programme.
    pub fn track(&self, codecs: &str, bandwidth: u64) -> Track {
        let main = (0..self.maps.len()).max_by(|&a, &b| {
            let time = |m: usize| self.segments.iter().filter(|s| s.map == Some(m)).map(|s| s.seconds).sum::<f64>();
            time(a).partial_cmp(&time(b)).unwrap_or(std::cmp::Ordering::Equal)
        });
        let parts: Vec<Part> = self.segments.iter().filter(|s| main.is_none() || s.map == main).map(|s| s.part.clone()).collect();
        let wrapping = if main.is_some() {
            Wrapping::Fmp4
        } else if parts.first().is_some_and(|p| {
            let path = p.url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
            path.ends_with(".aac") || path.ends_with(".mp3") || path.ends_with(".ac3") || path.ends_with(".ec3")
        }) {
            Wrapping::PackedAudio
        } else {
            Wrapping::Ts
        };
        Track { init: main.and_then(|m| self.maps.get(m).cloned()), parts, wrapping, codecs: codecs.to_string(), bandwidth }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> Url {
        Url::parse("https://cdn.example.com/v/abc/master.m3u8?token=1").unwrap()
    }

    #[test]
    fn attributes_keep_commas_inside_quotes() {
        let a = attributes(r#"BANDWIDTH=5000000,CODECS="avc1.640028,mp4a.40.2",RESOLUTION=1920x1080,AUDIO="aac""#);
        assert_eq!(get(&a, "CODECS"), Some("avc1.640028,mp4a.40.2"));
        assert_eq!(get(&a, "RESOLUTION"), Some("1920x1080"));
        assert_eq!(get(&a, "AUDIO"), Some("aac"));
        assert_eq!(get(&a, "BANDWIDTH"), Some("5000000"));
    }

    #[test]
    fn a_master_playlist_lists_its_qualities_and_sound() {
        let text = "#EXTM3U\n#EXT-X-INDEPENDENT-SEGMENTS\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"English\",LANGUAGE=\"en\",DEFAULT=YES,URI=\"audio/en.m3u8\"\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"aud\",NAME=\"Deutsch\",LANGUAGE=\"de\",URI=\"audio/de.m3u8\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=8000000,AVERAGE-BANDWIDTH=6000000,RESOLUTION=3840x2160,FRAME-RATE=59.940,CODECS=\"hvc1.2.4.L153.B0,mp4a.40.2\",AUDIO=\"aud\",VIDEO-RANGE=PQ\n\
            2160p/index.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=1280x720,CODECS=\"avc1.64001f,mp4a.40.2\",AUDIO=\"aud\"\n\
            https://other.example.com/720p.m3u8\n\
            #EXT-X-I-FRAME-STREAM-INF:BANDWIDTH=100000,URI=\"iframes.m3u8\"\n";
        let Some(Playlist::Master(m)) = parse(text, &base()) else { panic!("a master playlist") };
        assert_eq!(m.variants.len(), 2);
        let v = &m.variants[0];
        assert_eq!(v.uri, "https://cdn.example.com/v/abc/2160p/index.m3u8");
        assert_eq!((v.width, v.height, v.bandwidth, v.average), (3840, 2160, 8_000_000, Some(6_000_000)));
        assert_eq!(v.fps, Some(59.94));
        assert!(v.hdr);
        assert_eq!(m.variants[1].uri, "https://other.example.com/720p.m3u8");
        assert_eq!(m.renditions.len(), 2);
        assert!(m.renditions[0].default);
        assert_eq!(m.renditions[1].uri.as_deref(), Some("https://cdn.example.com/v/abc/audio/de.m3u8"));
        assert!(!m.protected);
    }

    #[test]
    fn a_media_playlist_lists_its_pieces_in_order() {
        let text = "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:6\n#EXT-X-PLAYLIST-TYPE:VOD\n\
            #EXT-X-MAP:URI=\"init.mp4\",BYTERANGE=\"720@0\"\n\
            #EXTINF:6.0,\n#EXT-X-BYTERANGE:1000@720\nmain.mp4\n\
            #EXTINF:6.0,\n#EXT-X-BYTERANGE:2000\nmain.mp4\n\
            #EXTINF:4.5,\nmain.mp4\n#EXT-X-ENDLIST\n";
        let Some(Playlist::Media(m)) = parse(text, &base()) else { panic!("a media playlist") };
        assert!(!m.live && !m.protected);
        assert_eq!(m.segments.len(), 3);
        assert_eq!(m.seconds(), 16.5);
        assert_eq!(m.segments[0].part.range, Some((720, 1000)));
        // No offset: right after the previous piece of the same file.
        assert_eq!(m.segments[1].part.range, Some((1720, 2000)));
        assert_eq!(m.segments[2].part.range, None);
        assert_eq!(m.maps, vec![Part { url: "https://cdn.example.com/v/abc/init.mp4".into(), range: Some((0, 720)) }]);
        let t = m.track("avc1.64001f", 1);
        assert_eq!(t.wrapping, Wrapping::Fmp4);
        assert_eq!(t.parts.len(), 3);
        assert_eq!(t.init.unwrap().range_header().as_deref(), Some("bytes=0-719"));
    }

    #[test]
    fn encrypted_and_live_playlists_say_so() {
        let text = "#EXTM3U\n#EXT-X-TARGETDURATION:6\n#EXT-X-KEY:METHOD=AES-128,URI=\"https://keys.example.com/k\"\n#EXTINF:6,\na.ts\n";
        let Some(Playlist::Media(m)) = parse(text, &base()) else { panic!() };
        assert!(m.protected);
        assert!(m.live, "no end and not VOD: still going");
        let text = "#EXTM3U\n#EXT-X-KEY:METHOD=NONE\n#EXTINF:6,\na.ts\n#EXT-X-ENDLIST\n";
        let Some(Playlist::Media(m)) = parse(text, &base()) else { panic!() };
        assert!(!m.protected && !m.live);
        assert_eq!(m.track("", 0).wrapping, Wrapping::Ts);
        let text = "#EXTM3U\n#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES,URI=\"skd://x\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n#EXT-X-STREAM-INF:BANDWIDTH=1\nv.m3u8\n";
        let Some(Playlist::Master(m)) = parse(text, &base()) else { panic!() };
        assert!(m.protected);
        assert!(parse("<html>", &base()).is_none());
    }

    #[test]
    fn advertisements_between_the_pieces_are_left_out() {
        let text = "#EXTM3U\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-MAP:URI=\"show/init.mp4\"\n\
            #EXTINF:6,\nshow/1.m4s\n#EXT-X-DISCONTINUITY\n#EXT-X-MAP:URI=\"ad/init.mp4\"\n#EXTINF:5,\nad/1.m4s\n\
            #EXT-X-DISCONTINUITY\n#EXT-X-MAP:URI=\"show/init.mp4\"\n#EXTINF:6,\nshow/2.m4s\n#EXT-X-GAP\n#EXTINF:6,\nshow/3.m4s\n#EXT-X-ENDLIST\n";
        let Some(Playlist::Media(m)) = parse(text, &base()) else { panic!() };
        let t = m.track("", 0);
        assert_eq!(t.init.unwrap().url, "https://cdn.example.com/v/abc/show/init.mp4");
        let names: Vec<&str> = t.parts.iter().map(|p| p.url.rsplit('/').next().unwrap()).collect();
        assert_eq!(names, ["1.m4s", "2.m4s"], "the advertisement and the gap are left out");
    }
}
