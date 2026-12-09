//! Fetching what a page's video is made of, the way the page itself would:
//! with the engine's own user agent, the page as the referrer, and the
//! cookies the engine holds for each address (sites that sign their
//! addresses or check who asks). Never anything the page could not fetch.

use skanpro_media::Part;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use ureq::ResponseExt;

/// What goes with every request.
#[derive(Clone, Debug, Default)]
pub struct Headers {
    pub user_agent: String,
    /// The page the video is on.
    pub referer: String,
    /// The engine's cookies, by the address they were asked for: each
    /// request gets those of the first address of its host and scheme.
    pub cookies: Vec<(String, String)>,
}

impl Headers {
    fn cookie_for(&self, url: &str) -> Option<&str> {
        let origin = origin(url)?;
        self.cookies.iter().find(|(u, c)| !c.is_empty() && origin_eq(u, &origin)).map(|(_, c)| c.as_str())
    }
}

/// `https://host:port`, lowercased.
pub fn origin(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    Some(u.origin().ascii_serialization())
}

fn origin_eq(url: &str, origin_text: &str) -> bool {
    origin(url).is_some_and(|o| o == origin_text)
}

/// Why a fetch did not work, in the downloads list's words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    Network,
    /// The server said no (401, 403, 404, 410).
    Forbidden,
    Server,
    /// The disk is full.
    Disk,
    /// The folder may not be written to.
    Denied,
    /// Some other fault of the file.
    File,
    /// What came is in a format SKANPro cannot join.
    Format,
    /// What came is encrypted.
    Protected,
    Stopped,
}

impl Fail {
    pub fn word(self) -> &'static str {
        match self {
            Fail::Network => "network",
            Fail::Forbidden => "forbidden",
            Fail::Server => "server",
            Fail::Disk => "disk_full",
            Fail::Denied => "denied",
            Fail::File => "file",
            Fail::Format => "video_format",
            Fail::Protected => "video_protected",
            Fail::Stopped => "cancelled",
        }
    }

    /// Worth trying again.
    fn passing(self) -> bool {
        matches!(self, Fail::Network | Fail::Server)
    }
}

/// A fault of the file, in the list's words. Windows says 112 for a full
/// disk, Linux and macOS 28.
pub fn disk(e: &io::Error) -> Fail {
    if e.kind() == io::ErrorKind::StorageFull || matches!(e.raw_os_error(), Some(112 | 28)) {
        Fail::Disk
    } else if e.kind() == io::ErrorKind::PermissionDenied {
        Fail::Denied
    } else {
        Fail::File
    }
}

pub struct Client {
    agent: ureq::Agent,
    pub headers: Headers,
}

/// What the server says of an address before it is fetched.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Probe {
    pub length: u64,
    pub mime: String,
    /// It sends parts of the file when asked.
    pub ranges: bool,
}

impl Client {
    pub fn new(headers: Headers) -> Self {
        let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let config = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .tls_config(tls)
            .http_status_as_error(false)
            .max_redirects(8)
            .build();
        Self { agent: ureq::Agent::new_with_config(config), headers }
    }

    fn request(&self, url: &str, range: Option<String>, body_seconds: Option<u64>) -> Result<ureq::http::Response<ureq::Body>, Fail> {
        let mut req = self.agent.get(url).config().timeout_recv_body(body_seconds.map(Duration::from_secs)).build();
        if !self.headers.user_agent.is_empty() {
            req = req.header("User-Agent", &self.headers.user_agent);
        }
        if !self.headers.referer.is_empty() {
            req = req.header("Referer", &self.headers.referer);
            if let Some(o) = origin(&self.headers.referer) {
                req = req.header("Origin", &o);
            }
        }
        if let Some(cookie) = self.headers.cookie_for(url) {
            req = req.header("Cookie", cookie);
        }
        if let Some(r) = range {
            req = req.header("Range", &r);
        }
        req = req.header("Accept", "*/*");
        let response = req.call().map_err(|_| Fail::Network)?;
        match response.status().as_u16() {
            200..=299 => Ok(response),
            401 | 403 | 404 | 410 => Err(Fail::Forbidden),
            _ => Err(Fail::Server),
        }
    }

