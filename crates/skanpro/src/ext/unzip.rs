//! Unpacking an extension's zip into a folder, refusing anything that could
//! write outside it (D-079).
//!
//! Only what extension packages use is read: entries stored or deflated,
//! not encrypted, sizes under 4 GB (no ZIP64), names in UTF-8 with `/`
//! between folders. Each name is checked before anything is written:
//! no `..`, no absolute paths, no drive letters, nothing Windows would
//! read as a device or quietly rename. Sizes and the CRC-32 are checked
//! against what the archive says, and there are limits on the total.

use flate2::read::DeflateDecoder;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Together, the files of one extension may not be larger than this.
pub const MOST_TOTAL: u64 = 1 << 30;
const MOST_FILES: usize = 50_000;

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// One entry of the central directory.
struct Entry<'a> {
    name: &'a str,
    method: u16,
    crc: u32,
    packed: u64,
    size: u64,
    local: usize,
}

fn entries(zip: &[u8]) -> Result<Vec<Entry<'_>>, String> {
    let damaged = || "the package's zip is damaged".to_string();
    // The end record is in the last 22 + 65535 bytes (its comment).
    let from = zip.len().saturating_sub(22 + 0xFFFF);
    let end = (from..=zip.len().saturating_sub(22)).rev().find(|&at| u32_at(zip, at) == Some(0x0605_4b50)).ok_or_else(damaged)?;
    let count = usize::from(u16_at(zip, end + 10).ok_or_else(damaged)?);
    let dir_size = u32_at(zip, end + 12).ok_or_else(damaged)?;
    let dir_at = u32_at(zip, end + 16).ok_or_else(damaged)?;
    if count == 0xFFFF || dir_size == u32::MAX || dir_at == u32::MAX {
        return Err("the package's zip is too large (ZIP64)".into());
    }
    if u16_at(zip, end + 4) != Some(0) || u16_at(zip, end + 6) != Some(0) {
        return Err("the package's zip is split in parts".into());
    }
    if count > MOST_FILES {
        return Err(format!("the package has more than {MOST_FILES} files"));
    }
    let mut at = dir_at as usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        if u32_at(zip, at) != Some(0x0201_4b50) {
            return Err(damaged());
        }
        let flags = u16_at(zip, at + 8).ok_or_else(damaged)?;
        let method = u16_at(zip, at + 10).ok_or_else(damaged)?;
        let crc = u32_at(zip, at + 16).ok_or_else(damaged)?;
        let packed = u32_at(zip, at + 20).ok_or_else(damaged)?;
        let size = u32_at(zip, at + 24).ok_or_else(damaged)?;
        let name_len = usize::from(u16_at(zip, at + 28).ok_or_else(damaged)?);
        let extra_len = usize::from(u16_at(zip, at + 30).ok_or_else(damaged)?);
        let comment_len = usize::from(u16_at(zip, at + 32).ok_or_else(damaged)?);
        let local = u32_at(zip, at + 42).ok_or_else(damaged)?;
        if flags & 1 != 0 {
            return Err("the package's zip is encrypted".into());
        }
        if packed == u32::MAX || size == u32::MAX || local == u32::MAX {
            return Err("the package's zip is too large (ZIP64)".into());
        }
        let name = zip.get(at + 46..at + 46 + name_len).ok_or_else(damaged)?;
        let name = std::str::from_utf8(name).map_err(|_| "a file in the package has a name that is not UTF-8".to_string())?;
        out.push(Entry { name, method, crc, packed: u64::from(packed), size: u64::from(size), local: local as usize });
        at += 46 + name_len + extra_len + comment_len;
    }
    Ok(out)
}

