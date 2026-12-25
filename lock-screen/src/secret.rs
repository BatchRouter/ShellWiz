//! Typed text that nobody else should see.
use zeroize::Zeroize;

/// More than any password that PAM takes.
const ROOM: usize = 1024;

/// Never moves to another place in memory, never goes to the disk, and is
/// wiped at the end.
pub struct Secret {
    bytes: Box<[u8; ROOM]>,
    length: usize,
}

impl Secret {
    pub fn new() -> Self {
        let bytes = Box::new([0; ROOM]);
        // SAFETY: the memory belongs to the box for as long as it lives. It is
        // fine when the system refuses. Then the text could reach the swap.
        unsafe { libc::mlock(bytes.as_ptr().cast(), ROOM) };
        Self { bytes, length: 0 }
    }

    /// False when there is no room for `text`. Then nothing is added.
    pub fn push(&mut self, text: &str) -> bool {
        let end = self.length + text.len();
        let Some(place) = self.bytes.get_mut(self.length..end) else {
            return false;
        };
        place.copy_from_slice(text.as_bytes());
        self.length = end;
        true
    }

    /// Adds one byte that came from another process.
    pub fn push_byte(&mut self, byte: u8) -> bool {
        let Some(place) = self.bytes.get_mut(self.length) else {
            return false;
        };
        *place = byte;
        self.length += 1;
        true
    }

    /// Takes the last letter away.
    pub fn pop(&mut self) {
        while self.length > 0 {
            self.length -= 1;
            let byte = std::mem::take(&mut self.bytes[self.length]);
            if byte & 0b1100_0000 != 0b1000_0000 {
                break;
            }
        }
    }

    pub fn clear(&mut self) {
        self.bytes.zeroize();
        self.length = 0;
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    pub fn letters(&self) -> usize {
        let starts = |byte: &&u8| **byte & 0b1100_0000 != 0b1000_0000;
        self.bytes().iter().filter(starts).count()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.clear();
        // SAFETY: this is the memory that `new` asked for.
        unsafe { libc::munlock(self.bytes.as_ptr().cast(), ROOM) };
    }
}

/// Other programs of the same person cannot look into this one, and a crash
/// leaves no copy of its memory.
pub fn keep_out() {
    // SAFETY: both calls only change what this process allows.
    unsafe {
        libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0);
        let none = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        libc::setrlimit(libc::RLIMIT_CORE, &none);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_come_and_go_as_a_whole() {
        let mut secret = Secret::new();
        assert!(secret.push("aå€🔑"));
        assert_eq!((secret.letters(), secret.bytes().len()), (4, 10));
        secret.pop();
        secret.pop();
        assert_eq!(secret.bytes(), "aå".as_bytes());
        secret.pop();
        secret.pop();
        secret.pop();
        assert_eq!(secret.letters(), 0);
    }

    #[test]
    fn nothing_is_left_behind() {
        let mut secret = Secret::new();
        secret.push("open sesame");
        secret.pop();
        assert_eq!(secret.bytes[10], 0);
        secret.clear();
        assert!(secret.bytes.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn a_text_that_is_too_long_changes_nothing() {
        let mut secret = Secret::new();
        assert!(secret.push(&"x".repeat(ROOM - 1)));
        assert!(!secret.push("ab"));
        assert_eq!(secret.letters(), ROOM - 1);
        assert!(secret.push("a"));
        assert!(!secret.push_byte(b'b'));
    }
}
