//! Reads the words in a picture with the program Tesseract. It runs on this
//! computer, gets the picture through a pipe and leaves no file behind.

use super::picture::Picture;
use image::imageops::{FilterType, resize};
use std::{
    io::{ErrorKind, Write},
    process::{Command, Stdio},
    thread,
};

const PROGRAM: &str = "tesseract";
const ENGLISH: &str = "eng";
/// Under this many of 100, what was read is mostly an icon.
const SURE: f32 = 25.;
/// Letters on a screen are small for it, so the picture is made twice as
/// large, unless that has more pixels than this.
const MOST: usize = 40_000_000;
pub enum Trouble {
    /// The program or the files for a language are not installed.
    Missing,
    Failed,
}

/// What was read, and in which languages it can be read.
pub struct Reading {
    pub text: String,
    pub language: String,
    pub languages: Vec<String>,
}

/// Reads in this language, or else in the first of `installed`. English knows
/// signs and numbers best, so it helps the others.
pub fn read(picture: &Picture, sharp: bool, wanted: Option<String>) -> Result<Reading, Trouble> {
    let languages = installed()?;
    let language = wanted.filter(|name| languages.contains(name));
    let Some(language) = language.or_else(|| languages.first().cloned()) else {
        return Err(Trouble::Missing);
    };
    let gray = gray(picture, sharp);
    let english = language != ENGLISH && languages.iter().any(|name| name == ENGLISH);
    let (own, english) = thread::scope(|scope| {
        let english = english.then(|| scope.spawn(|| table(&gray, ENGLISH)));
        let own = table(&gray, &language);
        (own, english.and_then(|work| work.join().ok()?.ok()))
    });
    let own = own?;
    let own = words(&own);
    let words = match &english {
        Some(english) => mixed(own, words(english)),
        None => own,
    };
    Ok(Reading {
        text: text(&words),
        language,
        languages,
    })
}