/// Where in `to` the entry `name` goes, if it may go anywhere. Names of
/// folders end in `/`.
fn place(to: &Path, name: &str) -> Result<PathBuf, String> {
    let refuse = || Err(format!("the package has a file that may not be unpacked: {name:?}"));
    let parts: Vec<&str> = name.strip_suffix('/').unwrap_or(name).split('/').collect();
    let mut path = to.to_path_buf();
    for part in parts {
        let upper = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        let device = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || ((upper.starts_with("COM") || upper.starts_with("LPT")) && upper.len() == 4 && upper.as_bytes()[3].is_ascii_digit());
        let bad = part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with('.')
            || part.ends_with(' ')
            || device
            || part.chars().any(|c| c.is_control() || matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'));
        if bad {
            return refuse();
        }
        path.push(part);
    }
    Ok(path)
}

/// Unpacks `zip` into the folder `to` (which must not exist yet), leaving
/// out every entry whose name `skip` says to. Returns how many bytes were
/// written. On an error the folder may be half made: the caller removes it.
pub fn unpack(zip: &[u8], to: &Path, skip: impl Fn(&str) -> bool) -> Result<u64, String> {
    let list = entries(zip)?;
    // Every name is checked before anything is written.
    let mut planned = Vec::with_capacity(list.len());
    let mut total = 0u64;
    for entry in &list {
        if skip(entry.name) {
            continue;
        }
        let path = place(to, entry.name)?;
        total = total.saturating_add(entry.size);
        if total > MOST_TOTAL {
            return Err("the package is larger than an extension may be".into());
        }
        planned.push((entry, path));
    }
    fs::create_dir(to).map_err(|e| format!("making the extension's folder: {e}"))?;
    let mut written = 0u64;
    for (entry, path) in planned {
        if entry.name.ends_with('/') {
            fs::create_dir_all(&path).map_err(|e| format!("unpacking: {e}"))?;
            continue;
        }
        let damaged = || format!("the package's zip is damaged at {:?}", entry.name);
        if u32_at(zip, entry.local) != Some(0x0403_4b50) {
            return Err(damaged());
        }
        let name_len = usize::from(u16_at(zip, entry.local + 26).ok_or_else(damaged)?);
        let extra_len = usize::from(u16_at(zip, entry.local + 28).ok_or_else(damaged)?);
        let start = entry.local + 30 + name_len + extra_len;
        let packed = zip.get(start..start.saturating_add(entry.packed as usize)).ok_or_else(damaged)?;
        let data = match entry.method {
            0 => packed.to_vec(),
            8 => {
                let mut out = Vec::with_capacity(entry.size as usize);
                // One byte more than promised shows a lie.
                DeflateDecoder::new(packed).take(entry.size + 1).read_to_end(&mut out).map_err(|_| damaged())?;
                out
            }
            other => return Err(format!("the package uses a kind of compression ({other}) extensions do not")),
        };
        if data.len() as u64 != entry.size {
            return Err(damaged());
        }
        let mut crc = flate2::Crc::new();
        crc.update(&data);
        if crc.sum() != entry.crc {
            return Err(damaged());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("unpacking: {e}"))?;
        }
        // Never over a file already written: two names that are one on
        // this system are refused.
        let mut file = OpenOptions::new().write(true).create_new(true).open(&path).map_err(|e| format!("unpacking {:?}: {e}", entry.name))?;
        file.write_all(&data).map_err(|e| format!("unpacking: {e}"))?;
        written += data.len() as u64;
    }
    Ok(written)
}

