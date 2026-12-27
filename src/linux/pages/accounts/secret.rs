//! Passwords, and the conversation with `passwd`.
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Room for the longest password the boxes take, so typing never leaves
/// copies behind in freed memory.
const ROOM: usize = 1024;
pub const MOST_CHARACTERS: usize = 128;
/// `passwd` waits some seconds after a wrong password.
const LIMIT: Duration = Duration::from_secs(60);

/// A password, overwritten when dropped. It has no `Debug` or `Clone`.
pub struct Secret(String);

impl Default for Secret {
    fn default() -> Self {
        Self(String::with_capacity(ROOM))
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

/// Clears the whole buffer, also what was deleted from the end.
pub fn wipe(text: &mut String) {
    // SAFETY: zero bytes are valid UTF-8, and the length stays within
    // the capacity, so nothing moves.
    let bytes = unsafe { text.as_mut_vec() };
    bytes.resize(bytes.capacity(), 0);
    bytes.fill(0);
    std::hint::black_box(&*bytes);
    bytes.clear();
}

impl Secret {
    /// For a text box.
    pub fn buffer(&mut self) -> &mut String {
        &mut self.0
    }

    pub fn text(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A line break or a control key would mean something else to the
    /// terminal that reads it.
    pub fn typable(&self) -> bool {
        !self.0.chars().any(char::is_control) && self.0.len() < ROOM
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Prompt {
    Current,
    New,
    Repeat,
}

/// What the last line of the output asks for, if it is a question.
fn prompt(output: &str) -> Option<Prompt> {
    let line = output.rsplit('\n').next()?.trim_end();
    let line = line.strip_suffix(':')?.to_ascii_lowercase();
    if !line.contains("password") {
        None
    } else if line.contains("retype") || line.contains("again") {
        Some(Prompt::Repeat)
    } else if line.contains("new") {
        Some(Prompt::New)
    } else {
        Some(Prompt::Current)
    }
}

const WRONG: &str = "The current password was not right.";
const FAILED: &str = "The password was not changed.";

/// A plain sentence for what `passwd` and its modules print. The output
/// itself is never shown.
fn reason(output: &str, sent_new: bool) -> &'static str {
    let output = output.to_ascii_lowercase();
    let has = |words: &str| output.contains(words);
    if has("wait longer") {
        "The password was changed recently. Try again later."
    } else if has("choose a longer") || has("too short") || has("shorter than") {
        "That password is too short. Choose a longer one."
    } else if has("choose a shorter") {
        "That password is too long. Choose a shorter one."
    } else if has("already used") || has("password unchanged\nnew") {
        "Choose a password you have not used before."
    } else if has("bad password") || has("too simple") || has("too similar") {
        "That password is too easy to guess. Choose another one."
    } else if has("do not match") || has("don't match") {
        "The two new passwords did not match."
    } else if !sent_new && (has("authentication") || has("sorry")) {
        WRONG
    } else {
        FAILED
    }
}

/// The terminal pair, with echo off so a password is never written back.
fn terminal() -> Option<(OwnedFd, OwnedFd)> {
    let (mut master, mut slave) = (0, 0);
    // SAFETY: openpty only writes the two descriptors. They become owned
    // once, and the termios value is filled before it is used.
    unsafe {
        let none = std::ptr::null_mut();
        if libc::openpty(
            &mut master,
            &mut slave,
            none,
            std::ptr::null(),
            std::ptr::null(),
        ) != 0
        {
            return None;
        }
        let pair = (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave));
        // Other programs started meanwhile must not inherit these.
        libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC);
        libc::fcntl(slave, libc::F_SETFD, libc::FD_CLOEXEC);
        let mut settings = std::mem::zeroed();
        if libc::tcgetattr(slave, &mut settings) != 0 {
            return None;
        }
        settings.c_lflag &= !(libc::ECHO | libc::ECHONL);
        (libc::tcsetattr(slave, libc::TCSANOW, &settings) == 0).then_some(pair)
    }
}

fn start(mut command: Command, slave: OwnedFd) -> Option<Child> {
    command
        .env("LC_ALL", "C")
        .stdin(Stdio::from(slave.try_clone().ok()?))
        .stdout(Stdio::from(slave.try_clone().ok()?))
        .stderr(Stdio::from(slave));
    // SAFETY: setsid and ioctl are safe between fork and exec. They make
    // the terminal the child's own, which is where `passwd` asks.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    // Dropping the command closes our copies of the slave, so reading
    // ends when the child does.
    command.spawn().ok()
}

fn readable(file: &File) -> bool {
    let mut wanted = libc::pollfd {
        fd: file.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: one valid entry.
    unsafe { libc::poll(&mut wanted, 1, 100) > 0 }
}

/// How the conversation ended.
enum End {
    /// By `passwd` itself.
    Closed,
    Refused(&'static str),
    /// It took the current password, and there is no new one to give.
    Accepted,
}

/// Answers each question once. A question that comes back means the last
/// answer was not accepted. The flag says whether a new password was sent.
fn talk(
    terminal: &mut File,
    current: &Secret,
    new: Option<&Secret>,
    limit: Duration,
) -> (String, bool, End) {
    let deadline = Instant::now() + limit;
    let mut output = String::new();
    let mut answered = 0;
    let mut asked: Vec<Prompt> = Vec::new();
    loop {
        if Instant::now() >= deadline {
            return (output, asked.contains(&Prompt::New), End::Refused(FAILED));
        }
        if !readable(terminal) {
            continue;
        }
        let mut bytes = [0; 512];
        match terminal.read(&mut bytes) {
            Ok(0) | Err(_) => return (output, asked.contains(&Prompt::New), End::Closed),
            Ok(count) => output.push_str(&String::from_utf8_lossy(&bytes[..count])),
        }
        let Some(question) = prompt(&output[answered..]) else {
            continue;
        };
        let sent_new = asked.contains(&Prompt::New);
        if asked.contains(&question) {
            let why = if sent_new {
                reason(&output, true)
            } else {
                WRONG
            };
            return (output, sent_new, End::Refused(why));
        }
        asked.push(question);
        answered = output.len();
        let answer = match (question, new) {
            (Prompt::Current, _) => current,
            (Prompt::New | Prompt::Repeat, Some(new)) => new,
            // Only a password that was asked for has been checked.
            (Prompt::New | Prompt::Repeat, None) if asked.contains(&Prompt::Current) => {
                return (output, false, End::Accepted);
            }
            (Prompt::New | Prompt::Repeat, None) => {
                return (output, false, End::Refused(FAILED));
            }
        };
        // Written in two parts, so no joined copy of the password exists.
        if terminal.write_all(answer.0.as_bytes()).is_err() || terminal.write_all(b"\n").is_err() {
            return (output, sent_new, End::Refused(FAILED));
        }
    }
}

/// Runs `command` as `passwd` and answers its questions. Without a new password
/// it stops once the current one was taken, and nothing changes.
pub fn converse(
    command: Command,
    current: &Secret,
    new: Option<&Secret>,
    limit: Duration,
) -> Result<(), &'static str> {
    if !current.typable() || !new.is_none_or(Secret::typable) {
        return Err("A password has a character that cannot be typed.");
    }
    let (master, slave) = terminal().ok_or(FAILED)?;
    let mut child = start(command, slave).ok_or("Passwords cannot be changed here.")?;
    let mut master = File::from(master);
    let (output, sent_new, end) = talk(&mut master, current, new, limit);
    // Hanging up ends `passwd`, which may not let us signal it.
    drop(master);
    let early = match end {
        End::Closed => None,
        End::Refused(why) => Some(Err(why)),
        End::Accepted => Some(Ok(())),
    };
    if let Some(result) = early {
        let _ = child.kill();
        std::thread::spawn(move || child.wait());
        return result;
    }
    match child.wait() {
        Ok(status) if status.success() && new.is_some() => Ok(()),
        _ => Err(reason(&output, sent_new)),
    }
}

/// Changes the person's own password. `passwd` also brings the keyring
/// along, which storing a hash would not.
pub fn change_own(current: &Secret, new: &Secret) -> Result<(), &'static str> {
    converse(passwd(), current, Some(new), LIMIT)
}

/// Whether this is the person's own password. `passwd` asks for it before the
/// new one, and is left at that question.
pub fn check_own(current: &Secret) -> Result<(), &'static str> {
    converse(passwd(), current, None, LIMIT).map_err(|why| match why {
        WRONG => "That is not your password.",
        _ => "Your password could not be checked.",
    })
}

fn passwd() -> Command {
    // For trying the pages out with a made-up one.
    if cfg!(debug_assertions)
        && let Some(program) = std::env::var_os("SHELLWIZ_PASSWD")
    {
        return Command::new(program);
    }
    Command::new("/usr/bin/passwd")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asks like `passwd` with `pam_unix`: a bad new password is told
    /// before the repeat question, and asked for again.
    const FAKE: &str = r#"
            : </dev/tty || exit 9
            echo "Changing password for tester."
            printf 'Current password: '; read -r current
            if [ "$current" != old-one ]; then
                echo; echo "passwd: Authentication token manipulation error"
                echo "passwd: password unchanged"; exit 10
            fi
            printf '\nNew password: '; read -r new
            if [ ${#new} -lt 8 ]; then
                echo; echo "You must choose a longer password."
                printf 'New password: '; read -r new; exit 10
            fi
            printf '\nRetype new password: '; read -r again
            [ "$new" = "$again" ] || exit 1
            echo; echo "passwd: password updated successfully"
        "#;

    fn secret(text: &str) -> Secret {
        let mut secret = Secret::default();
        secret.buffer().push_str(text);
        secret
    }

    fn run(script: &str, current: &str, new: &str) -> Result<(), &'static str> {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        converse(
            command,
            &secret(current),
            (!new.is_empty()).then(|| secret(new)).as_ref(),
            Duration::from_secs(5),
        )
    }

    #[test]
    fn only_the_right_password_passes_and_nothing_is_changed() {
        assert_eq!(run(FAKE, "old-one", ""), Ok(()));
        assert_eq!(run(FAKE, "guess", ""), Err(WRONG));
        assert_eq!(run("exit 0", "old-one", ""), Err(FAILED));
        // Nobody asked for the current one here.
        let skips = "printf 'New password: '; read -r new; exit 0";
        assert_eq!(run(skips, "old-one", ""), Err(FAILED));
        let mark = std::env::temp_dir().join(format!("passwd-mark-{}", std::process::id()));
        let changes = format!("{FAKE}\necho changed >{}", mark.display());
        assert_eq!(run(&changes, "old-one", ""), Ok(()));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!mark.exists());
    }

