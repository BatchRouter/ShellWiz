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
/// The parts of an SVG. Detailed icons have a few thousand.
const MAX_NODES: u32 = 100_000;
/// Patterns, masks and similar parts can use each other in a long chain.
const MAX_SHARED: usize = 256;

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

/// Draws an SVG, also a compressed one, so its longest side is `edge` pixels.
/// It never opens other files, whatever the SVG asks for.
pub fn draw(bytes: &[u8], edge: u32) -> Option<Art> {
    use resvg::{tiny_skia, usvg};
    let mut unpacked = Vec::new();
    let text = if bytes.starts_with(&[0x1f, 0x8b]) {
        // A small compressed file can hold any amount of text.
        flate2::read::GzDecoder::new(bytes)
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut unpacked)
            .ok()?;
        &unpacked
    } else {
        bytes
    };
    if text.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    let limits = usvg::roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: MAX_NODES,
        ..Default::default()
    };
    let text = std::str::from_utf8(text).ok()?;
    // Each use of an entity makes another copy of its text.
    if text.contains("<!ENTITY") && text.len() * text.matches('&').count() > MAX_FILE_BYTES as usize
    {
        return None;
    }
    let document = usvg::roxmltree::Document::parse_with_options(text, limits).ok()?;
    let shared = ["pattern", "clipPath", "mask", "marker", "filter"];
    let parts = document.descendants();
    if parts
        .filter(|part| shared.contains(&part.tag_name().name()))
        .count()
        > MAX_SHARED
    {
        return None;
    }
    let options = usvg::Options {
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _| None),
            resolve_string: Box::new(|_, _| None),
        },
        ..Default::default()
    };
    let tree = usvg::Tree::from_xmltree(&document, &options).ok()?;
    let size = tree.size();
    let scale = edge as f32 / size.width().max(size.height());
    let width = (size.width() * scale).round().max(1.0) as u32;
    let height = (size.height() * scale).round().max(1.0) as u32;
    let transform = tiny_skia::Transform::from_scale(scale, scale);
    if !drawable(tree.root(), transform, &mut { MAX_NODES }) {
        return None;
    }
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some((pixmap.take(), [width as usize, height as usize]))
}

