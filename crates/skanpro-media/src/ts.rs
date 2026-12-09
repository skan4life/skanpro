//! MPEG-2 transport streams, as older HLS sends them, taken apart into
//! samples that an MP4 file can hold: H.264 pictures (start codes become
//! lengths) and AAC frames (their ADTS headers go into the sample
//! description). The same for HLS "packed audio": AAC frames with an ID3
//! tag in front that says when they start.
//!
//! What it does not know (HEVC, MP3, AC-3 in a transport stream) makes
//! `Unknown`, and the caller keeps the pieces joined as a `.ts` file
//! instead, which loses nothing either.

use crate::bytes::{unescape, Bits};
use crate::mp4::{Media, Sample, Stream};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const PACKET: usize = 188;
const TS_CLOCK: u32 = 90_000;

/// A stream in the transport stream this cannot put into MP4.
#[derive(Debug)]
pub struct Unknown(pub u8);

/// Where the samples of the streams that were found went: one file per
/// stream, in `dir`.
pub struct Demuxed {
    pub streams: Vec<Stream>,
    pub files: Vec<PathBuf>,
}

/// An elementary stream being gathered.
struct Elementary {
    kind: u8,
    pes: Vec<u8>,
    out: BufWriter<File>,
    path: PathBuf,
    written: u64,
    samples: Vec<Sample>,
    /// H.264: parameter sets, first seen first.
    sps: Vec<Vec<u8>>,
    pps: Vec<Vec<u8>>,
    /// AAC: the configuration of the first frame, the next frame's time
    /// (in samples) and bytes of a frame cut across two PES packets.
    aac: Option<Aac>,
    next_audio: Option<i64>,
    carry: Vec<u8>,
    /// For undoing the 33-bit clock's wrap.
    last_pts: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Aac {
    object: u8,
    rate_index: u8,
    channels: u8,
}

const RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];

impl Aac {
    fn rate(self) -> u32 {
        RATES.get(self.rate_index as usize).copied().unwrap_or(44100)
    }

    /// AudioSpecificConfig.
    fn config(self) -> [u8; 2] {
        let v: u16 = (u16::from(self.object) << 11) | (u16::from(self.rate_index) << 7) | (u16::from(self.channels) << 3);
        v.to_be_bytes()
    }
}

/// The 33-bit time stamp at `b[0..5]`.
fn timestamp(b: &[u8]) -> Option<i64> {
    if b.len() < 5 {
        return None;
    }
    Some((i64::from(b[0] >> 1 & 0x07) << 30) | (i64::from(b[1]) << 22) | (i64::from(b[2] >> 1) << 15) | (i64::from(b[3]) << 7) | i64::from(b[4] >> 1))
}

fn unwrap_clock(last: &mut Option<i64>, raw: i64) -> i64 {
    const WRAP: i64 = 1 << 33;
    let value = match *last {
        Some(prev) => {
            // Bring it next to the previous value, across a wrap.
            let base = prev - prev.rem_euclid(WRAP);
            let mut v = base + raw;
            if v < prev - WRAP / 2 {
                v += WRAP;
            } else if v > prev + WRAP / 2 {
                v -= WRAP;
            }
            v
        }
        None => raw,
    };
    *last = Some(value);
    value
}

/// Is this the start of a transport stream?
pub fn looks_like_ts(head: &[u8]) -> bool {
    head.len() > PACKET && head[0] == 0x47 && head[PACKET] == 0x47
}

/// Is this ADTS audio, maybe behind an ID3 tag?
pub fn looks_like_packed_audio(head: &[u8]) -> bool {
    head.starts_with(b"ID3") || (head.len() >= 2 && head[0] == 0xff && head[1] & 0xf6 == 0xf0)
}