/// What it says about every word, as a table.
fn table(gray: &[u8], language: &str) -> Result<String, Trouble> {
    let mut child = Command::new(PROGRAM)
        .args(["-", "-", "-l", language, "--psm", "3", "tsv"])
        // Several threads for one picture wait for each other most of the time.
        .env("OMP_THREAD_LIMIT", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Trouble::Failed)?;
    let mut to = child.stdin.take().ok_or(Trouble::Failed)?;
    let sent = to.write_all(gray);
    drop(to);
    let output = child.wait_with_output().map_err(|_| Trouble::Failed)?;
    if sent.is_err() || !output.status.success() {
        return Err(Trouble::Failed);
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The picture in shades of gray, in the simplest format there is.
fn gray(picture: &Picture, sharp: bool) -> Vec<u8> {
    let [width, height] = picture.size;
    let pixels = picture.pixels.as_chunks::<4>().0;
    let light = |[r, g, b, _]: &[u8; 4]| {
        ((u32::from(*r) * 299 + u32::from(*g) * 587 + u32::from(*b) * 114) / 1000) as u8
    };
    let pixels: Vec<u8> = pixels.iter().map(light).collect();
    let (mut wide, mut high) = (width as u32, height as u32);
    let mut shades = image::GrayImage::from_raw(wide, high, pixels).unwrap_or_default();
    if !sharp && width * height * 4 <= MOST {
        (wide, high) = (wide * 2, high * 2);
        shades = resize(&shades, wide, high, FilterType::CatmullRom);
    }
    let mut bytes = format!("P5 {wide} {high} 255\n").into_bytes();
    bytes.extend_from_slice(shades.as_raw());
    bytes
}

/// The languages it knows, those of this person first and then English.
fn installed() -> Result<Vec<String>, Trouble> {
    let output = Command::new(PROGRAM)
        .arg("--list-langs")
        .stdin(Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            ErrorKind::NotFound => Trouble::Missing,
            _ => Trouble::Failed,
        })?;
    // Older ones write the list where errors go.
    let all = [output.stdout, output.stderr].concat();
    let known = listed(&String::from_utf8_lossy(&all));
    Ok(sorted(known, &system_languages()))
}

/// One name on each line, below a sentence. Two of them are no languages.
fn listed(text: &str) -> Vec<String> {
    let name = |line: &&str| {
        line.len() >= 3
            && line.chars().all(|c| c.is_ascii_alphabetic() || c == '_')
            && !["osd", "equ"].contains(line)
    };
    text.lines()
        .map(str::trim)
        .filter(name)
        .map(str::to_owned)
        .collect()
}

fn sorted(mut known: Vec<String>, own: &[&'static str]) -> Vec<String> {
    let place = |name: &String| {
        let first = own.iter().position(|own| own == name);
        first.unwrap_or(own.len() + usize::from(name != ENGLISH))
    };
    known.sort_by_key(place);
    known
}

/// What the system, Tesseract and people call a language.
#[rustfmt::skip]
const NAMES: &[(&str, &str, &str)] = &[
    ("ar", "ara", "Arabic"), ("bg", "bul", "Bulgarian"), ("ca", "cat", "Catalan"),
    ("cs", "ces", "Czech"), ("da", "dan", "Danish"), ("de", "deu", "German"),
    ("el", "ell", "Greek"), ("en", "eng", "English"), ("es", "spa", "Spanish"),
    ("et", "est", "Estonian"), ("eu", "eus", "Basque"), ("fa", "fas", "Persian"),
    ("fi", "fin", "Finnish"), ("fr", "fra", "French"), ("gl", "glg", "Galician"),
    ("he", "heb", "Hebrew"), ("hi", "hin", "Hindi"), ("hr", "hrv", "Croatian"),
    ("hu", "hun", "Hungarian"), ("id", "ind", "Indonesian"), ("is", "isl", "Icelandic"),
    ("it", "ita", "Italian"), ("ja", "jpn", "Japanese"), ("ko", "kor", "Korean"),
    ("lt", "lit", "Lithuanian"), ("lv", "lav", "Latvian"), ("nb", "nor", "Norwegian"),
    ("nl", "nld", "Dutch"), ("nn", "nor", "Norwegian"), ("no", "nor", "Norwegian"),
    ("pl", "pol", "Polish"), ("pt", "por", "Portuguese"), ("ro", "ron", "Romanian"),
    ("ru", "rus", "Russian"), ("sk", "slk", "Slovak"), ("sl", "slv", "Slovenian"),
    ("sr", "srp", "Serbian"), ("sv", "swe", "Swedish"), ("th", "tha", "Thai"),
    ("tr", "tur", "Turkish"), ("uk", "ukr", "Ukrainian"), ("vi", "vie", "Vietnamese"),
    ("zh_CN", "chi_sim", "Chinese, simplified"), ("zh_SG", "chi_sim", "Chinese, simplified"), ("zh_TW", "chi_tra", "Chinese, traditional"),
    ("zh_HK", "chi_tra", "Chinese, traditional"),
];

/// The language in words, or as Tesseract calls it.
pub fn name(language: &str) -> &str {
    let named = NAMES.iter().find(|(_, name, _)| *name == language);
    named.map_or(language, |(_, _, words)| words)
}

/// The language of this person, when Tesseract does not have it yet.
pub fn absent(languages: &[String]) -> Option<&'static str> {
    let own = system_languages().into_iter().next()?;
    (!languages.iter().any(|name| name == own)).then_some(own)
}

fn system_languages() -> Vec<&'static str> {
    let set = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
    let main = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(set);
    let all = [set("LANGUAGE"), main].map(Option::unwrap_or_default);
    languages(&all.join(":"))
}

/// `sv_SE.UTF-8:en` in the names that Tesseract uses.
fn languages(text: &str) -> Vec<&'static str> {
    let mut found = Vec::new();
    for word in text.split(':') {
        let word = word.split(['.', '@']).next().unwrap_or_default();
        let short = word.split('_').next().unwrap_or_default();
        let known = |(name, _, _): &&(&str, &str, &str)| *name == word || *name == short;
        if let Some((_, name, _)) = NAMES.iter().find(known)
            && !found.contains(name)
        {
            found.push(*name);
        }
    }
    found
}

