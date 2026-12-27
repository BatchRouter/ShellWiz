//! Shared services for ShellWiz and its installer.
#[cfg_attr(target_os = "linux", path = "linux/catalog.rs")]
pub mod catalog;
pub mod entry;
#[cfg(windows)]
#[path = "windows/fetched.rs"]
pub mod fetched;
#[cfg_attr(target_os = "linux", path = "linux/signin.rs")]
pub mod signin;
#[cfg(target_os = "linux")]
pub use filewiz::choose;
pub use filewiz::{files, ops_probe};
pub use keywiz;
mod logo_pixels;
pub mod renew;

#[cfg_attr(target_os = "linux", path = "linux/base.rs")]
#[cfg_attr(windows, path = "native_base.rs")]
pub mod native;

/// Wall clock time in the user's time zone. `weekday` counts from Sunday.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u16,
    pub day: u16,
    pub weekday: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
}

/// Where ShellWiz keeps its own preferences.
pub fn settings_dir() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(trial) = native::trial() {
        return Some(trial.join("settings"));
    }
    native::settings_base().map(|base| base.join("ShellWiz"))
}

/// The name of the person who is signed in.
pub fn person() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(native::person)
}

pub fn configure_ui(context: &eframe::egui::Context, isolated: bool) {
    if isolated {
        wiz_ui::configure_product_local(context, wiz_ui::Product::ShellWiz);
    } else {
        wiz_ui::configure_product(context, wiz_ui::Product::ShellWiz);
    }
}

/// The operating system's name in shared text.
pub const OS: &str = if cfg!(windows) { "Windows" } else { "Linux" };

/// Where `log` writes. One older file sits beside it, named `.old.log`.
pub fn log_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "linux")]
    return native::log_folder().map(|folder| folder.join("ShellWiz.log"));
    #[cfg(not(target_os = "linux"))]
    Some(std::env::temp_dir().join("ShellWiz-prototype.log"))
}

const MAX_LOG: u64 = 1024 * 1024;

/// Puts a long log aside as the one older file.
fn keep_log_short(path: &std::path::Path) {
    if std::fs::metadata(path).is_ok_and(|file| file.len() > MAX_LOG)
        && let Err(error) = std::fs::rename(path, path.with_extension("old.log"))
    {
        // The log is what could not be kept short, so it cannot say so.
        eprintln!("ShellWiz: the log stays long: {error}");
    }
}

pub fn log(message: &str) {
    use std::io::Write;
    #[cfg(target_os = "linux")]
    let file = native::log_file();
    #[cfg(not(target_os = "linux"))]
    let file = log_path().and_then(|path| {
        keep_log_short(&path);
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .ok()
    });
    if let Some(mut f) = file {
        let time = native::local_time();
        let line = format!(
            "{:02}:{:02}:{:02}  [{}] {}\n",
            time.hour,
            time.minute,
            time.second,
            std::process::id(),
            message
        );
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn save_screenshot(path: &str, image: &eframe::egui::ColorImage) -> std::io::Result<()> {
    std::fs::create_dir_all("evidence")?;
    let f = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(
        std::io::BufWriter::new(f),
        image.width() as u32,
        image.height() as u32,
    );
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(std::io::Error::other)?;
    let bytes = image
        .pixels
        .iter()
        .flat_map(|x| x.to_array())
        .collect::<Vec<_>>();
    w.write_image_data(&bytes).map_err(std::io::Error::other)?;
    w.finish().map_err(std::io::Error::other)
}

pub fn desktop_icon() -> eframe::egui::IconData {
    eframe::egui::IconData {
        rgba: logo_pixels::pixels(),
        width: 64,
        height: 64,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_lock_file_has_the_revisions_that_were_asked_for() {
        let lock = include_str!("../Cargo.lock");
        let pins: Vec<_> = lock
            .lines()
            .filter_map(|line| {
                line.split_once("?rev=")?
                    .1
                    .trim_end_matches('"')
                    .split_once('#')
            })
            .collect();
        assert!(!pins.is_empty());
        for (asked, taken) in pins {
            assert_eq!(asked, taken);
        }
    }
}
