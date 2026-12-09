//! The qualities a video can be downloaded in, as the menu lists them:
//! one per size (and frame rate, and HDR), each with its sound, the best
//! first. Out of what the manifests say.

use crate::dash::{self, Kind};
use crate::hls::{self, Master};
use crate::{Track, Wrapping};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub width: u32,
    /// 0: not known (a single playlist, or a file the page does not show).
    pub height: u32,
    pub fps: Option<f32>,
    pub hdr: bool,
    /// "H.264", "HEVC", "AV1", "VP9", or empty.
    pub codec: &'static str,
    /// Pictures and sound together, bits a second.
    pub bandwidth: u64,
    pub seconds: f64,
    /// About how big the file will be; 0 when not known.
    pub bytes: u64,
    pub video: Option<Track>,
    pub audio: Option<Track>,
    pub video_shift: f64,
    pub audio_shift: f64,
    /// The file's ending: what it will be once downloaded.
    pub ending: &'static str,
}

impl Offer {
    pub fn audio_only(&self) -> bool {
        self.video.is_none()
    }

    /// One file fetched as it is, nothing joined.
    pub fn whole(&self) -> bool {
        self.audio.is_none() && self.video.as_ref().is_some_and(|v| v.wrapping == Wrapping::Whole && v.init.is_none() && v.parts.len() == 1)
    }

    /// Every address its pieces come from.
    pub fn urls(&self) -> impl Iterator<Item = &str> {
        self.video.iter().chain(self.audio.iter()).flat_map(|t| t.init.iter().chain(t.parts.iter())).map(|p| p.url.as_str())
    }
}

/// The video codec's name as people know it, from RFC 6381 names.
pub fn codec_name(codecs: &str) -> &'static str {
    for c in codecs.split(',').map(str::trim) {
        let lower = c.to_ascii_lowercase();
        if lower.starts_with("avc") {
            return "H.264";
        }
        if lower.starts_with("hvc1") || lower.starts_with("hev1") || lower.starts_with("dvh") {
            return "HEVC";
        }
        if lower.starts_with("av01") {
            return "AV1";
        }
        if lower.starts_with("vp09") || lower.starts_with("vp9") {
            return "VP9";
        }
    }
    ""
}

/// How well Windows and macOS play it with nothing added: H.264 first,
/// HEVC last (Windows needs a paid extension for it).
fn plays_everywhere(codec: &str) -> u8 {
    match codec {
        "H.264" => 0,
        "AV1" => 1,
        "VP9" => 2,
        "HEVC" => 3,
        _ => 4,
    }
}

fn estimate(bandwidth: u64, seconds: f64) -> u64 {
    if seconds > 0.0 {
        (bandwidth as f64 * seconds / 8.0) as u64
    } else {
        0
    }
}

/// From an HLS master playlist and the media playlists already fetched
/// (by address). Variants whose playlist is missing, encrypted or still
/// live are left out.
pub fn from_hls(master: &Master, medias: &HashMap<String, hls::Media>) -> Vec<Offer> {
    let usable = |uri: &str| medias.get(uri).filter(|m| !m.protected && !m.live && !m.segments.is_empty());
    // The sound of a group: its default rendition, else its first.
    let sound_of = |group: &str| -> Option<(&hls::Rendition, &hls::Media)> {
        let in_group: Vec<&hls::Rendition> = master.renditions.iter().filter(|r| r.audio && r.group == group).collect();
        let pick = in_group.iter().find(|r| r.default && r.uri.is_some()).or_else(|| in_group.iter().find(|r| r.uri.is_some()))?;
        let media = usable(pick.uri.as_deref()?)?;
        Some((pick, media))
    };
    let mut offers = Vec::new();
    let mut best_sound: Option<(u64, Track, f64)> = None;
    for v in &master.variants {
        let Some(media) = usable(&v.uri) else { continue };
        let bandwidth = v.average.unwrap_or(v.bandwidth);
        let seconds = media.seconds();
        let codec = codec_name(&v.codecs);
        let only_sound = v.height == 0 && codec.is_empty() && v.codecs.contains("mp4a");
        if only_sound {
            let track = media.track(&v.codecs, bandwidth);
            if best_sound.as_ref().is_none_or(|(b, ..)| bandwidth > *b) {
                best_sound = Some((bandwidth, track, seconds));
            }
            continue;
        }
        let sound = v.audio.as_deref().and_then(sound_of);
        let audio = sound.map(|(_, m)| m.track("", 0));
        if let Some((_, m)) = sound {
            let track = m.track("", 0);
            // A rendition says no bandwidth: count it as 128 kbit/s.
            if best_sound.is_none() {
                best_sound = Some((128_000, track, m.seconds()));
            }
        }
        offers.push(Offer {
            width: v.width,
            height: v.height,
            fps: v.fps,
            hdr: v.hdr,
            codec,
            bandwidth,
            seconds,
            bytes: estimate(bandwidth, seconds),
            video: Some(media.track(&v.codecs, bandwidth)),
            audio,
            video_shift: 0.0,
            audio_shift: 0.0,
            ending: "mp4",
        });
    }
    if let Some((bandwidth, track, seconds)) = best_sound {
        offers.push(sound_offer(track, bandwidth, seconds, 0.0));
    }
    offers
}

