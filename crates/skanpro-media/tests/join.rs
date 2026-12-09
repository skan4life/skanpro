//! Joining real pieces made by ffmpeg, and asking ffprobe and ffmpeg what
//! came out: every picture and every frame of sound there, decodable, in
//! sync. Skipped where ffmpeg is not installed.

use skanpro_media::remux::{join, Pieces};
use std::path::{Path, PathBuf};
use std::process::Command;

fn have_ffmpeg() -> bool {
    Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
        && Command::new("ffprobe").arg("-version").output().is_ok_and(|o| o.status.success())
}

fn ffmpeg(dir: &Path, args: &[&str]) {
    let out = Command::new("ffmpeg").current_dir(dir).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).output().expect("ffmpeg runs");
    assert!(out.status.success(), "ffmpeg {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

const SOURCE: [&str; 8] = [
    "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=25:duration=4",
    "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000:duration=4",
];

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("skanpro-media-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// ffprobe's word on a file: per stream, (codec, frames, start, duration).
fn probe(path: &Path) -> Vec<(String, u64, f64, f64)> {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-count_frames", "-show_entries", "stream=codec_name,nb_read_frames,start_time,duration", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .expect("ffprobe runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            (f[0].to_string(), f.get(3).and_then(|x| x.parse().ok()).unwrap_or(0), f.get(1).and_then(|x| x.parse().ok()).unwrap_or(f64::NAN), f.get(2).and_then(|x| x.parse().ok()).unwrap_or(f64::NAN))
        })
        .collect()
}

/// Decoding the whole file reports nothing wrong.
fn decodes_cleanly(path: &Path) {
    let out = Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(path).args(["-f", "null", "-"]).output().expect("ffmpeg runs");
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && errors.trim().is_empty(), "decoding {}: {errors}", path.display());
}

fn listed(dir: &Path, prefix: &str, init: Option<&str>) -> Pieces {
    let mut names: Vec<String> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with(prefix)).collect();
    names.sort();
    let mut files: Vec<(PathBuf, u64)> = init.map(|i| (dir.join(i), 0)).into_iter().collect();
    files.extend(names.into_iter().map(|n| (dir.join(n), 0)));
    Pieces { files, shift: 0.0 }
}

fn check_av(out: &Path, frames: u64) {
    let streams = probe(out);
    println!("{}: {streams:?}", out.display());
    assert_eq!(streams.len(), 2, "{streams:?}");
    let v = streams.iter().find(|s| s.0 == "h264").expect("a picture track");
    let a = streams.iter().find(|s| s.0 == "aac").expect("a sound track");
    assert_eq!(v.1, frames, "every picture");
    // 4 s of sound at 48 kHz: 188 frames of 1024 samples, give or take the
    // encoder's first.
    assert!((187..=190).contains(&a.1), "every frame of sound: {}", a.1);
    assert!((v.3 - 4.0).abs() < 0.1, "4 s of pictures: {}", v.3);
    assert!((a.3 - 4.0).abs() < 0.1, "4 s of sound: {}", a.3);
    // In sync: they start within a frame of each other.
    assert!((v.2 - a.2).abs() < 0.045, "in sync: video {} audio {}", v.2, a.2);
    decodes_cleanly(out);
}

