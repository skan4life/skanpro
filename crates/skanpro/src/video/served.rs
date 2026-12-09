//! Video downloads end to end against a small web server on this machine
//! (D-120): videos made by ffmpeg the ways sites send them (HLS with its
//! own sound, DASH, MPEG-TS, a plain MP4 with and without parts), looked
//! for as the browser would, downloaded as a person would pick, and the
//! file asked of ffprobe: every picture, every frame of sound, in sync.
//! Also what must not work: encrypted video, a server that says no.
//! Skipped where ffmpeg is not installed.

use super::fetch::{Client, Headers};
use super::find::{self, Outcome, Said, Scan, Tag};
use super::job::{self, Control, Plan, Report};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn have_ffmpeg() -> bool {
    Command::new("ffmpeg").arg("-version").output().is_ok_and(|o| o.status.success())
        && Command::new("ffprobe").arg("-version").output().is_ok_and(|o| o.status.success())
}

fn ffmpeg(dir: &Path, args: &[&str]) {
    let out = Command::new("ffmpeg").current_dir(dir).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).output().expect("ffmpeg runs");
    assert!(out.status.success(), "ffmpeg {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

const PICTURE: &str = "testsrc2=size=640x360:rate=25:duration=4";
const SOUND: &str = "sine=frequency=440:sample_rate=48000:duration=4";

fn fresh(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("skanpro-video-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// How the server behaves.
#[derive(Clone, Default)]
struct Rules {
    /// It sends parts of a file when asked.
    ranges: bool,
    /// It waits this long before each answer.
    delay: Duration,
    /// Addresses (ending with) it refuses with 403.
    refuse: Vec<String>,
    /// It answers only requests that carry this referrer.
    referer: Option<String>,
}

struct Server {
    base: String,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = TcpStream::connect(self.base.trim_start_matches("http://").trim_end_matches('/'));
    }
}

/// Serve `root` on a free port of this machine.
fn serve(root: &Path, rules: Rules) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let (hits, stop) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)));
    let (root, counted, stopped) = (root.to_path_buf(), hits.clone(), stop.clone());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            if stopped.load(Ordering::Relaxed) {
                break;
            }
            let Ok(stream) = stream else { continue };
            let (root, rules, counted) = (root.clone(), rules.clone(), counted.clone());
            std::thread::spawn(move || answer(stream, &root, &rules, &counted));
        }
    });
    Server { base, hits, stop }
}

fn answer(mut stream: TcpStream, root: &Path, rules: &Rules, hits: &AtomicUsize) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    if reader.read_line(&mut first).is_err() {
        return;
    }
    let mut range = None;
    let mut referer = String::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
            break;
        }
        let lower = line.to_ascii_lowercase();
        if let Some(r) = lower.strip_prefix("range: bytes=") {
            let (a, b) = r.trim().split_once('-').unwrap_or(("0", ""));
            range = Some((a.parse::<u64>().unwrap_or(0), b.parse::<u64>().ok()));
        }
        if lower.starts_with("referer:") {
            referer = line[8..].trim().to_string();
        }
    }
    hits.fetch_add(1, Ordering::Relaxed);
    std::thread::sleep(rules.delay);
    let path = first.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/").trim_start_matches('/').to_string();
    let refused = rules.refuse.iter().any(|r| path.ends_with(r.as_str())) || rules.referer.as_ref().is_some_and(|want| *want != referer);
    let body = if refused || path.contains("..") { None } else { std::fs::read(root.join(&path)).ok() };
    let Some(body) = body else {
        let status = if refused { "403 Forbidden" } else { "404 Not Found" };
        let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let mime = match path.rsplit('.').next().unwrap_or("") {
        "m3u8" => "application/vnd.apple.mpegurl",
        "mpd" => "application/dash+xml",
        "mp4" => "video/mp4",
        "m4s" => "video/iso.segment",
        "ts" => "video/mp2t",
        _ => "application/octet-stream",
    };
    let len = body.len() as u64;
    let (status, slice, extra) = match range.filter(|_| rules.ranges) {
        Some((from, to)) if from < len => {
            let to = to.unwrap_or(len - 1).min(len - 1);
            ("206 Partial Content", &body[from as usize..=to as usize], format!("Content-Range: bytes {from}-{to}/{len}\r\nAccept-Ranges: bytes\r\n"))
        }
        _ => ("200 OK", &body[..], String::new()),
    };
    let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\n{extra}Connection: close\r\n\r\n", slice.len());
    let _ = stream.write_all(slice);
    let _ = stream.flush();
    // Let the client read it all before the line closes.
    let _ = stream.shutdown(std::net::Shutdown::Write);
    let mut rest = [0u8; 64];
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let _ = stream.read(&mut rest);
}

