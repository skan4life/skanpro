//! Just enough of ASN.1's DER to read what Firefox's NSS keeps: a value is
//! a tag, a length and its bytes, and a SEQUENCE's bytes are more values.

/// One value: its tag and its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tlv<'a> {
    pub tag: u8,
    pub body: &'a [u8],
}

pub const SEQUENCE: u8 = 0x30;
pub const OCTETS: u8 = 0x04;
pub const OID: u8 = 0x06;
pub const INTEGER: u8 = 0x02;

/// The value at the start of `b`, and what follows it.
pub fn read(b: &[u8]) -> Option<(Tlv<'_>, &[u8])> {
    let (&tag, rest) = b.split_first()?;
    let (&first, rest) = rest.split_first()?;
    let (len, rest) = if first < 0x80 {
        (usize::from(first), rest)
    } else {
        let n = usize::from(first & 0x7f);
        if n == 0 || n > 4 || rest.len() < n {
            return None;
        }
        (rest[..n].iter().fold(0usize, |acc, b| acc << 8 | usize::from(*b)), &rest[n..])
    };
    if rest.len() < len {
        return None;
    }
    Some((Tlv { tag, body: &rest[..len] }, &rest[len..]))
}

/// The values inside a SEQUENCE (or any constructed value).
pub fn items(t: Tlv<'_>) -> Option<Vec<Tlv<'_>>> {
    let mut out = Vec::new();
    let mut rest = t.body;
    while !rest.is_empty() {
        let (item, more) = read(rest)?;
        out.push(item);
        rest = more;
    }
    Some(out)
}

/// The whole of `b` as one value, with nothing after it.
pub fn whole(b: &[u8]) -> Option<Tlv<'_>> {
    read(b).filter(|(_, rest)| rest.is_empty()).map(|(t, _)| t)
}

/// A small non-negative INTEGER.
pub fn int(t: Tlv<'_>) -> Option<u64> {
    if t.tag != INTEGER || t.body.is_empty() || t.body.len() > 8 {
        return None;
    }
    Some(t.body.iter().fold(0u64, |acc, b| acc << 8 | u64::from(*b)))
}

/// Object identifiers, as their DER bytes.
pub mod oid {
    /// 1.2.840.113549.1.12.5.1.3 pbeWithSha1AndTripleDES-CBC
    pub const PBE_SHA1_3DES: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x0c, 0x05, 0x01, 0x03];
    /// 1.2.840.113549.1.5.13 PBES2
    pub const PBES2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0d];
    /// 1.2.840.113549.1.5.12 PBKDF2
    pub const PBKDF2: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x05, 0x0c];
    /// 1.2.840.113549.2.9 hmacWithSHA256
    pub const HMAC_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x02, 0x09];
    /// 2.16.840.1.101.3.4.1.42 aes256-CBC
    pub const AES256_CBC: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x01, 0x2a];
    /// 1.2.840.113549.3.7 des-ede3-cbc
    pub const DES_EDE3_CBC: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x03, 0x07];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_short_and_long_lengths_and_refuses_what_runs_past_the_end() {
        let (t, rest) = read(&[0x04, 0x02, 0xaa, 0xbb, 0x01]).unwrap();
        assert_eq!((t.tag, t.body, rest), (OCTETS, &[0xaa, 0xbb][..], &[0x01][..]));
        let mut long = vec![0x04, 0x81, 0x90];
        long.extend(std::iter::repeat_n(7u8, 0x90));
        assert_eq!(whole(&long).unwrap().body.len(), 0x90);
        assert!(read(&[0x04, 0x05, 0x00]).is_none());
        assert!(read(&[0x04, 0x85, 0, 0, 0, 0, 1]).is_none());
        let seq = [0x30, 0x06, 0x02, 0x01, 0x14, 0x04, 0x01, 0x09];
        let parts = items(whole(&seq).unwrap()).unwrap();
        assert_eq!(int(parts[0]), Some(20));
        assert_eq!(parts[1].body, &[9]);
    }
}
