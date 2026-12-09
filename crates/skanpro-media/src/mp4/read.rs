//! Reading the tracks of MP4 files: a plain file (`moov` with its sample
//! tables), or an init piece followed by fragments (`moof` + `mdat`), as
//! DASH and HLS send them. Several files make one presentation: their
//! samples point into whichever file holds them.

use super::{boxes, find, path, BoxAt, Media, Sample, Stream, UNDETERMINED};
use crate::bytes::{u16_at, u32_at, u64_at, Cursor};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

/// One file to read, and where its bytes began in the resource it was cut
/// from (a byte range), so that absolute offsets in it can be followed.
#[derive(Clone, Debug)]
pub struct Piece<'a> {
    pub path: &'a Path,
    /// This file's index in the remux's list.
    pub file: u32,
    pub origin: u64,
}

/// Defaults for a track's fragments (`trex`).
#[derive(Clone, Copy, Debug, Default)]
struct Defaults {
    desc: u32,
    duration: u32,
    size: u32,
    flags: u32,
}

struct Reading {
    tracks: Vec<(u32, Stream, Defaults)>,
    /// The next decode time of each track, for fragments without `tfdt`.
    next_dts: Vec<i64>,
}

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

/// The tracks in these files, in the order the first `moov` lists them.
pub fn read(pieces: &[Piece]) -> io::Result<Vec<Stream>> {
    let mut reading = Reading { tracks: Vec::new(), next_dts: Vec::new() };
    for piece in pieces {
        let mut file = File::open(piece.path)?;
        let len = file.metadata()?.len();
        let mut at = 0u64;
        while at + 8 <= len {
            file.seek(SeekFrom::Start(at))?;
            let mut head = [0u8; 16];
            let got = read_up_to(&mut file, &mut head)?;
            if got < 8 {
                break;
            }
            let size32 = u32::from_be_bytes(head[0..4].try_into().unwrap_or_default());
            let kind: [u8; 4] = head[4..8].try_into().unwrap_or(*b"    ");
            let size = match size32 {
                0 => len - at,
                1 if got >= 16 => u64::from_be_bytes(head[8..16].try_into().unwrap_or_default()),
                1 => break,
                n => u64::from(n),
            };
            if size < 8 || at + size > len {
                // A piece cut short: what came whole is kept.
                break;
            }
            if &kind == b"moov" || &kind == b"moof" {
                if size > 512 << 20 {
                    return Err(bad("a box too large to be a movie header"));
                }
                let mut whole = vec![0u8; size as usize];
                file.seek(SeekFrom::Start(at))?;
                file.read_exact(&mut whole)?;
                if &kind == b"moov" {
                    if reading.tracks.is_empty() {
                        reading.movie(&whole, piece)?;
                    }
                } else {
                    reading.fragment(&whole, at, piece);
                }
            }
            at += size;
        }
    }
    Ok(reading.tracks.into_iter().map(|(_, stream, _)| stream).collect())
}

fn read_up_to(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match file.read(&mut buf[got..])? {
            0 => break,
            n => got += n,
        }
    }
    Ok(got)
}

/// A full box's version and the rest of its body after version and flags.
fn full(b: &[u8], x: &BoxAt) -> Option<(u8, u32, usize)> {
    let vf = u32_at(b, x.body)?;
    Some(((vf >> 24) as u8, vf & 0x00ff_ffff, x.body + 4))
}

