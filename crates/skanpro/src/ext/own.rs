//! The person's own extensions (D-180): a folder they made or unpacked
//! (Chrome's "Load unpacked"), or a package they have as a file (`.crx`,
//! `.zip`).
//!
//! The engine runs an unpacked folder where it is, and drops the
//! extension from its profile as soon as a file in that folder changes
//! (WebView2's `AddBrowserExtension`, RESEARCH 23). So the person's folder
//! is never given to it: it is copied into `extensions/<id>/<version>/` of
//! the profile, as a store's package is unpacked there, and "Reload"
//! copies it again into a new folder that the engine takes in place of
//! the old one. The extension keeps its id, and so what it saved, from
//! copy to copy: the manifest's own `key` if it has one (as in Chrome),
//! otherwise a key SKANPro makes from where the folder is. Chrome makes
//! such an extension's id from its folder's path; the engine here only
//! ever sees the copy's path, which changes with each copy.

use super::store::Store;
use super::{crx, left_out, manifest, theme, unzip, Staged};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// A folder of the person's is copied only up to this many files (the
/// same as a store's package may have).
const MOST_FILES: usize = 50_000;
/// A package file larger than this is refused (as from a store).
const MOST_FILE: u64 = 512 << 20;
/// Folders at the top of a project that no extension loads, and that can
/// be large: left out of the copy.
const NOT_COPIED: [&str; 3] = [".git", ".svn", ".hg"];
/// The start of the name of a copy being made, inside `extensions/`.
const MAKING: &str = ".own-";

/// What the person picked.
#[derive(Debug, PartialEq, Eq)]
enum Kind {
    Folder,
    Crx,
    Zip,
}

fn kind_of(source: &Path) -> Result<Kind, String> {
    let meta = fs::metadata(source).map_err(|_| "the folder or file is not there".to_string())?;
    if meta.is_dir() {
        return Ok(Kind::Folder);
    }
    let mut magic = [0u8; 4];
    let read = fs::File::open(source).and_then(|mut f| f.read_exact(&mut magic));
    match (read, &magic) {
        (Ok(()), b"Cr24") => Ok(Kind::Crx),
        (Ok(()), b"PK\x03\x04") => Ok(Kind::Zip),
        _ => Err("not an extension: its folder, or a .crx or .zip file, is wanted".into()),
    }
}

/// A path as the person reads it: Windows' `\\?\C:\...` that comes out of
/// making a path whole is put back as `C:\...`.
fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => path,
    }
}

/// Where `path` is, the same way however it was written: made whole, and
/// on Windows (whose names do not care about case) in small letters.
fn place_of(path: &Path) -> String {
    let text = plain(path.to_path_buf()).to_string_lossy().into_owned();
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text
    }
}

/// A key for an extension that has none, made from where it is: the same
/// place gives the same key, so the same id, as Chrome gives an unpacked
/// extension the same id from the same folder. It is shaped as an RSA
/// public key (SubjectPublicKeyInfo, 2048 bits, exponent 65537), as every
/// extension's key is; nobody holds a private key for it, and nothing
/// needs one: the engine takes only the id from it (Chromium's
/// `ComputeExtensionID` base64-decodes the key and hashes it, RESEARCH 23).
pub fn key_for_place(place: &str) -> Vec<u8> {
    const HEAD: [u8; 33] = [
        0x30, 0x82, 0x01, 0x22, // SubjectPublicKeyInfo, 290 bytes
        0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01, 0x05, 0x00, // rsaEncryption, no parameters
        0x03, 0x82, 0x01, 0x0f, 0x00, // the key, 270 bytes, no unused bits
        0x30, 0x82, 0x01, 0x0a, // RSAPublicKey, 266 bytes
        0x02, 0x82, 0x01, 0x01, 0x00, // the modulus, 257 bytes, positive
    ];
    const EXPONENT: [u8; 5] = [0x02, 0x03, 0x01, 0x00, 0x01];
    let mut modulus = Vec::with_capacity(256);
    let mut n = 0u32;
    while modulus.len() < 256 {
        let mut hash = Sha256::new();
        hash.update(b"SKANPro: an extension of the person's own\0");
        hash.update(n.to_be_bytes());
        hash.update(place.as_bytes());
        modulus.extend_from_slice(&hash.finalize());
        n += 1;
    }
    // A full 2048 bits, and odd, as a real modulus is.
    modulus[0] |= 0x80;
    modulus[255] |= 1;
    [&HEAD[..], &modulus, &EXPONENT].concat()
}

