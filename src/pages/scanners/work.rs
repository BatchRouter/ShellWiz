//! What runs in the background for the page, and where its results go.
use super::native::{self, Order, Stop, Watch};
use super::pdf::{self, Sheet};
use eframe::egui::ColorImage;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The longest side of the picture of "Look first" on the screen.
const PREVIEW: u32 = 1000;

pub enum Done {
    Looked(Result<ColorImage, Stop>),
    /// The first file that was written, and how many.
    Saved(Result<(PathBuf, usize), Stop>),
    Added(Result<Vec<Sheet>, Stop>),
}

fn failed(text: &str) -> Stop {
    Stop::Failed(text.into())
}

fn read(path: &Path) -> Result<Vec<u8>, Stop> {
    std::fs::read(path).map_err(|_| failed("The scan could not be read."))
}

pub fn look(order: &Order, watch: &Arc<Watch>) -> Done {
    Done::Looked(native::scan(order, watch).and_then(|sheets| {
        let file = sheets
            .files
            .first()
            .ok_or_else(|| failed("Nothing was scanned."))?;
        let picture = image::load_from_memory(&read(file)?)
            .map_err(|_| failed("The scan could not be read."))?
            .thumbnail(PREVIEW, PREVIEW)
            .into_rgba8();
        let size = [picture.width() as usize, picture.height() as usize];
        Ok(ColorImage::from_rgba_unmultiplied(size, picture.as_raw()))
    }))
}

fn pack(files: &[PathBuf], dpi: u32) -> Result<Vec<Sheet>, Stop> {
    files
        .iter()
        .map(|file| {
            pdf::sheet(&read(file)?, dpi).map_err(|_| failed("The scan could not be read."))
        })
        .collect()
}

/// Writes under a name that no file has yet.
pub fn save(folder: &Path, name: &str, end: &str, bytes: &[u8]) -> Result<PathBuf, Stop> {
    let no = || failed("The scan could not be saved in that folder.");
    std::fs::create_dir_all(folder).map_err(|_| no())?;
    for number in 1..1000 {
        let path = match number {
            1 => folder.join(format!("{name}.{end}")),
            _ => folder.join(format!("{name} {number}.{end}")),
        };
        let mut file = match std::fs::File::create_new(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(no()),
        };
        if file.write_all(bytes).is_err() {
            // Half a file is worse than none, and this one is ours.
            let _ = std::fs::remove_file(&path);
            return Err(no());
        }
        return Ok(path);
    }
    Err(no())
}

pub fn scan(order: &Order, watch: &Arc<Watch>, folder: &Path, as_pdf: bool) -> Done {
    Done::Saved(native::scan(order, watch).and_then(|sheets| {
        let name = native::stamp();
        if as_pdf {
            let pages = pack(&sheets.files, order.resolution.unwrap_or(100))?;
            let path = save(folder, &name, "pdf", &pdf::write(&pages))?;
            return Ok((path, pages.len()));
        }
        let mut first = None;
        for file in &sheets.files {
            let path = save(folder, &name, "png", &read(file)?)?;
            first.get_or_insert(path);
        }
        let first = first.ok_or_else(|| failed("Nothing was scanned."))?;
        Ok((first, sheets.files.len()))
    }))
}

pub fn add(order: &Order, watch: &Arc<Watch>) -> Done {
    Done::Added(
        native::scan(order, watch)
            .and_then(|sheets| pack(&sheets.files, order.resolution.unwrap_or(100))),
    )
}

pub fn finish(pages: &[Sheet], folder: &Path) -> Done {
    let written = save(folder, &native::stamp(), "pdf", &pdf::write(pages));
    Done::Saved(written.map(|path| (path, pages.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_is_there_is_never_written_over() {
        let folder =
            std::env::temp_dir().join(format!("shellwiz-scan-test-{}", std::process::id()));
        let first = save(&folder, "Scan", "png", b"one").unwrap();
        let second = save(&folder, "Scan", "png", b"two").unwrap();
        assert_eq!(first.file_name().unwrap(), "Scan.png");
        assert_eq!(second.file_name().unwrap(), "Scan 2.png");
        assert_eq!(std::fs::read(first).unwrap(), b"one");
        std::fs::remove_dir_all(folder).unwrap();
    }
}
