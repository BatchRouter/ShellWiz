//! What is never kept: passwords, and files copied in a file manager.

/// Says with its value whether this is a secret.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const HINT: &str = "x-kde-passwordManagerHint";

/// Offering one of these is enough to leave it.
const NEVER: [&str; 4] = [
    "org.nspasteboard.ConcealedType",
    "org.nspasteboard.TransientType",
    "x-special/gnome-copied-files",
    "application/x-kde-cutselection",
];

/// By the types that are offered, and what the hint among them holds.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn by_types(offered: &[String], hint: Option<&[u8]>) -> bool {
    let has = |name: &str| offered.iter().any(|one| one == name);
    // A hint that cannot be read counts as a secret.
    let secret = has(HINT) && hint.is_none_or(|value| value.starts_with(b"secret"));
    // A list of addresses without a picture is a list of files.
    let files = has("text/uri-list") && !has("image/png");
    secret || files || NEVER.iter().any(|name| has(name))
}

/// What Windows says with its own formats. `allowed` is the value of
/// `CanIncludeInClipboardHistory` when it is there, or nothing if unreadable.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn by_marks(excluded: bool, allowed: Option<Option<u32>>, files: bool) -> bool {
    excluded || files || allowed.is_some_and(|value| value.is_none_or(|value| value == 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn types(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn passwords_are_skipped() {
        let password = types(&["UTF8_STRING", HINT]);
        assert!(by_types(&password, Some(b"secret")));
        assert!(by_types(&password, None));
        assert!(!by_types(&password, Some(b"public")));
        for mark in NEVER {
            assert!(by_types(&types(&["UTF8_STRING", mark]), None), "{mark}");
        }
        assert!(!by_types(&types(&["UTF8_STRING", "text/html"]), None));
    }

    #[test]
    fn files_are_skipped() {
        assert!(by_types(&types(&["text/uri-list", "UTF8_STRING"]), None));
        assert!(!by_types(&types(&["text/uri-list", "image/png"]), None));
    }

    #[test]
    fn windows_marks_are_followed() {
        assert!(!by_marks(false, None, false));
        assert!(!by_marks(false, Some(Some(1)), false));
        assert!(by_marks(false, Some(Some(0)), false));
        assert!(by_marks(false, Some(None), false));
        assert!(by_marks(true, None, false));
        assert!(by_marks(false, None, true));
    }
}