#[test]
fn dash_pictures_and_sound_become_one_mp4() {
    if !have_ffmpeg() {
        eprintln!("no ffmpeg here: skipped");
        return;
    }
    let dir = fresh("dash");
    let mut args: Vec<&str> = SOURCE.to_vec();
    args.extend(["-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-bf", "2", "-g", "25", "-c:a", "aac", "-b:a", "96k", "-f", "dash", "-seg_duration", "1", "-use_template", "1", "-use_timeline", "1", "manifest.mpd"]);
    ffmpeg(&dir, &args);
    let video = listed(&dir, "chunk-stream0-", Some("init-stream0.m4s"));
    let audio = listed(&dir, "chunk-stream1-", Some("init-stream1.m4s"));
    let joined = join(Some(&video), Some(&audio), &dir.join("work"), &mut |_, _| {}).expect("joins");
    assert_eq!(joined.ending, "mp4");
    assert_eq!((joined.width, joined.height), (320, 180));
    check_av(&joined.path, 100);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hls_transport_streams_become_one_mp4() {
    if !have_ffmpeg() {
        eprintln!("no ffmpeg here: skipped");
        return;
    }
    let dir = fresh("hls-ts");
    let mut args: Vec<&str> = SOURCE.to_vec();
    args.extend(["-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-bf", "2", "-g", "25", "-c:a", "aac", "-b:a", "96k", "-f", "hls", "-hls_time", "1", "-hls_playlist_type", "vod", "-hls_segment_filename", "seg_%03d.ts", "index.m3u8"]);
    ffmpeg(&dir, &args);
    let video = listed(&dir, "seg_", None);
    let joined = join(Some(&video), None, &dir.join("work"), &mut |_, _| {}).expect("joins");
    assert_eq!(joined.ending, "mp4");
    assert_eq!((joined.width, joined.height), (320, 180));
    check_av(&joined.path, 100);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hls_fmp4_with_sound_apart_becomes_one_mp4() {
    if !have_ffmpeg() {
        eprintln!("no ffmpeg here: skipped");
        return;
    }
    let dir = fresh("hls-fmp4");
    let mut args: Vec<&str> = SOURCE.to_vec();
    args.extend([
        "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-bf", "2", "-g", "25", "-c:a", "aac", "-b:a", "96k", "-f", "hls", "-hls_time", "1", "-hls_playlist_type", "vod",
        "-hls_segment_type", "fmp4", "-master_pl_name", "master.m3u8", "-var_stream_map", "v:0,agroup:aud a:0,agroup:aud",
        "-hls_fmp4_init_filename", "init_%v.mp4", "-hls_segment_filename", "f_%v_%03d.m4s", "f_%v.m3u8",
    ]);
    ffmpeg(&dir, &args);
    let video = listed(&dir, "f_0_", Some("init_0.mp4"));
    let audio = listed(&dir, "f_1_", Some("init_1.mp4"));
    let joined = join(Some(&video), Some(&audio), &dir.join("work"), &mut |_, _| {}).expect("joins");
    check_av(&joined.path, 100);
    // Sound alone makes an .m4a.
    let alone = join(None, Some(&audio), &dir.join("work2"), &mut |_, _| {}).expect("joins");
    assert_eq!(alone.ending, "m4a");
    let streams = probe(&alone.path);
    assert_eq!(streams.len(), 1);
    assert_eq!(streams[0].0, "aac");
    decodes_cleanly(&alone.path);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hls_ts_pictures_with_packed_audio_apart() {
    if !have_ffmpeg() {
        eprintln!("no ffmpeg here: skipped");
        return;
    }
    let dir = fresh("hls-packed");
    // Pictures in transport streams, sound as ADTS with an ID3 time stamp:
    // what Apple's own tools make for alternative sound.
    let mut args: Vec<&str> = SOURCE.to_vec();
    args.extend([
        "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-bf", "2", "-g", "25", "-c:a", "aac", "-b:a", "96k", "-f", "hls", "-hls_time", "1", "-hls_playlist_type", "vod",
        "-master_pl_name", "master.m3u8", "-var_stream_map", "v:0,agroup:aud a:0,agroup:aud", "-hls_segment_filename", "s_%v_%03d.ts", "s_%v.m3u8",
    ]);
    ffmpeg(&dir, &args);
    let video = listed(&dir, "s_0_", None);
    let audio = listed(&dir, "s_1_", None);
    let joined = join(Some(&video), Some(&audio), &dir.join("work"), &mut |_, _| {}).expect("joins");
    check_av(&joined.path, 100);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn dash_av1_and_opus_go_through_unchanged() {
    if !have_ffmpeg() {
        eprintln!("no ffmpeg here: skipped");
        return;
    }
    let dir = fresh("dash-av1");
    let mut args: Vec<&str> = SOURCE.to_vec();
    args.extend(["-map", "0:v", "-map", "1:a", "-c:v", "libsvtav1", "-preset", "12", "-g", "25", "-c:a", "libopus", "-b:a", "64k", "-f", "dash", "-seg_duration", "1", "-use_template", "1", "-use_timeline", "1", "-dash_segment_type", "mp4", "manifest.mpd"]);
    ffmpeg(&dir, &args);
    let video = listed(&dir, "chunk-stream0-", Some("init-stream0.m4s"));
    let audio = listed(&dir, "chunk-stream1-", Some("init-stream1.m4s"));
    let joined = join(Some(&video), Some(&audio), &dir.join("work"), &mut |_, _| {}).expect("joins");
    let streams = probe(&joined.path);
    println!("{streams:?}");
    let v = streams.iter().find(|s| s.0 == "av1").expect("AV1 pictures");
    let a = streams.iter().find(|s| s.0 == "opus").expect("Opus sound");
    assert_eq!(v.1, 100);
    assert!((v.3 - 4.0).abs() < 0.1 && (a.3 - 4.0).abs() < 0.1, "{streams:?}");
    assert!((v.2 - a.2).abs() < 0.045, "in sync: {streams:?}");
    decodes_cleanly(&joined.path);
    let _ = std::fs::remove_dir_all(&dir);
}