fn client(page: &str) -> Client {
    Client::new(Headers { user_agent: "SKANPro test".into(), referer: page.into(), cookies: Vec::new() })
}

/// What the browser would see: the page and what it fetched.
/// A file is the video element's own source; a playlist or manifest is
/// fetched by the page's player (the element plays a `blob:`).
fn scan_of(page: &str, fetched: &[&str], size: (u32, u32)) -> Scan {
    let file = fetched.iter().find(|u| u.ends_with(".mp4"));
    Scan {
        title: "Phim thử".into(),
        page: page.into(),
        videos: vec![Tag { src: file.map_or_else(|| format!("blob:{page}"), |f| f.to_string()), w: size.0, h: size.1, dur: 4.0, playing: true, area: 1.0, ..Tag::default() }],
        urls: fetched.iter().map(|u| Said { url: (*u).into(), how: if u.ends_with(".mp4") { "video" } else { "fetched" }.into() }).collect(),
        ..Scan::default()
    }
}

fn look(server: &Server, fetched: &[&str], size: (u32, u32)) -> Outcome {
    let page = format!("{}watch.html", server.base);
    let urls: Vec<String> = fetched.iter().map(|f| format!("{}{f}", server.base)).collect();
    let scan = scan_of(&page, &urls.iter().map(String::as_str).collect::<Vec<_>>(), size);
    let candidates = find::candidates(&scan, &[]);
    find::resolve(&client(&page), &scan, &candidates)
}

/// Download one offer; what was said along the way, and where it went.
fn download(server: &Server, offer: skanpro_media::offer::Offer, folder: &Path, control: &Control, during: impl Fn(&Report, &Control)) -> (Vec<Report>, Option<PathBuf>) {
    let page = format!("{}watch.html", server.base);
    let plan = Plan { offer, folder: folder.to_path_buf(), name: "Phim thử (360p)".into(), client: client(&page) };
    let said = Mutex::new(Vec::new());
    job::run(&plan, control, &|report| {
        during(&report, control);
        said.lock().unwrap().push(report);
    });
    let said = said.into_inner().unwrap();
    let path = said.iter().find_map(|r| match r {
        Report::Done { path } => Some(path.clone()),
        _ => None,
    });
    (said, path)
}

/// ffprobe's word: per stream (codec, frames, start, duration).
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

/// Four seconds of pictures and sound, all there and in sync, decodable.
fn whole_and_in_sync(path: &Path) {
    let streams = probe(path);
    println!("{}: {streams:?}", path.display());
    let v = streams.iter().find(|s| s.0 == "h264").expect("pictures");
    let a = streams.iter().find(|s| s.0 == "aac").expect("sound");
    assert_eq!(v.1, 100, "every picture");
    assert!((187..=190).contains(&a.1), "every frame of sound: {}", a.1);
    assert!((v.3 - 4.0).abs() < 0.1 && (a.3 - 4.0).abs() < 0.1, "4 s each: {} {}", v.3, a.3);
    assert!((v.2 - a.2).abs() < 0.045, "in sync: {} {}", v.2, a.2);
    let out = Command::new("ffmpeg").args(["-v", "error", "-i"]).arg(path).args(["-f", "null", "-"]).output().unwrap();
    assert!(out.status.success() && String::from_utf8_lossy(&out.stderr).trim().is_empty(), "decodes: {}", String::from_utf8_lossy(&out.stderr));
}

fn offers(outcome: Outcome) -> Vec<skanpro_media::offer::Offer> {
    match outcome {
        Outcome::Offers(o) => o,
        other => panic!("no offers: {other:?}"),
    }
}

/// An HLS stream as most sites send it: two sizes, their sound apart, in
/// fragmented MP4.
fn make_hls(dir: &Path) {
    ffmpeg(
        dir,
        &[
            "-f", "lavfi", "-i", PICTURE, "-f", "lavfi", "-i", SOUND,
            "-filter_complex", "[0:v]split=2[a][b];[b]scale=320:180[b2]",
            "-map", "[a]", "-map", "[b2]", "-map", "1:a",
            "-c:v", "libx264", "-g", "25", "-keyint_min", "25", "-sc_threshold", "0", "-b:v:0", "800k", "-b:v:1", "300k",
            "-c:a", "aac", "-b:a", "96k",
            "-f", "hls", "-hls_time", "1", "-hls_playlist_type", "vod", "-hls_segment_type", "fmp4",
            "-hls_segment_filename", "s%v_%03d.m4s", "-master_pl_name", "master.m3u8",
            "-var_stream_map", "v:0,agroup:aud v:1,agroup:aud a:0,agroup:aud", "p%v.m3u8",
        ],
    );
}

