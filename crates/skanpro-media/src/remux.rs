//! Joining what was downloaded into one file: the pictures of one track
//! and the sound of another (or both from one) into a plain MP4 file,
//! sample by sample, nothing decoded or encoded again.

use crate::mp4::{self, read::Piece, Media, Stream};
use crate::ts;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// What a downloaded piece is, by its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mp4,
    Ts,
    PackedAudio,
    WebM,
    Unknown,
}

pub fn sniff_bytes(head: &[u8]) -> Kind {
    if ts::looks_like_ts(head) {
        return Kind::Ts;
    }
    if head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Kind::WebM;
    }
    if head.len() >= 8 && matches!(&head[4..8], b"ftyp" | b"styp" | b"moov" | b"moof" | b"sidx" | b"free" | b"mdat" | b"emsg" | b"prft" | b"skip") {
        return Kind::Mp4;
    }
    if ts::looks_like_packed_audio(head) {
        return Kind::PackedAudio;
    }
    Kind::Unknown
}

pub fn sniff(path: &Path) -> io::Result<Kind> {
    let mut head = vec![0u8; 400];
    let mut file = File::open(path)?;
    let mut got = 0;
    while got < head.len() {
        match file.read(&mut head[got..])? {
            0 => break,
            n => got += n,
        }
    }
    head.truncate(got);
    Ok(sniff_bytes(&head))
}

/// One track's downloaded pieces, in order (an init piece first, if any),
/// each with where it began in the resource it was cut from.
#[derive(Clone, Debug, Default)]
pub struct Pieces {
    pub files: Vec<(PathBuf, u64)>,
    /// Seconds taken off its times to line it up with the other track
    /// (DASH's `presentationTimeOffset`).
    pub shift: f64,
}

/// What came out.
#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    pub path: PathBuf,
    /// The file's ending: `mp4`, `m4a`, or `ts` when the pieces were only
    /// put one after the other.
    pub ending: &'static str,
    pub bytes: u64,
    pub seconds: f64,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// The samples are encrypted.
    Protected,
    /// A format this cannot take apart ("webm", "ts stream type 0x24"...).
    Unsupported(String),
    /// Nothing in the pieces to write.
    Empty,
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Protected => write!(f, "protected"),
            Self::Unsupported(what) => write!(f, "unsupported: {what}"),
            Self::Empty => write!(f, "nothing to write"),
        }
    }
}

/// The tracks in one input, read according to its first bytes. TS and
/// packed audio are written out as samples into `work` first.
fn streams_of(pieces: &Pieces, work: &Path, files: &mut Vec<PathBuf>, tag: &str) -> Result<Vec<Stream>, Error> {
    let first = pieces.files.first().ok_or(Error::Empty)?;
    let kind = sniff(&first.0)?;
    let paths: Vec<PathBuf> = pieces.files.iter().map(|(p, _)| p.clone()).collect();
    let mut streams = match kind {
        Kind::Mp4 => {
            let base = files.len() as u32;
            let list: Vec<Piece> = pieces.files.iter().enumerate().map(|(i, (p, origin))| Piece { path: p, file: base + i as u32, origin: *origin }).collect();
            let streams = mp4::read::read(&list)?;
            files.extend(paths);
            streams
        }
        Kind::Ts => {
            let dir = work.join(format!("es-{tag}"));
            std::fs::create_dir_all(&dir)?;
            match ts::demux(&paths, &dir, files.len() as u32)? {
                Ok(d) => {
                    files.extend(d.files);
                    d.streams
                }
                Err(ts::Unknown(kind)) => return Err(Error::Unsupported(format!("ts stream type {kind:#04x}"))),
            }
        }
        Kind::PackedAudio => {
            let dir = work.join(format!("es-{tag}"));
            std::fs::create_dir_all(&dir)?;
            match ts::demux_packed(&paths, &dir, files.len() as u32)? {
                Some((stream, path)) => {
                    files.push(path);
                    vec![stream]
                }
                None => Vec::new(),
            }
        }
        Kind::WebM => return Err(Error::Unsupported("webm".into())),
        Kind::Unknown => return Err(Error::Unsupported("unknown".into())),
    };
    for s in &mut streams {
        s.shift = (pieces.shift * f64::from(s.timescale)).round() as i64;
    }
    Ok(streams)
}

/// Put `video` (whose own sound is used when there is no `audio`) and
/// `audio` together into one MP4 file in `work`. `progress` hears bytes
/// written and in all. Transport streams whose codecs this does not know
/// are put one after the other instead (`ending` "ts").
pub fn join(video: Option<&Pieces>, audio: Option<&Pieces>, work: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<Joined, Error> {
    std::fs::create_dir_all(work)?;
    let mut files = Vec::new();
    let mut chosen: Vec<Stream> = Vec::new();
    let mut video_streams = Vec::new();
    if let Some(v) = video {
        match streams_of(v, work, &mut files, "video") {
            Ok(s) => video_streams = s,
            Err(Error::Unsupported(why)) if audio.is_none() && sniff(&v.files[0].0)? == Kind::Ts => {
                // A transport stream with codecs that stay as they are.
                let _ = why;
                return concatenate(v, work, progress);
            }
            Err(e) => return Err(e),
        }
        if let Some(pos) = video_streams.iter().position(|s| s.media == Media::Video) {
            chosen.push(video_streams.remove(pos));
        }
    }
    let mut sound = None;
    if let Some(a) = audio {
        let mut s = streams_of(a, work, &mut files, "audio")?;
        if let Some(pos) = s.iter().position(|s| s.media == Media::Audio) {
            sound = Some(s.remove(pos));
        }
    }
    if sound.is_none() {
        if let Some(pos) = video_streams.iter().position(|s| s.media == Media::Audio) {
            sound = Some(video_streams.remove(pos));
        }
    }
    let audio_only = chosen.is_empty();
    chosen.extend(sound);
    chosen.retain(|s| !s.samples.is_empty());
    if chosen.is_empty() {
        return Err(Error::Empty);
    }
    if chosen.iter().any(Stream::encrypted) {
        return Err(Error::Protected);
    }
    let ending = if audio_only { "m4a" } else { "mp4" };
    let path = work.join(format!("joined.{ending}"));
    let bytes = mp4::write::write(&chosen, &files, &path, progress)?;
    let seconds = chosen.iter().map(|s| s.duration() as f64 / f64::from(s.timescale.max(1))).fold(0.0, f64::max);
    let (width, height) = chosen.iter().find(|s| s.media == Media::Video).map_or((0, 0), |s| (s.width >> 16, s.height >> 16));
    // The pieces of transport streams taken apart are not needed again.
    let _ = std::fs::remove_dir_all(work.join("es-video"));
    let _ = std::fs::remove_dir_all(work.join("es-audio"));
    Ok(Joined { path, ending, bytes, seconds, width, height })
}

/// The pieces one after the other, as they came.
fn concatenate(pieces: &Pieces, work: &Path, progress: &mut dyn FnMut(u64, u64)) -> Result<Joined, Error> {
    let path = work.join("joined.ts");
    let total: u64 = pieces.files.iter().filter_map(|(p, _)| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
    let mut out = io::BufWriter::with_capacity(1 << 20, File::create(&path)?);
    let mut written = 0;
    for (p, _) in &pieces.files {
        written += io::copy(&mut File::open(p)?, &mut out)?;
        progress(written, total);
    }
    out.flush()?;
    Ok(Joined { path, ending: "ts", bytes: written, seconds: 0.0, width: 0, height: 0 })
}
