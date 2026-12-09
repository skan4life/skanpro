//! ISO base media files (MP4): reading the tracks out of plain and
//! fragmented files, and writing one plain MP4 file (`write`).
//!
//! Only what joining tracks needs is read: each track's timing, its sample
//! descriptions (copied as they are, so every codec MP4 can carry goes
//! through: H.264, HEVC, AV1, VP9, AAC, Opus, AC-3...) and where each
//! sample's bytes are. The bytes themselves are never decoded.

pub mod read;
pub mod write;

use crate::bytes::{u32_at, u64_at};

/// What a track carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Video,
    Audio,
    Other,
}

/// One sample (a picture, or a frame of sound): where its bytes are and
/// when it plays. Times are in its track's timescale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    /// Which file of the remux's list holds it.
    pub file: u32,
    pub offset: u64,
    pub size: u32,
    /// Decoding time.
    pub dts: i64,
    pub duration: u32,
    /// Composition offset: shown at `dts + cts`.
    pub cts: i32,
    pub sync: bool,
    /// Which sample description, from 1.
    pub desc: u32,
}

/// A track as read, ready to be written into another file.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub media: Media,
    pub timescale: u32,
    /// `mdhd`'s packed ISO-639-2 language ("und" when unknown).
    pub language: u16,
    /// The display size in 16.16 fixed point (`tkhd`), for video.
    pub width: u32,
    pub height: u32,
    /// The sample descriptions: `stsd`'s entries, each a whole box.
    pub entries: Vec<Vec<u8>>,
    /// Where the file's own edit list says its presentation begins, in
    /// media time: past the pictures a decoder needs first (B-frames), or
    /// the encoder's first frame of sound (AAC priming). The engines'
    /// players follow a single edit like this one, and so does SKANPro.
    pub edit: Option<i64>,
    /// Taken off its times to line it up with the other tracks (DASH's
    /// `presentationTimeOffset`), in its timescale.
    pub shift: i64,
    pub samples: Vec<Sample>,
}

/// "und", packed as `mdhd` keeps it.
pub const UNDETERMINED: u16 = ((b'u' - 0x60) as u16) << 10 | ((b'n' - 0x60) as u16) << 5 | (b'd' - 0x60) as u16;

impl Stream {
    pub fn new(media: Media, timescale: u32) -> Self {
        Self { media, timescale, language: UNDETERMINED, width: 0, height: 0, entries: Vec::new(), edit: None, shift: 0, samples: Vec::new() }
    }

    /// The four letters of its first sample description ("avc1", "mp4a").
    pub fn codec(&self) -> [u8; 4] {
        self.entries.first().and_then(|e| e.get(4..8)).and_then(|t| t.try_into().ok()).unwrap_or(*b"    ")
    }

    /// Protected: its samples are encrypted (`encv`, `enca`: Common
    /// Encryption), which SKANPro never takes apart.
    pub fn encrypted(&self) -> bool {
        self.entries.iter().any(|e| matches!(e.get(4..8), Some(b"encv" | b"enca" | b"encs" | b"enct" | b"drms" | b"drmi")))
    }

    /// The composition time of its first picture (after a few that are
    /// decoded first).
    fn first_composition(&self) -> i64 {
        self.samples.iter().take(64).map(|s| s.dts + i64::from(s.cts)).min().unwrap_or(0)
    }

    /// The file's edit, where it falls among the samples (an edit far from
    /// them belongs to some other timeline and is left aside).
    fn usable_edit(&self) -> Option<i64> {
        let first = self.samples.first()?.dts;
        let edit = self.edit?;
        let slack = i64::from(self.timescale) * 10;
        (edit >= first - slack && edit <= first + slack).then_some(edit)
    }

    /// Where its presentation begins, in its media time.
    pub fn begin(&self) -> i64 {
        let first = self.first_composition();
        self.usable_edit().map_or(first, |edit| edit.max(first))
    }

    /// The first presented instant on the shared timeline, in seconds:
    /// what lines tracks from different files up.
    pub fn start_seconds(&self) -> f64 {
        let zero = self.usable_edit().unwrap_or(0);
        (self.begin() - zero - self.shift) as f64 / f64::from(self.timescale.max(1))
    }

    /// How long it shows, in its media time: from where it begins to the
    /// end of the last picture shown.
    pub fn presented(&self) -> u64 {
        let n = self.samples.len();
        let end = self.samples[n.saturating_sub(64)..].iter().map(|s| s.dts + i64::from(s.cts) + i64::from(s.duration)).max().unwrap_or(0);
        (end - self.begin()).max(0) as u64
    }

    /// The whole track's length in its timescale (decode times).
    pub fn duration(&self) -> u64 {
        match (self.samples.first(), self.samples.last()) {
            (Some(a), Some(z)) => (z.dts + i64::from(z.duration) - a.dts).max(0) as u64,
            _ => 0,
        }
    }
}

/// A box inside a slice: its type, where its contents start, and where it
/// ends.
#[derive(Clone, Copy, Debug)]
pub struct BoxAt {
    pub kind: [u8; 4],
    pub start: usize,
    pub body: usize,
    pub end: usize,
}

/// The boxes one after the other in `b[from..to]`. Stops at the first one
/// that does not fit.
pub fn boxes(b: &[u8], from: usize, to: usize) -> Vec<BoxAt> {
    let mut out = Vec::new();
    let mut at = from;
    let to = to.min(b.len());
    while at + 8 <= to {
        let Some(size32) = u32_at(b, at) else { break };
        let kind: [u8; 4] = b[at + 4..at + 8].try_into().unwrap_or(*b"    ");
        let (size, header) = match size32 {
            0 => ((to - at) as u64, 8),
            1 => match u64_at(b, at + 8) {
                Some(large) => (large, 16),
                None => break,
            },
            n => (u64::from(n), 8),
        };
        if size < header as u64 || at as u64 + size > to as u64 {
            break;
        }
        let end = at + size as usize;
        out.push(BoxAt { kind, start: at, body: at + header, end });
        at = end;
    }
    out
}

/// The first box of a kind among `b[from..to]`.
pub fn find(b: &[u8], from: usize, to: usize, kind: &[u8; 4]) -> Option<BoxAt> {
    boxes(b, from, to).into_iter().find(|x| &x.kind == kind)
}

/// Follow a path of box kinds down from `b[from..to]`.
pub fn path(b: &[u8], from: usize, to: usize, kinds: &[&[u8; 4]]) -> Option<BoxAt> {
    let mut range = (from, to);
    let mut last = None;
    for kind in kinds {
        let found = find(b, range.0, range.1, kind)?;
        range = (found.body, found.end);
        last = Some(found);
    }
    last
}
