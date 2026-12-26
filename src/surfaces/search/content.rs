//! What the search shows about the text inside files, and the row that offers
//! to make the search for names faster. The work itself is done by `native`.
use super::super::*;
use super::extra::{Do, Extra};
use super::native;
use eframe::egui::Context;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Lines that are shown before the search stops.
pub(in crate::surfaces) const MOST: usize = 200;
/// Characters of a line that stay in front of the first word that was found.
const BEFORE: usize = 30;
/// More of a line than any row can show.
const SHOWN: usize = 240;

pub const INSIDE: &str = "Inside files";
pub const FASTER: &str = "Faster search";

/// Words that are searched for inside files.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::surfaces) struct Ask {
    /// As it was typed. None means the usual folders.
    pub folder: Option<String>,
    pub words: String,
}

/// `in: words` or `in folder: words`.
pub(in crate::surfaces) fn asked(query: &str) -> Option<Ask> {
    let query = query.trim();
    let start = query.get(..2)?;
    let rest = &query[2..];
    if !start.eq_ignore_ascii_case("in") || !rest.starts_with([':', ' ']) {
        return None;
    }
    let (folder, words) = rest.split_once(':')?;
    let folder = folder.trim();
    Some(Ask {
        folder: (!folder.is_empty()).then(|| folder.to_owned()),
        words: words.trim().to_owned(),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::surfaces) struct Hit {
    pub path: PathBuf,
    /// None where lines mean nothing, as in a document.
    pub line: Option<u64>,
    pub text: String,
    /// The bytes of `text` that hold the words.
    pub marks: Vec<Range<usize>>,
}

#[derive(Default)]
pub(in crate::surfaces) struct Progress {
    pub hits: Vec<Hit>,
    pub done: bool,
    /// PDF files were met and there is nothing that reads them.
    pub pdf_left_out: bool,
    pub problem: Option<String>,
}

pub(in crate::surfaces) type Shared = Arc<Mutex<Progress>>;

/// One search. Dropping it, as closing the panel does, ends it.
pub(in crate::surfaces) struct Run {
    pub query: String,
    stop: Arc<AtomicBool>,
    progress: Shared,
}

impl Run {
    pub fn start(ctx: &Context, query: String, ask: Ask, left_out: Vec<PathBuf>) -> Self {
        let run = Self {
            query,
            stop: Arc::default(),
            progress: Arc::default(),
        };
        if ask.words.chars().count() >= 2 {
            let (stop, progress) = (run.stop.clone(), run.progress.clone());
            let ctx = ctx.clone();
            native::inside(ask, left_out, stop, progress, move || ctx.request_repaint());
        }
        run
    }

    #[cfg(test)]
    pub fn stopped(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    pub fn rows(&self, ask: &Ask) -> Vec<Extra> {
        let progress = self.progress.lock().unwrap_or_else(PoisonError::into_inner);
        rows(&progress, ask, std::env::home_dir().as_deref())
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn short(path: &Path, home: Option<&Path>) -> String {
    let inside = home.and_then(|home| path.strip_prefix(home).ok());
    inside.unwrap_or(path).to_string_lossy().into_owned()
}

/// The part of a line around the first word, without characters that would
/// break the row. Replaced ones keep their length, so the marks stay right.
fn excerpt(text: &str, marks: &[Range<usize>]) -> (String, Vec<Range<usize>>) {
    let mut marks: Vec<_> = marks
        .iter()
        .filter(|mark| mark.start < mark.end && text.get((*mark).clone()).is_some())
        .cloned()
        .collect();
    marks.sort_by_key(|mark| mark.start);
    let first = marks.first().map_or(0, |mark| mark.start);
    let indent = text.len() - text.trim_start().len();
    let before = text[..first].char_indices().rev().nth(BEFORE - 1);
    let from = before.map_or(0, |(at, _)| at).max(indent.min(first));
    let to = text[from..]
        .char_indices()
        .nth(SHOWN)
        .map_or(text.len(), |(at, _)| from + at);
    let lead = if from > indent { "…" } else { "" };
    let mut shown = lead.to_owned();
    for character in text[from..to].chars() {
        if character.is_control() {
            shown.extend(std::iter::repeat_n(' ', character.len_utf8()));
        } else {
            shown.push(character);
        }
    }
    let marks = marks
        .into_iter()
        .filter(|mark| mark.start >= from && mark.end <= to)
        .map(|mark| mark.start - from + lead.len()..mark.end - from + lead.len())
        .collect();
    (shown, marks)
}

fn row(hit: &Hit, home: Option<&Path>) -> Extra {
    let mut title = short(&hit.path, home);
    if let Some(line) = hit.line {
        title = format!("{title} · line {line}");
    }
    let (detail, marks) = excerpt(&hit.text, &hit.marks);
    let entry = Entry {
        label: hit
            .path
            .file_name()
            .map_or_else(|| title.clone(), |name| name.to_string_lossy().into_owned()),
        path: hit.path.clone(),
        kind: Kind::File,
    };
    // Not recorded as something that was chosen: only the file is opened.
    let does = Do::Action(Action::Launch(entry));
    let mut row = Extra::new(Icon::Forward, title, detail, does);
    row.marks = marks;
    row
}

/// What was found, and below it a sentence on how far the search is.
pub(in crate::surfaces) fn rows(progress: &Progress, ask: &Ask, home: Option<&Path>) -> Vec<Extra> {
    let mut rows: Vec<_> = progress.hits.iter().map(|hit| row(hit, home)).collect();
    let said = if let Some(problem) = &progress.problem {
        Some((Icon::Warning, problem.as_str()))
    } else if ask.words.chars().count() < 2 {
        Some((Icon::Search, "Type at least two characters"))
    } else if rows.len() >= MOST {
        Some((Icon::Search, "Only the first 200 lines are shown"))
    } else if !progress.done {
        Some((Icon::Search, "Searching inside files…"))
    } else if rows.is_empty() {
        Some((Icon::Search, "No file has these words"))
    } else {
        None
    };
    if let Some((icon, said)) = said {
        rows.push(Extra::note(icon, said, ""));
    }
    if progress.pdf_left_out {
        let said = "PDF files were left out. They need pdftotext.";
        rows.push(Extra::note(Icon::Warning, said, "").muted());
    }
    rows
}

/// The row at the end of the results that asks for the text inside files.
pub(in crate::surfaces) fn offer_inside(words: &str) -> Extra {
    let title = format!("Search inside files for “{words}”");
    let does = Do::Inside(words.to_owned());
    Extra::new(Icon::Search, title, "", does).picked()
}

/// The folders whose names would be listed.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::surfaces) struct Offer {
    pub roots: Vec<PathBuf>,
    /// The folders were chosen before and only the list is missing.
    pub rebuild: bool,
}

/// How listing the file names ended.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(in crate::surfaces) enum Listed {
    Failed,
    /// And kept up to date from now on.
    Kept,
    /// The list is there, but nothing will follow the changes.
    Once,
}

const IDLE: u8 = 0;
const BUSY: u8 = 1;
const MADE: u8 = 2;
const FAILED: u8 = 3;
const ONCE: u8 = 4;
/// It outlives the menu, so that it is never started twice.
static INDEXING: AtomicU8 = AtomicU8::new(IDLE);

/// Whether there is still something to offer, and so to ask about.
pub(in crate::surfaces) fn may_offer() -> bool {
    INDEXING.load(Ordering::Acquire) == IDLE
}

pub(in crate::surfaces) fn faster_row(offer: Option<&Offer>) -> Option<Extra> {
    faster(
        INDEXING.load(Ordering::Acquire),
        offer,
        std::env::home_dir().as_deref(),
    )
}

/// What the offer has besides being taken.
pub(in crate::surfaces) fn faster_actions(offer: &Offer) -> Vec<Extra> {
    let detail = "Lists your file names and keeps the list up to date";
    let does = Do::Index(offer.clone());
    vec![
        Extra::new(Icon::Search, "Make file search faster", detail, does),
        Extra::new(
            Icon::Close,
            "Not now",
            "This is not offered again",
            Do::NotNow,
        ),
    ]
}

/// A new menu: what could not be done was said in the one before.
pub(in crate::surfaces) fn seen() {
    let _ = INDEXING.compare_exchange(ONCE, MADE, Ordering::AcqRel, Ordering::Acquire);
}

fn faster(state: u8, offer: Option<&Offer>, home: Option<&Path>) -> Option<Extra> {
    match state {
        BUSY => Some(Extra::note(Icon::Search, "Listing your files…", "")),
        FAILED => Some(Extra::note(
            Icon::Warning,
            "The list of files could not be made",
            "",
        )),
        ONCE => Some(Extra::note(
            Icon::Warning,
            "The files are listed, but later changes will be missed",
            "",
        )),
        IDLE => {
            let offer = offer?;
            let name = |path: &PathBuf| match home {
                Some(home) if path == home => "your home folder".to_owned(),
                _ => short(path, home),
            };
            let names: Vec<_> = offer.roots.iter().map(name).collect();
            let detail = format!("Lists the file names in {}", names.join(", "));
            let does = Do::Index(offer.clone());
            Some(Extra::new(Icon::Search, "Make file search faster", detail, does).picked())
        }
        _ => None,
    }
}

/// Lists the names, only after somebody chose the row.
pub(in crate::surfaces) fn index(ctx: &Context, offer: Offer) {
    if INDEXING
        .compare_exchange(IDLE, BUSY, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let state = match native::make_index(&offer) {
            Listed::Failed => FAILED,
            Listed::Kept => MADE,
            Listed::Once => ONCE,
        };
        INDEXING.store(state, Ordering::Release);
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_word_in_front_asks_for_the_text_inside_files() {
        let ask = |folder: Option<&str>, words: &str| {
            Some(Ask {
                folder: folder.map(str::to_owned),
                words: words.into(),
            })
        };
        assert_eq!(asked("in: tax return "), ask(None, "tax return"));
        assert_eq!(asked("In:x"), ask(None, "x"));
        assert_eq!(
            asked("in Documents/old: a:b"),
            ask(Some("Documents/old"), "a:b")
        );
        assert_eq!(asked("in:"), ask(None, ""));
        for normal in ["in", "in the house", "index: x", "information", "é: x"] {
            assert_eq!(asked(normal), None, "{normal}");
        }
    }

    #[test]
    fn a_long_line_is_shown_around_its_first_word() {
        let text = format!("\t{} needle\tand{}", "a".repeat(100), "b".repeat(400));
        let at = text.find("needle").unwrap();
        let (shown, marks) = excerpt(&text, std::slice::from_ref(&(at..at + 6)));
        assert!(shown.starts_with('…') && !shown.contains('\t'));
        assert_eq!(&shown[marks[0].clone()], "needle");
        assert!(shown.chars().count() <= SHOWN + 1);
        let (shown, marks) = excerpt("   café au lait", &[4..7, 3..8, 20..30]);
        assert_eq!(shown, "café au lait");
        // One cuts a letter in half and one is past the end.
        assert_eq!(marks, vec![0..5]);
    }

    #[test]
    fn the_rows_say_how_far_the_search_is() {
        let ask = asked("in: needle").unwrap();
        let titles = |progress: &Progress| {
            rows(progress, &ask, Some(Path::new("/h")))
                .into_iter()
                .map(|row| row.title)
                .collect::<Vec<_>>()
        };
        let mut progress = Progress::default();
        assert_eq!(titles(&progress), ["Searching inside files…"]);
        progress.hits.push(Hit {
            path: "/h/Documents/a.txt".into(),
            line: Some(4),
            text: "a needle".into(),
            marks: std::iter::once(2..8).collect(),
        });
        progress.done = true;
        assert_eq!(titles(&progress), ["Documents/a.txt · line 4"]);
        progress.hits = vec![progress.hits[0].clone(); MOST];
        assert_eq!(
            titles(&progress).last().unwrap(),
            "Only the first 200 lines are shown"
        );
        progress.hits.clear();
        assert_eq!(titles(&progress), ["No file has these words"]);
        progress.pdf_left_out = true;
        let left_out = rows(&progress, &ask, None).pop().unwrap();
        assert_eq!(
            left_out.title,
            "PDF files were left out. They need pdftotext."
        );
        assert!(left_out.muted && left_out.needs_pick);
    }

    #[test]
    fn the_offer_names_the_folders_and_waits_for_a_choice() {
        let offer = Offer {
            roots: vec!["/h".into(), "/data".into()],
            rebuild: false,
        };
        let row = faster(IDLE, Some(&offer), Some(Path::new("/h"))).unwrap();
        assert_eq!(
            row.detail,
            "Lists the file names in your home folder, /data"
        );
        assert!(row.needs_pick);
        assert!(faster(IDLE, None, None).is_none());
        assert!(faster(MADE, Some(&offer), None).is_none());
        assert!(matches!(faster(BUSY, None, None), Some(row) if matches!(row.does, Do::Nothing)));
        assert!(offer_inside("tax").needs_pick);
        let actions = faster_actions(&offer);
        assert_eq!(actions[1].title, "Not now");
        assert!(matches!(actions[1].does, Do::NotNow));
    }
}