/// Take the transport streams `files` (one after the other) apart. The
/// samples are written to files in `dir`; their `file` numbers start at
/// `first_file`.
pub fn demux(files: &[PathBuf], dir: &Path, first_file: u32) -> io::Result<Result<Demuxed, Unknown>> {
    let mut pmt_pid: Option<u16> = None;
    let mut streams: HashMap<u16, Elementary> = HashMap::new();
    let mut order: Vec<u16> = Vec::new();
    let mut unknown: Option<u8> = None;
    let mut packet = [0u8; PACKET];
    for path in files {
        let mut reader = io::BufReader::with_capacity(1 << 16, File::open(path)?);
        loop {
            match reader.read_exact(&mut packet) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(e),
            }
            if packet[0] != 0x47 {
                // Lost the beat: look for the next packet start.
                continue;
            }
            let start = packet[1] & 0x40 != 0;
            let pid = (u16::from(packet[1] & 0x1f) << 8) | u16::from(packet[2]);
            let control = (packet[3] >> 4) & 0x03;
            let mut at = 4usize;
            if control & 0x02 != 0 {
                at += 1 + packet[4] as usize;
            }
            if control & 0x01 == 0 || at >= PACKET {
                continue;
            }
            let payload = &packet[at..];
            if pid == 0 {
                if pmt_pid.is_none() {
                    pmt_pid = program_map(payload);
                }
                continue;
            }
            if Some(pid) == pmt_pid {
                for (es_pid, kind) in elementary_streams(payload) {
                    if streams.contains_key(&es_pid) {
                        continue;
                    }
                    match kind {
                        0x1b | 0x0f => {
                            let path = dir.join(format!("es-{es_pid}.bin"));
                            let out = BufWriter::with_capacity(1 << 20, File::create(&path)?);
                            streams.insert(es_pid, Elementary {
                                kind, pes: Vec::new(), out, path, written: 0, samples: Vec::new(), sps: Vec::new(), pps: Vec::new(),
                                aac: None, next_audio: None, carry: Vec::new(), last_pts: None,
                            });
                            order.push(es_pid);
                        }
                        // Metadata (ID3, SCTE-35) carries no picture or sound.
                        0x15 | 0x86 => {}
                        other => unknown = unknown.or(Some(other)),
                    }
                }
                continue;
            }
            let Some(es) = streams.get_mut(&pid) else { continue };
            if start && !es.pes.is_empty() {
                let pes = std::mem::take(&mut es.pes);
                es.take_pes(&pes)?;
            }
            if start || !es.pes.is_empty() {
                es.pes.extend_from_slice(payload);
            }
        }
    }
    if let Some(kind) = unknown {
        return Ok(Err(Unknown(kind)));
    }
    let mut out = Demuxed { streams: Vec::new(), files: Vec::new() };
    for pid in order {
        let Some(mut es) = streams.remove(&pid) else { continue };
        let pes = std::mem::take(&mut es.pes);
        if !pes.is_empty() {
            es.take_pes(&pes)?;
        }
        es.out.flush()?;
        let file = first_file + out.files.len() as u32;
        let path = es.path.clone();
        if let Some(stream) = es.finish(file) {
            out.files.push(path);
            out.streams.push(stream);
        }
    }
    Ok(Ok(out))
}

/// The program map's PID, from the program association table.
fn program_map(payload: &[u8]) -> Option<u16> {
    let pointer = *payload.first()? as usize;
    let s = payload.get(1 + pointer..)?;
    if s.first() != Some(&0) {
        return None;
    }
    let length = ((usize::from(s[1] & 0x0f)) << 8) | usize::from(s[2]);
    let end = (3 + length).min(s.len()).saturating_sub(4);
    let mut at = 8;
    while at + 4 <= end {
        let program = u16::from_be_bytes([s[at], s[at + 1]]);
        let pid = (u16::from(s[at + 2] & 0x1f) << 8) | u16::from(s[at + 3]);
        if program != 0 {
            return Some(pid);
        }
        at += 4;
    }
    None
}

