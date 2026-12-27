//! Dark or light, and the accent color from the picture on the desktop.
//!
//! The choices are options of the shell. What follows from them is in the file
//! that all Wiz apps read, so the taskbar keeps that one right.
use crate::model::{Appearance, Brightness};
use eframe::egui::{Color32, Context, ecolor::Hsva};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use wiz_ui::{Look, Product, theme, watch::Files};

/// Whether it is light with these choices, at this hour.
pub fn light(options: &Appearance, hour: u16) -> bool {
    match options.brightness {
        Brightness::Dark => false,
        Brightness::Light => true,
        Brightness::Day => between(options.light_from, options.light_until, hour),
        Brightness::System => system_is_light(),
    }
}

/// Also right for a day that ends after midnight.
fn between(from: u8, until: u8, hour: u16) -> bool {
    let (from, until) = (u16::from(from), u16::from(until));
    if from <= until {
        (from..until).contains(&hour)
    } else {
        hour >= from || hour < until
    }
}

/// The look that these options lead to now. `before` has what they say nothing
/// about: high contrast, and an accent that somebody chose.
pub fn wanted(options: &Appearance, before: Look) -> Look {
    let picture = || read(&picture_file()?);
    Look {
        light: light(options, shellwiz::native::local_time().hour),
        accent: options
            .accent_from_picture
            .then(picture)
            .flatten()
            .or(before.accent),
        ..before
    }
}

/// Keeps the look right in the taskbar. It only acts when what it wants has
/// changed, so it never takes back what was just chosen in Settings.
#[derive(Default)]
pub struct Follow {
    last: Option<(bool, Option<Color32>)>,
    picture: Option<(Files, Option<Color32>)>,
}

impl Follow {
    pub fn run(&mut self, ctx: &Context, options: &Appearance) {
        #[cfg(windows)]
        if options.accent_from_picture || options.see_through {
            system_picture::follow(ctx);
        }
        let picture = if options.accent_from_picture {
            self.picture(ctx)
        } else {
            self.picture = None;
            None
        };
        let now = (light(options, shellwiz::native::local_time().hour), picture);
        if self.last.replace(now) == Some(now) {
            return;
        }
        // Settings may just have saved something that is not drawn here yet.
        let before = theme::read_look().unwrap_or_else(|_| theme::look(ctx));
        let look = Look {
            light: now.0,
            accent: picture.or(before.accent),
            ..before
        };
        if look == before {
            return;
        }
        if let Err(error) = theme::write_look(look) {
            crate::log(&format!("The look was not saved: {error}"));
        }
        theme::apply_look(ctx, Product::ShellWiz, look);
    }

    fn picture(&mut self, ctx: &Context) -> Option<Color32> {
        let path = picture_file()?;
        let (files, color) = self.picture.get_or_insert_with(|| {
            let files = Files::new(ctx, vec![path.clone()]);
            (files, read(&path))
        });
        if files.changed() {
            *color = read(&path);
        }
        *color
    }
}

/// Holds the color of the picture on the desktop. The program that draws the
/// picture writes it.
fn picture_file() -> Option<PathBuf> {
    Some(shellwiz::settings_dir()?.join("picture-color.txt"))
}

fn read(path: &Path) -> Option<Color32> {
    from_hex(fs::read_to_string(path).ok()?.trim())
}

/// `#82c9ff`, also without the sign or with three digits.
pub fn from_hex(text: &str) -> Option<Color32> {
    let digits = text.trim().trim_start_matches('#');
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let value = u32::from_str_radix(digits, 16).ok()?;
    let [r, g, b] = match digits.len() {
        3 => [8, 4, 0].map(|at| (value >> at & 15) as u8 * 17),
        6 => [16, 8, 0].map(|at| (value >> at & 255) as u8),
        _ => return None,
    };
    Some(Color32::from_rgb(r, g, b))
}

