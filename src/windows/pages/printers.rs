//! Printers, through the print spooler of Windows.
use crate::{
    elevate,
    reg::{Key, wide},
};
use std::{io, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_ACCESS_DENIED, ERROR_INSUFFICIENT_BUFFER, GetLastError, SYSTEMTIME},
    Graphics::{Gdi::*, Printing::*},
    Storage::Xps::{DOCINFOW, EndDoc, EndPage, StartDocW, StartPage},
    System::{Registry::HKEY_CURRENT_USER, Time::SystemTimeToTzSpecificLocalTime},
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

/// Windows finds and adds printers in its own window.
pub const SEARCHES: bool = false;
/// Paper and sides are set in the window of each driver.
pub const HAS_OPTIONS: bool = false;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Ready,
    Printing,
    Paused(String),
    /// What is wrong while it is not paused.
    Trouble(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Printer {
    pub name: String,
    pub status: Status,
    pub rejecting: bool,
    pub default: bool,
    pub automatic: bool,
    /// Pausing or removing it asks for an administrator.
    pub needs_permission: bool,
    pub uri: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// The number and the printer's name, as `12:Name`.
    pub id: String,
    pub printer: String,
    pub number: u32,
    pub size: String,
    pub since: String,
    pub paused: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub printers: Vec<Printer>,
    pub jobs: Vec<Waiting>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub uri: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub key: &'static str,
    pub title: &'static str,
    pub values: Vec<String>,
    pub current: String,
}

fn last_error() -> String {
    // SAFETY: only reads the number of the last failure.
    let error = unsafe { GetLastError() };
    if error == ERROR_ACCESS_DENIED {
        "Nothing changed, because your account may not manage printers.".into()
    } else {
        format!(
            "The printing service could not do that: {}",
            io::Error::from_raw_os_error(error as i32)
        )
    }
}

fn done(answer: i32) -> Result<(), String> {
    (answer != 0).then_some(()).ok_or_else(last_error)
}

/// An open printer.
struct Handle(PRINTER_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: opened by `open` and closed once.
        unsafe { ClosePrinter(self.0) };
    }
}

fn open(name: &str, access: u32) -> Option<Handle> {
    let mut handle = PRINTER_HANDLE::default();
    let wanted = PRINTER_DEFAULTSW {
        DesiredAccess: access,
        ..Default::default()
    };
    // SAFETY: the name ends with zero.
    let answer = unsafe { OpenPrinterW(wide(name).as_ptr(), &mut handle, &wanted) };
    (answer != 0).then_some(Handle(handle))
}

/// The answer of a call that is made once to learn the size and once more for
/// the records, which start the room and point further into it.
fn records<T: Copy>(
    ask: impl Fn(*mut u8, u32, &mut u32, &mut u32) -> i32,
) -> Result<(Vec<u64>, usize), String> {
    let (mut needed, mut count) = (0, 0);
    if ask(null_mut(), 0, &mut needed, &mut count) != 0 {
        return Ok((Vec::new(), 0));
    }
    // SAFETY: only reads the number of the last failure.
    if unsafe { GetLastError() } != ERROR_INSUFFICIENT_BUFFER {
        return Err(last_error());
    }
    // Words of eight bytes, so that the records are where they may be.
    let mut room = vec![0_u64; (needed as usize).div_ceil(8)];
    done(ask(
        room.as_mut_ptr().cast(),
        needed,
        &mut needed,
        &mut count,
    ))?;
    let fits = room.len() * 8 / size_of::<T>();
    Ok((room, (count as usize).min(fits)))
}

fn slice<T>(room: &[u64], count: usize) -> &[T] {
    if count == 0 {
        return &[];
    }
    // SAFETY: the call wrote `count` records to the start of the room.
    unsafe { std::slice::from_raw_parts(room.as_ptr().cast(), count) }
}

/// A text that a record points to.
fn text(at: *const u16) -> String {
    if at.is_null() {
        return String::new();
    }
    // SAFETY: the spooler ends its texts with zero.
    let length = (0..).take_while(|&i| unsafe { *at.add(i) } != 0).count();
    // SAFETY: that many are there.
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(at, length) })
}