fn sound_offer(track: Track, bandwidth: u64, seconds: f64, shift: f64) -> Offer {
    Offer {
        width: 0,
        height: 0,
        fps: None,
        hdr: false,
        codec: "",
        bandwidth,
        seconds,
        bytes: estimate(bandwidth, seconds),
        video: None,
        audio: Some(track),
        video_shift: 0.0,
        audio_shift: shift,
        ending: "m4a",
    }
}

/// A media playlist met on its own: one quality, the one that plays.
/// `size`: the picture's size as the page shows it, when known.
pub fn from_media(media: &hls::Media, size: (u32, u32)) -> Option<Offer> {
    if media.protected || media.live || media.segments.is_empty() {
        return None;
    }
    let seconds = media.seconds();
    Some(Offer {
        width: size.0,
        height: size.1,
        fps: None,
        hdr: false,
        codec: "",
        bandwidth: 0,
        seconds,
        bytes: 0,
        video: Some(media.track("", 0)),
        audio: None,
        video_shift: 0.0,
        audio_shift: 0.0,
        ending: "mp4",
    })
}

/// From a DASH manifest: every picture quality with the best sound. Only
/// MP4 pieces are joined; protected representations are left out.
pub fn from_dash(m: &dash::Manifest) -> Vec<Offer> {
    if m.live {
        return Vec::new();
    }
    let usable = |r: &&dash::Representation| !r.protected && r.is_mp4() && !r.track.parts.is_empty();
    let sound = m
        .representations
        .iter()
        .filter(|r| r.kind == Kind::Audio)
        .filter(usable)
        .max_by_key(|r| (r.main, r.bandwidth));
    let mut offers: Vec<Offer> = m
        .representations
        .iter()
        .filter(|r| r.kind == Kind::Video)
        .filter(usable)
        .map(|r| {
            let bandwidth = r.bandwidth + sound.map_or(0, |s| s.bandwidth);
            Offer {
                width: r.width,
                height: r.height,
                fps: r.fps,
                hdr: r.hdr,
                codec: codec_name(&r.codecs),
                bandwidth,
                seconds: m.seconds,
                bytes: estimate(bandwidth, m.seconds),
                video: Some(r.track.clone()),
                audio: sound.map(|s| s.track.clone()),
                video_shift: r.shift,
                audio_shift: sound.map_or(0.0, |s| s.shift),
                ending: "mp4",
            }
        })
        .collect();
    if let Some(s) = sound {
        offers.push(sound_offer(s.track.clone(), s.bandwidth, m.seconds, s.shift));
    }
    offers
}

/// One whole file, fetched as it is.
pub fn file(url: &str, bytes: u64, ending: &'static str, size: (u32, u32), seconds: f64) -> Offer {
    Offer {
        width: size.0,
        height: size.1,
        fps: None,
        hdr: false,
        codec: "",
        bandwidth: if seconds > 0.0 { (bytes as f64 * 8.0 / seconds) as u64 } else { 0 },
        seconds,
        bytes,
        video: Some(Track { init: None, parts: vec![crate::Part::whole(url)], wrapping: Wrapping::Whole, codecs: String::new(), bandwidth: 0 }),
        audio: None,
        video_shift: 0.0,
        audio_shift: 0.0,
        ending,
    }
}

