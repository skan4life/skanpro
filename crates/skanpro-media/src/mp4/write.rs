//! Writing one plain MP4 file from tracks read elsewhere: the movie header
//! first ("fast start": a player can begin before the end has arrived),
//! then every sample's bytes, copied, the tracks' pieces interleaved by
//! time as a muxer does, about a second at a time.

use super::{Media, Sample, Stream};
use std::fs::File;
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The movie's own timescale (milliseconds).
const MOVIE_SCALE: u32 = 1000;
/// About this long of one track before the other's turn.
const CHUNK_SECONDS: f64 = 1.0;

/// A run of one track's samples, kept together in the file.
#[derive(Clone, Copy, Debug)]
struct Chunk {
    stream: usize,
    first: usize,
    count: usize,
    start: f64,
}

/// Tracks to write, and where they start on the shared timeline.
struct Layout<'a> {
    streams: &'a [Stream],
    /// Per stream: seconds of nothing before it starts (an empty edit).
    delay: Vec<f64>,
    chunks: Vec<Chunk>,
    /// Chunks of each stream, in order, as indexes into `chunks`.
    per_stream: Vec<Vec<usize>>,
    payload: u64,
}

fn put_u16(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_be_bytes());
}
fn put_u32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_be_bytes());
}
fn put_u64(v: &mut Vec<u8>, x: u64) {
    v.extend_from_slice(&x.to_be_bytes());
}

/// A box around `body`.
fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(body.len() + 8);
    put_u32(&mut v, (body.len() + 8) as u32);
    v.extend_from_slice(kind);
    v.extend_from_slice(body);
    v
}

/// A full box: version and flags, then `body`.
fn full(kind: &[u8; 4], version: u8, flags: u32, body: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(body.len() + 4);
    put_u32(&mut b, (u32::from(version) << 24) | (flags & 0x00ff_ffff));
    b.extend_from_slice(body);
    boxed(kind, &b)
}

const MATRIX: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];

fn seconds_to(scale: u32, seconds: f64) -> u64 {
    (seconds.max(0.0) * f64::from(scale)).round() as u64
}

impl<'a> Layout<'a> {
    fn new(streams: &'a [Stream]) -> Self {
        let starts: Vec<f64> = streams.iter().map(Stream::start_seconds).collect();
        let earliest = starts.iter().copied().fold(f64::INFINITY, f64::min);
        let earliest = if earliest.is_finite() { earliest } else { 0.0 };
        let delay: Vec<f64> = starts.iter().map(|s| {
            let d = s - earliest;
            // Less than a millisecond is no delay.
            if d > 0.001 { d } else { 0.0 }
        }).collect();
        let mut chunks = Vec::new();
        let mut per_stream = vec![Vec::new(); streams.len()];
        let mut payload = 0u64;
        for (index, stream) in streams.iter().enumerate() {
            let scale = f64::from(stream.timescale.max(1));
            let first_dts = stream.samples.first().map_or(0, |s| s.dts);
            let span = (CHUNK_SECONDS * scale) as i64;
            let mut at = 0;
            while at < stream.samples.len() {
                let head = stream.samples[at];
                let mut end = at + 1;
                while end < stream.samples.len()
                    && stream.samples[end].dts - head.dts < span
                    && stream.samples[end].desc == head.desc
                    && end - at < 4096
                {
                    end += 1;
                }
                payload += stream.samples[at..end].iter().map(|s| u64::from(s.size)).sum::<u64>();
                per_stream[index].push(chunks.len());
                chunks.push(Chunk { stream: index, first: at, count: end - at, start: delay[index] + (head.dts - first_dts) as f64 / scale });
                at = end;
            }
        }
        Self { streams, delay, chunks, per_stream, payload }
    }