/// The packages that bring it, by the names that Debian, Fedora and Arch use.
pub fn packages() -> Vec<String> {
    let mut names = vec!["tesseract-ocr".to_owned(), "tesseract".to_owned()];
    let mut wanted = system_languages();
    if !wanted.contains(&ENGLISH) {
        wanted.push(ENGLISH);
    }
    for language in wanted {
        let language = language.replace('_', "-");
        for family in ["tesseract-ocr", "tesseract-langpack", "tesseract-data"] {
            names.push(format!("{family}-{language}"));
        }
        if language.contains('-') {
            names.push(format!("tesseract-langpack-{}", language.replace('-', "_")));
            names.push(format!("tesseract-data-{}", language.replace('-', "_")));
        }
    }
    names
}

/// On Debian, `tesseract` alone is a game.
pub fn right(found: &str, all: &[String]) -> bool {
    !all.iter().any(|name| name == "tesseract-ocr") || found.starts_with("tesseract-ocr")
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Word<'a> {
    text: &'a str,
    /// The numbers of its block, paragraph and line.
    place: [&'a str; 3],
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Word<'_> {
    /// Whether both are the same spot of the picture.
    fn meets(&self, other: &Word) -> bool {
        let near = |a: i32, long: i32, b: i32, other: i32| {
            let shared = (a + long).min(b + other) - a.max(b);
            shared * 10 >= long.max(other) * 7
        };
        near(self.left, self.width, other.left, other.width)
            && near(self.top, self.height, other.top, other.height)
    }

    /// Has a letter that English does not have.
    fn foreign(&self) -> bool {
        self.text
            .chars()
            .any(|c| c.is_alphabetic() && !c.is_ascii())
    }
}

fn words(table: &str) -> Vec<Word<'_>> {
    let word = |row| {
        let cells: Vec<&str> = str::splitn(row, 12, '\t').collect();
        #[rustfmt::skip]
        let ["5", _, block, paragraph, line, _, left, top, width, height, sure, text] = cells[..]
        else {
            return None;
        };
        let text = text.trim();
        if text.is_empty() || sure.parse::<f32>().is_ok_and(|sure| sure < SURE) {
            return None;
        }
        let number = |text: &str| text.parse().ok();
        Some(Word {
            text,
            place: [block, paragraph, line],
            left: number(left)?,
            top: number(top)?,
            width: number(width)?,
            height: number(height)?,
        })
    };
    table.lines().filter_map(word).collect()
}

/// The English words, with those of the other language where they have letters
/// of its own. English is no help for a language with an alphabet of its own.
fn mixed<'a>(own: Vec<Word<'a>>, english: Vec<Word<'a>>) -> Vec<Word<'a>> {
    let letters = own.iter().flat_map(|word| word.text.chars());
    let (plain, other): (Vec<char>, Vec<char>) = letters
        .filter(|letter| letter.is_alphabetic())
        .partition(char::is_ascii);
    if other.len() > plain.len() || english.len() * 2 < own.len() {
        return own;
    }
    let foreign: Vec<Word> = own.into_iter().filter(Word::foreign).collect();
    let better = |word: Word<'a>| match foreign.iter().find(|own| own.meets(&word)) {
        Some(own) => Word {
            text: own.text,
            ..word
        },
        None => word,
    };
    english.into_iter().map(better).collect()
}

/// Puts the words into lines. An empty line parts what stands apart in the
/// picture.
fn text(words: &[Word]) -> String {
    let mut text = String::new();
    let mut last: Option<[&str; 3]> = None;
    for word in words {
        text.push_str(match last {
            None => "",
            Some(last) if last == word.place => " ",
            Some(last) if last[..2] == word.place[..2] => "\n",
            Some(_) => "\n\n",
        });
        text.push_str(word.text);
        last = Some(word.place);
    }
    text
}