/// The menu: one offer per size, frame rate and dynamic range (the one
/// that plays most widely, then the most bits), the biggest first, sound
/// alone last.
pub fn tidy(offers: Vec<Offer>) -> Vec<Offer> {
    let mut kept: Vec<Offer> = Vec::new();
    for o in offers {
        let key = |x: &Offer| (x.audio_only(), x.height, x.fps.map(|f| f.round() as i32), x.hdr);
        match kept.iter_mut().find(|k| key(k) == key(&o)) {
            Some(k) => {
                let rank = |x: &Offer| (!x.whole(), plays_everywhere(x.codec), u64::MAX - x.bandwidth);
                if rank(&o) < rank(k) {
                    *k = o;
                }
            }
            None => kept.push(o),
        }
    }
    kept.sort_by(|a, b| {
        a.audio_only()
            .cmp(&b.audio_only())
            .then(b.height.cmp(&a.height))
            .then(b.fps.unwrap_or(0.0).partial_cmp(&a.fps.unwrap_or(0.0)).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.hdr.cmp(&b.hdr))
            .then(b.bandwidth.cmp(&a.bandwidth))
    });
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::Url;

    #[test]
    fn codecs_have_their_common_names() {
        assert_eq!(codec_name("avc1.640028,mp4a.40.2"), "H.264");
        assert_eq!(codec_name("mp4a.40.2,hvc1.2.4.L153.B0"), "HEVC");
        assert_eq!(codec_name("av01.0.08M.08"), "AV1");
        assert_eq!(codec_name("vp09.00.40.08"), "VP9");
        assert_eq!(codec_name("mp4a.40.2"), "");
    }

    #[test]
    fn an_hls_master_gives_each_quality_with_its_sound() {
        let base = Url::parse("https://cdn.example.com/m.m3u8").unwrap();
        let master = "#EXTM3U\n\
            #EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID=\"a\",NAME=\"en\",DEFAULT=YES,URI=\"a.m3u8\"\n\
            #EXT-X-STREAM-INF:BANDWIDTH=6000000,RESOLUTION=1920x1080,CODECS=\"hvc1.1.6.L120.90,mp4a.40.2\",AUDIO=\"a\"\nhevc1080.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=8000000,RESOLUTION=1920x1080,CODECS=\"avc1.640028,mp4a.40.2\",AUDIO=\"a\"\navc1080.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=14000000,RESOLUTION=3840x2160,CODECS=\"avc1.640033,mp4a.40.2\",AUDIO=\"a\"\n2160.m3u8\n\
            #EXT-X-STREAM-INF:BANDWIDTH=1000000,RESOLUTION=640x360,CODECS=\"avc1.4d401e,mp4a.40.2\",AUDIO=\"a\"\nenc360.m3u8\n";
        let Some(hls::Playlist::Master(master)) = hls::parse(master, &base) else { panic!() };
        let piece = |name: &str| format!("#EXTM3U\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-MAP:URI=\"{name}-init.mp4\"\n#EXTINF:10,\n{name}-1.m4s\n#EXTINF:10,\n{name}-2.m4s\n#EXT-X-ENDLIST\n");
        let mut medias = HashMap::new();
        for name in ["a", "hevc1080", "avc1080", "2160"] {
            let Some(hls::Playlist::Media(m)) = hls::parse(&piece(name), &base) else { panic!() };
            medias.insert(format!("https://cdn.example.com/{name}.m3u8"), m);
        }
        let Some(hls::Playlist::Media(enc)) = hls::parse("#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n#EXTINF:10,\nx.ts\n#EXT-X-ENDLIST\n", &base) else { panic!() };
        medias.insert("https://cdn.example.com/enc360.m3u8".into(), enc);
        let offers = tidy(from_hls(&master, &medias));
        let heights: Vec<(u32, &str, bool)> = offers.iter().map(|o| (o.height, o.codec, o.audio_only())).collect();
        // The encrypted 360p is left out; of the two 1080p, H.264.
        assert_eq!(heights, [(2160, "H.264", false), (1080, "H.264", false), (0, "", true)]);
        let top = &offers[0];
        assert_eq!(top.seconds, 20.0);
        assert_eq!(top.bytes, 14_000_000 * 20 / 8);
        assert_eq!(top.audio.as_ref().unwrap().parts[0].url, "https://cdn.example.com/a-1.m4s");
        assert_eq!(top.video.as_ref().unwrap().init.as_ref().unwrap().url, "https://cdn.example.com/2160-init.mp4");
        assert_eq!(offers[2].ending, "m4a");
    }

    #[test]
    fn a_whole_file_is_preferred_to_pieces_of_the_same_quality() {
        let a = file("https://x.example.com/v.mp4", 50_000_000, "mp4", (1280, 720), 100.0);
        let mut b = a.clone();
        b.video = Some(Track { init: Some(crate::Part::whole("i")), parts: vec![], wrapping: Wrapping::Fmp4, codecs: String::new(), bandwidth: 0 });
        b.codec = "H.264";
        let offers = tidy(vec![b, a.clone()]);
        assert_eq!(offers, vec![a]);
        assert!(offers[0].whole());
    }
}
