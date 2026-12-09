//! The ciphers other browsers seal their passwords with, as small
//! functions over byte slices. Every one returns None rather than panic on
//! a key, an IV or a body of the wrong size.

use aes::cipher::{block_padding::NoPadding, BlockModeDecrypt, KeyIvInit};
use hmac::{Hmac, KeyInit, Mac};
use sha1::{Digest, Sha1};

pub fn sha1(parts: &[&[u8]]) -> [u8; 20] {
    let mut h = Sha1::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().into()
}

pub fn hmac_sha1(key: &[u8], parts: &[&[u8]]) -> [u8; 20] {
    let mut m = <Hmac<Sha1> as KeyInit>::new_from_slice(key).expect("HMAC takes any key");
    for p in parts {
        m.update(p);
    }
    m.finalize().into_bytes().into()
}

pub fn pbkdf2_sha1(password: &[u8], salt: &[u8], rounds: u32, out: &mut [u8]) {
    pbkdf2::pbkdf2_hmac::<Sha1>(password, salt, rounds, out);
}

pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], rounds: u32, out: &mut [u8]) {
    pbkdf2::pbkdf2_hmac::<sha2::Sha256>(password, salt, rounds, out);
}

/// Take PKCS#7 padding off, checking it.
pub fn unpad(mut data: Vec<u8>, block: usize) -> Option<Vec<u8>> {
    let n = usize::from(*data.last()?);
    if n == 0 || n > block || n > data.len() || !data[data.len() - n..].iter().all(|b| usize::from(*b) == n) {
        return None;
    }
    data.truncate(data.len() - n);
    Some(data)
}

/// AES-CBC with a 16- or 32-byte key; the padding is left on.
pub fn aes_cbc(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if iv.len() != 16 || data.is_empty() || !data.len().is_multiple_of(16) {
        return None;
    }
    let mut buf = data.to_vec();
    match key.len() {
        16 => {
            cbc::Decryptor::<aes::Aes128>::new_from_slices(key, iv).ok()?.decrypt_padded::<NoPadding>(&mut buf).ok()?;
        }
        32 => {
            cbc::Decryptor::<aes::Aes256>::new_from_slices(key, iv).ok()?.decrypt_padded::<NoPadding>(&mut buf).ok()?;
        }
        _ => return None,
    }
    Some(buf)
}

/// Triple DES (EDE, three keys) in CBC; the padding is left on.
pub fn des3_cbc(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if key.len() != 24 || iv.len() != 8 || data.is_empty() || !data.len().is_multiple_of(8) {
        return None;
    }
    let mut buf = data.to_vec();
    cbc::Decryptor::<des::TdesEde3>::new_from_slices(key, iv).ok()?.decrypt_padded::<NoPadding>(&mut buf).ok()?;
    Some(buf)
}

/// AES-256-GCM: the body with its 16-byte tag at the end.
pub fn aes_gcm(key: &[u8], nonce: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::aead::{Aead, KeyInit};
    let key: [u8; 32] = key.try_into().ok()?;
    let nonce: [u8; 12] = nonce.try_into().ok()?;
    aes_gcm::Aes256Gcm::new(&key.into()).decrypt(&nonce.into(), data).ok()
}

#[cfg(test)]
pub mod seal {
    //! The other way round, for the tests: what the browsers do when they
    //! save a password.
    use aes::cipher::{block_padding::Pkcs7, BlockModeEncrypt, KeyIvInit};

    pub fn aes_cbc(key: &[u8], iv: &[u8], plain: &[u8]) -> Vec<u8> {
        let mut buf = plain.to_vec();
        buf.resize(plain.len() + 16, 0);
        let n = match key.len() {
            16 => cbc::Encryptor::<aes::Aes128>::new_from_slices(key, iv).unwrap().encrypt_padded::<Pkcs7>(&mut buf, plain.len()).unwrap().len(),
            _ => cbc::Encryptor::<aes::Aes256>::new_from_slices(key, iv).unwrap().encrypt_padded::<Pkcs7>(&mut buf, plain.len()).unwrap().len(),
        };
        buf.truncate(n);
        buf
    }

    pub fn des3_cbc(key: &[u8], iv: &[u8], plain: &[u8]) -> Vec<u8> {
        let mut buf = plain.to_vec();
        buf.resize(plain.len() + 8, 0);
        let n = cbc::Encryptor::<des::TdesEde3>::new_from_slices(key, iv).unwrap().encrypt_padded::<Pkcs7>(&mut buf, plain.len()).unwrap().len();
        buf.truncate(n);
        buf
    }

    pub fn aes_gcm(key: &[u8; 32], nonce: &[u8; 12], plain: &[u8]) -> Vec<u8> {
        use aes_gcm::aead::{Aead, KeyInit};
        aes_gcm::Aes256Gcm::new(&(*key).into()).encrypt(&(*nonce).into(), plain).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_is_checked() {
        assert_eq!(unpad(vec![1, 2, 2], 16), Some(vec![1]));
        assert_eq!(unpad(vec![1, 3, 2], 16), None);
        assert_eq!(unpad(vec![1, 0], 16), None);
        assert_eq!(unpad(vec![17; 17], 16), None);
        assert_eq!(unpad(Vec::new(), 16), None);
    }

    #[test]
    fn what_is_sealed_opens() {
        let key = [7u8; 32];
        let iv = [9u8; 16];
        let sealed = seal::aes_cbc(&key, &iv, b"hello");
        assert_eq!(unpad(aes_cbc(&key, &iv, &sealed).unwrap(), 16).unwrap(), b"hello");
        assert_eq!(aes_cbc(&key[..16], &iv, &seal::aes_cbc(&key[..16], &iv, b"x")).map(|p| unpad(p, 16)), Some(Some(b"x".to_vec())));
        let sealed = seal::des3_cbc(&key[..24], &iv[..8], b"hello world");
        assert_eq!(unpad(des3_cbc(&key[..24], &iv[..8], &sealed).unwrap(), 8).unwrap(), b"hello world");
        let sealed = seal::aes_gcm(&key, &[1; 12], b"gcm");
        assert_eq!(aes_gcm(&key, &[1; 12], &sealed).unwrap(), b"gcm");
        assert_eq!(aes_gcm(&key, &[2; 12], &sealed), None);
        assert_eq!(aes_cbc(&key, &iv, &[1, 2, 3]), None);
        assert_eq!(des3_cbc(&key[..16], &iv[..8], &[0; 8]), None);
    }

    /// RFC 6070's first PBKDF2-HMAC-SHA1 vector.
    #[test]
    fn pbkdf2_is_the_standard_one() {
        let mut out = [0u8; 20];
        pbkdf2_sha1(b"password", b"salt", 1, &mut out);
        assert_eq!(out[..4], [0x0c, 0x60, 0xc8, 0x0f]);
    }
}
