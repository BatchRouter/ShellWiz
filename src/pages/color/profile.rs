//! What a color profile file has to be, from its first 128 bytes.

pub const NOT_ONE: &str = "That file is not a color profile.";
const OTHER_KIND: &str = "That profile is for another kind of device.";
/// Real profiles are a few megabytes at most.
pub const MOST_BYTES: u64 = 64 << 20;

/// Refuses a file that is not a profile, or one for another kind of device.
pub fn check(start: &[u8], length: u64, printer: bool) -> Result<(), &'static str> {
    if start.len() < 128 || length > MOST_BYTES || &start[36..40] != b"acsp" {
        return Err(NOT_ONE);
    }
    let said = u64::from(u32::from_be_bytes([start[0], start[1], start[2], start[3]]));
    if said < 128 || said > length {
        return Err(NOT_ONE);
    }
    let class: &[u8] = if printer { b"prtr" } else { b"mntr" };
    if &start[12..16] != class {
        return Err(OTHER_KIND);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_file_is_refused() {
        let mut file = [0u8; 200];
        file[3] = 200;
        file[12..16].copy_from_slice(b"mntr");
        file[36..40].copy_from_slice(b"acsp");
        assert_eq!(check(&file, 200, false), Ok(()));
        assert_eq!(check(&file, 200, true), Err(OTHER_KIND));
        // Cut off, too short, and plain text.
        assert_eq!(check(&file, 150, false), Err(NOT_ONE));
        assert_eq!(check(&file[..40], 40, false), Err(NOT_ONE));
        assert_eq!(check(&[b'a'; 200], 200, false), Err(NOT_ONE));
    }
}