/// The key in the extension's own manifest, if it has one, read as
/// Chromium reads it (base64, with or without a PEM header and footer).
fn manifest_key(dir: &Path) -> Result<Option<Vec<u8>>, String> {
    use base64::Engine;
    let text = fs::read_to_string(dir.join("manifest.json")).map_err(|_| "the extension has no manifest.json".to_string())?;
    let Some(key) = manifest::lenient_json(&text)?.get("key").cloned() else { return Ok(None) };
    let bad = || "manifest.json has a \"key\" that is not a key".to_string();
    let text = key.as_str().ok_or_else(bad)?;
    let body: String = text.lines().filter(|line| !line.trim_start().starts_with("-----")).collect::<String>().split_whitespace().collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(body.as_bytes()).map_err(|_| bad())?;
    if bytes.is_empty() {
        return Err(bad());
    }
    Ok(Some(bytes))
}

/// A folder that has no manifest.json of its own but one folder inside it
/// that has (a project whose built extension is in `dist`, a download
/// unpacked into a folder of its name): that one.
fn extension_folder(folder: &Path) -> Result<PathBuf, String> {
    if folder.join("manifest.json").is_file() {
        return Ok(folder.to_path_buf());
    }
    let inner: Vec<PathBuf> = fs::read_dir(folder)
        .map_err(|e| format!("reading the folder: {e}"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("manifest.json").is_file())
        .collect();
    match inner.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err("the extension has no manifest.json".into()),
    }
}

/// Copies the person's folder `from` into `to` (which must not exist yet),
/// leaving out what the engine refuses (names starting with `_` at the
/// top, but `_locales`) and version control's folders. Files only, and
/// folders: a link to a folder is not followed (it could lead anywhere,
/// or in a circle). On an error `to` may be half made: the caller
/// removes it.
fn copy_folder(from: &Path, to: &Path) -> Result<(), String> {
    let mut files = 0usize;
    let mut total = 0u64;
    fs::create_dir(to).map_err(|e| format!("making the copy: {e}"))?;
    let mut todo = vec![(from.to_path_buf(), to.to_path_buf(), true)];
    while let Some((source, target, top)) = todo.pop() {
        let entries = fs::read_dir(&source).map_err(|e| format!("reading {}: {e}", source.display()))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("reading {}: {e}", source.display()))?;
            let name = entry.file_name();
            let text = name.to_string_lossy();
            if top && (left_out(&text) || NOT_COPIED.contains(&text.as_ref())) {
                continue;
            }
            let kind = entry.file_type().map_err(|e| format!("reading {}: {e}", entry.path().display()))?;
            let path = entry.path();
            let into = target.join(&name);
            if kind.is_dir() {
                fs::create_dir(&into).map_err(|e| format!("copying {}: {e}", path.display()))?;
                todo.push((path, into, false));
            } else if kind.is_file() || (kind.is_symlink() && path.is_file()) {
                files += 1;
                if files > MOST_FILES {
                    return Err(format!("the extension has more than {MOST_FILES} files: larger than SKANPro takes"));
                }
                total += fs::copy(&path, &into).map_err(|e| format!("copying {}: {e}", path.display()))?;
                if total > unzip::MOST_TOTAL {
                    return Err("the extension is larger than SKANPro takes".into());
                }
            }
        }
    }
    Ok(())
}

/// The top folder of a zip, if its extension is inside one (`name/` as
/// GitHub's downloads are); `""` if its manifest is at the top.
fn zip_root(zip: &[u8]) -> Result<String, String> {
    let names = unzip::names(zip)?;
    if names.iter().any(|n| n == "manifest.json") {
        return Ok(String::new());
    }
    let tops: Vec<&str> = names.iter().filter_map(|n| n.split_once('/').map(|(top, _)| top)).collect();
    let Some(first) = tops.first() else { return Err("the extension has no manifest.json".into()) };
    let root = format!("{first}/");
    if tops.iter().all(|t| t == first) && names.iter().any(|n| *n == format!("{root}manifest.json")) {
        Ok(root)
    } else {
        Err("the extension has no manifest.json".into())
    }
}