/// The names in the zip, read without unpacking (D-180: where in it an
/// extension is).
pub fn names(zip: &[u8]) -> Result<Vec<String>, String> {
    Ok(entries(zip)?.into_iter().map(|e| e.name.to_string()).collect())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A zip of stored files, as a test wants it.
    pub fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut directory = Vec::new();
        for (name, data) in files {
            let mut crc = flate2::Crc::new();
            crc.update(data);
            let at = out.len() as u32;
            let head = |sig: u32, out: &mut Vec<u8>, central: bool| {
                out.extend_from_slice(&sig.to_le_bytes());
                if central {
                    out.extend_from_slice(&20u16.to_le_bytes());
                }
                out.extend_from_slice(&20u16.to_le_bytes());
                out.extend_from_slice(&0x0800u16.to_le_bytes());
                out.extend_from_slice(&0u16.to_le_bytes());
                out.extend_from_slice(&0u32.to_le_bytes());
                out.extend_from_slice(&crc.sum().to_le_bytes());
                out.extend_from_slice(&(data.len() as u32).to_le_bytes());
                out.extend_from_slice(&(data.len() as u32).to_le_bytes());
                out.extend_from_slice(&(name.len() as u16).to_le_bytes());
                out.extend_from_slice(&0u16.to_le_bytes());
                if central {
                    // Comment length, disk, internal and external attributes.
                    out.extend_from_slice(&[0u8; 10]);
                    out.extend_from_slice(&at.to_le_bytes());
                }
                out.extend_from_slice(name.as_bytes());
            };
            head(0x0403_4b50, &mut out, false);
            out.extend_from_slice(data);
            head(0x0201_4b50, &mut directory, true);
        }
        let dir_at = out.len() as u32;
        out.extend_from_slice(&directory);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&[0u8; 4]);
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(directory.len() as u32).to_le_bytes());
        out.extend_from_slice(&dir_at.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-unzip-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_stores_package_unpacks_whole_without_its_metadata() {
        let package = crate::ext::crx::open(include_bytes!("testdata/tiny.crx"), &crate::ext::tests::tiny_id()).unwrap();
        let to = scratch("tiny");
        let written = unpack(package.zip, &to, |name| name.starts_with("_metadata/")).unwrap();
        assert!(written > 0);
        assert!(to.join("manifest.json").is_file());
        assert!(to.join("js").join("deep").join("popup.js").is_file());
        assert!(to.join("_locales").join("vi").join("messages.json").is_file());
        assert!(!to.join("_metadata").exists());
        assert_eq!(fs::read(to.join("img").join("48.png")).unwrap()[..4], *b"\x89PNG");
        fs::remove_dir_all(&to).unwrap();
    }

    #[test]
    fn names_that_leave_the_folder_or_trick_windows_are_refused_before_anything_is_written() {
        for name in [
            "../evil.js",
            "a/../../evil.js",
            "/etc/evil",
            "C:/evil.js",
            "a\\..\\evil.js",
            "a//b.js",
            "./a.js",
            "con.js",
            "a/LPT1",
            "aux",
            "com9.txt",
            "dots.",
            "space ",
            "bad\u{1}name",
            "what?.js",
        ] {
            let to = scratch("evil");
            let zip = zip_of(&[("manifest.json", b"{}"), (name, b"x")]);
            let error = unpack(&zip, &to, |_| false).unwrap_err();
            assert!(error.contains("may not be unpacked"), "{name}: {error}");
            assert!(!to.exists(), "{name}: something was written");
        }
        // Names that only look odd are fine.
        let to = scratch("fine");
        let zip = zip_of(&[("console.js", b"1"), ("com10.js", b"2"), ("a.b.c/d e.js", b"3"), ("tiếng việt.js", b"4")]);
        assert_eq!(unpack(&zip, &to, |_| false).unwrap(), 4);
        fs::remove_dir_all(&to).unwrap();
    }

    #[test]
    fn a_name_twice_is_refused() {
        let to = scratch("twice");
        let zip = zip_of(&[("a.js", b"1"), ("a.js", b"2")]);
        assert!(unpack(&zip, &to, |_| false).is_err());
        let _ = fs::remove_dir_all(&to);
    }

    #[test]
    fn damage_is_noticed() {
        let zip = zip_of(&[("a.js", b"hello")]);
        // The file's bytes changed: the CRC says so.
        let mut changed = zip.clone();
        let at = changed.windows(5).position(|w| w == b"hello").unwrap();
        changed[at] = b'j';
        let to = scratch("crc");
        assert!(unpack(&changed, &to, |_| false).unwrap_err().contains("damaged"));
        let _ = fs::remove_dir_all(&to);
        // Cut anywhere: an error, never a panic.
        for cut in 0..zip.len() {
            let to = scratch("cut");
            let _ = unpack(&zip[..cut], &to, |_| false);
            let _ = fs::remove_dir_all(&to);
        }
        assert!(names(b"not a zip").is_err());
    }

    #[test]
    fn the_folder_must_be_new() {
        let to = scratch("exists");
        fs::create_dir_all(&to).unwrap();
        assert!(unpack(&zip_of(&[("a.js", b"1")]), &to, |_| false).is_err());
        fs::remove_dir_all(&to).unwrap();
    }
}
