//! Scanners, through `scanimage`.
#[path = "scanners/read.rs"]
pub mod read;

use crate::control;
use read::{Device, Options};
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const PROGRAM: &str = "scanimage";
/// Looking around the network takes long.
const SEARCH: Duration = Duration::from_secs(90);
const ASK: Duration = Duration::from_secs(60);
/// Without a word for this long, the scanner is given up.
const SILENT: Duration = Duration::from_secs(180);
/// How long it may take to stop after being asked to.
const STOPPING: Duration = Duration::from_secs(20);
const MOST_SAID: usize = 4000;

pub fn installed() -> bool {
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|folder| folder.join(PROGRAM).is_file())
    })
}

pub fn find() -> Result<Vec<Device>, String> {
    if !installed() {
        return Err("The program for scanning is not installed.".into());
    }
    control::run(PROGRAM, &[read::LIST_FORMAT], SEARCH)
        .map(|text| read::devices(&text))
        .map_err(|_| "Looking for scanners did not work.".into())
}

/// What the device can do. Some things depend on where the paper is.
pub fn options(device: &str, source: Option<&str>) -> Result<Options, String> {
    let mut arguments = vec!["--help", "-d", device];
    if let Some(source) = source {
        arguments.extend(["--source", source]);
    }
    let text =
        control::run(PROGRAM, &arguments, ASK).map_err(|error| read::error(&error).to_owned())?;
    // It also succeeds for a device it cannot open, and only says so.
    if text.contains("open of device") {
        return Err(read::error(&text).into());
    }
    Ok(read::options(&text))
}

/// What to scan.
#[derive(Clone, Debug, Default)]
pub struct Order {
    pub device: String,
    pub source: Option<String>,
    pub mode: Option<String>,
    pub resolution: Option<u32>,
    /// Left, top, width and height in millimetres.
    pub area: Option<[f32; 4]>,
    /// Every sheet of the paper feeder, one after another.
    pub all_sheets: bool,
}

impl Order {
    fn arguments(&self) -> Vec<String> {
        let mut all = vec!["-d".to_owned(), self.device.clone()];
        let mut add = |name: &str, value: String| all.extend([name.to_owned(), value]);
        // First, because what else can be chosen depends on it.
        if let Some(source) = &self.source {
            add("--source", source.clone());
        }
        if let Some(mode) = &self.mode {
            add("--mode", mode.clone());
        }
        if let Some(resolution) = self.resolution {
            add("--resolution", resolution.to_string());
        }
        if let Some(area) = self.area {
            for (name, value) in ["-l", "-t", "-x", "-y"].into_iter().zip(area) {
                add(name, format!("{value:.1}"));
            }
        }
        all.extend(["--format=png".to_owned(), "--progress".to_owned()]);
        all
    }
}

/// What the page and the running scan tell each other.
#[derive(Default)]
pub struct Watch {
    pub cancel: AtomicBool,
    /// Of the current sheet, in thousandths.
    done: AtomicU32,
    sheets: AtomicUsize,
}

impl Watch {
    pub fn share(&self) -> f32 {
        self.done.load(Ordering::Relaxed) as f32 / 1000.
    }

    /// The sheet that is being scanned, from 1.
    pub fn sheet(&self) -> usize {
        self.sheets.load(Ordering::Relaxed).max(1)
    }

    fn told(&self, line: &str, said: &mut String) {
        if let Some(share) = read::progress(line) {
            self.done.store((share * 1000.) as u32, Ordering::Relaxed);
        } else if let Some(sheet) = line.strip_prefix("Scanning page ") {
            if let Ok(sheet) = sheet.trim().parse() {
                self.sheets.store(sheet, Ordering::Relaxed);
                self.done.store(0, Ordering::Relaxed);
            }
        } else if said.len() < MOST_SAID {
            said.push_str(line);
            said.push('\n');
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Cancelled,
    Failed(String),
}

/// A folder of our own for the sheets until they are written where they belong.
/// It goes away with this.
pub struct Sheets {
    folder: PathBuf,
    pub files: Vec<PathBuf>,
}

impl Drop for Sheets {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn draft_folder() -> std::io::Result<PathBuf> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))
        .ok_or(std::io::ErrorKind::NotFound)?;
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = cache.join(format!("ShellWiz/scan-{}-{number}", std::process::id()));
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    Ok(folder)
}

