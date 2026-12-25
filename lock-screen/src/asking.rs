//! The talk between the lock screen and the process that asks PAM.
use std::{
    io::{self, BufRead as _, BufReader, Read as _, Write as _},
    process::{ChildStdin, Command, Stdio},
    thread,
};

use smithay_client_toolkit::reexports::calloop::channel::Sender;

use crate::secret::Secret;

/// Starts this program as the one that asks.
pub const CHECK: &str = "--check";
/// The exit status when the answers were wrong.
pub const REFUSED: u8 = 1;
/// A text on the screen is not longer than this.
const LONGEST: usize = 200;
/// Nobody has this much to say during one try.
const MOST: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The answer may not be seen while it is typed.
    Hidden,
    Shown,
    Wrong,
    Note,
}

impl Kind {
    const ALL: [(Self, i32, &str); 4] = [
        (Self::Hidden, 1, "hidden"),
        (Self::Shown, 2, "shown"),
        (Self::Wrong, 3, "wrong"),
        (Self::Note, 4, "note"),
    ];

    pub fn from_pam(style: i32) -> Option<Self> {
        let mut all = Self::ALL.iter();
        all.find(|(_, own, _)| *own == style)
            .map(|(kind, ..)| *kind)
    }

    pub fn word(self) -> &'static str {
        let mut all = Self::ALL.iter();
        all.find(|(kind, ..)| *kind == self)
            .map_or("", |(.., word)| word)
    }

    pub fn asks(self) -> bool {
        matches!(self, Self::Hidden | Self::Shown)
    }
}

/// What came from one try.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    Said(Kind, String),
    /// True only when the person is the right one.
    Ended(bool),
}

/// Makes one short line without anything that is not a letter or a sign.
pub fn clean(text: &str) -> String {
    let spaced = text.chars().map(|letter| {
        if letter.is_control() || matches!(letter, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') {
            ' '
        } else {
            letter
        }
    });
    let short: String = spaced.take(LONGEST).collect();
    short.trim().to_owned()
}

fn read(line: &str) -> Option<Heard> {
    let (word, text) = line.split_once(' ').unwrap_or((line, ""));
    let mut all = Kind::ALL.iter();
    let (kind, ..) = all.find(|(.., own)| *own == word)?;
    Some(Heard::Said(*kind, clean(text)))
}

/// One try to unlock.
pub struct Try {
    answers: ChildStdin,
}

impl Try {
    /// Everything that is heard goes to `sender` with the `number` of this try.
    pub fn start(sender: Sender<(u64, Heard)>, number: u64) -> io::Result<Self> {
        let mut command = Command::new("/proc/self/exe");
        command.arg(CHECK);
        Self::run(command, sender, number)
    }

    fn run(mut command: Command, sender: Sender<(u64, Heard)>, number: u64) -> io::Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let missing = || io::Error::other("the check has no pipe");
        let answers = child.stdin.take().ok_or_else(missing)?;
        let said = child.stdout.take().ok_or_else(missing)?;
        thread::spawn(move || {
            for line in BufReader::new(said.take(MOST)).split(b'\n') {
                let Ok(line) = line else { break };
                if let Some(heard) = read(&String::from_utf8_lossy(&line)) {
                    let _ = sender.send((number, heard));
                }
            }
            let right = child.wait().is_ok_and(|status| status.success());
            let _ = sender.send((number, Heard::Ended(right)));
        });
        Ok(Self { answers })
    }

    pub fn answer(&mut self, secret: &Secret) -> io::Result<()> {
        self.answers.write_all(secret.bytes())?;
        self.answers.write_all(b"\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smithay_client_toolkit::reexports::calloop::channel::{Channel, channel};

    fn hear(channel: &Channel<(u64, Heard)>) -> Heard {
        let (number, heard) = channel.recv().unwrap();
        assert_eq!(number, 7);
        heard
    }

    fn pretend(script: &str) -> (Try, Channel<(u64, Heard)>) {
        let (sender, channel) = channel();
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        (Try::run(command, sender, 7).unwrap(), channel)
    }

    #[test]
    fn a_question_is_answered_and_the_right_answer_opens() {
        let script = "echo 'hidden Password: '; read -r line; [ \"$line\" = 'sésame ouvre' ]";
        for (answer, right) in [("sésame ouvre", true), ("sesame", false)] {
            let (mut attempt, channel) = pretend(script);
            assert_eq!(
                hear(&channel),
                Heard::Said(Kind::Hidden, "Password:".into())
            );
            let mut secret = Secret::new();
            secret.push(answer);
            attempt.answer(&secret).unwrap();
            assert_eq!(hear(&channel), Heard::Ended(right));
        }
    }

    #[test]
    fn only_the_exit_status_opens() {
        for script in ["echo ok; echo 'ended true'; exit 1", "kill -9 $$", "exit 2"] {
            let (_attempt, channel) = pretend(script);
            assert_eq!(hear(&channel), Heard::Ended(false), "{script}");
        }
    }

    #[test]
    fn a_text_is_one_short_line() {
        assert_eq!(
            clean("  Touch\u{1b}[2J the\nkey \u{202e}"),
            "Touch [2J the key"
        );
        assert_eq!(clean(&"å".repeat(500)).chars().count(), LONGEST);
    }

    #[test]
    fn every_kind_is_written_and_read_alike() {
        for (kind, style, word) in Kind::ALL {
            assert_eq!(Kind::from_pam(style), Some(kind));
            let heard = read(&format!("{} a b", kind.word()));
            assert_eq!(heard, Some(Heard::Said(kind, "a b".into())), "{word}");
        }
        assert_eq!(read("open sesame"), None);
        assert_eq!(Kind::from_pam(0), None);
    }
}