/// Copies or unpacks the person's extension at `source` into a new folder
/// `dir/<id>/<version>` for the engine, and reads it.
pub fn stage(source: &Path, dir: &Path, lang: &str) -> Result<Staged, String> {
    let whole = fs::canonicalize(source).map_err(|_| "the folder or file is not there".to_string())?;
    let kind = kind_of(&whole)?;
    fs::create_dir_all(dir).map_err(|e| format!("making the extensions folder: {e}"))?;
    // What a copy cut short (SKANPro closed while copying) left behind.
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(MAKING) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
    }
    if kind == Kind::Crx {
        // A package as the stores make it, signed by its developer (Chrome's
        // "Pack extension" makes these): checked as one from a store is.
        let bytes = read_file(&whole)?;
        let id = crx::id_in(&bytes)?;
        let mut staged = super::stage(&bytes, Store::Own, &id, dir, lang)?;
        staged.source = Some(plain(whole));
        return Ok(staged);
    }
    let making = dir.join(format!("{MAKING}{}", std::process::id()));
    let _ = fs::remove_dir_all(&making);
    let staged = (|| {
        let (unpacked, source) = match kind {
            Kind::Folder => {
                let folder = extension_folder(&whole)?;
                copy_folder(&folder, &making)?;
                (making.clone(), folder)
            }
            _ => {
                let bytes = read_file(&whole)?;
                let root = zip_root(&bytes)?;
                unzip::unpack(&bytes, &making, |name| match name.strip_prefix(root.as_str()) {
                    Some(rest) => rest.is_empty() || left_out(rest),
                    None => true,
                })?;
                let unpacked = if root.is_empty() { making.clone() } else { making.join(root.trim_end_matches('/')) };
                (unpacked, whole.clone())
            }
        };
        let manifest = manifest::read(&unpacked, lang)?;
        let key = match manifest_key(&unpacked)? {
            Some(key) => key,
            None => {
                let key = key_for_place(&place_of(&source));
                manifest::write_key(&unpacked, &key)?;
                key
            }
        };
        let id = crx::id_of(&key);
        let found = theme::read(&unpacked)?;
        let home = dir.join(&id);
        fs::create_dir_all(&home).map_err(|e| format!("making the extension's folder: {e}"))?;
        // Never into a version folder that is there already: the engine
        // drops an extension whose files change.
        let mut folder_name = manifest.version.clone();
        let mut n = 1;
        while home.join(&folder_name).exists() {
            folder_name = format!("{}.{n}", manifest.version);
            n += 1;
        }
        let folder = home.join(&folder_name);
        fs::rename(&unpacked, &folder).map_err(|e| format!("putting the extension in place: {e}"))?;
        Ok(Staged { id: id.clone(), store: Store::Own, manifest, folder_name: format!("{id}/{folder_name}"), folder, theme: found, source: Some(plain(source)) })
    })();
    let _ = fs::remove_dir_all(&making);
    staged
}

