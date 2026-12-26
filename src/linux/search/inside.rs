//! Searches the text inside files with `gwz`, a few files at a time, so that
//! results come while it goes on and a stop ends the running program at once.
use super::documents::{self, Kind};
use std::io::{Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub const BIGGEST: u64 = 20 * 1024 * 1024;
const BATCH_FILES: usize = 100;
const BATCH_BYTES: u64 = 8 * 1024 * 1024;
/// A batch that waits this long for more files is searched as it is.
const BATCH_WAIT: Duration = Duration::from_millis(150);
const PROGRAM_TIME: Duration = Duration::from_secs(30);
const MOST_OUTPUT: u64 = 8 * 1024 * 1024;

pub struct Tools {
    pub grep: PathBuf,
    pub pdftotext: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub path: PathBuf,
    pub number: Option<u64>,
    pub text: String,
    pub marks: Vec<Range<usize>>,
}

/// The matching lines in the output. A cut off or broken line is passed over.
pub fn parse(output: &[u8]) -> Vec<Line> {
    #[derive(serde::Deserialize)]
    struct Record {
        #[serde(rename = "type")]
        kind: String,
        path: Option<PathBuf>,
        line_number: u64,
        text: String,
        #[serde(default)]
        submatches: Vec<Range<usize>>,
    }
    output
        .split(|&byte| byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<Record>(line).ok())
        .filter(|record| record.kind == "match")
        .filter_map(|record| {
            Some(Line {
                path: record.path?,
                number: Some(record.line_number),
                text: record.text,
                marks: record.submatches,
            })
        })
        .collect()
}

/// What a program prints, or None when it was stopped or would not start.
pub(super) fn output(
    command: &mut Command,
    input: Option<Vec<u8>>,
    stop: &AtomicBool,
) -> Option<Vec<u8>> {
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    if let (Some(input), Some(mut pipe)) = (input, child.stdin.take()) {
        thread::spawn(move || pipe.write_all(&input));
    }
    let pipe = child.stdout.take()?;
    let reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.take(MOST_OUTPUT).read_to_end(&mut bytes);
        bytes
    });
    let deadline = Instant::now() + PROGRAM_TIME;
    loop {
        // The pipe is closed by now when it printed too much, which ends it.
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if !stop.load(Ordering::Acquire) && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(5));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    reader.join().ok()
}

struct Search<'a, F: FnMut(Vec<Line>)> {
    tools: &'a Tools,
    words: &'a str,
    stop: &'a AtomicBool,
    left: usize,
    found: F,
    batch: Vec<PathBuf>,
    bytes: u64,
    since: Instant,
    pdf_left_out: bool,
}

impl<F: FnMut(Vec<Line>)> Search<'_, F> {
    fn over(&self) -> bool {
        self.left == 0 || self.stop.load(Ordering::Acquire)
    }

    fn grep(&self, files: &[PathBuf], input: Option<Vec<u8>>) -> Vec<Line> {
        let mut command = Command::new(&self.tools.grep);
        command
            .args(["--json", "-F", "-i", "--max-matches"])
            .arg(self.left.to_string())
            .arg("--")
            .arg(self.words)
            .args(files);
        if files.is_empty() {
            command.arg("-");
        }
        output(&mut command, input, self.stop).map_or_else(Vec::new, |out| parse(&out))
    }

    fn give(&mut self, mut lines: Vec<Line>) {
        lines.truncate(self.left);
        if !lines.is_empty() && !self.stop.load(Ordering::Acquire) {
            self.left -= lines.len();
            (self.found)(lines);
        }
    }

    fn flush(&mut self) {
        if !self.batch.is_empty() && !self.over() {
            let lines = self.grep(&self.batch, None);
            self.give(lines);
        }
        self.batch.clear();
        self.bytes = 0;
    }

    fn file(&mut self, path: PathBuf, size: u64) {
        let kind = documents::kind(&path);
        if kind == Kind::Plain {
            if self.batch.is_empty() {
                self.since = Instant::now();
            }
            self.batch.push(path);
            self.bytes += size;
            if self.batch.len() >= BATCH_FILES
                || self.bytes >= BATCH_BYTES
                || self.since.elapsed() >= BATCH_WAIT
            {
                self.flush();
            }
            return;
        }
        self.flush();
        let pdftotext = self.tools.pdftotext.as_deref();
        self.pdf_left_out |= kind == Kind::Pdf && pdftotext.is_none();
        if self.over() {
            return;
        }
        if let Some(text) = documents::text(&path, kind, pdftotext, self.stop) {
            let mut lines = self.grep(&[], Some(text));
            for line in &mut lines {
                line.path.clone_from(&path);
                line.number = None;
            }
            self.give(lines);
        }
    }
}