pub fn to_hex(color: Color32) -> String {
    let [r, g, b, _] = color.to_array();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Remembers the color of a new picture. Empty for one without colors.
pub fn keep_picture(pixels: &[Color32]) {
    let Some(path) = picture_file() else { return };
    let text = accent_of(pixels).map_or(String::new(), to_hex);
    if fs::read_to_string(&path).is_ok_and(|before| before == text) {
        return;
    }
    if let Err(error) = save(&path, text.as_bytes()) {
        crate::log(&format!("The color of the picture was not saved: {error}"));
    }
}

/// Replaces the whole file at once, because another program can read it at any
/// time.
pub fn save(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    wiz_base::save::replace(path, bytes)
}

/// [`save`] for what only the person may read. A file that came with wider
/// rights, such as from a copied folder, loses them first.
pub fn save_private(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    #[cfg(unix)]
    if fs::symlink_metadata(path).is_ok_and(|old| old.is_file()) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    wiz_base::save::replace_with(path, write)
}

/// How many pixels are looked at. More do not change the answer.
const LOOKS: usize = 20_000;
const HUES: usize = 24;

/// The color that a picture has most of, in the brightness of our accents.
/// Nothing for a gray one.
pub fn accent_of(pixels: &[Color32]) -> Option<Color32> {
    // An odd step, so that it does not follow the columns.
    let step = (pixels.len() / LOOKS).max(1) | 1;
    let mut found = [0_f32; HUES];
    let mut seen = 0_f32;
    for pixel in pixels.iter().step_by(step) {
        seen += 1.;
        let color = Hsva::from(*pixel);
        // Nearly black and nearly gray ones have a hue that nobody sees.
        if color.v > 0.15 && color.s > 0.2 {
            found[(color.h * HUES as f32) as usize % HUES] += color.s * color.v;
        }
    }
    // A color between two steps counts for both.
    let around = |at: usize| {
        let [before, after] = [(at + HUES - 1) % HUES, (at + 1) % HUES];
        [(before, -1_f32), (at, 0.), (after, 1.)]
    };
    let much = |at: usize| around(at).map(|(at, _)| found[at]).iter().sum::<f32>();
    let most = (0..HUES).max_by(|a, b| much(*a).total_cmp(&much(*b)))?;
    let weight = much(most);
    if weight <= seen * 0.01 {
        return None;
    }
    let off = around(most).map(|(at, side)| found[at] * side);
    let hue = (most as f32 + 0.5 + off.iter().sum::<f32>() / weight) / HUES as f32;
    Some(Hsva::new(hue.rem_euclid(1.), 0.5, 1., 1.).into())
}

#[cfg(not(windows))]
fn system_is_light() -> bool {
    false
}

#[cfg(windows)]
fn system_is_light() -> bool {
    use windows_sys::{
        Win32::{
            Foundation::ERROR_SUCCESS,
            System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
        },
        w,
    };
    let (mut value, mut size) = (0_u32, size_of::<u32>() as u32);
    // SAFETY: `value` has room for the four bytes that `size` allows.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    result == ERROR_SUCCESS && value != 0
}

/// Windows draws its own desktop and keeps the picture on it in one file.
#[cfg(windows)]
mod system_picture {
    use super::*;
    use eframe::egui::ColorImage;
    use std::{cell::RefCell, thread};

    thread_local! {
        static WATCH: RefCell<Option<Files>> = const { RefCell::new(None) };
    }

    pub fn follow(ctx: &Context) {
        let Some(folder) = std::env::var_os("APPDATA") else {
            return;
        };
        let file = PathBuf::from(folder).join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
        WATCH.with_borrow_mut(|watch| {
            let first = watch.is_none();
            let files = watch.get_or_insert_with(|| Files::new(ctx, vec![file.clone()]));
            if files.changed() || first {
                thread::spawn(move || look(&file));
            }
        });
    }

    fn look(file: &Path) {
        let decoded = image::ImageReader::open(file)
            .and_then(|reader| reader.with_guessed_format())
            .map_err(image::ImageError::from)
            .and_then(|reader| reader.decode());
        match decoded {
            Ok(picture) => {
                let small = picture.thumbnail(200, 200).to_rgb8();
                let size = [small.width() as usize, small.height() as usize];
                let small = ColorImage::from_rgb(size, small.as_raw());
                keep_picture(&small.pixels);
                let displays = crate::displays::all().unwrap_or_default();
                crate::depth::soft::keep(displays.iter().map(|display| {
                    let area = &display.bounds;
                    ([area.left, area.top, area.right, area.bottom], &small)
                }));
            }
            Err(error) => crate::log(&format!("The desktop picture was not read: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hours_of_a_day() {
        assert!(!between(7, 19, 6) && between(7, 19, 7) && between(7, 19, 18));
        assert!(!between(7, 19, 19) && !between(7, 7, 7));
        // Until two at night.
        assert!(between(10, 2, 23) && between(10, 2, 1) && !between(10, 2, 2));
    }

    #[test]
    fn a_color_is_read_as_people_write_it() {
        let sky = Color32::from_rgb(0x82, 0xc9, 0xff);
        for text in ["#82c9ff", "82C9FF", " #82c9ff "] {
            assert_eq!(from_hex(text), Some(sky), "{text}");
        }
        assert_eq!(from_hex("#fa0"), Some(Color32::from_rgb(255, 170, 0)));
        for text in ["", "#", "#82c9f", "blue", "#+2c9ff", "#ééé"] {
            assert_eq!(from_hex(text), None, "{text}");
        }
        assert_eq!(to_hex(sky), "#82c9ff");
    }

    #[test]
    fn a_picture_gives_the_color_it_has_most_of() {
        let picture = |parts: &[(usize, [u8; 3])]| {
            let pixels = parts.iter().flat_map(|&(count, [r, g, b])| {
                std::iter::repeat_n(Color32::from_rgb(r, g, b), count)
            });
            pixels.collect::<Vec<_>>()
        };
        // A forest with much gray sky and one red coat.
        let forest = picture(&[
            (6000, [180, 184, 188]),
            (3000, [40, 110, 50]),
            (60, [220, 30, 30]),
        ]);
        let found = accent_of(&forest).unwrap();
        assert!(found.g() > found.r() && found.g() > found.b(), "{found:?}");
        // Red lies at both ends of the circle of hues.
        let red = accent_of(&picture(&[(500, [200, 20, 30]), (500, [200, 30, 20])])).unwrap();
        assert!(red.r() == 255 && red.g().abs_diff(red.b()) < 12, "{red:?}");
        assert_eq!(accent_of(&picture(&[(900, [90, 92, 91])])), None);
        assert_eq!(accent_of(&[]), None);
    }

    #[test]
    fn the_options_change_only_what_they_are_about() {
        let own = Look {
            contrast: true,
            accent: from_hex("#fa0"),
            ..Look::default()
        };
        let options = Appearance {
            brightness: Brightness::Light,
            ..Appearance::default()
        };
        assert_eq!(wanted(&options, own), Look { light: true, ..own });
        assert_eq!(wanted(&Appearance::default(), own), own);
    }
}
