//! Extension packages as the stores serve them: CRX version 3 (D-079).
//!
//! A package is "Cr24", the format's version (3), the header's length, the
//! header (a protocol buffer) and a zip. The header carries signatures over
//! the zip, each with the public key that made it, and the extension's id,
//! which is the first 16 bytes of the SHA-256 of the developer's key. A
//! package is taken only if one of its RSA signatures is good, made by the
//! key the header's id belongs to, and that id is the one asked for: what
//! is installed is then the developer's own zip, whatever the network did.
//! The stores add a signature of their own; it is not needed for that.

use num_bigint::BigUint;
use sha2::{Digest, Sha256};

const MAGIC: &[u8; 4] = b"Cr24";
/// A header longer than this is not one a store makes.
const MOST_HEADER: usize = 1 << 20;
const SIGNED_PREFIX: &[u8] = b"CRX3 SignedData\x00";

/// A package whose signature is good.
#[derive(Debug)]
pub struct Package<'a> {
    /// The developer's public key (SubjectPublicKeyInfo, DER). Written into
    /// the unpacked manifest as `key`, it gives the folder the store's id.
    pub key: Vec<u8>,
    pub zip: &'a [u8],
}

/// The id an extension's key gives it: 32 letters from `a` to `p`.
pub fn id_of(key: &[u8]) -> String {
    let digest = Sha256::digest(key);
    digest[..16].iter().flat_map(|b| [b >> 4, b & 15]).map(|n| char::from(b'a' + n)).collect()
}

/// Is `id` written like an extension's id?
pub fn is_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// A package's parts, before any signature is checked.
struct Parts<'a> {
    proofs: Vec<&'a [u8]>,
    signed_data: &'a [u8],
    /// The extension the package says it is.
    declared: String,
    zip: &'a [u8],
}

fn parts(bytes: &[u8]) -> Result<Parts<'_>, String> {
    if bytes.len() < 12 || &bytes[..4] != MAGIC {
        return Err("not an extension package".into());
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().expect("four bytes"));
    if version != 3 {
        return Err(format!("package format {version} (only 3 is read)"));
    }
    let header_len = u32::from_le_bytes(bytes[8..12].try_into().expect("four bytes")) as usize;
    if header_len > MOST_HEADER || bytes.len() < 12 + header_len {
        return Err("the package's header is cut short".into());
    }
    let header = &bytes[12..12 + header_len];
    let zip = &bytes[12 + header_len..];

    let mut proofs = Vec::new();
    let mut signed_data = None;
    for field in Fields(header) {
        match field? {
            (2, Value::Bytes(proof)) => proofs.push(proof),
            (10000, Value::Bytes(data)) => signed_data = Some(data),
            _ => {}
        }
    }
    let signed_data = signed_data.ok_or("the package names no extension")?;
    let mut declared = None;
    for field in Fields(signed_data) {
        if let (1, Value::Bytes(id)) = field? {
            declared = Some(id);
        }
    }
    let declared = declared.filter(|id| id.len() == 16).ok_or("the package names no extension")?;
    let declared: String = declared.iter().flat_map(|b| [b >> 4, b & 15]).map(|n| char::from(b'a' + n)).collect();
    Ok(Parts { proofs, signed_data, declared, zip })
}

/// The extension a package says it is (D-180: a package the person has as
/// a file, whose id nobody asked for). `open` then checks it is so.
pub fn id_in(bytes: &[u8]) -> Result<String, String> {
    parts(bytes).map(|p| p.declared)
}

/// Opens a package and checks it is the extension `want`.
pub fn open<'a>(bytes: &'a [u8], want: &str) -> Result<Package<'a>, String> {
    let Parts { proofs, signed_data, declared, zip } = parts(bytes)?;
    if declared != want {
        return Err(format!("the package is extension {declared}, not {want}"));
    }

    let mut message = Sha256::new();
    message.update(SIGNED_PREFIX);
    message.update((signed_data.len() as u32).to_le_bytes());
    message.update(signed_data);
    message.update(zip);
    let digest = message.finalize();

    for proof in proofs {
        let (mut key, mut signature) = (None, None);
        for field in Fields(proof) {
            match field? {
                (1, Value::Bytes(k)) => key = Some(k),
                (2, Value::Bytes(s)) => signature = Some(s),
                _ => {}
            }
        }
        let (Some(key), Some(signature)) = (key, signature) else { continue };
        if id_of(key) != declared {
            // Another party's signature (the store's).
            continue;
        }
        return if verify_rsa_sha256(key, signature, &digest)? {
            Ok(Package { key: key.to_vec(), zip })
        } else {
            Err("the package's signature is not good".into())
        };
    }
    Err("the package is not signed by its developer".into())
}