pub fn scan(order: &Order, watch: &Arc<Watch>) -> Result<Sheets, Stop> {
    let failed = |_| Stop::Failed("The scan could not be saved.".into());
    let folder = draft_folder().map_err(failed)?;
    let mut sheets = Sheets {
        folder,
        files: Vec::new(),
    };
    let mut command = Command::new(PROGRAM);
    command.args(order.arguments()).env("LC_ALL", "C.UTF-8");
    if order.all_sheets {
        let pattern = sheets.folder.join("sheet-%04d.png");
        command.arg(format!("--batch={}", pattern.display()));
        command.stdout(Stdio::null());
    } else {
        let file = sheets.folder.join("sheet-0001.png");
        command.stdout(std::fs::File::create(file).map_err(failed)?);
    }
    let said = run(command, watch)?;
    let mut files: Vec<_> = std::fs::read_dir(&sheets.folder)
        .map_err(failed)?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|end| end == "png"))
        .collect();
    files.sort();
    let complete = match &said {
        Ok(()) => true,
        // The feeder running empty is how a good run of sheets ends.
        Err(text) => order.all_sheets && !files.is_empty() && read::empty_feeder(text),
    };
    match said {
        Err(text) if !complete => Err(Stop::Failed(read::error(&text).into())),
        _ if files.is_empty() => Err(Stop::Failed("The scanner sent nothing.".into())),
        _ => {
            sheets.files = files;
            Ok(sheets)
        }
    }
}

fn signal(child: &Child, signal: libc::c_int) {
    if let Ok(id) = libc::pid_t::try_from(child.id()) {
        // SAFETY: the child was not waited for yet, so the number is still its.
        unsafe { libc::kill(id, signal) };
    }
}