/// The lines of each paragraph in one.
pub fn joined(text: &str) -> String {
    let paragraphs = text.split("\n\n");
    let joined = paragraphs.map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "));
    joined
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_become_lines_and_icons_are_left_out() {
        let row = |block, line, sure, word: &str| {
            format!("5\t1\t{block}\t1\t{line}\t1\t0\t0\t9\t9\t{sure}\t{word}\n")
        };
        let table = [
            "level\tpage_num\tblock_num\n".to_owned(),
            "4\t1\t1\t1\t1\t0\t0\t0\t9\t9\t-1\t\n".to_owned(),
            row(1, 1, "96.5", "Dear"),
            row(1, 1, "91", "Anna,"),
            row(1, 2, "93", "thank"),
            row(1, 2, "12", "(®"),
            row(1, 2, "95", "you"),
            row(2, 1, "95", " "),
            row(3, 1, "88", "Bye"),
        ];
        let table = table.concat();
        let read = text(&words(&table));
        assert_eq!(read, "Dear Anna,\nthank you\n\nBye");
        assert_eq!(joined(&read), "Dear Anna, thank you\n\nBye");
    }

    #[test]
    fn each_word_comes_from_the_language_that_knows_it() {
        let table = |words: &[(i32, &str)]| -> String {
            let row = |(left, word): &(i32, &str)| {
                format!("5\t1\t1\t1\t1\t1\t{left}\t10\t50\t12\t90\t{word}\n")
            };
            words.iter().map(row).collect()
        };
        let swedish = table(&[
            (0, "Åsa"),
            (60, "betalar"),
            (120, "2596"),
            (180, "på"),
            (240, "hö"),
        ]);
        let english = table(&[
            (1, "Asa"),
            (60, "betalar"),
            (121, "25%"),
            (182, "pa"),
            (300, "x"),
        ]);
        let both = mixed(words(&swedish), words(&english));
        assert_eq!(text(&both), "Åsa betalar 25% på x");
        let russian = table(&[(0, "Привет"), (60, "мир"), (120, "2026")]);
        let wrong = table(&[(0, "Mpwset"), (60, "mmp"), (120, "2026")]);
        let kept = mixed(words(&russian), words(&wrong));
        assert_eq!(text(&kept), "Привет мир 2026");
    }

    #[test]
    fn its_languages_are_the_ones_of_the_person() {
        let list = "List of available languages in \"/a/\" (5):\nchi_sim\neng\nosd\nswe\nfra\n";
        let there = listed(list);
        assert_eq!(there, ["chi_sim", "eng", "swe", "fra"]);
        assert_eq!(languages("sv_SE.UTF-8:en:C"), ["swe", "eng"]);
        assert_eq!(languages("zh_TW.UTF-8"), ["chi_tra"]);
        let first = |own: &[&'static str]| sorted(there.clone(), own);
        assert_eq!(first(&["swe"]), ["swe", "eng", "chi_sim", "fra"]);
        assert_eq!(first(&["deu"]), ["eng", "chi_sim", "swe", "fra"]);
        assert_eq!(first(&["fra", "eng"])[..2], ["fra", "eng"]);
        assert_eq!((name("swe"), name("tlh")), ("Swedish", "tlh"));
    }

    #[test]
    fn a_game_is_not_installed() {
        let debian = ["tesseract", "tesseract-ocr", "tesseract-ocr-eng"].map(str::to_owned);
        assert!(!right("tesseract", &debian));
        assert!(right("tesseract-ocr-eng", &debian));
        let fedora = ["tesseract", "tesseract-langpack-eng"].map(str::to_owned);
        assert!(fedora.iter().all(|name| right(name, &fedora)));
    }

    #[test]
    fn a_small_picture_is_made_larger() {
        let picture = Picture::new([3, 2], vec![255; 24]).unwrap();
        assert!(gray(&picture, false).starts_with(b"P5 6 4 255\n"));
        let sharp = gray(&picture, true);
        assert!(sharp.starts_with(b"P5 3 2 255\n"));
        assert_eq!(sharp.len(), 11 + 6);
    }
}