/// The streams the program map lists: (pid, stream type).
fn elementary_streams(payload: &[u8]) -> Vec<(u16, u8)> {
    let mut out = Vec::new();
    let Some(&pointer) = payload.first() else { return out };
    let Some(s) = payload.get(1 + pointer as usize..) else { return out };
    if s.len() < 12 || s[0] != 2 {
        return out;
    }
    let length = ((usize::from(s[1] & 0x0f)) << 8) | usize::from(s[2]);
    let end = (3 + length).min(s.len()).saturating_sub(4);
    let info = ((usize::from(s[10] & 0x0f)) << 8) | usize::from(s[11]);
    let mut at = 12 + info;
    while at + 5 <= end {
        let kind = s[at];
        let pid = (u16::from(s[at + 1] & 0x1f) << 8) | u16::from(s[at + 2]);
        let es_info = ((usize::from(s[at + 3] & 0x0f)) << 8) | usize::from(s[at + 4]);
        out.push((pid, kind));
        at += 5 + es_info;
    }
    out
}

/// The NAL units of an Annex B byte stream.
fn nal_units(b: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut start = None;
    while i + 3 <= b.len() {
        if b[i] == 0 && b[i + 1] == 0 && b[i + 2] == 1 {
            if let Some(s) = start {
                let mut end = i;
                // A four-byte start code's leading zero belongs to it.
                while end > s && b[end - 1] == 0 {
                    end -= 1;
                }
                if end > s {
                    out.push(&b[s..end]);
                }
            }
            i += 3;
            start = Some(i);
        } else {
            i += 1;
        }
    }
    if let Some(s) = start {
        if s < b.len() {
            out.push(&b[s..]);
        }
    }
    out
}

impl Elementary {
    /// One PES packet, whole.
    fn take_pes(&mut self, pes: &[u8]) -> io::Result<()> {
        if pes.len() < 9 || pes[0] != 0 || pes[1] != 0 || pes[2] != 1 {
            return Ok(());
        }
        let flags = pes[7] >> 6;
        let header = 9 + pes[8] as usize;
        if header > pes.len() {
            return Ok(());
        }
        let pts = if flags & 0x2 != 0 { timestamp(&pes[9..]) } else { None };
        let dts = if flags == 0x3 { timestamp(&pes[14..]) } else { None };
        let pts = pts.map(|p| unwrap_clock(&mut self.last_pts, p));
        // The decode time sits a little before the presentation time.
        let dts = match (dts, pts) {
            (Some(d), Some(p)) => {
                let mut d = p - ((p - d).rem_euclid(1 << 33));
                if p - d > i64::from(TS_CLOCK) * 10 {
                    d = p;
                }
                Some(d)
            }
            (None, p) => p,
            (Some(_), None) => None,
        };
        let data = &pes[header..];
        match self.kind {
            0x1b => self.picture(data, pts, dts),
            _ => self.sound(data, pts),
        }
    }

    fn picture(&mut self, data: &[u8], pts: Option<i64>, dts: Option<i64>) -> io::Result<()> {
        let mut sample = Vec::with_capacity(data.len() + 16);
        let mut sync = false;
        for nal in nal_units(data) {
            let kind = nal[0] & 0x1f;
            match kind {
                // Access unit delimiters say nothing an MP4 file needs.
                9 => continue,
                7 if !self.sps.iter().any(|s| s == nal) => self.sps.push(nal.to_vec()),
                8 if !self.pps.iter().any(|s| s == nal) => self.pps.push(nal.to_vec()),
                5 => sync = true,
                _ => {}
            }
            sample.extend_from_slice(&(nal.len() as u32).to_be_bytes());
            sample.extend_from_slice(nal);
        }
        if sample.is_empty() {
            return Ok(());
        }
        let (dts, pts) = match (dts, pts) {
            (Some(d), Some(p)) => (d, p),
            _ => match self.samples.last() {
                // No time: right after the previous picture.
                Some(prev) => {
                    let step = self.samples.len().checked_sub(2).and_then(|i| self.samples.get(i)).map_or(3000, |p2| (prev.dts - p2.dts).max(1));
                    (prev.dts + step, prev.dts + step + i64::from(prev.cts))
                }
                None => (0, 0),
            },
        };
        self.out.write_all(&sample)?;
        self.samples.push(Sample {
            file: 0,
            offset: self.written,
            size: sample.len() as u32,
            dts,
            duration: 0,
            cts: (pts - dts).clamp(0, i64::from(i32::MAX)) as i32,
            sync,
            desc: 1,
        });
        self.written += sample.len() as u64;
        Ok(())
    }

