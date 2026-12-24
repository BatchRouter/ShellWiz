//! Accounts through AccountsService, groups through the system's own tools,
//! and the person's own password through `passwd`.
use crate::control;
use image::{ImageReader, imageops::FilterType};
use std::path::{Path, PathBuf};
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

const ACCOUNTS: &str = "org.freedesktop.Accounts";
const ROOT: &str = "/org/freedesktop/Accounts";
const USER: &str = "org.freedesktop.Accounts.User";
const STOCK_PICTURES: &str = "/usr/share/cinnamon/faces";
/// The size Cinnamon's own account settings save.
const SAVED_SIZE: u32 = 255;
pub const SHOWN_SIZE: u32 = 48;
/// Time for the person to type an administrator password.
const ADMIN_LIMIT: Duration = Duration::from_secs(600);
/// Membership of these is what makes an administrator, or skips the password,
/// so the account type decides them and the group list does not.
const HIDDEN_GROUPS: [&str; 5] = ["root", "sudo", "admin", "wheel", "nopasswdlogin"];
// `PasswordMode` of AccountsService.
pub const REGULAR: i32 = 0;
pub const SET_AT_LOGIN: i32 = 1;

pub mod secret {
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

    /// Answers each question once. A question that comes back means the last
    /// answer was not accepted.
    fn talk(
        terminal: &mut File,
        current: &Secret,
        new: &Secret,
        limit: Duration,
    ) -> (String, bool, Option<&'static str>) {
        let deadline = Instant::now() + limit;
        let mut output = String::new();
        let mut answered = 0;
        let mut asked: Vec<Prompt> = Vec::new();
        loop {
            if Instant::now() >= deadline {
                return (output, asked.contains(&Prompt::New), Some(FAILED));
            }
            if !readable(terminal) {
                continue;
            }
            let mut bytes = [0; 512];
            match terminal.read(&mut bytes) {
                Ok(0) | Err(_) => return (output, asked.contains(&Prompt::New), None),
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
                return (output, sent_new, Some(why));
            }
            asked.push(question);
            answered = output.len();
            let answer = match question {
                Prompt::Current => current,
                Prompt::New | Prompt::Repeat => new,
            };
            // Written in two parts, so no joined copy of the password exists.
            if terminal.write_all(answer.0.as_bytes()).is_err()
                || terminal.write_all(b"\n").is_err()
            {
                return (output, sent_new, Some(FAILED));
            }
        }
    }

    /// Runs `command` as `passwd` and answers its questions.
    pub fn converse(
        command: Command,
        current: &Secret,
        new: &Secret,
        limit: Duration,
    ) -> Result<(), &'static str> {
        if !current.typable() || !new.typable() {
            return Err("A password has a character that cannot be typed.");
        }
        let (master, slave) = terminal().ok_or(FAILED)?;
        let mut child = start(command, slave).ok_or("Passwords cannot be changed here.")?;
        let mut master = File::from(master);
        let (output, sent_new, gave_up) = talk(&mut master, current, new, limit);
        // Hanging up ends `passwd`, which may not let us signal it.
        drop(master);
        if let Some(why) = gave_up {
            let _ = child.kill();
            std::thread::spawn(move || child.wait());
            return Err(why);
        }
        match child.wait() {
            Ok(status) if status.success() => Ok(()),
            _ => Err(reason(&output, sent_new)),
        }
    }

    /// Changes the person's own password. `passwd` also brings the keyring
    /// along, which storing a hash would not.
    pub fn change_own(current: &Secret, new: &Secret) -> Result<(), &'static str> {
        converse(Command::new("/usr/bin/passwd"), current, new, LIMIT)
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
                &secret(new),
                Duration::from_secs(5),
            )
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
                converse(command, &current, &new, Duration::from_millis(200)),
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
}
use secret::Secret;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub uid: u32,
    pub name: String,
    pub real_name: String,
    pub admin: bool,
    pub home: String,
    /// Not managed by a network directory.
    pub local: bool,
    pub locked: bool,
    pub signed_in: bool,
    /// `None` when the service does not have the switch.
    pub automatic: Option<bool>,
    pub password_mode: i32,
    pub icon: String,
    /// The extra groups it is in.
    pub groups: Vec<String>,
}