impl Reading {
    fn movie(&mut self, b: &[u8], piece: &Piece) -> io::Result<()> {
        let moov = find(b, 0, b.len(), b"moov").ok_or_else(|| bad("no movie header"))?;
        let mut defaults: Vec<(u32, Defaults)> = Vec::new();
        if let Some(mvex) = find(b, moov.body, moov.end, b"mvex") {
            for trex in boxes(b, mvex.body, mvex.end).into_iter().filter(|x| &x.kind == b"trex") {
                let at = trex.body + 4;
                if let (Some(id), Some(desc), Some(duration), Some(size), Some(flags)) =
                    (u32_at(b, at), u32_at(b, at + 4), u32_at(b, at + 8), u32_at(b, at + 12), u32_at(b, at + 16))
                {
                    defaults.push((id, Defaults { desc, duration, size, flags }));
                }
            }
        }
        for trak in boxes(b, moov.body, moov.end).into_iter().filter(|x| &x.kind == b"trak") {
            let Some((id, stream)) = track(b, &trak, piece) else { continue };
            let d = defaults.iter().find(|(i, _)| *i == id).map(|(_, d)| *d).unwrap_or(Defaults { desc: 1, ..Defaults::default() });
            let next = stream.samples.last().map_or(0, |s| s.dts + i64::from(s.duration));
            self.tracks.push((id, stream, d));
            self.next_dts.push(next);
        }
        if self.tracks.is_empty() {
            return Err(bad("a movie header without tracks"));
        }
        Ok(())
    }

    /// A fragment: `b` is the whole `moof`, which began at `at` in the file.
    fn fragment(&mut self, b: &[u8], at: u64, piece: &Piece) {
        let Some(moof) = find(b, 0, b.len(), b"moof") else { return };
        // Where the previous track fragment's data ended: the base for one
        // that names none (ISO/IEC 14496-12, 8.8.7.1).
        let mut previous_end = at;
        for traf in boxes(b, moof.body, moof.end).into_iter().filter(|x| &x.kind == b"traf") {
            let Some(tfhd) = find(b, traf.body, traf.end, b"tfhd") else { continue };
            let Some((_, flags, mut p)) = full(b, &tfhd) else { continue };
            let Some(id) = u32_at(b, p) else { continue };
            p += 4;
            let Some(index) = self.tracks.iter().position(|(i, ..)| *i == id) else { continue };
            let d = self.tracks[index].2;
            let mut base = None;
            if flags & 0x01 != 0 {
                base = u64_at(b, p).map(|absolute| absolute.saturating_sub(piece.origin));
                p += 8;
            }
            let mut desc = d.desc;
            if flags & 0x02 != 0 {
                desc = u32_at(b, p).unwrap_or(desc);
                p += 4;
            }
            let mut duration = d.duration;
            if flags & 0x08 != 0 {
                duration = u32_at(b, p).unwrap_or(duration);
                p += 4;
            }
            let mut size = d.size;
            if flags & 0x10 != 0 {
                size = u32_at(b, p).unwrap_or(size);
                p += 4;
            }
            let mut sample_flags = d.flags;
            if flags & 0x20 != 0 {
                sample_flags = u32_at(b, p).unwrap_or(sample_flags);
            }
            let base = base.unwrap_or(if flags & 0x20000 != 0 { at } else { previous_end });
            if let Some(tfdt) = find(b, traf.body, traf.end, b"tfdt") {
                if let Some((version, _, q)) = full(b, &tfdt) {
                    let time = if version == 1 { u64_at(b, q) } else { u32_at(b, q).map(u64::from) };
                    if let Some(time) = time {
                        self.next_dts[index] = time as i64;
                    }
                }
            }
            let mut position = base;
            for trun in boxes(b, traf.body, traf.end).into_iter().filter(|x| &x.kind == b"trun") {
                let Some((version, tflags, q)) = full(b, &trun) else { continue };
                let mut c = Cursor::new(&b[..trun.end]);
                c.at = q;
                let Some(count) = c.u32() else { continue };
                if tflags & 0x01 != 0 {
                    let Some(offset) = c.u32() else { continue };
                    position = (base as i64 + i64::from(offset as i32)).max(0) as u64;
                }
                let mut first_flags = None;
                if tflags & 0x04 != 0 {
                    first_flags = c.u32();
                }
                let stream = &mut self.tracks[index].1;
                stream.samples.reserve(count as usize);
                for n in 0..count {
                    let sd = if tflags & 0x100 != 0 { c.u32() } else { Some(duration) };
                    let ss = if tflags & 0x200 != 0 { c.u32() } else { Some(size) };
                    let sf = if tflags & 0x400 != 0 { c.u32() } else if n == 0 { first_flags.or(Some(sample_flags)) } else { Some(sample_flags) };
                    let sc = if tflags & 0x800 != 0 { c.u32().map(|v| if version == 0 { v.min(i32::MAX as u32) as i32 } else { v as i32 }) } else { Some(0) };
                    let (Some(sd), Some(ss), Some(sf), Some(sc)) = (sd, ss, sf, sc) else { break };
                    let dts = self.next_dts[index];
                    stream.samples.push(Sample {
                        file: piece.file,
                        offset: position,
                        size: ss,
                        dts,
                        duration: sd,
                        cts: sc,
                        sync: sf & 0x0001_0000 == 0,
                        desc: desc.max(1),
                    });
                    self.next_dts[index] = dts + i64::from(sd);
                    position += u64::from(ss);
                }
            }
            previous_end = position;
        }
    }
}

