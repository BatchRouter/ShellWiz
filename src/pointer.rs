//! Our own mouse pointer. The system keeps it, so every app shows it, and the
//! one from before comes back when ours is no longer wanted.
use shellwiz_pictures::pointer::Colors;
use std::sync::{Mutex, PoisonError};

#[cfg_attr(target_os = "linux", path = "linux/pointer.rs")]
#[cfg_attr(windows, path = "pointer/windows.rs")]
#[cfg_attr(not(any(target_os = "linux", windows)), path = "pointer/none.rs")]
mod native;

#[cfg(target_os = "linux")]
pub use native::{choose_other, end_trial, session_env};

type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Dark,
    Light,
}

impl Kind {
    pub fn colors(self, accent: Rgb) -> Colors {
        let (dark, light) = ([16, 22, 31], [250; 3]);
        let (body, edge) = match self {
            Self::Dark => (dark, light),
            Self::Light => (light, dark),
        };
        Colors { body, edge, accent }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }
}

const OURS: &str = "Wiz-";

/// Programs keep a pointer they have read, so each set of colors has a name.
fn name(kind: Kind, [r, g, b]: Rgb) -> String {
    format!("{OURS}{}-{r:02x}{g:02x}{b:02x}", kind.word())
}

fn kind_of(name: &str) -> Option<Kind> {
    let (word, color) = name.strip_prefix(OURS)?.split_once('-')?;
    let known = color.len() == 6 && color.bytes().all(|b| b.is_ascii_hexdigit());
    [Kind::Dark, Kind::Light]
        .into_iter()
        .find(|kind| known && kind.word() == word)
}

#[derive(Clone, Default)]
pub struct Status {
    pub ours: Option<Kind>,
    /// The name of the one that is used when it is not ours, and all there are.
    #[cfg(target_os = "linux")]
    pub others: Option<(String, Vec<String>)>,
}

/// `None` where it cannot be chosen.
pub fn read() -> Option<Status> {
    native::read()
}

/// The accent that is chosen now, also for those who do not draw.
fn accent() -> Rgb {
    let product = wiz_ui::theme::read().ok().flatten();
    let look = wiz_ui::theme::read_look().unwrap_or_default();
    let palette = look.palette(product.unwrap_or(wiz_ui::Product::ShellWiz));
    let [r, g, b, _] = palette.accent.to_array();
    [r, g, b]
}

/// Ours, or the one from before again.
pub fn choose(kind: Option<Kind>) -> Result<(), String> {
    native::choose(kind.map(|kind| (kind, accent())))
}

/// Gives ours the accent of the desktop, also when that changes.
pub fn follow(accent: Rgb) {
    static LAST: Mutex<Option<Rgb>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if last.replace(accent) == Some(accent) {
        return;
    }
    std::thread::spawn(move || {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(kind) = read().and_then(|status| status.ours) else {
            return;
        };
        if let Err(error) = native::choose(Some((kind, accent))) {
            crate::log(&format!("The mouse pointer: {error}"));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_names_are_ours() {
        for kind in [Kind::Dark, Kind::Light] {
            assert_eq!(kind_of(&name(kind, [1, 0xab, 255])), Some(kind));
        }
        for other in [
            "Wiz-dark-",
            "Wiz-dark-12345g",
            "Wiz-1234abcd",
            "Adwaita",
            "",
        ] {
            assert_eq!(kind_of(other), None, "{other}");
        }
    }
}