impl Account {
    pub fn title(&self) -> &str {
        if self.real_name.is_empty() {
            &self.name
        } else {
            &self.real_name
        }
    }

    /// Someone who can really act as administrator today.
    fn can_administer(&self) -> bool {
        self.admin && !self.locked && self.password_mode != SET_AT_LOGIN
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    /// Made by a person, so it may be renamed or removed.
    pub own: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub path: String,
    /// `SHOWN_SIZE` square, four bytes a pixel.
    pub pixels: Vec<u8>,
}

#[derive(Clone, Default)]
pub struct Status {
    /// The person's own account first.
    pub accounts: Vec<Account>,
    pub groups: Vec<Group>,
    pub pictures: Vec<Picture>,
}

fn other_administrator(accounts: &[Account], uid: u32) -> bool {
    accounts
        .iter()
        .any(|account| account.uid != uid && account.can_administer())
}

/// Why this account must stay an administrator, if it must.
pub fn keeps_admin(accounts: &[Account], account: &Account) -> Option<&'static str> {
    (account.can_administer() && !other_administrator(accounts, account.uid))
        .then_some("This is the only administrator, and there has to be one.")
}

/// Why this account may not be removed. `me` is the person asking.
pub fn keeps_account(accounts: &[Account], me: u32, account: &Account) -> Option<&'static str> {
    if account.uid == me {
        Some("You cannot remove the account you are using.")
    } else if !account.local {
        Some("This account is managed by your organisation.")
    } else if account.signed_in {
        Some("They are signed in. They have to sign out first.")
    } else {
        keeps_admin(accounts, account)
    }
}

/// The rules of `useradd` on Debian and Ubuntu.
pub fn name_problem(name: &str) -> Option<&'static str> {
    let bad = |c: char| c.is_whitespace() || c.is_control() || ":,/".contains(c);
    let number =
        |digits: &str, radix| !digits.is_empty() && digits.chars().all(|c| c.is_digit(radix));
    let numeric = number(name, 10)
        || name
            .strip_prefix("0x")
            .or_else(|| name.strip_prefix("0X"))
            .is_some_and(|hex| number(hex, 16));
    if name.is_empty() {
        Some("Type a user name.")
    } else if name.len() > 32 {
        Some("A user name can be 32 characters at most.")
    } else if name.starts_with(['-', '+', '~']) {
        Some("A user name cannot start with -, + or ~.")
    } else if name.chars().any(bad) {
        Some("A user name cannot have spaces, colons, commas or slashes.")
    } else if numeric || name == "." || name == ".." {
        Some("A user name cannot be only a number or dots.")
    } else {
        None
    }
}

/// Stricter, as Debian's own tools want for groups.
pub fn group_problem(name: &str) -> Option<&'static str> {
    let first = |c: char| c.is_ascii_lowercase() || c == '_';
    let rest = |c: char| first(c) || c.is_ascii_digit() || c == '-';
    let fits = name.len() <= 32 && name.starts_with(first) && name.chars().all(rest);
    (!fits).then_some("Use small letters, digits, - and _, starting with a letter.")
}

/// Groups worth showing, and each user's extra ones, from `/etc/group` and
/// `/etc/passwd`.
fn groups(group_file: &str, passwd_file: &str) -> (Vec<Group>, Vec<(String, String)>) {
    // Every user's own group, which is part of the account itself.
    let primary: Vec<&str> = passwd_file
        .lines()
        .filter_map(|line| line.split(':').nth(3))
        .collect();
    let mut groups = Vec::new();
    let mut members = Vec::new();
    for line in group_file.lines() {
        let fields: Vec<&str> = line.split(':').collect();
        let [name, _, gid, list] = fields[..] else {
            continue;
        };
        if HIDDEN_GROUPS.contains(&name) || primary.contains(&gid) {
            continue;
        }
        let own = gid
            .parse()
            .is_ok_and(|gid: u32| (1000..65534).contains(&gid));
        groups.push(Group {
            name: name.into(),
            own,
        });
        for user in list.split(',').filter(|user| !user.is_empty()) {
            members.push((user.to_owned(), name.to_owned()));
        }
    }
    groups.sort_by(|a, b| a.name.cmp(&b.name));
    (groups, members)
}