/// Whether drawing stays small. It follows shared parts each time they are
/// used, like the renderer, which gives each pattern a picture of its own.
fn drawable(
    group: &resvg::usvg::Group,
    transform: resvg::tiny_skia::Transform,
    left: &mut u32,
) -> bool {
    use resvg::{tiny_skia::Transform, usvg};
    let transform = transform.pre_concat(group.transform());
    let mut clip = group.clip_path();
    while let Some(part) = clip {
        if !drawable(part.root(), transform.pre_concat(part.transform()), left) {
            return false;
        }
        clip = part.clip_path();
    }
    let mut mask = group.mask();
    while let Some(part) = mask {
        if !drawable(part.root(), transform, left) {
            return false;
        }
        mask = part.mask();
    }
    let effects = group
        .filters()
        .iter()
        .flat_map(|filter| filter.primitives());
    for effect in effects {
        let fits = match effect.kind() {
            usvg::filter::Kind::Turbulence(noise) => noise.num_octaves() <= 16,
            usvg::filter::Kind::Image(image) => drawable(image.root(), transform, left),
            _ => true,
        };
        if !fits {
            return false;
        }
    }
    group.children().iter().all(|node| {
        if *left == 0 {
            return false;
        }
        *left -= 1;
        let path = match node {
            usvg::Node::Group(group) => return drawable(group, transform, left),
            usvg::Node::Path(path) => path,
            _ => return true,
        };
        let paints = [
            path.fill().map(|fill| fill.paint()),
            path.stroke().map(|stroke| stroke.paint()),
        ];
        paints.into_iter().flatten().all(|paint| {
            let usvg::Paint::Pattern(pattern) = paint else {
                return true;
            };
            let (x, y) = transform.pre_concat(pattern.transform()).get_scale();
            let (width, height) = (pattern.rect().width() * x, pattern.rect().height() * y);
            width.max(height) <= MAX_EDGE as f32
                && drawable(pattern.root(), Transform::from_scale(x, y), left)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn svg(inside: &str) -> String {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">{inside}</svg>"#)
    }

    fn packed(text: &str) -> Vec<u8> {
        let mut packer = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        packer.write_all(text.as_bytes()).unwrap();
        packer.finish().unwrap()
    }

    #[test]
    fn an_svg_opens_no_other_file() {
        // The picture it names is an SVG that would fill everything with red.
        let other = std::env::temp_dir().join(format!("shellwiz-other-{}.svg", std::process::id()));
        fs::write(&other, svg(r#"<rect width="10" height="10" fill="red"/>"#)).unwrap();
        let image = format!(
            r#"<image href="{}" width="10" height="10"/>"#,
            other.display()
        );
        let (pixels, _) = draw(svg(&image).as_bytes(), 8).unwrap();
        fs::remove_file(other).unwrap();
        assert!(pixels.iter().all(|&byte| byte == 0));
    }

    #[test]
    fn a_compressed_svg_has_a_limit() {
        let red = r#"<rect width="10" height="10" fill="red"/>"#;
        let small = packed(&svg(red));
        assert_eq!(draw(&small, 8).unwrap().0[..4], [255, 0, 0, 255]);
        let large = packed(&svg(
            &(red.to_owned() + &" ".repeat(MAX_FILE_BYTES as usize))
        ));
        assert!(large.len() < 100_000);
        assert!(draw(&large, 8).is_none());
    }

    #[test]
    fn an_svg_has_a_size_and_a_number_of_parts() {
        let part = r#"<rect width="1" height="1"/>"#;
        assert!(draw(svg(&part.repeat(1000)).as_bytes(), 8).is_some());
        assert!(draw(svg(&part.repeat(MAX_NODES as usize)).as_bytes(), 8).is_none());
        let mut nested = r#"<g id="a0"><rect width="1" height="1"/></g>"#.to_owned();
        for level in 1..10 {
            let again = format!(r##"<use href="#a{}"/>"##, level - 1).repeat(10);
            nested += &format!(r#"<g id="a{level}">{again}</g>"#);
        }
        assert!(draw(svg(&nested).as_bytes(), 8).is_none());
        let huge = r#"<svg xmlns="http://www.w3.org/2000/svg" width="1e30" height="1e30"/>"#;
        assert_eq!(draw(huge.as_bytes(), 8).unwrap().1, [8, 8]);
    }

    #[test]
    fn shared_parts_of_an_svg_have_limits() {
        let pattern = |size: &str, inside: &str| {
            let units = r#"patternUnits="userSpaceOnUse""#;
            format!(
                r##"<pattern id="p" width="{size}" height="{size}" {units}>{inside}</pattern>
                <rect width="9" height="9" fill="url(#p)"/>"##
            )
        };
        let part = r#"<rect width="9" height="9"/>"#;
        assert!(draw(svg(&pattern("2", part)).as_bytes(), 8).is_some());
        assert!(draw(svg(&pattern("1e6", part)).as_bytes(), 8).is_none());
        let mut chain = String::new();
        for link in 0..3000 {
            let next = link + 1;
            chain +=
                &format!(r##"<clipPath id="c{link}" clip-path="url(#c{next})">{part}</clipPath>"##);
        }
        chain += r##"<rect width="9" height="9" clip-path="url(#c0)"/>"##;
        assert!(draw(svg(&chain).as_bytes(), 8).is_none());
        // Each clip uses the one before it twice.
        let mut twice = format!(r#"<clipPath id="c0">{part}</clipPath>"#);
        for link in 1..20 {
            let clipped = format!(
                r##"<rect width="9" height="9" clip-path="url(#c{})"/>"##,
                link - 1
            );
            twice += &format!(r#"<clipPath id="c{link}">{clipped}{clipped}</clipPath>"#);
        }
        twice += r##"<rect width="9" height="9" clip-path="url(#c19)"/>"##;
        assert!(draw(svg(&twice).as_bytes(), 8).is_none());
        let entity = |length: usize| {
            let uses = r#"<g id="&a;"/>"#.repeat(100);
            format!(
                r#"<!DOCTYPE svg [<!ENTITY a "{}">]>{}"#,
                "x".repeat(length),
                svg(&uses)
            )
        };
        assert!(draw(entity(10).as_bytes(), 8).is_some());
        assert!(draw(entity(100_000).as_bytes(), 8).is_none());
        let noise = |octaves: u32| {
            svg(&format!(
                r##"<filter id="f"><feTurbulence baseFrequency=".1" numOctaves="{octaves}"/>
                </filter><rect width="9" height="9" filter="url(#f)"/>"##
            ))
        };
        assert!(draw(noise(4).as_bytes(), 8).is_some());
        assert!(draw(noise(1_000_000).as_bytes(), 8).is_none());
    }

    /// Checks the limits against the icons of this computer:
    /// `cargo test --lib every_installed_svg -- --ignored --nocapture`
    #[test]
    #[ignore = "reads all icons of this computer"]
    fn every_installed_svg_still_draws() {
        let mut folders = vec![PathBuf::from("/usr/share")];
        let (mut drawn, mut slowest) = (0, std::time::Duration::ZERO);
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    folders.push(path);
                } else if icon_file(&path).is_some_and(|(_, vector)| vector) && path.is_file() {
                    let start = std::time::Instant::now();
                    if load(&path, 64).is_none() {
                        println!("{} does not draw", path.display());
                    }
                    slowest = slowest.max(start.elapsed());
                    drawn += 1;
                }
            }
        }
        println!("{drawn} files, the slowest took {slowest:?}");
    }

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