fn read_file(path: &Path) -> Result<Vec<u8>, String> {
    let size = fs::metadata(path).map_err(|_| "the folder or file is not there".to_string())?.len();
    if size > MOST_FILE {
        return Err("the extension is larger than SKANPro takes".into());
    }
    fs::read(path).map_err(|e| format!("reading the file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ext::unzip::tests::zip_of;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("skanpro-own-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(dir: &Path, files: &[(&str, &str)]) {
        for (name, text) in files {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    const MANIFEST: &str = r#"{
        // A comment, as Chrome allows.
        "manifest_version": 3,
        "name": "My own",
        "version": "1.0",
        "content_scripts": [{ "matches": ["https://example.com/*"], "js": ["content.js"] }],
    }"#;

    fn project(root: &Path) -> PathBuf {
        let src = root.join("my-extension");
        write(&src, &[("manifest.json", MANIFEST), ("content.js", "document.title = 'own';"), ("img/icon.png", "png"), (".git/HEAD", "ref"), ("_notes.txt", "x"), ("_locales/en/messages.json", "{}")]);
        src
    }

    #[test]
    fn a_folder_is_copied_with_a_key_that_keeps_its_id() {
        let root = scratch("folder");
        let src = project(&root);
        let dir = root.join("profile");
        let staged = stage(&src, &dir, "vi").unwrap();
        assert_eq!(staged.store, Store::Own);
        assert_eq!(staged.manifest.name, "My own");
        assert_eq!(staged.folder, dir.join(&staged.id).join("1.0"));
        assert_eq!(staged.source.as_deref(), Some(plain(fs::canonicalize(&src).unwrap()).as_path()));
        // What the extension uses is there; version control's folder and
        // what the engine refuses are not.
        assert!(staged.folder.join("content.js").is_file() && staged.folder.join("img/icon.png").is_file() && staged.folder.join("_locales/en/messages.json").is_file());
        assert!(!staged.folder.join(".git").exists() && !staged.folder.join("_notes.txt").exists());
        // The copy carries the key its id comes from; the person's folder is
        // left as it was.
        let key = manifest::raw(&staged.folder)["key"].as_str().unwrap().to_string();
        assert_eq!(crx::id_of(&manifest_key(&staged.folder).unwrap().unwrap()), staged.id);
        assert!(!key.is_empty() && !fs::read_to_string(src.join("manifest.json")).unwrap().contains("\"key\""));
        // Copied again after a change: the same id, a folder of its own.
        write(&src, &[("content.js", "document.title = 'own, changed';")]);
        let again = stage(&src, &dir, "vi").unwrap();
        assert_eq!(again.id, staged.id);
        assert_eq!(again.folder, dir.join(&staged.id).join("1.0.1"));
        assert_eq!(fs::read_to_string(again.folder.join("content.js")).unwrap(), "document.title = 'own, changed';");
        assert_eq!(fs::read_to_string(staged.folder.join("content.js")).unwrap(), "document.title = 'own';", "the copy the engine has is never written into");
        // Nothing half made is left in the extensions folder.
        assert!(fs::read_dir(&dir).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with(MAKING)));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_id_follows_the_folder_and_a_key_of_its_own_wins() {
        let root = scratch("ids");
        let one = project(&root);
        let two = root.join("copy-of-it");
        write(&two, &[("manifest.json", MANIFEST), ("content.js", "")]);
        let dir = root.join("profile");
        let a = stage(&one, &dir, "en").unwrap();
        let b = stage(&two, &dir, "en").unwrap();
        assert_ne!(a.id, b.id, "two folders, two extensions (as in Chrome)");
        // The same folder written another way is the same place.
        let roundabout = one.join("img").join("..");
        assert_eq!(stage(&roundabout, &dir, "en").unwrap().id, a.id);
        // A manifest with a key of its own keeps it: the id is the one the
        // developer gave it (as in Chrome), and the copy's key is untouched.
        let tiny = crx::open(include_bytes!("testdata/tiny.crx"), &crate::ext::tests::tiny_id()).unwrap().key;
        let pem = format!("-----BEGIN PUBLIC KEY-----\n{}\n-----END PUBLIC KEY-----", manifest::base64(&tiny));
        let keyed = root.join("keyed");
        write(&keyed, &[("manifest.json", &MANIFEST.replace("\"version\"", &format!("\"key\": {pem:?}, \"version\"")))]);
        let c = stage(&keyed, &dir, "en").unwrap();
        assert_eq!(c.id, crate::ext::tests::tiny_id());
        assert!(manifest::raw(&c.folder)["key"].as_str().unwrap().starts_with("-----BEGIN"));
        // A key that is not one is said so.
        write(&keyed, &[("manifest.json", &MANIFEST.replace("\"version\"", "\"key\": \"not base64!\", \"version\""))]);
        assert!(stage(&keyed, &dir, "en").unwrap_err().contains("key"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_key_made_for_a_place_reads_as_a_2048_bit_rsa_key() {
        let key = key_for_place(r"e:\tạo web\my-extension");
        assert_eq!(key.len(), 294);
        assert_eq!(crx::rsa_bits(&key), Some(2048));
        assert_eq!(key, key_for_place(r"e:\tạo web\my-extension"));
        assert_ne!(crx::id_of(&key), crx::id_of(&key_for_place(r"e:\tạo web\my-extension2")));
        assert!(crx::is_id(&crx::id_of(&key)));
    }

    #[test]
    fn a_project_whose_extension_is_one_folder_down_is_found() {
        let root = scratch("dist");
        let project = root.join("project");
        write(&project, &[("package.json", "{}"), ("src/x.ts", ""), ("dist/manifest.json", MANIFEST), ("dist/content.js", "")]);
        let staged = stage(&project, &root.join("profile"), "en").unwrap();
        assert!(staged.folder.join("content.js").is_file() && !staged.folder.join("package.json").exists());
        assert!(staged.source.as_ref().unwrap().ends_with("dist"), "reloading reads the folder that has the manifest");
        // Two such folders: which one is meant is not guessed.
        write(&project, &[("build/manifest.json", MANIFEST)]);
        assert_eq!(stage(&project, &root.join("profile"), "en").unwrap_err(), "the extension has no manifest.json");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_zip_is_unpacked_from_its_top_or_from_the_one_folder_in_it() {
        let root = scratch("zip");
        let dir = root.join("profile");
        let flat = root.join("flat.zip");
        fs::write(&flat, zip_of(&[("manifest.json", MANIFEST.as_bytes()), ("content.js", b"1")])).unwrap();
        let a = stage(&flat, &dir, "en").unwrap();
        assert!(a.folder.join("content.js").is_file());
        assert_eq!(a.source.as_deref(), Some(plain(fs::canonicalize(&flat).unwrap()).as_path()));
        let nested = root.join("my-extension-main.zip");
        fs::write(&nested, zip_of(&[("my-extension-main/", b""), ("my-extension-main/manifest.json", MANIFEST.as_bytes()), ("my-extension-main/js/content.js", b"2"), ("my-extension-main/_metadata/x", b"")])).unwrap();
        let b = stage(&nested, &dir, "en").unwrap();
        assert!(b.folder.join("js/content.js").is_file() && b.folder.join("manifest.json").is_file());
        assert!(!b.folder.join("my-extension-main").exists() && !b.folder.join("_metadata").exists());
        assert_ne!(a.id, b.id);
        // A zip with no extension in it.
        let other = root.join("photos.zip");
        fs::write(&other, zip_of(&[("a/manifest.json", b"{}"), ("b/x.jpg", b"")])).unwrap();
        assert_eq!(stage(&other, &dir, "en").unwrap_err(), "the extension has no manifest.json");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_packed_crx_keeps_the_id_of_its_key_and_its_signature_is_checked() {
        let root = scratch("crx");
        let dir = root.join("profile");
        let file = root.join("tiny.crx");
        fs::write(&file, include_bytes!("testdata/tiny.crx")).unwrap();
        let staged = stage(&file, &dir, "vi").unwrap();
        assert_eq!(staged.id, crate::ext::tests::tiny_id());
        assert_eq!((staged.store, staged.manifest.name.as_str()), (Store::Own, "Thử nhỏ"));
        assert!(staged.source.is_some());
        let mut broken = include_bytes!("testdata/tiny.crx").to_vec();
        let at = broken.len() - 10;
        broken[at] ^= 0xFF;
        fs::write(&file, broken).unwrap();
        assert!(stage(&file, &dir, "vi").is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn what_is_not_an_extension_is_said_plainly() {
        let root = scratch("not");
        let dir = root.join("profile");
        assert_eq!(stage(&root.join("gone"), &dir, "en").unwrap_err(), "the folder or file is not there");
        let photo = root.join("photo.jpg");
        fs::write(&photo, b"\xFF\xD8\xFF\xE0 not an extension").unwrap();
        assert!(stage(&photo, &dir, "en").unwrap_err().starts_with("not an extension"));
        let empty = root.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert_eq!(stage(&empty, &dir, "en").unwrap_err(), "the extension has no manifest.json");
        let broken = root.join("broken");
        write(&broken, &[("manifest.json", "{ \"name\": \"x\", ")]);
        assert!(stage(&broken, &dir, "en").unwrap_err().starts_with("manifest.json cannot be read"));
        let nameless = root.join("nameless");
        write(&nameless, &[("manifest.json", r#"{ "version": "1" }"#)]);
        assert_eq!(stage(&nameless, &dir, "en").unwrap_err(), "the extension has no name");
        // Nothing of these is left behind.
        assert!(fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0) == 0);
        fs::remove_dir_all(&root).unwrap();
    }
}