    fn sound(&mut self, data: &[u8], pts: Option<i64>) -> io::Result<()> {
        let mut bytes = std::mem::take(&mut self.carry);
        let carried = bytes.len();
        bytes.extend_from_slice(data);
        let mut at = 0;
        let mut first = true;
        while at + 7 <= bytes.len() {
            let h = &bytes[at..];
            if h[0] != 0xff || h[1] & 0xf6 != 0xf0 {
                at += 1;
                continue;
            }
            let protection_absent = h[1] & 0x01 != 0;
            let config = Aac { object: ((h[2] >> 6) & 0x03) + 1, rate_index: (h[2] >> 2) & 0x0f, channels: ((h[2] & 0x01) << 2) | (h[3] >> 6) };
            let length = ((usize::from(h[3] & 0x03)) << 11) | (usize::from(h[4]) << 3) | usize::from(h[5] >> 5);
            let head = if protection_absent { 7 } else { 9 };
            if length < head {
                at += 1;
                continue;
            }
            if at + length > bytes.len() {
                break;
            }
            let blocks = u32::from(h[6] & 0x03) + 1;
            let aac = *self.aac.get_or_insert(config);
            let rate = i64::from(aac.rate());
            // Time in samples: where the PES says, unless that is within
            // half a frame of where the frames before end.
            let said = if first && at >= carried { pts.map(|p| p * rate / i64::from(TS_CLOCK)) } else { None };
            let time = match (self.next_audio, said) {
                (Some(next), Some(s)) if (s - next).abs() < 512 => next,
                (_, Some(s)) => s,
                (Some(next), None) => next,
                (None, None) => 0,
            };
            first = false;
            let frame = &bytes[at + head..at + length];
            self.out.write_all(frame)?;
            let duration = 1024 * blocks;
            self.samples.push(Sample { file: 0, offset: self.written, size: frame.len() as u32, dts: time, duration, cts: 0, sync: true, desc: 1 });
            self.written += frame.len() as u64;
            self.next_audio = Some(time + i64::from(duration));
            at += length;
        }
        self.carry = bytes[at..].to_vec();
        Ok(())
    }

    /// The stream, once everything has been read.
    fn finish(mut self, file: u32) -> Option<Stream> {
        if self.samples.is_empty() {
            return None;
        }
        for s in &mut self.samples {
            s.file = file;
        }
        match self.kind {
            0x1b => {
                // Durations from one decode time to the next.
                let n = self.samples.len();
                for i in 0..n {
                    let d = if i + 1 < n { self.samples[i + 1].dts - self.samples[i].dts } else { 0 };
                    self.samples[i].duration = d.clamp(0, i64::from(u32::MAX)) as u32;
                }
                if n >= 2 {
                    self.samples[n - 1].duration = self.samples[n - 2].duration;
                }
                let sps = self.sps.first()?.clone();
                let info = SpsInfo::parse(&sps)?;
                let mut stream = Stream::new(Media::Video, TS_CLOCK);
                stream.width = info.display_width() << 16;
                stream.height = info.height << 16;
                stream.entries = vec![avc1(&info, &self.sps, &self.pps)];
                stream.samples = self.samples;
                Some(stream)
            }
            _ => {
                let aac = self.aac?;
                let mut stream = Stream::new(Media::Audio, aac.rate());
                stream.entries = vec![mp4a(aac)];
                stream.samples = self.samples;
                Some(stream)
            }
        }
    }
}

