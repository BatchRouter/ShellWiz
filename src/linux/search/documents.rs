//! The text of PDF and office files, so that it can be searched like any other.
use super::inside::output;
use std::io::Read;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;

/// More text than a file of 20 MB is likely to hold.
const MOST_TEXT: u64 = 32 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Plain,
    Pdf,
    /// A zip file with the text in this entry.
    Zipped(&'static str),
}

pub fn kind(path: &Path) -> Kind {
    let end = path.extension().unwrap_or_default().to_ascii_lowercase();
    match end.to_str() {
        Some("pdf") => Kind::Pdf,
        Some("docx") => Kind::Zipped("word/document.xml"),
        Some("xlsx") => Kind::Zipped("xl/sharedStrings.xml"),
        Some("odt" | "ods" | "odp") => Kind::Zipped("content.xml"),
        _ => Kind::Plain,
    }
}

pub fn text(
    path: &Path,
    kind: Kind,
    pdftotext: Option<&Path>,
    stop: &AtomicBool,
) -> Option<Vec<u8>> {
    match kind {
        Kind::Plain => None,
        Kind::Pdf => {
            let mut command = Command::new(pdftotext?);
            command.args(["-q", "-enc", "UTF-8"]).arg(path).arg("-");
            output(&mut command, None, stop)
        }
        Kind::Zipped(name) => {
            let zip = std::fs::read(path).ok()?;
            Some(plain(&unzip(&zip, name)?).into_bytes())
        }
    }
}

fn number(bytes: &[u8], at: usize, long: usize) -> Option<usize> {
    let part = bytes.get(at..at.checked_add(long)?)?;
    Some(
        part.iter()
            .rev()
            .fold(0, |all, &byte| all << 8 | usize::from(byte)),
    )
}

/// One entry of a zip file. Its list of entries is at the end.
fn unzip(zip: &[u8], wanted: &str) -> Option<String> {
    let end = zip.windows(4).rposition(|part| part == b"PK\x05\x06")?;
    let count = number(zip, end + 10, 2)?;
    let mut at = number(zip, end + 16, 4)?;
    for _ in 0..count {
        if zip.get(at..at.checked_add(4)?)? != b"PK\x01\x02" {
            return None;
        }
        let method = number(zip, at + 10, 2)?;
        let packed = number(zip, at + 20, 4)?;
        let name = number(zip, at + 28, 2)?;
        let after = name + number(zip, at + 30, 2)? + number(zip, at + 32, 2)?;
        if zip.get(at + 46..at + 46 + name)? == wanted.as_bytes() {
            let local = number(zip, at + 42, 4)?;
            let skip = number(zip, local + 26, 2)? + number(zip, local + 28, 2)?;
            let start = local.checked_add(30 + skip)?;
            let data = zip.get(start..start.checked_add(packed)?)?;
            let mut bytes = Vec::new();
            match method {
                0 => bytes.extend_from_slice(data),
                8 => {
                    flate2::read::DeflateDecoder::new(data)
                        .take(MOST_TEXT)
                        .read_to_end(&mut bytes)
                        .ok()?;
                }
                _ => return None,
            }
            return Some(String::from_utf8_lossy(&bytes).into_owned());
        }
        at += 46 + after;
    }
    None
}

/// The words of XML, a line for every paragraph, cell and break.
fn plain(xml: &str) -> String {
    let mut text = String::new();
    let mut rest = xml;
    while let Some((words, tail)) = rest.split_once('<') {
        unescape(words, &mut text);
        let (tag, tail) = tail.split_once('>').unwrap_or((tail, ""));
        let name = tag.split([' ', '/']).find(|part| !part.is_empty());
        match name.unwrap_or_default() {
            // Closing and empty tags alike.
            "w:p" | "w:br" | "text:p" | "text:h" | "text:line-break" | "si" | "a:p"
                if tag.starts_with('/') || tag.ends_with('/') =>
            {
                text.push('\n');
            }
            "w:tab" | "text:tab" | "text:s" => text.push(' '),
            _ => {}
        }
        rest = tail;
    }
    unescape(rest, &mut text);
    text
}

fn unescape(words: &str, into: &mut String) {
    let mut parts = words.split('&');
    into.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let known = part.split_once(';').and_then(|(name, after)| {
            let character = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let number = name.strip_prefix('#')?;
                    let value = match number.strip_prefix('x') {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(value)?
                }
            };
            Some((character, after))
        });
        match known {
            Some((character, after)) => {
                into.push(character);
                into.push_str(after);
            }
            None => {
                into.push('&');
                into.push_str(part);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A zip file with one packed entry, as far as it is read.
    fn zip(name: &str, text: &str) -> Vec<u8> {
        let mut packer = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        packer.write_all(text.as_bytes()).expect("pack");
        let data = packer.finish().expect("packed");
        let le = |value: usize, long: usize| value.to_le_bytes()[..long].to_vec();
        let mut zip = b"PK\x03\x04".to_vec();
        zip.extend([0; 22]);
        zip.extend([le(name.len(), 2), le(0, 2)].concat());
        zip.extend(name.bytes());
        zip.extend(&data);
        let list = zip.len();
        zip.extend(b"PK\x01\x02");
        zip.extend([0; 6]);
        zip.extend(le(8, 2));
        zip.extend([0; 8]);
        zip.extend([le(data.len(), 4), le(text.len(), 4), le(name.len(), 2)].concat());
        zip.extend([0; 16]);
        zip.extend(name.bytes());
        zip.extend(b"PK\x05\x06");
        zip.extend([0; 6]);
        zip.extend(le(1, 2));
        zip.extend([0; 4]);
        zip.extend(le(list, 4));
        zip.extend([0; 2]);
        zip
    }

    #[test]
    fn the_words_of_an_office_file_are_read() {
        let xml = "<?xml?><w:document><w:p><w:r><w:t>Tax &amp; </w:t></w:r>\
                   <w:r><w:t>caf&#233;</w:t></w:r></w:p><w:p><w:t>two &no</w:t></w:p>";
        let packed = zip("word/document.xml", xml);
        let text = unzip(&packed, "word/document.xml").expect("entry");
        assert_eq!(plain(&text), "Tax & café\ntwo &no\n");
        assert_eq!(unzip(&packed, "content.xml"), None);
        for cut in [0, 10, packed.len() / 2, packed.len() - 5] {
            assert_eq!(unzip(&packed[..cut], "word/document.xml"), None);
        }
        assert_eq!(
            kind(Path::new("/a/B.DOCX")),
            Kind::Zipped("word/document.xml")
        );
        assert_eq!(kind(Path::new("/a/b.md")), Kind::Plain);
    }
}