#[test]
fn an_hls_stream_with_its_own_sound_comes_as_one_file_in_sync() {
    if !have_ffmpeg() {
        return;
    }
    let dir = fresh("hls");
    make_hls(&dir);
    let server = serve(&dir, Rules { ranges: true, ..Rules::default() });
    let found = offers(look(&server, &["master.m3u8"], (640, 360)));
    let heights: Vec<u32> = found.iter().map(|o| o.height).collect();
    assert_eq!(heights, [360, 180, 0], "both sizes, largest first, then the sound: {found:?}");
    assert!(found[2].audio_only());
    let out = fresh("hls-out");
    let (said, path) = download(&server, found[0].clone(), &out, &Control::default(), |_, _| {});
    let path = path.unwrap_or_else(|| panic!("done: {said:?}"));
    assert_eq!(path.file_name().unwrap().to_string_lossy(), "Phim thử (360p).mp4");
    whole_and_in_sync(&path);
    // Nothing left beside it.
    let left: Vec<_> = std::fs::read_dir(&out).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name()).collect();
    assert_eq!(left.len(), 1, "{left:?}");
    // The sound alone.
    let (_, sound) = download(&server, found[2].clone(), &out, &Control::default(), |_, _| {});
    let sound = sound.expect("the sound came");
    assert!(sound.to_string_lossy().ends_with(".m4a"));
    let streams = probe(&sound);
    assert_eq!(streams.len(), 1);
    assert_eq!(streams[0].0, "aac");
}

#[test]
fn a_dash_video_comes_as_one_file_in_sync() {
    if !have_ffmpeg() {
        return;
    }
    let dir = fresh("dash");
    ffmpeg(
        &dir,
        &[
            "-f", "lavfi", "-i", PICTURE, "-f", "lavfi", "-i", SOUND,
            "-map", "0:v", "-map", "1:a", "-c:v", "libx264", "-g", "25", "-keyint_min", "25", "-sc_threshold", "0", "-c:a", "aac",
            "-f", "dash", "-seg_duration", "1", "-use_template", "1", "-use_timeline", "1",
            "-adaptation_sets", "id=0,streams=v id=1,streams=a", "manifest.mpd",
        ],
    );
    let server = serve(&dir, Rules { ranges: true, ..Rules::default() });
    let found = offers(look(&server, &["manifest.mpd"], (640, 360)));
    assert_eq!(found[0].height, 360, "{found:?}");
    let out = fresh("dash-out");
    let (said, path) = download(&server, found[0].clone(), &out, &Control::default(), |_, _| {});
    whole_and_in_sync(&path.unwrap_or_else(|| panic!("done: {said:?}")));
}

#[test]
fn an_mpeg_ts_playlist_becomes_an_mp4() {
    if !have_ffmpeg() {
        return;
    }
    let dir = fresh("ts");
    ffmpeg(
        &dir,
        &[
            "-f", "lavfi", "-i", PICTURE, "-f", "lavfi", "-i", SOUND,
            "-c:v", "libx264", "-g", "25", "-keyint_min", "25", "-sc_threshold", "0", "-c:a", "aac",
            "-f", "hls", "-hls_time", "1", "-hls_playlist_type", "vod", "-hls_segment_filename", "t%03d.ts", "index.m3u8",
        ],
    );
    let server = serve(&dir, Rules { ranges: true, ..Rules::default() });
    let found = offers(look(&server, &["index.m3u8"], (640, 360)));
    assert_eq!((found[0].width, found[0].height), (640, 360), "the size the page shows: {found:?}");
    let out = fresh("ts-out");
    let (said, path) = download(&server, found[0].clone(), &out, &Control::default(), |_, _| {});
    let path = path.unwrap_or_else(|| panic!("done: {said:?}"));
    assert!(path.to_string_lossy().ends_with(".mp4"));
    let streams = probe(&path);
    let v = streams.iter().find(|s| s.0 == "h264").expect("pictures");
    let a = streams.iter().find(|s| s.0 == "aac").expect("sound");
    assert_eq!(v.1, 100, "every picture");
    assert!((187..=190).contains(&a.1), "every frame of sound: {}", a.1);
}

fn make_mp4(dir: &Path) -> Vec<u8> {
    ffmpeg(dir, &["-f", "lavfi", "-i", PICTURE, "-f", "lavfi", "-i", SOUND, "-c:v", "libx264", "-c:a", "aac", "-movflags", "+faststart", "clip.mp4"]);
    std::fs::read(dir.join("clip.mp4")).unwrap()
}

