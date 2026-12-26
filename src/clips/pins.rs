//! The pinned entries on disk. Only the person can read the file.

use super::{
    Copied,
    list::{Content, MOST, PICTURE_MOST, PICTURES_MOST},
};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const TEXT: u8 = b't';
const PNG: u8 = b'p';

pub fn path() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join("clipboard-pins"))
}

/// Each entry is its kind, its length and its bytes.
pub fn save(path: &Path, pinned: &[Content]) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let beside = path.with_extension("new");
    // One that was left over could have other rights.
    let _ = fs::remove_file(&beside);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&beside)?;
    for content in pinned {
        let (kind, bytes) = match content {
            Content::Text(text) => (TEXT, text.as_bytes()),
            Content::Picture(picture) => (PNG, picture.png.as_slice()),
        };
        file.write_all(&[kind])?;
        file.write_all(&(bytes.len() as u32).to_le_bytes())?;
        file.write_all(bytes)?;
    }
    file.sync_all()?;
    drop(file);
    fs::rename(&beside, path)
}

/// What can be read of it. A damaged end is left out.
pub fn load(path: &Path) -> Vec<Copied> {
    // The most that can ever be saved.
    const LONGEST: u64 = (PICTURES_MOST + MOST * (1 << 20)) as u64 + 1024;
    let mut data = Vec::new();
    let read = fs::File::open(path).and_then(|file| file.take(LONGEST).read_to_end(&mut data));
    if read.is_err() {
        return Vec::new();
    }
    parse(&data)
}

fn parse(mut data: &[u8]) -> Vec<Copied> {
    let mut found = Vec::new();
    while found.len() < MOST {
        let Some((&[kind, a, b, c, d], rest)) = data.split_first_chunk() else {
            break;
        };
        let length = u32::from_le_bytes([a, b, c, d]) as usize;
        let Some((bytes, rest)) = rest.split_at_checked(length) else {
            break;
        };
        data = rest;
        match kind {
            TEXT => found.extend(String::from_utf8(bytes.to_vec()).ok().map(Copied::Text)),
            PNG if length <= PICTURE_MOST => found.push(Copied::Png(bytes.to_vec())),
            _ => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::{super::list::tests::*, *};

    fn words(found: Vec<Copied>) -> Vec<String> {
        let found = found.into_iter();
        found
            .map(|one| match one {
                Copied::Text(text) => text,
                Copied::Png(png) => format!("png {}", png.len()),
            })
            .collect()
    }

    #[test]
    fn pins_come_back_after_a_restart_and_only_the_person_reads_them() {
        let folder = std::env::temp_dir().join(format!("wiz-clips-{}", std::process::id()));
        let file = folder.join("pins");
        save(&file, &[text("kept\nlines"), picture(5, 1)]).unwrap();
        assert_eq!(words(load(&file)), ["kept\nlines", "png 5"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        save(&file, &[]).unwrap();
        assert!(load(&file).is_empty());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_damaged_file_gives_what_is_whole() {
        let data = [TEXT, 2, 0, 0, 0, b'h', b'i', TEXT, 9, 0, 0, 0, b'x'];
        assert_eq!(words(parse(&data)), ["hi"]);
        assert!(parse(&[PNG, 1]).is_empty());
    }
}