fn default_name() -> Option<String> {
    let mut name = [0_u16; 512];
    let mut length = name.len() as u32;
    // SAFETY: the room is as long as said.
    let answer = unsafe { GetDefaultPrinterW(name.as_mut_ptr(), &mut length) };
    (answer != 0).then(|| text(name.as_ptr()))
}

fn status(bits: u32) -> Status {
    if bits & PRINTER_STATUS_PAUSED != 0 {
        return Status::Paused(String::new());
    }
    let wrong = [
        (PRINTER_STATUS_OFFLINE, "Offline"),
        (PRINTER_STATUS_PAPER_JAM, "Paper is stuck"),
        (PRINTER_STATUS_PAPER_OUT, "Out of paper"),
        (PRINTER_STATUS_NO_TONER, "Out of ink"),
        (PRINTER_STATUS_DOOR_OPEN, "A cover is open"),
        (PRINTER_STATUS_ERROR, "Something is wrong"),
    ];
    if let Some((_, what)) = wrong.iter().find(|(bit, _)| bits & bit != 0) {
        Status::Trouble((*what).into())
    } else if bits & (PRINTER_STATUS_PRINTING | PRINTER_STATUS_BUSY) != 0 {
        Status::Printing
    } else {
        Status::Ready
    }
}

/// A connection to a printer of another computer belongs to the person.
fn connection_only(attributes: u32) -> bool {
    attributes & PRINTER_ATTRIBUTE_NETWORK != 0 && attributes & PRINTER_ATTRIBUTE_LOCAL == 0
}

fn size(bytes: u64) -> String {
    if bytes < 1_000_000 {
        format!("{} kB", bytes.div_ceil(1000))
    } else {
        format!("{:.1} MB", bytes as f64 / 1e6)
    }
}

/// When a document was sent, from the time of the spooler to the person's.
fn since(utc: &SYSTEMTIME) -> String {
    let mut local = SYSTEMTIME::default();
    // SAFETY: no zone asks for the one of this computer.
    if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), utc, &mut local) } == 0 {
        return String::new();
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        local.wYear, local.wMonth, local.wDay, local.wHour, local.wMinute
    )
}

fn jobs(name: &str) -> Vec<Waiting> {
    let Some(printer) = open(name, PRINTER_ACCESS_USE) else {
        return Vec::new();
    };
    let found = records::<JOB_INFO_2W>(|room, size, needed, count| {
        // SAFETY: the room is as long as said.
        unsafe { EnumJobsW(printer.0, 0, 100, 2, room, size, needed, count) }
    });
    let Ok((room, count)) = found else {
        return Vec::new();
    };
    slice::<JOB_INFO_2W>(&room, count)
        .iter()
        .map(|job| Waiting {
            id: format!("{}:{name}", job.JobId),
            printer: name.to_owned(),
            number: job.JobId,
            size: size(u64::from(job.Size)),
            since: since(&job.Submitted),
            paused: Some(job.Status & JOB_STATUS_PAUSED != 0),
        })
        .collect()
}

pub fn read() -> Result<State, String> {
    let all = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (room, count) = records::<PRINTER_INFO_2W>(|room, size, needed, count| {
        // SAFETY: the room is as long as said.
        unsafe { EnumPrintersW(all, std::ptr::null(), 2, room, size, needed, count) }
    })
    .map_err(|_| "The printing service is not running.".to_owned())?;
    let default = default_name();
    let mut printers = Vec::new();
    let mut waiting = Vec::new();
    for found in slice::<PRINTER_INFO_2W>(&room, count) {
        let name = text(found.pPrinterName);
        let needs_permission =
            !connection_only(found.Attributes) && open(&name, PRINTER_ALL_ACCESS).is_none();
        waiting.extend(jobs(&name));
        printers.push(Printer {
            default: default.as_deref() == Some(name.as_str()),
            status: status(found.Status),
            rejecting: false,
            automatic: false,
            needs_permission,
            uri: text(found.pPortName),
            name,
        });
    }
    printers.sort_by_key(|printer| printer.name.to_lowercase());
    Ok(State {
        printers,
        jobs: waiting,
    })
}

