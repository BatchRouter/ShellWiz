//! App icons, found the freedesktop Icon Theme way and decoded at a size that
//! stays sharp on high-DPI screens.
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

/// Premultiplied RGBA and its width and height.
pub type Art = (Vec<u8>, [usize; 2]);

const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_EDGE: u32 = 2048;

struct Candidate {
    size: u32,
    vector: bool,
    path: PathBuf,
}

impl Candidate {
    /// Prefer enough pixels, then the closest size, then a vector image.
    fn rank(&self, edge: u32) -> (bool, u32, bool) {
        (self.size < edge, self.size.abs_diff(edge), !self.vector)
    }
}

#[derive(Default)]
struct Theme {
    inherits: Vec<String>,
    icons: HashMap<String, Vec<Candidate>>,
}

impl Theme {
    fn load(base: &[PathBuf], name: &str, edge: u32) -> Self {
        let mut theme = Self::default();
        let Some(index) = base
            .iter()
            .find_map(|folder| fs::read_to_string(folder.join(name).join("index.theme")).ok())
        else {
            return theme;
        };
        let groups = groups(&index);
        let listed = |key: &str| {
            groups
                .get("Icon Theme")
                .and_then(|group| group.get(key))
                .copied()
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
        };
        theme.inherits = listed("Inherits").map(str::to_owned).collect();
        for directory in listed("Directories").chain(listed("ScaledDirectories")) {
            let Some(group) = groups.get(directory) else {
                continue;
            };
            let number = |key: &str, default: u32| {
                group
                    .get(key)
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(default)
            };
            let size = number("Size", 0);
            let scale = number("Scale", 1);
            let size = if group.get("Type") == Some(&"Scalable") {
                edge.clamp(
                    number("MinSize", size),
                    number("MaxSize", size).max(number("MinSize", size)),
                )
            } else {
                size
            }
            .saturating_mul(scale);
            for folder in base {
                let Ok(files) = fs::read_dir(folder.join(name).join(directory)) else {
                    continue;
                };
                for file in files.flatten() {
                    let path = file.path();
                    if let Some((stem, vector)) = icon_file(&path) {
                        theme
                            .icons
                            .entry(stem.to_owned())
                            .or_default()
                            .push(Candidate { size, vector, path });
                    }
                }
            }
        }
        theme
    }
}

/// The name of a supported image file and whether it scales.
fn icon_file(path: &Path) -> Option<(&str, bool)> {
    let vector = match path.extension()?.to_str()? {
        "svg" | "svgz" => true,
        "png" => false,
        _ => return None,
    };
    Some((path.file_stem()?.to_str()?, vector))
}

fn groups(text: &str) -> HashMap<&str, HashMap<&str, &str>> {
    let mut groups: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    let mut current = "";
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            current = name;
        } else if !line.starts_with('#')
            && let Some((key, value)) = line.split_once('=')
        {
            groups
                .entry(current)
                .or_default()
                .insert(key.trim_end(), value.trim_start());
        }
    }
    groups
}

pub struct Icons {
    /// Folders that hold themes, most important first.
    base: Vec<PathBuf>,
    /// Folders with loose images.
    loose: Vec<PathBuf>,
    theme: String,
    edge: u32,
    loaded: HashMap<String, Theme>,
}

impl Icons {
    pub fn new(base: Vec<PathBuf>, loose: Vec<PathBuf>, theme: String, edge: u32) -> Self {
        Self {
            base,
            loose,
            theme,
            edge,
            loaded: HashMap::new(),
        }
    }

    /// The file for an icon name: the chosen theme and what it inherits, then
    /// `hicolor`, then loose images.
    pub fn find(&mut self, name: &str) -> Option<PathBuf> {
        // Some entries wrongly include the file type in the name.
        let name = [".png", ".svg", ".xpm"]
            .iter()
            .find_map(|end| name.strip_suffix(end))
            .unwrap_or(name);
        let mut queue = VecDeque::from([self.theme.clone()]);
        let mut seen = HashSet::from(["hicolor".to_owned()]);
        let mut hicolor = false;
        loop {
            let theme = match queue.pop_front() {
                Some(theme) => {
                    if !seen.insert(theme.clone()) {
                        continue;
                    }
                    theme
                }
                None if !hicolor => {
                    hicolor = true;
                    "hicolor".to_owned()
                }
                None => break,
            };
            let loaded = self
                .loaded
                .entry(theme.clone())
                .or_insert_with(|| Theme::load(&self.base, &theme, self.edge));
            if let Some(best) = loaded
                .icons
                .get(name)
                .and_then(|found| found.iter().min_by_key(|c| c.rank(self.edge)))
            {
                return Some(best.path.clone());
            }
            queue.extend(loaded.inherits.iter().cloned());
        }
        self.loose.iter().find_map(|folder| {
            ["svg", "png"]
                .iter()
                .map(|kind| folder.join(format!("{name}.{kind}")))
                .find(|path| path.is_file())
        })
    }
}

static ICONS: Mutex<Option<Icons>> = Mutex::new(None);