/// A `trak`: its id and its stream, with the samples its tables list
/// (none in a fragmented file's init piece).
fn track(b: &[u8], trak: &BoxAt, piece: &Piece) -> Option<(u32, Stream)> {
    let tkhd = find(b, trak.body, trak.end, b"tkhd")?;
    let (version, _, p) = full(b, &tkhd)?;
    let id = if version == 1 { u32_at(b, p + 16)? } else { u32_at(b, p + 8)? };
    // Width and height are the last two fields.
    let width = u32_at(b, tkhd.end - 8).unwrap_or(0);
    let height = u32_at(b, tkhd.end - 4).unwrap_or(0);
    let mdia = find(b, trak.body, trak.end, b"mdia")?;
    let mdhd = find(b, mdia.body, mdia.end, b"mdhd")?;
    let (version, _, p) = full(b, &mdhd)?;
    let (timescale, language) = if version == 1 { (u32_at(b, p + 16)?, u16_at(b, p + 28)?) } else { (u32_at(b, p + 8)?, u16_at(b, p + 16)?) };
    let hdlr = find(b, mdia.body, mdia.end, b"hdlr")?;
    let media = match b.get(hdlr.body + 8..hdlr.body + 12) {
        Some(b"vide") => Media::Video,
        Some(b"soun") => Media::Audio,
        _ => Media::Other,
    };
    let mut stream = Stream::new(media, timescale.max(1));
    stream.language = if language == 0 { UNDETERMINED } else { language };
    stream.width = width;
    stream.height = height;
    let stbl = path(b, mdia.body, mdia.end, &[b"minf", b"stbl"])?;
    let stsd = find(b, stbl.body, stbl.end, b"stsd")?;
    stream.entries = boxes(b, stsd.body + 8, stsd.end).into_iter().map(|x| b[x.start..x.end].to_vec()).collect();
    if stream.entries.is_empty() {
        return None;
    }
    // The first edit that shows something: where the presentation begins.
    if let Some(elst) = path(b, trak.body, trak.end, &[b"edts", b"elst"]) {
        if let Some((version, _, p)) = full(b, &elst) {
            let count = u32_at(b, p).unwrap_or(0);
            let step = if version == 1 { 20 } else { 12 };
            for n in 0..count.min(16) as usize {
                let at = p + 4 + n * step;
                let media_time = if version == 1 { u64_at(b, at + 8).map(|v| v as i64) } else { u32_at(b, at + 4).map(|v| i64::from(v as i32)) };
                match media_time {
                    Some(-1) => continue,
                    Some(m) => {
                        stream.edit = Some(m);
                        break;
                    }
                    None => break,
                }
            }
        }
    }
    stream.samples = table(b, &stbl, piece.file).unwrap_or_default();
    Some((id, stream))
}