pub fn set_default(name: &str) -> Result<(), String> {
    // SAFETY: the name ends with zero.
    done(unsafe { SetDefaultPrinterW(wide(name).as_ptr()) })
}

/// Windows can make the last used printer the default one. Where it keeps that
/// switch is not documented.
pub fn default_note() -> Option<&'static str> {
    let key = Key::open(
        HKEY_CURRENT_USER,
        r"Software\Microsoft\Windows NT\CurrentVersion\Windows",
        0,
    )?;
    (key.number("LegacyDefaultPrinterMode") == Some(0))
        .then_some("Windows is set to make the last used printer the default, so this can change.")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Pause,
    Resume,
    Remove,
}

impl Change {
    const ALL: [(Self, &'static str); 3] = [
        (Self::Pause, "pause"),
        (Self::Resume, "resume"),
        (Self::Remove, "remove"),
    ];
}

fn apply(name: &str, change: Change) -> Result<(), String> {
    let printer = open(name, PRINTER_ALL_ACCESS).ok_or_else(last_error)?;
    // SAFETY: the printer is open, and these commands take no record.
    done(unsafe {
        match change {
            Change::Pause => SetPrinterW(printer.0, 0, std::ptr::null(), PRINTER_CONTROL_PAUSE),
            Change::Resume => SetPrinterW(printer.0, 0, std::ptr::null(), PRINTER_CONTROL_RESUME),
            Change::Remove => DeletePrinter(printer.0),
        }
    })
}

/// Does it, and asks for an administrator when the account may not.
fn change(name: &str, change: Change) -> Result<(), String> {
    if open(name, PRINTER_ALL_ACCESS).is_some() {
        return apply(name, change);
    }
    let word = Change::ALL.iter().find(|one| one.0 == change);
    let word = word.map(|one| one.1).unwrap_or_default();
    elevate::run(&["printer", word, name])
}

/// What the program with administrator rights does.
pub fn change_elevated(arguments: &[String]) -> Result<(), String> {
    let wrong = || "This change is not known.".to_owned();
    let [word, name] = arguments else {
        return Err(wrong());
    };
    let found = Change::ALL.iter().find(|one| one.1 == word);
    apply(name, found.ok_or_else(wrong)?.0)
}

pub fn pause(name: &str) -> Result<(), String> {
    change(name, Change::Pause)
}

pub fn resume(name: &str) -> Result<(), String> {
    change(name, Change::Resume)
}

pub fn remove(name: &str) -> Result<(), String> {
    // SAFETY: the name ends with zero.
    if unsafe { DeletePrinterConnectionW(wide(name).as_ptr()) } != 0 {
        return Ok(());
    }
    change(name, Change::Remove)
}

fn control_job(id: &str, command: u32) -> Result<(), String> {
    let gone = || "This document is no longer waiting.".to_owned();
    let (number, name) = id.split_once(':').ok_or_else(gone)?;
    let number = number.parse().map_err(|_| gone())?;
    let printer = open(name, PRINTER_ACCESS_USE).ok_or_else(last_error)?;
    // SAFETY: the printer is open, and these commands take no record.
    done(unsafe { SetJobW(printer.0, number, 0, std::ptr::null(), command) })
}

pub fn cancel(id: &str) -> Result<(), String> {
    control_job(id, JOB_CONTROL_DELETE)
}

pub fn hold(id: &str, pause: bool) -> Result<(), String> {
    let command = if pause {
        JOB_CONTROL_PAUSE
    } else {
        JOB_CONTROL_RESUME
    };
    control_job(id, command)
}

/// The page is drawn here, so there is no file for it.
pub fn test_page() -> Option<&'static str> {
    Some("")
}