/// What a sequence parameter set says that a sample description needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpsInfo {
    pub profile: u8,
    pub compatibility: u8,
    pub level: u8,
    pub chroma_format: u32,
    pub bit_depth_luma: u32,
    pub bit_depth_chroma: u32,
    pub width: u32,
    pub height: u32,
    pub sar: (u32, u32),
}

impl SpsInfo {
    pub fn parse(nal: &[u8]) -> Option<Self> {
        let raw = unescape(nal.get(1..)?);
        let mut b = Bits::new(&raw);
        let profile = b.bits(8)? as u8;
        let compatibility = b.bits(8)? as u8;
        let level = b.bits(8)? as u8;
        b.ue()?;
        let (mut chroma_format, mut bit_depth_luma, mut bit_depth_chroma) = (1, 8, 8);
        if matches!(profile, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135) {
            chroma_format = b.ue()?;
            if chroma_format == 3 {
                b.bit()?;
            }
            bit_depth_luma = b.ue()? + 8;
            bit_depth_chroma = b.ue()? + 8;
            b.bit()?;
            if b.bit()? == 1 {
                for i in 0..if chroma_format == 3 { 12 } else { 8 } {
                    if b.bit()? == 1 {
                        let size = if i < 6 { 16 } else { 64 };
                        let (mut last, mut next) = (8i32, 8i32);
                        for _ in 0..size {
                            if next != 0 {
                                let delta = b.se()?;
                                next = (last + delta + 256).rem_euclid(256);
                            }
                            last = if next == 0 { last } else { next };
                        }
                    }
                }
            }
        }
        b.ue()?; // log2_max_frame_num_minus4
        match b.ue()? {
            0 => {
                b.ue()?;
            }
            1 => {
                b.bit()?;
                b.se()?;
                b.se()?;
                for _ in 0..b.ue()?.min(255) {
                    b.se()?;
                }
            }
            _ => {}
        }
        b.ue()?; // max_num_ref_frames
        b.bit()?;
        let width_mbs = b.ue()? + 1;
        let height_units = b.ue()? + 1;
        let frame_mbs_only = b.bit()?;
        if frame_mbs_only == 0 {
            b.bit()?;
        }
        b.bit()?;
        let (mut left, mut right, mut top, mut bottom) = (0, 0, 0, 0);
        if b.bit()? == 1 {
            left = b.ue()?;
            right = b.ue()?;
            top = b.ue()?;
            bottom = b.ue()?;
        }
        let mut sar = (1, 1);
        if b.bit() == Some(1) && b.bit() == Some(1) {
            match b.bits(8) {
                Some(255) => {
                    let (w, h) = (b.bits(16).unwrap_or(1), b.bits(16).unwrap_or(1));
                    if w > 0 && h > 0 {
                        sar = (w, h);
                    }
                }
                Some(idc) => {
                    const TABLE: [(u32, u32); 17] = [(0, 0), (1, 1), (12, 11), (10, 11), (16, 11), (40, 33), (24, 11), (20, 11), (32, 11), (80, 33), (18, 11), (15, 11), (64, 33), (160, 99), (4, 3), (3, 2), (2, 1)];
                    if let Some(&(w, h)) = TABLE.get(idc as usize).filter(|&&(w, _)| w > 0) {
                        sar = (w, h);
                    }
                }
                None => {}
            }
        }
        let (crop_x, crop_y) = match chroma_format {
            0 => (1, 2 - frame_mbs_only),
            1 => (2, 2 * (2 - frame_mbs_only)),
            2 => (2, 2 - frame_mbs_only),
            _ => (1, 2 - frame_mbs_only),
        };
        let width = (width_mbs * 16).saturating_sub(crop_x * (left + right));
        let height = ((2 - frame_mbs_only) * height_units * 16).saturating_sub(crop_y * (top + bottom));
        Some(Self { profile, compatibility, level, chroma_format, bit_depth_luma, bit_depth_chroma, width, height, sar })
    }