/// A plain file's sample tables, put together.
fn table(b: &[u8], stbl: &BoxAt, file: u32) -> Option<Vec<Sample>> {
    let get = |kind: &[u8; 4]| find(b, stbl.body, stbl.end, kind);
    let stsz = get(b"stsz").or_else(|| get(b"stz2"))?;
    let stts = get(b"stts")?;
    let stsc = get(b"stsc")?;
    let (offsets_box, wide) = match get(b"stco") {
        Some(x) => (x, false),
        None => (get(b"co64")?, true),
    };
    // Sizes.
    let mut sizes = Vec::new();
    {
        let p = stsz.body + 4;
        if &stsz.kind == b"stsz" {
            let fixed = u32_at(b, p)?;
            let count = u32_at(b, p + 4)? as usize;
            if count > 50_000_000 {
                return None;
            }
            sizes.reserve(count);
            for n in 0..count {
                sizes.push(if fixed != 0 { fixed } else { u32_at(b, p + 8 + n * 4)? });
            }
        } else {
            let field = *b.get(p + 3)?;
            let count = u32_at(b, p + 4)? as usize;
            for n in 0..count {
                let v = match field {
                    4 => {
                        let byte = *b.get(p + 8 + n / 2)?;
                        u32::from(if n % 2 == 0 { byte >> 4 } else { byte & 0x0f })
                    }
                    8 => u32::from(*b.get(p + 8 + n)?),
                    16 => u32::from(u16_at(b, p + 8 + n * 2)?),
                    _ => return None,
                };
                sizes.push(v);
            }
        }
    }
    let total = sizes.len();
    // Chunk offsets.
    let p = offsets_box.body + 4;
    let chunks = u32_at(b, p)? as usize;
    let mut offsets = Vec::with_capacity(chunks);
    for n in 0..chunks {
        offsets.push(if wide { u64_at(b, p + 4 + n * 8)? } else { u64::from(u32_at(b, p + 4 + n * 4)?) });
    }
    // Samples to chunks.
    let p = stsc.body + 4;
    let runs = u32_at(b, p)? as usize;
    let mut stsc_rows = Vec::with_capacity(runs);
    for n in 0..runs {
        let at = p + 4 + n * 12;
        stsc_rows.push((u32_at(b, at)?, u32_at(b, at + 4)?, u32_at(b, at + 8)?));
    }
    let mut samples = Vec::with_capacity(total);
    let mut index = 0usize;
    for (row, &(first, per_chunk, desc)) in stsc_rows.iter().enumerate() {
        let last = stsc_rows.get(row + 1).map_or(chunks as u32 + 1, |r| r.0);
        for chunk in first..last {
            let Some(&base) = offsets.get(chunk as usize - 1) else { break };
            let mut at = base;
            for _ in 0..per_chunk {
                let Some(&size) = sizes.get(index) else { break };
                samples.push(Sample { file, offset: at, size, dts: 0, duration: 0, cts: 0, sync: true, desc: desc.max(1) });
                at += u64::from(size);
                index += 1;
            }
        }
    }
    // Times.
    let p = stts.body + 4;
    let runs = u32_at(b, p)? as usize;
    let (mut n, mut dts) = (0usize, 0i64);
    for r in 0..runs {
        let count = u32_at(b, p + 4 + r * 8)?;
        let delta = u32_at(b, p + 8 + r * 8)?;
        for _ in 0..count {
            if let Some(s) = samples.get_mut(n) {
                s.dts = dts;
                s.duration = delta;
            }
            n += 1;
            dts += i64::from(delta);
        }
    }
    if let Some(ctts) = get(b"ctts") {
        let (version, _, p) = full(b, &ctts)?;
        let runs = u32_at(b, p)? as usize;
        let mut n = 0usize;
        for r in 0..runs {
            let count = u32_at(b, p + 4 + r * 8)?;
            let raw = u32_at(b, p + 8 + r * 8)?;
            let offset = if version == 0 { raw.min(i32::MAX as u32) as i32 } else { raw as i32 };
            for _ in 0..count {
                if let Some(s) = samples.get_mut(n) {
                    s.cts = offset;
                }
                n += 1;
            }
        }
    }
    if let Some(stss) = get(b"stss") {
        let p = stss.body + 4;
        let count = u32_at(b, p)? as usize;
        for s in samples.iter_mut() {
            s.sync = false;
        }
        for n in 0..count {
            let number = u32_at(b, p + 4 + n * 4)? as usize;
            if let Some(s) = samples.get_mut(number.wrapping_sub(1)) {
                s.sync = true;
            }
        }
    }
    Some(samples)
}
