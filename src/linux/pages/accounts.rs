//! Accounts through AccountsService, groups through the system's own tools,
//! and the person's own password through `passwd`.
use crate::control;
use image::{ImageReader, imageops::FilterType};
use std::fs::OpenOptions;
use std::io::BufReader;
use std::os::unix::fs::OpenOptionsExt;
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
const LARGEST_PICTURE: u64 = 10_000_000;
/// Time for the person to type an administrator password.
const ADMIN_LIMIT: Duration = Duration::from_secs(600);
/// Membership of these is what makes an administrator, or skips the password,
/// so the account type decides them and the group list does not.
const HIDDEN_GROUPS: [&str; 5] = ["root", "sudo", "admin", "wheel", "nopasswdlogin"];
// `PasswordMode` of AccountsService.
pub const REGULAR: i32 = 0;
pub const SET_AT_LOGIN: i32 = 1;

#[path = "accounts/secret.rs"]
pub mod secret;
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

/// The path can be in another person's folder, where a file may never end or
/// never answer.
fn shown(path: &str) -> Option<Picture> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let about = file.metadata().ok()?;
    if !about.is_file() || about.len() > LARGEST_PICTURE {
        return None;
    }
    let image = ImageReader::new(BufReader::new(file))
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
    let input = Some(line.as_bytes());
    let result = control::run_with("pkexec", &["/usr/sbin/chpasswd"], input, ADMIN_LIMIT);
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
#[path = "accounts/tests.rs"]
mod tests;