    pub fn display_width(&self) -> u32 {
        (u64::from(self.width) * u64::from(self.sar.0) / u64::from(self.sar.1.max(1))) as u32
    }
}

fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(body.len() + 8);
    v.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
    v.extend_from_slice(kind);
    v.extend_from_slice(body);
    v
}

/// The H.264 sample description: `avc1` with its `avcC`.
fn avc1(info: &SpsInfo, sps: &[Vec<u8>], pps: &[Vec<u8>]) -> Vec<u8> {
    let mut c = vec![1, info.profile, info.compatibility, info.level, 0xff, 0xe0 | sps.len().min(31) as u8];
    for s in sps.iter().take(31) {
        c.extend_from_slice(&(s.len() as u16).to_be_bytes());
        c.extend_from_slice(s);
    }
    c.push(pps.len().min(255) as u8);
    for p in pps.iter().take(255) {
        c.extend_from_slice(&(p.len() as u16).to_be_bytes());
        c.extend_from_slice(p);
    }
    if matches!(info.profile, 100 | 110 | 122 | 144) {
        c.push(0xfc | (info.chroma_format & 3) as u8);
        c.push(0xf8 | (info.bit_depth_luma.saturating_sub(8) & 7) as u8);
        c.push(0xf8 | (info.bit_depth_chroma.saturating_sub(8) & 7) as u8);
        c.push(0);
    }
    let mut e = vec![0u8; 6];
    e.extend_from_slice(&1u16.to_be_bytes());
    e.extend_from_slice(&[0u8; 16]);
    e.extend_from_slice(&(info.width as u16).to_be_bytes());
    e.extend_from_slice(&(info.height as u16).to_be_bytes());
    e.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    e.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    e.extend_from_slice(&[0u8; 4]);
    e.extend_from_slice(&1u16.to_be_bytes());
    e.extend_from_slice(&[0u8; 32]);
    e.extend_from_slice(&0x0018u16.to_be_bytes());
    e.extend_from_slice(&(-1i16).to_be_bytes());
    e.extend(boxed(b"avcC", &c));
    if info.sar != (1, 1) {
        let mut p = Vec::new();
        p.extend_from_slice(&info.sar.0.to_be_bytes());
        p.extend_from_slice(&info.sar.1.to_be_bytes());
        e.extend(boxed(b"pasp", &p));
    }
    boxed(b"avc1", &e)
}

/// An MPEG-4 descriptor: tag, length, body.
fn descriptor(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![tag];
    let n = body.len() as u32;
    v.extend_from_slice(&[0x80 | ((n >> 21) & 0x7f) as u8, 0x80 | ((n >> 14) & 0x7f) as u8, 0x80 | ((n >> 7) & 0x7f) as u8, (n & 0x7f) as u8]);
    v.extend_from_slice(body);
    v
}

/// The AAC sample description: `mp4a` with its `esds`.
fn mp4a(aac: Aac) -> Vec<u8> {
    let mut dcd = vec![0x40, 0x15, 0, 0, 0];
    dcd.extend_from_slice(&0u32.to_be_bytes());
    dcd.extend_from_slice(&0u32.to_be_bytes());
    dcd.extend(descriptor(0x05, &aac.config()));
    let mut es = vec![0, 0, 0];
    es.extend(descriptor(0x04, &dcd));
    es.extend(descriptor(0x06, &[0x02]));
    let mut esds = vec![0u8; 4];
    esds.extend(descriptor(0x03, &es));
    let mut e = vec![0u8; 6];
    e.extend_from_slice(&1u16.to_be_bytes());
    e.extend_from_slice(&[0u8; 8]);
    // Channel configuration 0 names its channels elsewhere: two is safe.
    e.extend_from_slice(&u16::from(if aac.channels == 0 { 2 } else { aac.channels.min(8) }).to_be_bytes());
    e.extend_from_slice(&16u16.to_be_bytes());
    e.extend_from_slice(&[0u8; 4]);
    e.extend_from_slice(&(aac.rate().min(65535) << 16).to_be_bytes());
    e.extend(boxed(b"esds", &esds));
    boxed(b"mp4a", &e)
}