// ----- the protocol buffer, as far as the header needs it -----

enum Value<'a> {
    Number,
    Bytes(&'a [u8]),
}

struct Fields<'a>(&'a [u8]);

fn varint(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<(u64, Value<'a>), String>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let bad = || {
            Some(Err("the package's header is damaged".to_string()))
        };
        let mut rest = self.0;
        let Some(tag) = varint(&mut rest) else { self.0 = &[]; return bad() };
        let value = match tag & 7 {
            0 => {
                if varint(&mut rest).is_none() {
                    self.0 = &[];
                    return bad();
                }
                Value::Number
            }
            1 | 5 => {
                let n = if tag & 7 == 1 { 8 } else { 4 };
                if rest.len() < n {
                    self.0 = &[];
                    return bad();
                }
                rest = &rest[n..];
                Value::Number
            }
            2 => {
                let Some(len) = varint(&mut rest).and_then(|n| usize::try_from(n).ok()).filter(|&n| n <= rest.len()) else {
                    self.0 = &[];
                    return bad();
                };
                let (data, after) = rest.split_at(len);
                rest = after;
                Value::Bytes(data)
            }
            _ => {
                self.0 = &[];
                return bad();
            }
        };
        self.0 = rest;
        Some(Ok((tag >> 3, value)))
    }
}

// ----- RSA (PKCS #1 v1.5 with SHA-256), verification only -----

/// The DER prefix of a SHA-256 DigestInfo (RFC 8017, 9.2 note 1).
const SHA256_INFO: [u8; 19] = [0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05, 0x00, 0x04, 0x20];
/// rsaEncryption, 1.2.840.113549.1.1.1.
const RSA_OID: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];

/// One DER element: its tag and contents, and what follows it.
fn der(bytes: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = bytes.split_first()?;
    let (&first, mut rest) = rest.split_first()?;
    let len = if first < 0x80 {
        usize::from(first)
    } else {
        let count = usize::from(first & 0x7F);
        if count == 0 || count > 4 || rest.len() < count {
            return None;
        }
        let n = rest[..count].iter().fold(0usize, |n, &b| n << 8 | usize::from(b));
        rest = &rest[count..];
        n
    };
    (rest.len() >= len).then(|| (tag, &rest[..len], &rest[len..]))
}

/// The modulus and exponent of an RSA SubjectPublicKeyInfo.
fn rsa_key(spki: &[u8]) -> Option<(BigUint, BigUint)> {
    let (0x30, info, _) = der(spki)? else { return None };
    let (0x30, algorithm, rest) = der(info)? else { return None };
    let (0x06, oid, _) = der(algorithm)? else { return None };
    if oid != RSA_OID {
        return None;
    }
    let (0x03, bits, _) = der(rest)? else { return None };
    let (&0, key) = bits.split_first()? else { return None };
    let (0x30, numbers, _) = der(key)? else { return None };
    let (0x02, n, rest) = der(numbers)? else { return None };
    let (0x02, e, _) = der(rest)? else { return None };
    Some((BigUint::from_bytes_be(n), BigUint::from_bytes_be(e)))
}

/// How long an RSA key is, in bits (tests: a key SKANPro makes must read
/// as one).
#[cfg(test)]
pub fn rsa_bits(spki: &[u8]) -> Option<u64> {
    rsa_key(spki).map(|(n, _)| n.bits())
}