fn me() -> u32 {
    // SAFETY: getuid has no conditions and cannot fail.
    unsafe { libc::getuid() }
}

fn manager(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, ACCOUNTS, ROOT, ACCOUNTS)
}

fn user(bus: &Connection, uid: u32) -> zbus::Result<Proxy<'static>> {
    let path: OwnedObjectPath = manager(bus)?.call("FindUserById", &(i64::from(uid),))?;
    Proxy::new(bus, ACCOUNTS, path, USER)
}

fn account(values: &control::Properties) -> Option<Account> {
    let text = |name: &str| {
        values
            .get(name)
            .and_then(|value| value.downcast_ref::<String>().ok())
            .unwrap_or_default()
    };
    let yes = |name: &str| {
        values
            .get(name)
            .and_then(|value| value.downcast_ref::<bool>().ok())
    };
    let number = |name: &str| {
        values
            .get(name)
            .and_then(|value: &OwnedValue| value.downcast_ref::<i32>().ok())
    };
    let uid = values.get("Uid")?.downcast_ref::<u64>().ok()?;
    (yes("SystemAccount") != Some(true)).then(|| Account {
        uid: uid as u32,
        name: text("UserName"),
        real_name: text("RealName"),
        admin: number("AccountType") == Some(1),
        home: text("HomeDirectory"),
        local: yes("LocalAccount").unwrap_or(true),
        locked: yes("Locked").unwrap_or(false),
        signed_in: false,
        automatic: yes("AutomaticLogin"),
        password_mode: number("PasswordMode").unwrap_or(REGULAR),
        icon: text("IconFile"),
        groups: Vec::new(),
    })
}