/// Hidden things and the parts that projects download are left out.
fn skipped(name: &std::ffi::OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".") || name == "node_modules"
}

/// Goes through `folders` in order and gives the lines that hold `words` to
/// `found`, at most `most` of them. True when PDF files were met and nothing
/// could read them.
pub fn search(
    tools: &Tools,
    folders: &[PathBuf],
    words: &str,
    left_out: &[PathBuf],
    most: usize,
    stop: &AtomicBool,
    found: impl FnMut(Vec<Line>),
) -> bool {
    let mut search = Search {
        tools,
        words,
        stop,
        left: most,
        found,
        batch: Vec::new(),
        bytes: 0,
        since: Instant::now(),
        pdf_left_out: false,
    };
    let out = |path: &Path| left_out.iter().any(|folder| path.starts_with(folder));
    for (at, folder) in folders.iter().enumerate() {
        // One inside an earlier one was gone through with it.
        if folders[..at].iter().any(|other| folder.starts_with(other)) || out(folder) {
            continue;
        }
        let mut open = vec![folder.clone()];
        while let Some(folder) = open.pop() {
            if search.over() {
                return search.pdf_left_out;
            }
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            let mut below = Vec::new();
            for entry in entries {
                let path = entry.path();
                // Links are not followed: they can lead anywhere and in circles.
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if skipped(&entry.file_name()) || out(&path) || search.over() {
                    continue;
                }
                if kind.is_dir() {
                    below.push(path);
                } else if kind.is_file() {
                    let size = entry.metadata().map_or(u64::MAX, |file| file.len());
                    if size <= BIGGEST {
                        search.file(path, size);
                    }
                }
            }
            open.extend(below.into_iter().rev());
        }
        search.flush();
    }
    search.pdf_left_out
}

/// The folder that was named after `in`, from the home folder unless it starts
/// at the root. Capital letters may differ.
pub fn named(typed: &str, home: &Path, places: &[(String, PathBuf)]) -> Option<PathBuf> {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let typed = typed.trim_end_matches('/');
    if let Some((_, path)) = places.iter().find(|(name, _)| same(name, typed)) {
        return Some(path.clone());
    }
    let (mut folder, rest) = if let Some(rest) = typed.strip_prefix('~') {
        (home.to_owned(), rest)
    } else if typed.starts_with('/') {
        (PathBuf::from("/"), typed)
    } else {
        (home.to_owned(), typed)
    };
    for part in rest.split('/').filter(|part| !part.is_empty()) {
        let exact = folder.join(part);
        folder = if exact.is_dir() {
            exact
        } else {
            std::fs::read_dir(&folder)
                .ok()?
                .flatten()
                .find(|entry| same(&entry.file_name().to_string_lossy(), part))?
                .path()
        };
    }
    folder.is_dir().then_some(folder)
}

/// Only one search runs a program at a time, also while an old one ends.
pub static ONE: Mutex<()> = Mutex::new(());

#[cfg(test)]
#[path = "inside_tests.rs"]
mod tests;