/// Is `signature` the key's RSA signature (PKCS #1 v1.5) of `digest`?
/// The whole encoded block is rebuilt and compared, never parsed.
fn verify_rsa_sha256(spki: &[u8], signature: &[u8], digest: &[u8]) -> Result<bool, String> {
    let (n, e) = rsa_key(spki).ok_or("the developer's key is not an RSA key")?;
    let bits = n.bits();
    // Extensions made before about 2013 have 1024-bit keys (Google
    // Translate is one); the stores and Chrome still take them.
    if !(1024..=8192).contains(&bits) || e < BigUint::from(3u8) || e.bits() > 32 {
        return Err("the developer's key is not one the stores use".into());
    }
    let k = bits.div_ceil(8) as usize;
    if signature.len() != k {
        return Ok(false);
    }
    let s = BigUint::from_bytes_be(signature);
    if s >= n {
        return Ok(false);
    }
    let m = s.modpow(&e, &n).to_bytes_be();
    if m.len() > k {
        return Ok(false);
    }
    let mut encoded = vec![0u8; k - m.len()];
    encoded.extend_from_slice(&m);
    let mut expected = Vec::with_capacity(k);
    expected.extend_from_slice(&[0x00, 0x01]);
    expected.resize(k - SHA256_INFO.len() - digest.len() - 1, 0xFF);
    expected.push(0x00);
    expected.extend_from_slice(&SHA256_INFO);
    expected.extend_from_slice(digest);
    Ok(encoded == expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TINY: &[u8] = include_bytes!("testdata/tiny.crx");
    const TWO: &[u8] = include_bytes!("testdata/two-proofs.crx");

    fn ids() -> serde_json::Value {
        serde_json::from_str(include_str!("testdata/ids.json")).unwrap()
    }

    fn tiny_id() -> String {
        ids()["tiny"].as_str().unwrap().to_string()
    }

    #[test]
    fn a_package_signed_by_its_developer_opens() {
        let package = open(TINY, &tiny_id()).unwrap();
        assert_eq!(id_of(&package.key), tiny_id());
        assert_eq!(&package.zip[..4], b"PK\x03\x04");
    }

    #[test]
    fn the_stores_own_signature_ahead_of_the_developers_is_passed_over() {
        let package = open(TWO, &tiny_id()).unwrap();
        assert_eq!(id_of(&package.key), tiny_id());
    }

    #[test]
    fn a_package_signed_with_an_old_1024_bit_key_opens() {
        const OLD: &[u8] = include_bytes!("testdata/old-key.crx");
        let old = ids()["old"].as_str().unwrap().to_string();
        let package = open(OLD, &old).unwrap();
        assert_eq!(id_of(&package.key), old);
        assert_eq!(rsa_key(&package.key).unwrap().0.bits(), 1024);
    }

    #[test]
    fn another_extension_than_the_one_asked_for_is_refused() {
        let other = ids()["other"].as_str().unwrap().to_string();
        let error = open(TINY, &other).unwrap_err();
        assert!(error.contains("not"), "{error}");
    }

    #[test]
    fn a_changed_byte_in_the_zip_breaks_the_signature() {
        let mut bytes = TINY.to_vec();
        let at = bytes.len() - 40;
        bytes[at] ^= 1;
        assert_eq!(open(&bytes, &tiny_id()).unwrap_err(), "the package's signature is not good");
    }

    #[test]
    fn a_changed_signature_is_refused() {
        // The developer's signature is the last 256 bytes before the field
        // that names the extension.
        let package = open(TINY, &tiny_id()).unwrap();
        let header_end = TINY.len() - package.zip.len();
        let mut bytes = TINY.to_vec();
        bytes[header_end - 40] ^= 0x10;
        assert!(open(&bytes, &tiny_id()).is_err());
    }

    #[test]
    fn damaged_or_foreign_files_are_refused_without_a_panic() {
        assert!(open(b"", &tiny_id()).is_err());
        assert!(open(b"PK\x03\x04 a zip, not a package", &tiny_id()).is_err());
        let mut old = TINY.to_vec();
        old[4] = 2;
        assert_eq!(open(&old, &tiny_id()).unwrap_err(), "package format 2 (only 3 is read)");
        for cut in [5, 12, 20, 100, 300, 600] {
            assert!(open(&TINY[..cut], &tiny_id()).is_err(), "cut at {cut}");
        }
        let mut long = TINY.to_vec();
        long[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(open(&long, &tiny_id()).is_err());
        // Every single byte of the header changed in turn: an error or the
        // package, never a panic.
        let header_len = u32::from_le_bytes(TINY[8..12].try_into().unwrap()) as usize;
        for at in 12..12 + header_len {
            let mut bytes = TINY.to_vec();
            bytes[at] = bytes[at].wrapping_add(0x41);
            let _ = open(&bytes, &tiny_id());
        }
    }

    #[test]
    fn ids_are_letters_a_to_p() {
        assert!(is_id("melikbkhkpgijlcfgmnmglgeiijnignk"));
        assert!(!is_id("melikbkhkpgijlcfgmnmglgeiijnign"));
        assert!(!is_id("melikbkhkpgijlcfgmnmglgeiijnignz"));
        assert!(!is_id("MELIKBKHKPGIJLCFGMNMGLGEIIJNIGNK"));
        assert!(is_id(&id_of(b"any key")));
    }
}