/// Forget folder listings after apps are installed or removed.
pub fn forget() {
    *ICONS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

/// Artwork for a desktop entry's `Icon` value. Call this on a worker thread.
pub fn art(icon: &str, edge: u32) -> Option<Art> {
    if icon.is_empty() {
        return None;
    }
    let path = if icon.starts_with('/') {
        PathBuf::from(icon)
    } else {
        ICONS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get_or_insert_with(|| system_icons(edge))
            .find(icon)?
    };
    load(&path, edge)
}

fn system_icons(edge: u32) -> Icons {
    let data = super::data_dirs();
    let mut base: Vec<_> = std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".icons"))
        .into_iter()
        .collect();
    base.extend(data.iter().map(|folder| folder.join("icons")));
    let mut loose = base.clone();
    loose.extend(data.iter().map(|folder| folder.join("pixmaps")));
    loose.push("/usr/share/pixmaps".into());
    Icons::new(base, loose, current_theme(), edge)
}

/// The icon theme the running desktop uses.
fn current_theme() -> String {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let answer = |program: &str, arguments: &[&str]| {
        let mut command = Command::new(program);
        command.args(arguments);
        // The answer is kept for the whole session, so a busy sign-in may take its time.
        let output = super::run(command, Duration::from_secs(10), 4096, || false).ok()?;
        let text = String::from_utf8(output.stdout).ok()?;
        let name = text.trim().trim_matches('\'').to_owned();
        (output.code == Some(0) && !name.is_empty()).then_some(name)
    };
    let chosen = if desktop.contains("kde") {
        crate::native::settings_base()
            .and_then(|folder| fs::read_to_string(folder.join("kdeglobals")).ok())
            .and_then(|text| Some(groups(&text).get("Icons")?.get("Theme")?.to_string()))
    } else if desktop.contains("xfce") {
        answer(
            "xfconf-query",
            &["-c", "xsettings", "-p", "/Net/IconThemeName"],
        )
    } else {
        let schema = if desktop.contains("cinnamon") {
            "org.cinnamon.desktop.interface"
        } else if desktop.contains("mate") {
            "org.mate.interface"
        } else {
            "org.gnome.desktop.interface"
        };
        answer("gsettings", &["get", schema, "icon-theme"])
    };
    chosen.unwrap_or_else(|| "hicolor".into())
}

/// Decodes a PNG, or draws an SVG so its longest side is `edge` pixels.
pub fn load(path: &Path, edge: u32) -> Option<Art> {
    let (_, vector) = icon_file(path)?;
    // Only ordinary files: a pipe or device would never finish.
    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    if vector {
        return draw(&bytes, edge);
    }
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    reader.limits(limits);
    let image = reader.decode().ok()?.into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let mut rgba = image.into_raw();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
        }
    }
    Some((rgba, size))
}

fn draw(bytes: &[u8], edge: u32) -> Option<Art> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = edge as f32 / size.width().max(size.height());
    let width = (size.width() * scale).round().max(1.0) as u32;
    let height = (size.height() * scale).round().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    Some((pixmap.take(), [width as usize, height as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_follows_the_theme_chain_and_prefers_sharp_images() {
        let root = std::env::temp_dir().join(format!("shellwiz-icons-{}", std::process::id()));
        let index = |inherits: &str| {
            format!(
                "[Icon Theme]\nInherits={inherits}\nDirectories=16,128,any\n[16]\nSize=16\n[128]\nSize=128\n[any]\nSize=48\nType=Scalable\nMinSize=8\nMaxSize=512\n"
            )
        };
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="5"><rect width="10" height="5" fill="red"/></svg>"#;
        for (theme, inherits) in [("mine", "parent"), ("parent", "mine"), ("hicolor", "")] {
            for folder in ["16", "128", "any"] {
                fs::create_dir_all(root.join(theme).join(folder)).unwrap();
            }
            fs::write(root.join(theme).join("index.theme"), index(inherits)).unwrap();
        }
        let put = |file: &str| fs::write(root.join(file), svg).unwrap();
        put("mine/16/small.png");
        put("mine/16/both.png");
        put("mine/128/both.png");
        put("mine/128/scales.png");
        put("mine/any/scales.svg");
        put("parent/128/inherited.png");
        put("hicolor/128/small.png");
        put("hicolor/128/last.png");
        put("loose.svg");
        let mut icons = Icons::new(vec![root.clone()], vec![root.clone()], "mine".into(), 80);
        let mut find = |name: &str| {
            icons
                .find(name)
                .map(|path| path.strip_prefix(&root).unwrap().display().to_string())
        };
        // The theme's own icon beats a larger one further down the chain.
        assert_eq!(find("small").unwrap(), "mine/16/small.png");
        assert_eq!(find("both.png").unwrap(), "mine/128/both.png");
        assert_eq!(find("scales").unwrap(), "mine/any/scales.svg");
        assert_eq!(find("inherited").unwrap(), "parent/128/inherited.png");
        assert_eq!(find("last").unwrap(), "hicolor/128/last.png");
        assert_eq!(find("loose").unwrap(), "loose.svg");
        assert_eq!(find("missing"), None);

        let (pixels, size) = load(&root.join("loose.svg"), 80).unwrap();
        assert_eq!(size, [80, 40]);
        assert_eq!(pixels[..4], [255, 0, 0, 255]);
        assert!(load(&root.join("mine/16/small.png"), 80).is_none());
        fs::remove_dir_all(&root).unwrap();
    }
}