/// Runs a scan. The inner result is what the program said when it failed.
fn run(mut command: Command, watch: &Arc<Watch>) -> Result<Result<(), String>, Stop> {
    command.stdin(Stdio::null()).stderr(Stdio::piped());
    // SAFETY: prctl only sets a flag of the new process. It then ends with us.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGINT);
            Ok(())
        });
    }
    let mut child = command
        .spawn()
        .map_err(|_| Stop::Failed("The program for scanning could not start.".into()))?;
    let (send, lines) = std::sync::mpsc::channel();
    if let Some(mut errors) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut bytes = [0; 512];
            let mut line = Vec::new();
            while let Ok(count @ 1..) = errors.read(&mut bytes) {
                for &byte in &bytes[..count] {
                    // Progress is written over itself on one line.
                    if byte == b'\r' || byte == b'\n' {
                        let _ = send.send(String::from_utf8_lossy(&line).into_owned());
                        line.clear();
                    } else if line.len() < MOST_SAID {
                        line.push(byte);
                    }
                }
            }
            let _ = send.send(String::from_utf8_lossy(&line).into_owned());
        });
    }
    let mut said = String::new();
    let mut heard = Instant::now();
    let mut asked = None;
    let status = loop {
        while let Ok(line) = lines.try_recv() {
            heard = Instant::now();
            watch.told(&line, &mut said);
        }
        if let Ok(Some(status)) = child.try_wait() {
            break Some(status);
        }
        let cancel = watch.cancel.load(Ordering::Relaxed);
        match asked {
            None if cancel || heard.elapsed() > SILENT => {
                // The first interrupt lets it stop the scanner cleanly.
                signal(&child, libc::SIGINT);
                asked = Some(Instant::now());
            }
            Some(when) if Instant::now() - when > STOPPING => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    if watch.cancel.load(Ordering::Relaxed) {
        return Err(Stop::Cancelled);
    }
    if asked.is_some() {
        return Err(Stop::Failed("The scanner stopped answering.".into()));
    }
    // The last words can still be on their way.
    while let Ok(line) = lines.recv_timeout(Duration::from_millis(500)) {
        watch.told(&line, &mut said);
    }
    Ok(match status {
        Some(status) if status.success() => Ok(()),
        _ => Err(said),
    })
}

/// Lets the person choose a folder. `None` when they cancel.
pub fn pick_folder() -> Result<Option<PathBuf>, String> {
    let picked = Command::new("zenity")
        .args(["--file-selection", "--directory", "--title=Save scans in"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "No window for choosing folders is installed.".to_owned())?;
    let path = String::from_utf8_lossy(&picked.stdout);
    let path = path.trim_end_matches('\n');
    Ok((picked.status.success() && !path.is_empty()).then(|| path.into()))
}

fn choice_file() -> Option<PathBuf> {
    Some(shellwiz::native::settings_base()?.join("ShellWiz/scan-folder"))
}

/// The folder that was chosen, or `Scans` in the pictures.
pub fn folder() -> Option<PathBuf> {
    let chosen = choice_file()
        .and_then(|file| std::fs::read_to_string(file).ok())
        .map(|text| PathBuf::from(text.trim_end_matches('\n')))
        .filter(|path| path.is_absolute());
    chosen.or_else(|| {
        let pictures = shellwiz::catalog::places()
            .into_iter()
            .find(|place| place.label == "Pictures");
        let pictures = match pictures {
            Some(place) => place.path,
            None => PathBuf::from(std::env::var_os("HOME")?).join("Pictures"),
        };
        Some(pictures.join("Scans"))
    })
}

pub fn keep_folder(folder: &Path) -> Result<(), String> {
    let failed = || "The folder could not be remembered.".to_owned();
    let file = choice_file().ok_or_else(failed)?;
    let text = folder.to_str().ok_or_else(failed)?;
    std::fs::create_dir_all(file.parent().ok_or_else(failed)?).map_err(|_| failed())?;
    control::save_file(&file, text).map_err(|_| failed())
}

/// The date and time now, as a file name.
pub fn stamp() -> String {
    // SAFETY: an all zero `tm` is a valid value for the call to fill in.
    let parts = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut parts: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut parts);
        parts
    };
    format!(
        "Scan {:04}-{:02}-{:02} {:02}.{:02}.{:02}",
        parts.tm_year + 1900,
        parts.tm_mon + 1,
        parts.tm_mday,
        parts.tm_hour,
        parts.tm_min,
        parts.tm_sec
    )
}

pub fn show(path: &Path) -> Result<(), String> {
    use shellwiz::catalog::{Entry, Kind};
    shellwiz::catalog::launch(&Entry {
        label: path.display().to_string(),
        path: path.into(),
        kind: if path.is_dir() {
            Kind::Folder
        } else {
            Kind::File
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_source_comes_before_what_depends_on_it() {
        let order = Order {
            device: "test:0".into(),
            source: Some("Automatic Document Feeder".into()),
            mode: Some("Color".into()),
            resolution: Some(150),
            area: Some([0., 1.25, 100., 150.]),
            all_sheets: false,
        };
        assert_eq!(
            order.arguments().join(","),
            "-d,test:0,--source,Automatic Document Feeder,--mode,Color,--resolution,150,\
             -l,0.0,-t,1.2,-x,100.0,-y,150.0,--format=png,--progress"
        );
    }

    #[test]
    fn a_cancelled_scan_is_interrupted() {
        let watch = Arc::new(Watch::default());
        watch.cancel.store(true, Ordering::Relaxed);
        let mut command = Command::new("sleep");
        command.arg("30");
        let started = Instant::now();
        assert_eq!(run(command, &watch), Err(Stop::Cancelled));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn what_it_says_is_split_into_progress_and_words() {
        let watch = Arc::new(Watch::default());
        let mut command = Command::new("sh");
        command.args([
            "-c",
            "printf 'Scanning page 2\\nProgress: 40.0%%\\rProgress: 50.0%%\\r' >&2; \
             echo 'scanimage: sane_start: Device busy' >&2; exit 3",
        ]);
        let said = run(command, &watch).unwrap().unwrap_err();
        assert_eq!((watch.sheet(), watch.share()), (2, 0.5));
        assert_eq!(
            read::error(&said),
            "The scanner is busy, maybe in another program."
        );
    }
}