/// HLS packed audio: an ID3 tag, then ADTS frames. The tag's
/// `com.apple.streaming.transportStreamTimestamp` says when the first
/// frame plays, on the video's clock.
pub fn demux_packed(files: &[PathBuf], dir: &Path, file: u32) -> io::Result<Option<(Stream, PathBuf)>> {
    let path = dir.join("es-audio.bin");
    let out = BufWriter::with_capacity(1 << 20, File::create(&path)?);
    let mut es = Elementary {
        kind: 0x0f, pes: Vec::new(), out, path, written: 0, samples: Vec::new(), sps: Vec::new(), pps: Vec::new(),
        aac: None, next_audio: None, carry: Vec::new(), last_pts: None,
    };
    for f in files {
        let mut bytes = Vec::new();
        File::open(f)?.read_to_end(&mut bytes)?;
        let mut at = 0;
        let mut pts = None;
        while bytes.len() >= at + 10 && &bytes[at..at + 3] == b"ID3" {
            let size = bytes[at + 6..at + 10].iter().fold(0usize, |v, b| (v << 7) | usize::from(b & 0x7f));
            let footer = if bytes[at + 5] & 0x10 != 0 { 10 } else { 0 };
            let end = (at + 10 + size + footer).min(bytes.len());
            if let Some(p) = id3_timestamp(&bytes[at + 10..end]) {
                pts = Some(unwrap_clock(&mut es.last_pts, p));
            }
            at = end;
        }
        es.carry.clear();
        es.sound(&bytes[at..], pts)?;
    }
    es.out.flush()?;
    let path = es.path.clone();
    Ok(es.finish(file).map(|s| (s, path)))
}

/// The transport stream time stamp in an ID3 tag's PRIV frame.
fn id3_timestamp(tag: &[u8]) -> Option<i64> {
    const OWNER: &[u8] = b"com.apple.streaming.transportStreamTimestamp\0";
    let at = tag.windows(OWNER.len()).position(|w| w == OWNER)? + OWNER.len();
    let b = tag.get(at..at + 8)?;
    Some((i64::from_be_bytes(b.try_into().ok()?)) & ((1 << 33) - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nal_units_are_found_between_start_codes() {
        let b = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 9, 9];
        let units = nal_units(&b);
        assert_eq!(units, vec![&[0x67, 1, 2][..], &[0x68, 3][..], &[0x65, 9, 9][..]]);
    }

    #[test]
    fn the_clock_is_carried_over_its_wrap() {
        let mut last = None;
        assert_eq!(unwrap_clock(&mut last, (1 << 33) - 100), (1 << 33) - 100);
        assert_eq!(unwrap_clock(&mut last, 50), (1 << 33) + 50);
        assert_eq!(unwrap_clock(&mut last, 3000), (1 << 33) + 3000);
    }

    #[test]
    fn a_1080p_sps_says_1920_by_1080() {
        // x264, High profile, 1920x1080 (1088 coded, cropped by 8).
        let sps = [0x67, 0x64, 0x00, 0x28, 0xac, 0xd9, 0x40, 0x78, 0x02, 0x27, 0xe5, 0xc0, 0x44, 0x00, 0x00, 0x03, 0x00, 0x04, 0x00, 0x00, 0x03, 0x00, 0xf0, 0x3c, 0x60, 0xc6, 0x58];
        let info = SpsInfo::parse(&sps).expect("parses");
        assert_eq!((info.profile, info.level), (100, 40));
        assert_eq!((info.width, info.height), (1920, 1080));
        assert_eq!(info.chroma_format, 1);
    }
}
