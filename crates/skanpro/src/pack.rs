//! A release is one file (D-078): the program, then Shield's data pack as a
//! gzipped tar, then the pack's length (8 bytes, little-endian) and the
//! mark `SKANPAK1`. Windows runs such a file as the program at its front and
//! never reads what follows it. The same file installs SKANPro
//! (`setup.rs`) and updates it (`update.rs`); `tools/pack/make-setup.py`
//! makes it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

/// The last eight bytes of a release.
pub const MARK: &[u8; 8] = b"SKANPAK1";
/// The most a pack may unpack to. Shield's is about 10 MB.
const MOST_UNPACKED: u64 = 512 * 1024 * 1024;

/// Where the program ends and the pack begins, in a release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    /// The program's length: it starts the file.
    pub program: u64,
    /// The pack's length: it follows the program.
    pub pack: u64,
}

/// The parts of a release `len` bytes long that ends with `tail`.
pub fn parts(len: u64, tail: &[u8; 16]) -> Option<Parts> {
    if &tail[8..] != MARK {
        return None;
    }
    let pack = u64::from_le_bytes(tail[..8].try_into().ok()?);
    let program = len.checked_sub(16)?.checked_sub(pack)?;
    (program > 0 && pack > 0).then_some(Parts { program, pack })
}

/// The parts of the file at `path`, if it is a release.
pub fn read_parts(path: &Path) -> io::Result<Option<Parts>> {
    let mut file = File::open(path)?;
    let len = file.metadata()?.len();
    if len < 16 {
        return Ok(None);
    }
    file.seek(SeekFrom::End(-16))?;
    let mut tail = [0u8; 16];
    file.read_exact(&mut tail)?;
    Ok(parts(len, &tail))
}

/// Copies the program at the front of the release `from` to the file `to`,
/// which can then be started.
pub fn write_program(from: &Path, parts: Parts, to: &Path) -> io::Result<()> {
    let mut source = File::open(from)?.take(parts.program);
    let mut out = File::create(to)?;
    let copied = io::copy(&mut source, &mut out)?;
    if copied != parts.program {
        return Err(bad("the program is cut short"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(std::fs::Permissions::from_mode(0o755))?;
    }
    out.sync_all()
}

/// Unpacks the pack of the release `from` into the folder `to`.
pub fn unpack(from: &Path, parts: Parts, to: &Path) -> io::Result<()> {
    let mut file = File::open(from)?;
    file.seek(SeekFrom::Start(parts.program))?;
    unpack_from(file.take(parts.pack), to)
}

/// Unpacks a gzipped tar into the folder `to`. Only files and folders, and
/// only inside `to`: anything else ends it with an error.
pub fn unpack_from(reader: impl Read, to: &Path) -> io::Result<()> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(reader));
    std::fs::create_dir_all(to)?;
    let mut total = 0u64;
    for entry in archive.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let relative = inside(&path).ok_or_else(|| bad(&format!("a name that is not allowed: {}", path.display())))?;
        let target = to.join(relative);
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            std::fs::create_dir_all(&target)?;
            continue;
        }
        if !kind.is_file() {
            return Err(bad(&format!("something other than a file or a folder: {}", path.display())));
        }
        total = total.saturating_add(entry.size());
        if total > MOST_UNPACKED {
            return Err(bad("more than a pack can hold"));
        }
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut out = File::create(&target)?;
        io::copy(&mut entry, &mut out)?;
    }
    Ok(())
}

/// The path within the folder, if it is plain names only: no drive, no
/// root, no `..`, nothing Windows reads as more than a name.
fn inside(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => {
                let name = name.to_str()?;
                let odd = |c: char| c.is_control() || matches!(c, ':' | '\\' | '*' | '?' | '"' | '<' | '>' | '|');
                if name.chars().any(odd) || name.ends_with('.') || name.ends_with(' ') {
                    return None;
                }
                out.push(name);
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

fn bad(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why.to_string())
}

/// A release of `program` and these files, as `tools/pack/make-setup.py`
/// makes one (for tests).
#[cfg(test)]
pub fn build(program: &[u8], files: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default()));
    for (name, bytes) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(bytes.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, name, *bytes).unwrap();
    }
    let pack = tar.into_inner().unwrap().finish().unwrap();
    let mut out = program.to_vec();
    out.write_all(&pack).unwrap();
    out.extend_from_slice(&(pack.len() as u64).to_le_bytes());
    out.extend_from_slice(MARK);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-pack-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_release_splits_into_its_program_and_its_pack() {
        let dir = folder("split");
        let release = dir.join("SKANPro-Setup.exe");
        std::fs::write(&release, build(b"MZ the program", &[("resources.json", b"{}"), ("lists/easylist.txt", b"||ads.example^")])).unwrap();
        let parts = read_parts(&release).unwrap().expect("a release");
        assert_eq!(parts.program, 14);
        write_program(&release, parts, &dir.join("skanpro.exe")).unwrap();
        assert_eq!(std::fs::read(dir.join("skanpro.exe")).unwrap(), b"MZ the program");
        unpack(&release, parts, &dir.join("shield")).unwrap();
        assert_eq!(std::fs::read(dir.join("shield/resources.json")).unwrap(), b"{}");
        assert_eq!(std::fs::read(dir.join("shield/lists/easylist.txt")).unwrap(), b"||ads.example^");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_alone_is_no_release() {
        let dir = folder("plain");
        std::fs::write(dir.join("a.exe"), b"MZ just a program, long enough to have a tail").unwrap();
        assert_eq!(read_parts(&dir.join("a.exe")).unwrap(), None);
        std::fs::write(dir.join("b.exe"), b"MZ").unwrap();
        assert_eq!(read_parts(&dir.join("b.exe")).unwrap(), None);
        // A length that says more than there is.
        let mut tail = [0u8; 16];
        tail[..8].copy_from_slice(&1000u64.to_le_bytes());
        tail[8..].copy_from_slice(MARK);
        assert_eq!(parts(100, &tail), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn names_that_leave_the_folder_are_refused() {
        for name in ["../evil.txt", "/etc/evil", "a/../../evil", "C:/evil", "a/b:stream", "con.", ""] {
            assert_eq!(inside(Path::new(name)), None, "{name:?}");
        }
        assert_eq!(inside(Path::new("./lists/easylist.txt")), Some(PathBuf::from("lists").join("easylist.txt")));
    }

    #[test]
    fn a_pack_with_a_link_is_refused() {
        let dir = folder("link");
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default()));
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        header.set_cksum();
        tar.append_link(&mut header, "resources.json", "/etc/passwd").unwrap();
        let pack = tar.into_inner().unwrap().finish().unwrap();
        assert!(unpack_from(&pack[..], &dir.join("shield")).is_err());
        assert!(!dir.join("shield/resources.json").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