/// A page with the name of the printer, drawn through its driver.
pub fn print_test_page(name: &str, _: &str) -> Result<(), String> {
    let printer = wide(name);
    // SAFETY: the names end with zero.
    let paper = unsafe {
        CreateDCW(
            windows_sys::core::w!("WINSPOOL"),
            printer.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if paper.is_null() {
        return Err(last_error());
    }
    let title = wide("Test page");
    let document = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: title.as_ptr(),
        lpszOutput: std::ptr::null(),
        lpszDatatype: std::ptr::null(),
        fwType: 0,
    };
    // SAFETY: the paper is ours until `DeleteDC`, and the texts are as long as said.
    let result = unsafe {
        // Half an inch, in the dots of this printer.
        let edge = GetDeviceCaps(paper, LOGPIXELSY as i32) / 2;
        let font = CreateFontW(
            edge / 2,
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            0,
            0,
            0,
            0,
            windows_sys::core::w!("Segoe UI"),
        );
        let before = SelectObject(paper, font);
        let mut sent = StartDocW(paper, &document) > 0 && StartPage(paper) > 0;
        for (row, line) in ["Test page", name].iter().enumerate() {
            let line: Vec<u16> = line.encode_utf16().collect();
            let top = edge + row as i32 * edge;
            sent = sent && TextOutW(paper, edge, top, line.as_ptr(), line.len() as i32) != 0;
        }
        sent = sent && EndPage(paper) > 0 && EndDoc(paper) > 0;
        let result = sent.then_some(()).ok_or_else(last_error);
        SelectObject(paper, before);
        DeleteObject(font);
        DeleteDC(paper);
        result
    };
    result
}

pub fn open_add_page() -> Result<(), String> {
    // SAFETY: the texts end with zero.
    let answer = unsafe {
        ShellExecuteW(
            null_mut(),
            windows_sys::core::w!("open"),
            windows_sys::core::w!("ms-settings:printers"),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Above 32 means that it started.
    (answer as isize > 32)
        .then_some(())
        .ok_or_else(|| "Windows could not open its page for printers.".into())
}

// The rest belongs to searching and to options, which this system does itself.

pub fn search() -> Result<Vec<Found>, String> {
    Ok(Vec::new())
}

pub fn add(_: &str, _: &Found) -> Result<(), String> {
    open_add_page()
}

pub fn suggest_name(title: &str) -> String {
    title.to_owned()
}

pub fn name_problem(_: &str, _: &[Printer]) -> Option<&'static str> {
    None
}

pub fn options(_: &str) -> Result<Vec<Choice>, String> {
    Ok(Vec::new())
}

pub fn set_option(_: &str, _: &str, _: &str) -> Result<(), String> {
    Err("This is set in the window of the printer's driver.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_printer_status_is_said_in_words() {
        assert_eq!(status(0), Status::Ready);
        assert_eq!(status(PRINTER_STATUS_PRINTING), Status::Printing);
        let paused = PRINTER_STATUS_PAUSED | PRINTER_STATUS_PAPER_OUT;
        assert_eq!(status(paused), Status::Paused(String::new()));
        assert_eq!(
            status(PRINTER_STATUS_PAPER_OUT),
            Status::Trouble("Out of paper".into())
        );
        assert!(connection_only(PRINTER_ATTRIBUTE_NETWORK));
        assert!(!connection_only(PRINTER_ATTRIBUTE_LOCAL));
        assert_eq!(size(2048), "3 kB");
    }

    #[test]
    fn the_printers_of_this_computer_are_read() {
        let state = read().unwrap();
        assert!(
            state
                .printers
                .iter()
                .all(|printer| !printer.name.is_empty())
        );
        assert!(state.printers.iter().filter(|p| p.default).count() <= 1);
    }

    #[test]
    fn the_elevated_program_takes_only_known_changes() {
        let ask = |parts: &[&str]| {
            let parts: Vec<_> = parts.iter().map(|p| (*p).to_owned()).collect();
            change_elevated(&parts)
        };
        assert!(ask(&["add", "x"]).is_err());
        assert!(ask(&["pause"]).is_err());
    }
}
