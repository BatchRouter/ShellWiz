//! Whether a release comes from us. The list of checksums is signed together
//! with the version, because the names of the files are the same in every
//! release, and an old one must not pass for a new one.
use ed25519_dalek::{Signature, VerifyingKey};

pub const SUMS: &str = "SHA256SUMS";
/// Not named after the list, because publishing checks every file named like it.
pub const SIGNATURE: &str = "RELEASE.sig";

/// The public half of the key that signs releases. Nothing is fetched or
/// installed by itself while there is none.
pub const KEY: Option<[u8; 32]> = None;

/// What is signed: the name, the version and the list as it is published.
fn message(version: &str, sums: &str) -> Vec<u8> {
    format!("ShellWiz {version}\n{sums}").into_bytes()
}

fn from_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim();
    if text.len() != 2 * N || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let mut bytes = [0; N];
    for (byte, at) in bytes.iter_mut().zip((0..).step_by(2)) {
        *byte = u8::from_str_radix(&text[at..at + 2], 16).ok()?;
    }
    Some(bytes)
}

/// The checksum of a file, when the list around it is signed for this version.
pub fn checksum(
    key: &[u8; 32],
    version: &str,
    sums: &str,
    signature: &str,
    file: &str,
) -> Result<[u8; 32], String> {
    let key = VerifyingKey::from_bytes(key).map_err(|_| "The key of the releases is damaged.")?;
    let signature = from_hex(signature).ok_or("The signature of the release is damaged.")?;
    key.verify_strict(&message(version, sums), &Signature::from_bytes(&signature))
        .map_err(|_| "The release is not signed by us.")?;
    let mut found = sums
        .lines()
        .filter_map(|line| line.split_once("  "))
        .filter(|(_, name)| *name == file)
        .map(|(sum, _)| from_hex(sum));
    match (found.next(), found.next()) {
        (Some(Some(sum)), None) => Ok(sum),
        _ => Err(format!("The release has no clear checksum for {file}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn only_our_signature_for_this_version_and_list_counts() {
        // A key for this test alone.
        let ours = SigningKey::from_bytes(&[7; 32]);
        let key = ours.verifying_key().to_bytes();
        let sums = format!("{}  A.zip\n{}  B.zip\n", "11".repeat(32), "22".repeat(32));
        let sign = |by: &SigningKey, version| hex(&by.sign(&message(version, &sums)).to_bytes());
        let good = sign(&ours, "0.1.17");
        let check = |version, sums: &str, signature: &str, file| {
            checksum(&key, version, sums, signature, file)
        };
        assert_eq!(check("0.1.17", &sums, &good, "B.zip"), Ok([0x22; 32]));
        // Published with a line break behind it.
        assert!(check("0.1.17", &sums, &format!("{good}\n"), "A.zip").is_ok());
        // An old release under a new number.
        assert!(check("0.1.18", &sums, &good, "B.zip").is_err());
        assert!(check("0.1.17", &sums.replace("22", "23"), &good, "B.zip").is_err());
        let other = sign(&SigningKey::from_bytes(&[8; 32]), "0.1.17");
        assert!(check("0.1.17", &sums, &other, "B.zip").is_err());
        assert!(check("0.1.17", &sums, &good, "C.zip").is_err());
        for damaged in ["", "zz", &good[2..], "é"] {
            assert!(check("0.1.17", &sums, damaged, "B.zip").is_err());
        }
    }

    #[test]
    fn a_name_that_is_there_twice_is_refused() {
        let ours = SigningKey::from_bytes(&[7; 32]);
        let sums = format!("{}  A.zip\n{}  A.zip\n", "11".repeat(32), "22".repeat(32));
        let signature = hex(&ours.sign(&message("1.0.0", &sums)).to_bytes());
        let key = ours.verifying_key().to_bytes();
        assert!(checksum(&key, "1.0.0", &sums, &signature, "A.zip").is_err());
    }
}
