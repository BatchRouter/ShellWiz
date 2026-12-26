//! The accounts of this computer, only read. Every change is made in the pages
//! of Windows.
use crate::registry::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    NetworkManagement::NetManagement::*,
    Security::{
        Authentication::Identity::{GetUserNameExW, NameDisplay, NameSamCompatible},
        CreateWellKnownSid, LookupAccountSidW, WinBuiltinAdministratorsSid,
    },
};

#[path = "accounts/picture.rs"]
mod picture;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub full_name: String,
    pub admin: bool,
    /// `None` when Windows does not tell, as for an account of an organization.
    pub online: Option<Online>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Online {
    Local,
    /// With the address it signs in with.
    Microsoft(String),
}

impl Account {
    pub fn title(&self) -> &str {
        if self.full_name.is_empty() {
            &self.name
        } else {
            &self.full_name
        }
    }

    pub fn kind(&self) -> Option<String> {
        Some(match self.online.as_ref()? {
            Online::Local => "A local account".into(),
            Online::Microsoft(address) if address.is_empty() => "A Microsoft account".into(),
            Online::Microsoft(address) => format!("A Microsoft account, {address}"),
        })
    }
}

/// Pixels of four bytes, and how many across and down.
pub type Picture = (Vec<u8>, [usize; 2]);

#[derive(Clone)]
pub struct Status {
    pub me: Account,
    pub picture: Option<Picture>,
    pub others: Vec<Account>,
}

/// The pages of Windows where accounts are changed.
#[derive(Clone, Copy)]
pub enum Elsewhere {
    Own,
    SignIn,
    Others,
}

pub fn open(page: Elsewhere) -> Result<(), String> {
    let name = match page {
        Elsewhere::Own => "yourinfo",
        Elsewhere::SignIn => "signinoptions",
        Elsewhere::Others => "otherusers",
    };
    crate::machine::open_page(name)
        .then_some(())
        .ok_or_else(|| "Windows could not open its page for accounts.".into())
}

/// Memory that the network functions hand out.
struct Buffer(*mut u8);

impl Drop for Buffer {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: handed out by such a function, and freed once.
            unsafe { NetApiBufferFree(self.0.cast()) };
        }
    }
}

/// The text up to its zero.
///
/// # Safety
/// `text` is null or ends with zero.
unsafe fn read_text(text: *const u16) -> String {
    if text.is_null() {
        return String::new();
    }
    let mut length = 0;
    // SAFETY: the caller's promise.
    while unsafe { *text.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: that many were just read.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) })
}

/// What one level of `NetUserGetInfo` says about an account of this computer.
fn info<T>(name: &str, level: u32, read: impl FnOnce(&T) -> String) -> Option<String> {
    let mut buffer = Buffer(null_mut());
    // SAFETY: the name ends with zero, and the buffer is freed by `Buffer`.
    let answer = unsafe { NetUserGetInfo(null(), wide(name).as_ptr(), level, &mut buffer.0) };
    // SAFETY: on success the buffer holds the structure of the level asked for.
    (answer == 0).then(|| read(unsafe { &*buffer.0.cast::<T>() }))
}

fn full_name(name: &str) -> Option<String> {
    info(name, 10, |found: &USER_INFO_10| {
        // SAFETY: a text of the structure.
        unsafe { read_text(found.usri10_full_name) }
    })
}

fn online(name: &str) -> Option<Online> {
    let mut connected = false;
    let address = info(name, 24, |found: &USER_INFO_24| {
        connected = found.usri24_internet_identity != 0;
        // SAFETY: a text of the structure.
        unsafe { read_text(found.usri24_internet_principal_name) }
    })?;
    Some(if connected {
        Online::Microsoft(address)
    } else {
        Online::Local
    })
}

/// The name of the group of administrators, which depends on the language.
fn administrators() -> Option<String> {
    let mut sid = [0_u64; 9];
    let mut size = size_of_val(&sid) as u32;
    let kind = WinBuiltinAdministratorsSid;
    // SAFETY: the room is as long as said.
    if unsafe { CreateWellKnownSid(kind, null_mut(), sid.as_mut_ptr().cast(), &mut size) } == 0 {
        return None;
    }
    let (mut name, mut domain) = ([0_u16; 256], [0_u16; 256]);
    let (mut name_length, mut domain_length, mut use_) = (256, 256, 0);
    // SAFETY: the rooms are as long as said, and the SID was just made.
    let found = unsafe {
        LookupAccountSidW(
            null(),
            sid.as_mut_ptr().cast(),
            name.as_mut_ptr(),
            &mut name_length,
            domain.as_mut_ptr(),
            &mut domain_length,
            &mut use_,
        )
    };
    let name = name.get(..name_length as usize)?;
    (found != 0).then(|| String::from_utf16_lossy(name))
}

