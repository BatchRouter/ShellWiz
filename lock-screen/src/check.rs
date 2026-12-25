//! Asks PAM, in a process of its own.
//!
//! What PAM wants to know goes out as one line, and the answer comes back as
//! one line. Only an exit status of 0 means that the person is the right one.
use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    io::Write as _,
    process::ExitCode,
    ptr,
};

use crate::{
    asking::{Kind, REFUSED, clean},
    secret::Secret,
};

/// The rules are in `/etc/pam.d/wiz-lock`.
const SERVICE: &CStr = c"wiz-lock";
/// PAM modules ask one or two things at a time.
const MOST: usize = 32;

const SUCCESS: c_int = 0;
const NO_MEMORY: c_int = 5;
const NO_TALK: c_int = 19;
const REFRESH: c_int = 0x10;

#[repr(C)]
struct Message {
    style: c_int,
    text: *const c_char,
}

#[repr(C)]
struct Reply {
    text: *mut c_char,
    code: c_int,
}

type Talk = extern "C" fn(
    count: c_int,
    messages: *mut *const Message,
    replies: *mut *mut Reply,
    data: *mut c_void,
) -> c_int;

#[repr(C)]
struct Conversation {
    talk: Talk,
    data: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(
        service: *const c_char,
        login: *const c_char,
        conversation: *const Conversation,
        handle: *mut *mut c_void,
    ) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_setcred(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
}

pub fn run() -> ExitCode {
    // SAFETY: this only asks to be stopped together with the lock screen.
    unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL, 0, 0, 0) };
    let person = crate::person::person();
    let Some(login) = person.and_then(|person| CString::new(person.login).ok()) else {
        eprintln!("The person at this computer is not known.");
        return ExitCode::FAILURE;
    };
    match ask(&login) {
        SUCCESS => ExitCode::SUCCESS,
        _ => ExitCode::from(REFUSED),
    }
}

/// An expired account can still be opened again. It was already in use when
/// the screen was locked, and its open files must not be lost.
fn ask(login: &CStr) -> c_int {
    let conversation = Conversation {
        talk,
        data: ptr::null_mut(),
    };
    let mut handle = ptr::null_mut();
    // SAFETY: all texts and the conversation live until `pam_end`, and the
    // handle is only used when PAM gave one.
    unsafe {
        let started = pam_start(
            SERVICE.as_ptr(),
            login.as_ptr(),
            &conversation,
            &mut handle,
        );
        if started != SUCCESS || handle.is_null() {
            return NO_TALK;
        }
        let status = pam_authenticate(handle, 0);
        if status == SUCCESS {
            // Renews tickets of network drives. It does not decide anything.
            pam_setcred(handle, REFRESH);
        }
        pam_end(handle, status);
        status
    }
}

/// Called by PAM whenever it wants to say or to know something.
extern "C" fn talk(
    count: c_int,
    messages: *mut *const Message,
    replies: *mut *mut Reply,
    _: *mut c_void,
) -> c_int {
    let count = usize::try_from(count).unwrap_or(0);
    if count == 0 || count > MOST || messages.is_null() || replies.is_null() {
        return NO_TALK;
    }
    // SAFETY: PAM hands over `count` messages. It expects memory from `calloc`
    // for as many replies, and frees them and their texts itself.
    unsafe {
        let all = libc::calloc(count, size_of::<Reply>()).cast::<Reply>();
        if all.is_null() {
            return NO_MEMORY;
        }
        for index in 0..count {
            let answer = (*messages.add(index)).as_ref().and_then(answer);
            let Some(text) = answer else {
                for done in 0..index {
                    let text = (*all.add(done)).text;
                    if !text.is_null() {
                        libc::explicit_bzero(text.cast(), libc::strlen(text));
                        libc::free(text.cast());
                    }
                }
                libc::free(all.cast());
                return NO_TALK;
            };
            (*all.add(index)).text = text;
        }
        *replies = all;
    }
    SUCCESS
}

/// The answer to one message, which is null when none is needed.
fn answer(message: &Message) -> Option<*mut c_char> {
    let kind = Kind::from_pam(message.style)?;
    let text = if message.text.is_null() {
        String::new()
    } else {
        // SAFETY: a text of PAM ends with a zero.
        clean(&unsafe { CStr::from_ptr(message.text) }.to_string_lossy())
    };
    let mut out = std::io::stdout().lock();
    writeln!(out, "{} {text}", kind.word()).ok()?;
    out.flush().ok()?;
    if !kind.asks() {
        return Some(ptr::null_mut());
    }
    let secret = line()?;
    // SAFETY: there is one byte more than the text needs, and it stays zero.
    unsafe {
        let copy = libc::calloc(secret.bytes().len() + 1, 1).cast::<u8>();
        if copy.is_null() {
            return None;
        }
        ptr::copy_nonoverlapping(secret.bytes().as_ptr(), copy, secret.bytes().len());
        Some(copy.cast())
    }
}

/// One line from the lock screen, without copies in other places.
fn line() -> Option<Secret> {
    let mut secret = Secret::new();
    loop {
        let mut byte = 0_u8;
        // SAFETY: there is room for the one byte that is asked for.
        let got = unsafe { libc::read(0, (&raw mut byte).cast(), 1) };
        match (got, byte) {
            (1, b'\n') => return Some(secret),
            (1, 0) => return None,
            (1, _) if secret.push_byte(byte) => {}
            (-1, _)
                if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted => {}
            _ => return None,
        }
    }
}