    /// The order the chunks go into the file: by time, then by track.
    fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.chunks.len()).collect();
        order.sort_by(|&a, &b| {
            let (a, b) = (&self.chunks[a], &self.chunks[b]);
            a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal).then(a.stream.cmp(&b.stream))
        });
        order
    }

    fn track_movie_duration(&self, index: usize) -> u64 {
        let s = &self.streams[index];
        seconds_to(MOVIE_SCALE, self.delay[index]) + (s.presented() * u64::from(MOVIE_SCALE)).div_ceil(u64::from(s.timescale.max(1)))
    }

    fn moov(&self, offsets: &[u64], wide: bool) -> Vec<u8> {
        let duration = (0..self.streams.len()).map(|i| self.track_movie_duration(i)).max().unwrap_or(0);
        let mut body = Vec::new();
        // mvhd
        let mut m = Vec::new();
        let v1 = duration > u64::from(u32::MAX);
        if v1 {
            put_u64(&mut m, 0);
            put_u64(&mut m, 0);
            put_u32(&mut m, MOVIE_SCALE);
            put_u64(&mut m, duration);
        } else {
            put_u32(&mut m, 0);
            put_u32(&mut m, 0);
            put_u32(&mut m, MOVIE_SCALE);
            put_u32(&mut m, duration as u32);
        }
        put_u32(&mut m, 0x0001_0000);
        put_u16(&mut m, 0x0100);
        m.extend_from_slice(&[0u8; 10]);
        for x in MATRIX {
            put_u32(&mut m, x);
        }
        m.extend_from_slice(&[0u8; 24]);
        put_u32(&mut m, self.streams.len() as u32 + 1);
        body.extend(full(b"mvhd", u8::from(v1), 0, &m));
        for index in 0..self.streams.len() {
            body.extend(self.trak(index, offsets, wide));
        }
        boxed(b"moov", &body)
    }

    fn trak(&self, index: usize, offsets: &[u64], wide: bool) -> Vec<u8> {
        let s = &self.streams[index];
        let id = index as u32 + 1;
        let movie_duration = self.track_movie_duration(index);
        let mut body = Vec::new();
        // tkhd
        let (mut width, mut height) = (s.width, s.height);
        if s.media == Media::Video && (width == 0 || height == 0) {
            if let Some(e) = s.entries.first() {
                width = u32::from(u16::from_be_bytes([*e.get(32).unwrap_or(&0), *e.get(33).unwrap_or(&0)])) << 16;
                height = u32::from(u16::from_be_bytes([*e.get(34).unwrap_or(&0), *e.get(35).unwrap_or(&0)])) << 16;
            }
        }
        let mut t = Vec::new();
        let v1 = movie_duration > u64::from(u32::MAX);
        if v1 {
            put_u64(&mut t, 0);
            put_u64(&mut t, 0);
            put_u32(&mut t, id);
            put_u32(&mut t, 0);
            put_u64(&mut t, movie_duration);
        } else {
            put_u32(&mut t, 0);
            put_u32(&mut t, 0);
            put_u32(&mut t, id);
            put_u32(&mut t, 0);
            put_u32(&mut t, movie_duration as u32);
        }
        t.extend_from_slice(&[0u8; 8]);
        put_u16(&mut t, 0); // layer
        put_u16(&mut t, 0); // alternate group
        put_u16(&mut t, if s.media == Media::Audio { 0x0100 } else { 0 });
        put_u16(&mut t, 0);
        for x in MATRIX {
            put_u32(&mut t, x);
        }
        put_u32(&mut t, if s.media == Media::Video { width } else { 0 });
        put_u32(&mut t, if s.media == Media::Video { height } else { 0 });
        body.extend(full(b"tkhd", u8::from(v1), 0x3, &t));
        // edts: nothing for the delay, then the track from where it begins.
        let first_dts = s.samples.first().map_or(0, |x| x.dts);
        let media_time = (s.begin() - first_dts).max(0) as u64;
        let delay = seconds_to(MOVIE_SCALE, self.delay[index]);
        if delay > 0 || media_time > 0 {
            let shown = movie_duration - delay;
            let mut e = Vec::new();
            let entries: Vec<(u64, i64)> = if delay > 0 { vec![(delay, -1), (shown, media_time as i64)] } else { vec![(shown, media_time as i64)] };
            let v1 = entries.iter().any(|&(d, m)| d > u64::from(u32::MAX) || m > i64::from(i32::MAX));
            put_u32(&mut e, entries.len() as u32);
            for (d, m) in entries {
                if v1 {
                    put_u64(&mut e, d);
                    put_u64(&mut e, m as u64);
                } else {
                    put_u32(&mut e, d as u32);
                    put_u32(&mut e, m as i32 as u32);
                }
                put_u16(&mut e, 1);
                put_u16(&mut e, 0);
            }
            body.extend(boxed(b"edts", &full(b"elst", u8::from(v1), 0, &e)));
        }
        // mdia
        let mut mdia = Vec::new();
        let media_duration = s.duration();
        let mut h = Vec::new();
        let v1 = media_duration > u64::from(u32::MAX);
        if v1 {
            put_u64(&mut h, 0);
            put_u64(&mut h, 0);
            put_u32(&mut h, s.timescale);
            put_u64(&mut h, media_duration);
        } else {
            put_u32(&mut h, 0);
            put_u32(&mut h, 0);
            put_u32(&mut h, s.timescale);
            put_u32(&mut h, media_duration as u32);
        }
        put_u16(&mut h, s.language);
        put_u16(&mut h, 0);
        mdia.extend(full(b"mdhd", u8::from(v1), 0, &h));
        let (handler, name, header): (&[u8; 4], &[u8], Vec<u8>) = match s.media {
            Media::Video => (b"vide", b"VideoHandler\0", full(b"vmhd", 0, 1, &[0u8; 8])),
            Media::Audio => (b"soun", b"SoundHandler\0", full(b"smhd", 0, 0, &[0u8; 4])),
            Media::Other => (b"meta", b"DataHandler\0", full(b"nmhd", 0, 0, &[])),
        };
        let mut r = Vec::new();
        put_u32(&mut r, 0);
        r.extend_from_slice(handler);
        r.extend_from_slice(&[0u8; 12]);
        r.extend_from_slice(name);
        mdia.extend(full(b"hdlr", 0, 0, &r));
        let mut minf = header;
        let mut dref = Vec::new();
        put_u32(&mut dref, 1);
        dref.extend(full(b"url ", 0, 1, &[]));
        minf.extend(boxed(b"dinf", &full(b"dref", 0, 0, &dref)));
        minf.extend(boxed(b"stbl", &self.stbl(index, offsets, wide)));
        mdia.extend(boxed(b"minf", &minf));
        body.extend(boxed(b"mdia", &mdia));
        boxed(b"trak", &body)
    }

    fn stbl(&self, index: usize, offsets: &[u64], wide: bool) -> Vec<u8> {
        let s = &self.streams[index];
        let samples: &[Sample] = &s.samples;
        let mut out = Vec::new();
        // stsd
        let mut d = Vec::new();
        put_u32(&mut d, s.entries.len() as u32);
        for e in &s.entries {
            d.extend_from_slice(e);
        }
        out.extend(full(b"stsd", 0, 0, &d));
        // stts
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for x in samples {
            match runs.last_mut() {
                Some((n, d)) if *d == x.duration => *n += 1,
                _ => runs.push((1, x.duration)),
            }
        }
        let mut t = Vec::new();
        put_u32(&mut t, runs.len() as u32);
        for (n, d) in runs {
            put_u32(&mut t, n);
            put_u32(&mut t, d);
        }
        out.extend(full(b"stts", 0, 0, &t));
        // ctts
        if samples.iter().any(|x| x.cts != 0) {
            let negative = samples.iter().any(|x| x.cts < 0);
            let mut runs: Vec<(u32, i32)> = Vec::new();
            for x in samples {
                match runs.last_mut() {
                    Some((n, c)) if *c == x.cts => *n += 1,
                    _ => runs.push((1, x.cts)),
                }
            }
            let mut c = Vec::new();
            put_u32(&mut c, runs.len() as u32);
            for (n, v) in runs {
                put_u32(&mut c, n);
                put_u32(&mut c, v as u32);
            }
            out.extend(full(b"ctts", u8::from(negative), 0, &c));
        }
        // stss
        if samples.iter().any(|x| !x.sync) {
            let syncs: Vec<u32> = samples.iter().enumerate().filter(|(_, x)| x.sync).map(|(i, _)| i as u32 + 1).collect();
            let mut v = Vec::new();
            put_u32(&mut v, syncs.len() as u32);
            for n in syncs {
                put_u32(&mut v, n);
            }
            out.extend(full(b"stss", 0, 0, &v));
        }
        // stsc
        let mut rows: Vec<(u32, u32, u32)> = Vec::new();
        for (n, &c) in self.per_stream[index].iter().enumerate() {
            let chunk = &self.chunks[c];
            let desc = samples[chunk.first].desc;
            if rows.last().is_none_or(|&(_, count, d)| count != chunk.count as u32 || d != desc) {
                rows.push((n as u32 + 1, chunk.count as u32, desc));
            }
        }
        let mut v = Vec::new();
        put_u32(&mut v, rows.len() as u32);
        for (a, b, c) in rows {
            put_u32(&mut v, a);
            put_u32(&mut v, b);
            put_u32(&mut v, c);
        }
        out.extend(full(b"stsc", 0, 0, &v));
        // stsz
        let mut v = Vec::new();
        put_u32(&mut v, 0);
        put_u32(&mut v, samples.len() as u32);
        for x in samples {
            put_u32(&mut v, x.size);
        }
        out.extend(full(b"stsz", 0, 0, &v));
        // stco / co64
        let mut v = Vec::new();
        put_u32(&mut v, self.per_stream[index].len() as u32);
        for &c in &self.per_stream[index] {
            if wide {
                put_u64(&mut v, offsets[c]);
            } else {
                put_u32(&mut v, offsets[c] as u32);
            }
        }
        out.extend(full(if wide { b"co64" } else { b"stco" }, 0, 0, &v));
        out
    }
}