/// Whether the account is in that group, also through another group. Asking the
/// running program would say no for an administrator who has not asked for it.
fn is_member(name: &str, group: Option<&str>) -> bool {
    let Some(group) = group else { return false };
    let mut buffer = Buffer(null_mut());
    let (mut read, mut total) = (0, 0);
    // SAFETY: the name ends with zero, and the buffer is freed by `Buffer`.
    let answer = unsafe {
        NetUserGetLocalGroups(
            null(),
            wide(name).as_ptr(),
            0,
            LG_INCLUDE_INDIRECT,
            &mut buffer.0,
            MAX_PREFERRED_LENGTH,
            &mut read,
            &mut total,
        )
    };
    if answer != 0 || buffer.0.is_null() {
        return false;
    }
    // SAFETY: that many structures of level 0 were written.
    let groups = unsafe {
        std::slice::from_raw_parts(buffer.0.cast::<LOCALGROUP_USERS_INFO_0>(), read as usize)
    };
    groups.iter().any(|one| {
        // SAFETY: a text of the structure.
        unsafe { read_text(one.lgrui0_name) }.eq_ignore_ascii_case(group)
    })
}

/// The accounts of this computer that can be used.
fn names() -> Result<Vec<String>, String> {
    let mut buffer = Buffer(null_mut());
    let (mut read, mut total) = (0, 0);
    // SAFETY: the buffer is freed by `Buffer`. Without a resume handle and with
    // no limit on the length, everything comes at once.
    let answer = unsafe {
        NetUserEnum(
            null(),
            1,
            FILTER_NORMAL_ACCOUNT,
            &mut buffer.0,
            MAX_PREFERRED_LENGTH,
            &mut read,
            &mut total,
            null_mut(),
        )
    };
    if answer != 0 || buffer.0.is_null() {
        return Err("Windows did not list the accounts.".into());
    }
    // SAFETY: that many structures of level 1 were written.
    let users =
        unsafe { std::slice::from_raw_parts(buffer.0.cast::<USER_INFO_1>(), read as usize) };
    Ok(users
        .iter()
        .filter(|user| user.usri1_flags & UF_ACCOUNTDISABLE == 0)
        // SAFETY: a text of the structure.
        .map(|user| unsafe { read_text(user.usri1_name) })
        .collect())
}

fn user_name(format: i32) -> Option<String> {
    let mut text = [0_u16; 512];
    let mut length = text.len() as u32;
    // SAFETY: the room is as long as said.
    let found = unsafe { GetUserNameExW(format, text.as_mut_ptr(), &mut length) };
    let text = text.get(..length as usize)?;
    found.then(|| String::from_utf16_lossy(text))
}

/// `COMPUTER\name` without what comes before the name.
fn short(full: &str) -> &str {
    full.rsplit('\\').next().unwrap_or(full)
}

fn account(name: String, admin: Option<&str>) -> Account {
    Account {
        full_name: full_name(&name).unwrap_or_default(),
        admin: is_member(&name, admin),
        online: online(&name),
        name,
    }
}

pub fn read() -> Result<Status, String> {
    let unknown = || "Windows did not say who is signed in.".to_owned();
    // With the domain, which an account of an organization needs.
    let signed_in = user_name(NameSamCompatible).ok_or_else(unknown)?;
    let name = short(&signed_in).to_owned();
    let admins = administrators();
    let mut me = account(name.clone(), admins.as_deref());
    if me.online.is_none() {
        // Not an account of this computer, or one Windows keeps to itself.
        me.admin = is_member(&signed_in, admins.as_deref());
    }
    if me.full_name.is_empty() {
        me.full_name = user_name(NameDisplay).unwrap_or_default();
    }
    let others = names()
        .unwrap_or_default()
        .into_iter()
        .filter(|other| !other.eq_ignore_ascii_case(&name))
        .map(|other| account(other, admins.as_deref()))
        .collect();
    Ok(Status {
        me,
        picture: picture::read(),
        others,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_is_signed_in_here_is_read() {
        let status = read().unwrap();
        assert!(!status.me.name.is_empty());
        // The machines that run the tests work as an administrator.
        assert!(status.me.admin);
        assert!(status.others.iter().all(|one| one.name != status.me.name));
    }

    #[test]
    fn an_account_is_named_and_its_kind_said() {
        assert_eq!(short(r"DESKTOP\ada"), "ada");
        assert_eq!(short("ada"), "ada");
        let mut account = Account {
            name: "ada".into(),
            full_name: String::new(),
            admin: false,
            online: None,
        };
        assert_eq!((account.title(), account.kind()), ("ada", None));
        account.full_name = "Ada L".into();
        account.online = Some(Online::Microsoft("ada@example.com".into()));
        assert_eq!(account.title(), "Ada L");
        assert_eq!(
            account.kind().as_deref(),
            Some("A Microsoft account, ada@example.com")
        );
    }
}