    #[test]
    fn a_password_is_changed_on_a_terminal_of_its_own() {
        assert_eq!(run(FAKE, "old-one", "long enough now"), Ok(()));
    }

    #[test]
    fn refusals_become_plain_sentences() {
        assert_eq!(run(FAKE, "guess", "long enough now"), Err(WRONG));
        assert_eq!(
            run(FAKE, "old-one", "short"),
            Err("That password is too short. Choose a longer one.")
        );
        assert_eq!(run("exit 3", "a", "b"), Err(FAILED));
        assert_eq!(
            run(FAKE, "old\none", "x"),
            Err("A password has a character that cannot be typed.")
        );
    }

    #[test]
    fn a_silent_tool_is_given_up_on() {
        let mut command = Command::new("sleep");
        command.arg("5");
        let (current, new) = (secret("a"), secret("b"));
        let started = Instant::now();
        assert_eq!(
            converse(command, &current, Some(&new), Duration::from_millis(200)),
            Err(FAILED)
        );
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn echo_stays_off_so_nothing_typed_comes_back() {
        let (master, slave) = terminal().unwrap();
        let mut command = Command::new("sh");
        command.args(["-c", "read -r line; echo done"]);
        let mut child = start(command, slave).unwrap();
        let mut master = File::from(master);
        master.write_all(b"hidden\n").unwrap();
        let mut seen = Vec::new();
        // Ends with an error when the child closes its side.
        let _ = master.read_to_end(&mut seen);
        assert!(child.wait().unwrap().success());
        assert_eq!(seen, b"done\r\n");
    }

    #[test]
    fn questions_are_told_apart() {
        assert_eq!(
            prompt("Changing password for x.\nCurrent password: "),
            Some(Prompt::Current)
        );
        assert_eq!(prompt("(current) UNIX password:"), Some(Prompt::Current));
        assert_eq!(prompt("\nNew password: "), Some(Prompt::New));
        assert_eq!(prompt("Retype new password: "), Some(Prompt::Repeat));
        assert_eq!(prompt("passwd: password updated successfully\n"), None);
        assert_eq!(prompt("Changing password for x.\n"), None);
    }

    #[test]
    fn wiping_clears_what_was_deleted_too() {
        let mut text = String::with_capacity(32);
        text.push_str("secret");
        text.truncate(2);
        let start = text.as_ptr();
        wipe(&mut text);
        assert!(text.is_empty());
        // SAFETY: the buffer is still allocated and was just written.
        let left = unsafe { std::slice::from_raw_parts(start, 6) };
        assert_eq!(left, [0; 6]);
    }
}
