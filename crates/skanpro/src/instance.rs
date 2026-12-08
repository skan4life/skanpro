//! One SKANPro per profile. A start that finds another one running on the
//! same profile hands it what it was asked to open and leaves; the system's
//! part of that is `platform::claim_profile` and `platform::listen`. Here
//! is what both sides must agree on: the name they meet under and the shape
//! of what is handed over.

use std::path::Path;

/// The name one profile's SKANPro goes by among the programs running on
/// this computer: the same for every spelling of the folder, and the same
/// in every version of the program (an old one may be running when a new
/// one starts).
pub fn name(profile: &Path) -> String {
    let folder = std::fs::canonicalize(profile).unwrap_or_else(|_| profile.to_path_buf());
    format!("SKANPro.{:016x}", fnv1a(folder.to_string_lossy().to_lowercase().as_bytes()))
}

/// FNV-1a, 64 bits: small, and the same everywhere and for ever, which the
/// standard library's hasher does not promise to be.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Tells a hand-over from anything else that may be sent to the listener.
#[cfg_attr(not(windows), allow(dead_code))]
pub const MARK: usize = 0x534B_414E;

/// More than this is not a list of addresses.
const MAX_BYTES: usize = 64 * 1024;

/// What a start was asked to open, as it travels to the running program.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn pack(open: &[String]) -> Vec<u8> {
    // A command line cannot hold a zero, so nothing in `open` does.
    open.join("\0").into_bytes()
}

/// The same, as it arrives. Whoever sent it is not trusted to have been
/// us: `None` for anything that `pack` would not have made.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn unpack(bytes: &[u8]) -> Option<Vec<String>> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.split('\0').filter(|one| !one.is_empty()).map(String::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hash_is_fnv1a() {
        // The published test values.
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn a_profile_has_one_name_however_its_folder_is_spelled() {
        let folder = std::env::temp_dir().join(format!("skanpro-instance-{}", std::process::id()));
        let other = folder.join("other");
        std::fs::create_dir_all(&other).unwrap();
        let plain = name(&folder);
        assert!(plain.starts_with("SKANPro.") && plain.len() == "SKANPro.".len() + 16, "{plain}");
        assert_eq!(plain, name(&folder.join(".")));
        assert_eq!(plain, name(&other.join("..")));
        assert_ne!(plain, name(&other));
        // A folder that is not there yet still has a name.
        assert_ne!(name(&folder.join("missing")), plain);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn what_is_handed_over_arrives_as_it_was() {
        let open = vec!["vnexpress.net".to_string(), "thời tiết hà nội".to_string(), "https://a.vn/?q=1&r=2".to_string()];
        assert_eq!(unpack(&pack(&open)), Some(open));
        // Nothing to open is a hand-over too: "come to the front".
        assert_eq!(unpack(&pack(&[])), Some(vec![]));
    }

    #[test]
    fn what_did_not_come_from_us_is_refused() {
        assert_eq!(unpack(&[0xff, 0xfe, 0x00]), None);
        assert_eq!(unpack(&vec![b'a'; MAX_BYTES + 1]), None);
        assert_eq!(unpack(&vec![b'a'; MAX_BYTES]).map(|open| open.len()), Some(1));
        // Empty entries are nobody's address.
        assert_eq!(unpack(b"\0a.vn\0\0b.vn\0"), Some(vec!["a.vn".to_string(), "b.vn".to_string()]));
    }
}