    /// A playlist or manifest: its text (at most `limit` bytes) and the
    /// address it finally came from (after redirects), which its own
    /// addresses are relative to.
    pub fn text(&self, url: &str, limit: u64) -> Result<(String, String), Fail> {
        let mut last = Fail::Network;
        for attempt in 0..3 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(400 << attempt));
            }
            match self.request(url, None, Some(30)) {
                Ok(mut response) => {
                    let final_url = response.get_uri().to_string();
                    let body = response.body_mut().with_config().limit(limit).read_to_vec().map_err(|_| Fail::Network)?;
                    return Ok((final_url, String::from_utf8_lossy(&body).into_owned()));
                }
                Err(f) if f.passing() => last = f,
                Err(f) => return Err(f),
            }
        }
        Err(last)
    }

    /// The size and kind of a file, and whether parts of it can be asked
    /// for: the first byte is asked for (servers that ignore HEAD or treat
    /// it differently still answer this the same way as the player).
    pub fn probe(&self, url: &str) -> Result<Probe, Fail> {
        let response = self.request(url, Some("bytes=0-0".into()), Some(15))?;
        let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let mime = header("content-type").split(';').next().unwrap_or("").trim().to_ascii_lowercase();
        let (length, ranges) = if response.status().as_u16() == 206 {
            // "bytes 0-0/12345"
            (header("content-range").rsplit('/').next().and_then(|n| n.trim().parse().ok()).unwrap_or(0), true)
        } else {
            (header("content-length").parse().unwrap_or(0), false)
        };
        Ok(Probe { length, mime, ranges })
    }

    /// One piece into a file of its own (written beside it first, so that
    /// a piece cut short is never taken for a whole one). `got` counts the
    /// bytes as they come.
    pub fn piece(&self, part: &Part, path: &std::path::Path, stop: &AtomicBool, got: &AtomicU64) -> Result<u64, Fail> {
        let partial = path.with_extension("partial");
        let mut last = Fail::Network;
        for attempt in 0..5 {
            if stop.load(Ordering::Relaxed) {
                return Err(Fail::Stopped);
            }
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(500 << attempt.min(4)));
            }
            let mut counted = 0u64;
            let result = (|| -> Result<u64, Fail> {
                let mut response = self.request(&part.url, part.range_header(), Some(180))?;
                let mut reader = response.body_mut().as_reader();
                let mut file = io::BufWriter::with_capacity(256 << 10, File::create(&partial).map_err(|e| disk(&e))?);
                let mut buffer = vec![0u8; 64 << 10];
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return Err(Fail::Stopped);
                    }
                    let n = reader.read(&mut buffer).map_err(|_| Fail::Network)?;
                    if n == 0 {
                        break;
                    }
                    file.write_all(&buffer[..n]).map_err(|e| disk(&e))?;
                    counted += n as u64;
                    got.fetch_add(n as u64, Ordering::Relaxed);
                }
                file.flush().map_err(|e| disk(&e))?;
                Ok(counted)
            })();
            match result {
                Ok(n) => {
                    std::fs::rename(&partial, path).map_err(|e| disk(&e))?;
                    return Ok(n);
                }
                Err(f) => {
                    // What came of a failed try is counted again next time.
                    got.fetch_sub(counted, Ordering::Relaxed);
                    let _ = std::fs::remove_file(&partial);
                    if !f.passing() {
                        return Err(f);
                    }
                    last = f;
                }
            }
        }
        Err(last)
    }

    /// Bytes `start..start + length` of `url` into `file` at the same
    /// place. Returns how many came.
    pub fn span(&self, url: &str, start: u64, length: u64, file: &std::path::Path, stop: &AtomicBool, got: &AtomicU64) -> Result<u64, Fail> {
        let mut last = Fail::Network;
        let mut done = 0u64;
        for attempt in 0..6 {
            if stop.load(Ordering::Relaxed) {
                return Err(Fail::Stopped);
            }
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(500 << attempt.min(4)));
            }
            let result = (|| -> Result<(), Fail> {
                // What came before a fault is kept; the rest is asked for.
                let from = start + done;
                let to = start + length - 1;
                let mut response = self.request(url, Some(format!("bytes={from}-{to}")), Some(180))?;
                if response.status().as_u16() != 206 {
                    return Err(Fail::Server);
                }
                let mut reader = response.body_mut().as_reader();
                let mut out = OpenOptions::new().write(true).open(file).map_err(|e| disk(&e))?;
                out.seek(SeekFrom::Start(from)).map_err(|e| disk(&e))?;
                let mut out = io::BufWriter::with_capacity(256 << 10, out);
                let mut buffer = vec![0u8; 64 << 10];
                while done < length {
                    if stop.load(Ordering::Relaxed) {
                        return Err(Fail::Stopped);
                    }
                    let want = buffer.len().min((length - done) as usize);
                    let n = reader.read(&mut buffer[..want]).map_err(|_| Fail::Network)?;
                    if n == 0 {
                        break;
                    }
                    out.write_all(&buffer[..n]).map_err(|e| disk(&e))?;
                    done += n as u64;
                    got.fetch_add(n as u64, Ordering::Relaxed);
                }
                out.flush().map_err(|e| disk(&e))?;
                if done < length {
                    return Err(Fail::Network);
                }
                Ok(())
            })();
            match result {
                Ok(()) => return Ok(done),
                Err(f) if f.passing() => last = f,
                Err(f) => return Err(f),
            }
        }
        Err(last)
    }

    /// A whole file in one go, for servers that do not send parts.
    pub fn stream(&self, url: &str, file: &std::path::Path, stop: &AtomicBool, got: &AtomicU64) -> Result<u64, Fail> {
        let mut response = self.request(url, None, None)?;
        let mut reader = response.body_mut().as_reader();
        let mut out = io::BufWriter::with_capacity(1 << 20, File::create(file).map_err(|e| disk(&e))?);
        let mut buffer = vec![0u8; 64 << 10];
        let mut done = 0u64;
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(Fail::Stopped);
            }
            let n = reader.read(&mut buffer).map_err(|_| Fail::Network)?;
            if n == 0 {
                break;
            }
            out.write_all(&buffer[..n]).map_err(|e| disk(&e))?;
            done += n as u64;
            got.fetch_add(n as u64, Ordering::Relaxed);
        }
        out.flush().map_err(|e| disk(&e))?;
        Ok(done)
    }
}