#[test]
fn a_plain_file_comes_as_it_is_in_parts_or_in_one_go() {
    if !have_ffmpeg() {
        return;
    }
    let dir = fresh("mp4");
    let original = make_mp4(&dir);
    for ranges in [true, false] {
        let server = serve(&dir, Rules { ranges, ..Rules::default() });
        let found = offers(look(&server, &["clip.mp4"], (640, 360)));
        assert_eq!(found.len(), 1);
        assert!(found[0].whole());
        assert_eq!(found[0].bytes, original.len() as u64);
        let out = fresh(&format!("mp4-out-{ranges}"));
        let (said, path) = download(&server, found[0].clone(), &out, &Control::default(), |_, _| {});
        let path = path.unwrap_or_else(|| panic!("done: {said:?}"));
        assert_eq!(std::fs::read(&path).unwrap(), original, "byte for byte (ranges: {ranges})");
    }
}

#[test]
fn a_pause_keeps_what_came_and_going_on_fetches_only_the_rest() {
    if !have_ffmpeg() {
        return;
    }
    let dir = fresh("pause");
    make_hls(&dir);
    let server = serve(&dir, Rules { ranges: true, delay: Duration::from_millis(120), ..Rules::default() });
    let found = offers(look(&server, &["master.m3u8"], (640, 360)));
    let before = server.hits.load(Ordering::Relaxed);
    let out = fresh("pause-out");
    let paused = AtomicBool::new(false);
    let (said, path) = download(&server, found[0].clone(), &out, &Control::default(), |report, control| match report {
        Report::Progress { received, .. } if *received > 0 && !paused.swap(true, Ordering::Relaxed) => control.pause.store(true, Ordering::Relaxed),
        Report::Paused => {
            // Go on a moment later, from another thread, as the app would.
            std::thread::sleep(Duration::from_millis(300));
            control.pause.store(false, Ordering::Relaxed);
        }
        _ => {}
    });
    assert!(said.contains(&Report::Paused) && said.contains(&Report::Running), "{said:?}");
    whole_and_in_sync(&path.unwrap_or_else(|| panic!("done: {said:?}")));
    // 5 inits and pieces of each track (4 + 4 + init x2 = 10), give or take
    // the few cut short by the pause.
    let fetched = server.hits.load(Ordering::Relaxed) - before;
    assert!(fetched <= 10 + 4, "fetched {fetched} times");
}

#[test]
fn encrypted_video_is_never_taken_apart() {
    if !have_ffmpeg() {
        return;
    }
    let dir = fresh("aes");
    std::fs::write(dir.join("k.key"), [7u8; 16]).unwrap();
    std::fs::write(dir.join("k.info"), "k.key\nk.key\n").unwrap();
    ffmpeg(
        &dir,
        &[
            "-f", "lavfi", "-i", PICTURE, "-c:v", "libx264", "-f", "hls", "-hls_time", "1", "-hls_playlist_type", "vod",
            "-hls_key_info_file", "k.info", "-hls_segment_filename", "e%03d.ts", "locked.m3u8",
        ],
    );
    let server = serve(&dir, Rules::default());
    assert_eq!(look(&server, &["locked.m3u8"], (640, 360)), Outcome::Protected);
}

#[test]
fn a_server_that_says_no_fails_the_download_and_says_why() {
    if !have_ffmpeg() {
        return;
    }
    let dir = fresh("refuse");
    make_hls(&dir);
    let open = serve(&dir, Rules { ranges: true, ..Rules::default() });
    let found = offers(look(&open, &["master.m3u8"], (640, 360)));
    let base = open.base.clone();
    drop(open);
    // The same files, but one piece is refused.
    let mut offer = found[0].clone();
    let refusing = serve(&dir, Rules { ranges: true, refuse: vec!["s0_002.m4s".into()], ..Rules::default() });
    for part in offer.video.iter_mut().flat_map(|t| t.parts.iter_mut().chain(t.init.iter_mut())).chain(offer.audio.iter_mut().flat_map(|t| t.parts.iter_mut().chain(t.init.iter_mut()))) {
        part.url = part.url.replace(&base, &refusing.base);
    }
    let out = fresh("refuse-out");
    let (said, path) = download(&refusing, offer, &out, &Control::default(), |_, _| {});
    assert!(path.is_none());
    assert_eq!(said.last(), Some(&Report::Failed("forbidden")), "{said:?}");
    // What came is kept for trying again, hidden beside where the file goes.
    assert!(job::work_dir(&out, "Phim thử (360p)").is_dir());
}

#[test]
fn the_page_is_named_as_the_referrer() {
    if !have_ffmpeg() {
        return;
    }
    let dir = fresh("referer");
    make_mp4(&dir);
    // Only for requests from its own page, as many video servers do.
    let own_page = "http://site.example/watch.html";
    let server = serve(&dir, Rules { ranges: true, referer: Some(own_page.into()), ..Rules::default() });
    let file = format!("{}clip.mp4", server.base);
    assert!(client("http://elsewhere.example/").probe(&file).is_err(), "a page of another site is refused");
    assert!(client(own_page).probe(&file).is_ok(), "its own page is let through");
}
