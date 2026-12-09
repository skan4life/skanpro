//! Video on the web, for SKANPro's video downloads (DECISIONS.md D-120).
//!
//! A site hands its video to the browser in one of a few ways: one file
//! (progressive MP4 or WebM), or a list of short pieces that the page's
//! player feeds to the engine (Media Source Extensions): an HLS playlist
//! (RFC 8216) or a DASH manifest (ISO/IEC 23009-1). The larger qualities
//! come as pictures without sound plus the sound on its own, which have to
//! be put together into one file.
//!
//! This crate knows the formats and nothing of the network: `hls` and
//! `dash` read manifests into a `Plan` (what to fetch, in which order),
//! `offer` turns them into the qualities a person can pick, and `remux`
//! joins what was fetched into one MP4 file, sample by sample, without
//! decoding or encoding anything: the file holds exactly what the site
//! sent, at its full quality.
//!
//! What is protected is left alone (DRM, encrypted streams): `Protection`.

pub mod dash;
pub mod hls;
pub mod mp4;
pub mod offer;
pub mod remux;
pub mod ts;

mod bytes;

/// One piece to fetch: an address, maybe only some bytes of it
/// (`start`, `length`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub url: String,
    pub range: Option<(u64, u64)>,
}

impl Part {
    pub fn whole(url: impl Into<String>) -> Self {
        Self { url: url.into(), range: None }
    }

    /// The `Range` header's value for it, when only some bytes are wanted.
    pub fn range_header(&self) -> Option<String> {
        self.range.map(|(start, length)| format!("bytes={}-{}", start, start + length.max(1) - 1))
    }
}

/// What the pieces of a track are, as far as the manifest says. The
/// pieces' own first bytes have the last word (`remux::sniff`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrapping {
    /// Fragmented MP4 (CMAF): an init piece, then fragments.
    Fmp4,
    /// MPEG-2 transport stream pieces (older HLS).
    Ts,
    /// AAC or MP3 frames with an ID3 tag in front (HLS "packed audio").
    PackedAudio,
    /// One whole file: plain or fragmented MP4, or WebM.
    Whole,
}

/// One track's pieces, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub init: Option<Part>,
    pub parts: Vec<Part>,
    pub wrapping: Wrapping,
    /// RFC 6381 codec names as the manifest gives them ("avc1.64001f").
    pub codecs: String,
    /// Bits a second, as the manifest says.
    pub bandwidth: u64,
}

/// Why a video cannot be downloaded although it was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    /// Encrypted (HLS `EXT-X-KEY`) or under DRM (DASH `ContentProtection`,
    /// the page's player holding media keys). SKANPro never takes these
    /// apart (§95a UrhG and its equivalents elsewhere).
    Protected,
    /// Still being broadcast: no end to download yet.
    Live,
}

/// What an address a page asked for looks like, to the browser that
/// watches for video (the network side: every request passes here, so it
/// only looks at the end of the path).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Hls,
    Dash,
    /// A whole video file, played by a `<video>` element.
    File(&'static str),
    /// YouTube's own video servers: never downloaded unless the owner
    /// says so (DECISIONS.md D-121).
    YouTube,
}

/// `media`: the engine says a `<video>` or `<audio>` element asked.
pub fn classify(url: &str, media: bool) -> Option<Seen> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..host_end];
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = host.split(':').next().unwrap_or(host);
    if is_youtube_host(host) {
        return Some(Seen::YouTube);
    }
    let path = &rest[host_end..];
    let path = &path[..path.find(['?', '#']).unwrap_or(path.len())];
    let ends = |ending: &str| path.len() > ending.len() && path[path.len() - ending.len()..].eq_ignore_ascii_case(ending);
    if ends(".m3u8") {
        return Some(Seen::Hls);
    }
    if ends(".mpd") {
        return Some(Seen::Dash);
    }
    if media {
        for (ending, name) in [(".mp4", "mp4"), (".m4v", "m4v"), (".webm", "webm"), (".mov", "mov"), (".ogv", "ogv"), (".mkv", "mkv")] {
            if ends(ending) {
                return Some(Seen::File(name));
            }
        }
    }
    None
}

/// YouTube's sites and its video servers.
pub fn is_youtube_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    ["youtube.com", "youtu.be", "youtube-nocookie.com", "googlevideo.com", "youtubekids.com"].iter().any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_told_apart_by_the_end_of_their_path() {
        assert_eq!(classify("https://cdn.example.com/v/master.m3u8?token=a.mp4", false), Some(Seen::Hls));
        assert_eq!(classify("https://cdn.example.com/v/Manifest.MPD", false), Some(Seen::Dash));
        assert_eq!(classify("https://cdn.example.com/v/clip.mp4#t=10", true), Some(Seen::File("mp4")));
        // A piece fetched by the page's player is not a whole file.
        assert_eq!(classify("https://cdn.example.com/v/clip.mp4", false), None);
        assert_eq!(classify("https://cdn.example.com/v/seg-1.m4s", true), None);
        assert_eq!(classify("https://rr3---sn-4g5e6nzz.googlevideo.com/videoplayback?itag=22", false), Some(Seen::YouTube));
        assert_eq!(classify("https://www.youtube.com/watch?v=abc", false), Some(Seen::YouTube));
        assert_eq!(classify("https://notyoutube.com/a.m3u8", false), Some(Seen::Hls));
        assert_eq!(classify("ftp://example.com/a.m3u8", false), None);
        assert_eq!(classify("https://example.com/.mp4", true), Some(Seen::File("mp4")));
    }
}