fn signed_in(bus: &Connection) -> Vec<u32> {
    const LOGIND: &str = "org.freedesktop.login1";
    let users: zbus::Result<Vec<(u32, String, OwnedObjectPath)>> = Proxy::new(
        bus,
        LOGIND,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .and_then(|logind| logind.call("ListUsers", &()));
    users
        .map(|users| users.into_iter().map(|(uid, ..)| uid).collect())
        .unwrap_or_default()
}

fn accounts(bus: &Connection) -> zbus::Result<Vec<Account>> {
    let mut paths: Vec<OwnedObjectPath> = manager(bus)?.call("ListCachedUsers", &())?;
    // The list leaves out some accounts, so ask for one's own by number.
    let own: OwnedObjectPath = manager(bus)?.call("FindUserById", &(i64::from(me()),))?;
    if !paths.contains(&own) {
        paths.push(own);
    }
    let signed_in = signed_in(bus);
    let mut accounts = Vec::new();
    for path in paths {
        let values = control::properties(bus, ACCOUNTS, path.as_str(), USER)?;
        if let Some(mut found) = account(&values) {
            found.signed_in = signed_in.contains(&found.uid);
            accounts.push(found);
        }
    }
    let own = me();
    accounts.sort_by_key(|a| (a.uid != own, a.title().to_lowercase()));
    Ok(accounts)
}

fn shown(path: &str) -> Option<Picture> {
    let image = ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let image = image.resize_to_fill(SHOWN_SIZE, SHOWN_SIZE, FilterType::Triangle);
    Some(Picture {
        path: path.into(),
        pixels: image.to_rgba8().into_raw(),
    })
}

pub fn read() -> Result<(u32, Status), String> {
    let unreadable = |_| "This system has no account service to change accounts with.".to_owned();
    let bus = control::system_bus().map_err(unreadable)?;
    let mut accounts = accounts(&bus).map_err(unreadable)?;
    let file = |path| std::fs::read_to_string(path).unwrap_or_default();
    let (groups, members) = groups(&file("/etc/group"), &file("/etc/passwd"));
    for account in &mut accounts {
        account.groups = members
            .iter()
            .filter(|(user, _)| *user == account.name)
            .map(|(_, group)| group.clone())
            .collect();
    }
    let pictures = accounts.iter().filter_map(|a| shown(&a.icon)).collect();
    let status = Status {
        accounts,
        groups,
        pictures,
    };
    Ok((me(), status))
}

/// The pictures the desktop ships, if it does.
pub fn stock_pictures() -> Vec<Picture> {
    let Ok(entries) = std::fs::read_dir(STOCK_PICTURES) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    paths
        .iter()
        .filter_map(|path| shown(path.to_str()?))
        .collect()
}

pub fn choose_picture() -> Result<Option<PathBuf>, String> {
    control::pick_file(
        "Choose a picture",
        "Pictures",
        &["*.png", "*.jpg", "*.jpeg", "*.PNG", "*.JPG", "*.JPEG"],
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    RealName(u32, String),
    Admin(u32, bool),
    Automatic(u32, bool),
    /// One of the shipped pictures.
    StockPicture(u32, String),
    /// A file of the person's own, which is cut square and made small.
    Picture(u32, PathBuf),
    Add {
        name: String,
        real_name: String,
        admin: bool,
    },
    Remove {
        uid: u32,
        files: bool,
    },
    Member {
        uid: u32,
        group: String,
        on: bool,
    },
    AddGroup(String),
    RenameGroup(String, String),
    RemoveGroup(String),
}

/// Permission refusals become the usual sentence. Passwords never pass here.
fn accounts_error(error: zbus::Error) -> String {
    control::refused(&error)
}

/// Whether the change may still be made, asked again just before it is.
fn allowed(bus: &Connection, change: &Change) -> Result<(), String> {
    let (uid, removing) = match change {
        Change::Remove { uid, .. } => (*uid, true),
        Change::Admin(uid, false) => (*uid, false),
        _ => return Ok(()),
    };
    let accounts = accounts(bus).map_err(accounts_error)?;
    let account = accounts
        .iter()
        .find(|account| account.uid == uid)
        .ok_or("That account is gone.")?;
    let why = if removing {
        keeps_account(&accounts, me(), account)
    } else {
        keeps_admin(&accounts, account)
    };
    why.map_or(Ok(()), |why| Err(why.into()))
}

/// Writes a small square copy of the picture.
fn square(from: &Path, to: &Path) -> Result<(), String> {
    let unusable = || "That picture could not be used.".to_owned();
    let image = ImageReader::open(from)
        .map_err(|_| unusable())?
        .with_guessed_format()
        .map_err(|_| unusable())?
        .decode()
        .map_err(|_| unusable())?;
    image
        .resize_to_fill(SAVED_SIZE, SAVED_SIZE, FilterType::Lanczos3)
        .save_with_format(to, image::ImageFormat::Png)
        .map_err(|_| unusable())
}

fn set_picture(bus: &Connection, uid: u32, from: &Path) -> Result<(), String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or("Your home folder was not found.")?;
    let copy = home.join(".cache/account-picture.png");
    if let Some(folder) = copy.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    square(from, &copy)?;
    let set = |path: &Path| {
        user(bus, uid)
            .and_then(|user| user.call::<_, _, ()>("SetIconFile", &(path.to_string_lossy(),)))
            .map_err(accounts_error)
    };
    let result = if uid == me() {
        // Cinnamon's menu reads this file, as its own settings write it.
        let face = home.join(".face");
        std::fs::copy(&copy, &face)
            .map_err(|_| "The picture could not be saved.".to_owned())
            .and_then(|_| set(&face))
    } else {
        set(&copy)
    };
    let _ = std::fs::remove_file(copy);
    result
}

/// Runs one of the system's account tools with administrator rights. Its own
/// words are not for people, except that permission was refused.
fn admin_tool(program: &str, arguments: &[&str], failed: &str) -> Result<(), String> {
    control::run_as_admin(program, arguments)
        .map(drop)
        .map_err(|error| {
            if error.starts_with("Nothing changed") {
                error
            } else {
                failed.into()
            }
        })
}

fn name_of(bus: &Connection, uid: u32) -> Result<String, String> {
    let name: String = user(bus, uid)
        .and_then(|user| user.get_property("UserName"))
        .map_err(accounts_error)?;
    match name_problem(&name) {
        None => Ok(name),
        Some(_) => Err("That account cannot be changed here.".into()),
    }
}

fn group_tool(change: &Change, bus: &Connection) -> Result<(), String> {
    const FAILED: &str = "The group was not changed.";
    let checked = |name: &str| group_problem(name).map_or(Ok(()), |why| Err(why.to_owned()));
    match change {
        Change::Member { uid, group, on } => {
            let user = name_of(bus, *uid)?;
            if HIDDEN_GROUPS.contains(&group.as_str()) || group.starts_with('-') {
                return Err(FAILED.into());
            }
            let flag = if *on { "-a" } else { "-d" };
            admin_tool("/usr/bin/gpasswd", &[flag, &user, "--", group], FAILED)
        }
        Change::AddGroup(name) => {
            checked(name)?;
            let failed = "The group was not added. It may exist already.";
            admin_tool("/usr/sbin/groupadd", &["--", name], failed)
        }
        Change::RenameGroup(old, new) => {
            checked(new)?;
            admin_tool("/usr/sbin/groupmod", &["-n", new, "--", old], FAILED)
        }
        Change::RemoveGroup(name) => admin_tool("/usr/sbin/groupdel", &["--", name], FAILED),
        _ => Ok(()),
    }
}

pub fn change(change: &Change) -> Result<(), String> {
    let bus = control::asking_bus().map_err(accounts_error)?;
    allowed(&bus, change)?;
    let on_user = |uid: u32, call: &dyn Fn(&Proxy) -> zbus::Result<()>| {
        user(&bus, uid)
            .and_then(|user| call(&user))
            .map_err(accounts_error)
    };
    match change {
        Change::RealName(uid, name) => {
            if name.chars().any(|c| c.is_control() || ":,".contains(c)) {
                return Err("A name cannot have colons or commas.".into());
            }
            on_user(*uid, &|u| u.call("SetRealName", &(name,)))
        }
        Change::Admin(uid, admin) => {
            on_user(*uid, &|u| u.call("SetAccountType", &(i32::from(*admin),)))
        }
        Change::Automatic(uid, on) => on_user(*uid, &|u| u.call("SetAutomaticLogin", &(on,))),
        Change::StockPicture(uid, path) => on_user(*uid, &|u| u.call("SetIconFile", &(path,))),
        Change::Picture(uid, path) => set_picture(&bus, *uid, path),
        Change::Add {
            name,
            real_name,
            admin,
        } => add(&bus, name, real_name, *admin),
        Change::Remove { uid, files } => manager(&bus)
            .and_then(|manager| manager.call::<_, _, ()>("DeleteUser", &(i64::from(*uid), *files)))
            .map_err(accounts_error),
        group => group_tool(group, &bus),
    }
}

fn add(bus: &Connection, name: &str, real_name: &str, admin: bool) -> Result<(), String> {
    if let Some(why) = name_problem(name) {
        return Err(why.into());
    }
    let path: OwnedObjectPath = manager(bus)
        .and_then(|manager| manager.call("CreateUser", &(name, real_name, i32::from(admin))))
        .map_err(accounts_error)?;
    // Without this the new account is locked and nobody can use it.
    Proxy::new(bus, ACCOUNTS, path, USER)
        .and_then(|user| user.call::<_, _, ()>("SetPasswordMode", &(SET_AT_LOGIN,)))
        .map_err(|_| {
            "The account was added, but nobody can sign in to it yet. Remove it and try again."
                .to_owned()
        })
}

/// Sets another person's password. It goes to the tool's input, never into
/// its arguments.
pub fn reset_password(uid: u32, new: &Secret) -> Result<(), String> {
    if uid == me() || !new.typable() || new.is_empty() {
        return Err("The password was not changed.".into());
    }
    let bus = control::system_bus().map_err(accounts_error)?;
    let name = name_of(&bus, uid)?;
    let mut line = String::with_capacity(name.len() + new.text().len() + 2);
    for part in [&name, ":", new.text(), "\n"] {
        line.push_str(part);
    }
    let result = control::run_with("pkexec", &["/usr/sbin/chpasswd"], Some(&line), ADMIN_LIMIT);
    secret::wipe(&mut line);
    result.map(drop).map_err(|error| {
        if error.starts_with("Nothing changed") {
            error
        } else {
            "The password was not changed.".into()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(uid: u32, admin: bool) -> Account {
        Account {
            uid,
            admin,
            local: true,
            ..Account::default()
        }
    }

    #[test]
    fn the_last_administrator_stays_one_and_stays() {
        let mut everyone = vec![person(1, true), person(2, false)];
        assert!(keeps_admin(&everyone, &everyone[0]).is_some());
        assert!(keeps_admin(&everyone, &everyone[1]).is_none());
        assert!(keeps_account(&everyone, 2, &everyone[0]).is_some());
        assert!(keeps_account(&everyone, 1, &everyone[1]).is_none());
        // Nobody removes the account they are using.
        everyone[1].admin = true;
        assert!(keeps_account(&everyone, 1, &everyone[0]).is_some());
        assert!(keeps_admin(&everyone, &everyone[0]).is_none());
        // One who has not chosen a password yet does not count.
        everyone[1].password_mode = SET_AT_LOGIN;
        assert!(keeps_admin(&everyone, &everyone[0]).is_some());
        assert!(keeps_account(&everyone, 1, &everyone[1]).is_none());
        everyone[1].password_mode = REGULAR;
        everyone[1].locked = true;
        assert!(keeps_admin(&everyone, &everyone[0]).is_some());
    }

    #[test]
    fn accounts_in_use_or_managed_elsewhere_stay() {
        let mut everyone = vec![person(1, true), person(2, false)];
        everyone[1].signed_in = true;
        assert!(keeps_account(&everyone, 1, &everyone[1]).is_some());
        everyone[1].signed_in = false;
        everyone[1].local = false;
        assert!(keeps_account(&everyone, 1, &everyone[1]).is_some());
    }

    #[test]
    fn user_names_follow_useradd() {
        for good in ["ann", "Ann.B", "a_1-x$", "_svc", "0day", "0xyz"] {
            assert_eq!(name_problem(good), None, "{good}");
        }
        for bad in [
            "",
            "-a",
            "+a",
            "~a",
            "a b",
            "a:b",
            "a,b",
            "a/b",
            "a\n",
            "12",
            "0x1F",
            ".",
            "..",
            "abcdefghijklmnopqrstuvwxyzabcdefg",
        ] {
            assert!(name_problem(bad).is_some(), "{bad}");
        }
        assert_eq!(group_problem("photo-club"), None);
        for bad in ["", "-x", "Photo", "a b", "9a"] {
            assert!(group_problem(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn personal_and_administrator_groups_are_not_listed() {
        let group = "root:x:0:\nsudo:x:27:ann\nann:x:1000:\nlp:x:7:ann,bo\nclub:x:1002:bo\n";
        let passwd = "ann:x:1000:1000::/home/ann:/bin/bash\n";
        let (list, members) = groups(group, passwd);
        assert_eq!(
            list,
            [
                Group {
                    name: "club".into(),
                    own: true
                },
                Group {
                    name: "lp".into(),
                    own: false
                }
            ]
        );
        assert_eq!(members.len(), 3);
    }

    #[test]
    fn a_picture_is_cut_square_and_made_small() {
        let folder = std::env::temp_dir();
        let from = folder.join(format!("accounts-{}-from.png", std::process::id()));
        let to = folder.join(format!("accounts-{}-to.png", std::process::id()));
        image::RgbaImage::new(600, 300).save(&from).unwrap();
        square(&from, &to).unwrap();
        assert_eq!(image::image_dimensions(&to).unwrap(), (255, 255));
        assert_eq!(
            shown(to.to_str().unwrap()).unwrap().pixels.len(),
            48 * 48 * 4
        );
        std::fs::remove_file(from).unwrap();
        std::fs::remove_file(to).unwrap();
    }
}