fn ftyp(streams: &[Stream]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"isom");
    put_u32(&mut b, 0x200);
    b.extend_from_slice(b"isomiso2");
    let codecs: Vec<[u8; 4]> = streams.iter().map(Stream::codec).collect();
    if codecs.iter().any(|c| c == b"avc1" || c == b"avc3") {
        b.extend_from_slice(b"avc1");
    }
    if codecs.iter().any(|c| c == b"av01") {
        b.extend_from_slice(b"av01");
    }
    b.extend_from_slice(b"mp41");
    boxed(b"ftyp", &b)
}

/// Write `streams` (whose samples are in `files`) as one MP4 file at `out`.
/// `progress` hears the bytes written so far and in all. Returns the
/// file's size.
pub fn write(streams: &[Stream], files: &[PathBuf], out: &Path, progress: &mut dyn FnMut(u64, u64)) -> io::Result<u64> {
    if streams.iter().all(|s| s.samples.is_empty()) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "no samples to write"));
    }
    let layout = Layout::new(streams);
    let order = layout.order();
    let ftyp = ftyp(streams);
    let large = layout.payload + 8 > u64::from(u32::MAX);
    let mdat_header = if large { 16 } else { 8 };
    // Offsets need the header's size, which does not depend on them.
    let guess = layout.moov(&vec![0; layout.chunks.len()], true);
    let wide = ftyp.len() as u64 + guess.len() as u64 + mdat_header + layout.payload > u64::from(u32::MAX);
    let sized = if wide { guess.len() } else { layout.moov(&vec![0; layout.chunks.len()], false).len() };
    let mut offsets = vec![0u64; layout.chunks.len()];
    let mut at = ftyp.len() as u64 + sized as u64 + mdat_header;
    for &c in &order {
        offsets[c] = at;
        let chunk = &layout.chunks[c];
        at += streams[chunk.stream].samples[chunk.first..chunk.first + chunk.count].iter().map(|s| u64::from(s.size)).sum::<u64>();
    }
    let moov = layout.moov(&offsets, wide);
    debug_assert_eq!(moov.len(), sized);
    let total = ftyp.len() as u64 + moov.len() as u64 + mdat_header + layout.payload;

    let mut w = BufWriter::with_capacity(1 << 20, File::create(out)?);
    w.write_all(&ftyp)?;
    w.write_all(&moov)?;
    if large {
        w.write_all(&1u32.to_be_bytes())?;
        w.write_all(b"mdat")?;
        w.write_all(&(layout.payload + 16).to_be_bytes())?;
    } else {
        w.write_all(&((layout.payload + 8) as u32).to_be_bytes())?;
        w.write_all(b"mdat")?;
    }
    let mut written = ftyp.len() as u64 + moov.len() as u64 + mdat_header;
    let mut open: Vec<Option<File>> = (0..files.len()).map(|_| None).collect();
    let mut buffer = vec![0u8; 1 << 20];
    let mut told = 0u64;
    for &c in &order {
        let chunk = layout.chunks[c];
        let samples = &streams[chunk.stream].samples[chunk.first..chunk.first + chunk.count];
        // Runs of samples that lie one after the other in one file are
        // read in one go.
        let mut n = 0;
        while n < samples.len() {
            let first = samples[n];
            let mut length = u64::from(first.size);
            let mut m = n + 1;
            while m < samples.len() && samples[m].file == first.file && samples[m].offset == first.offset + length {
                length += u64::from(samples[m].size);
                m += 1;
            }
            let file = match &mut open[first.file as usize] {
                Some(f) => f,
                slot => slot.insert(File::open(&files[first.file as usize])?),
            };
            file.seek(SeekFrom::Start(first.offset))?;
            let mut left = length;
            while left > 0 {
                let take = left.min(buffer.len() as u64) as usize;
                file.read_exact(&mut buffer[..take])?;
                w.write_all(&buffer[..take])?;
                left -= take as u64;
            }
            written += length;
            n = m;
        }
        if written - told >= 4 << 20 {
            told = written;
            progress(written, total);
        }
    }
    w.flush()?;
    progress(written, total);
    Ok(written)
}
