//! The switch for our open and save window in other apps: the two small files
//! that tell the desktop portal about it, and a third that starts a stand-in
//! when no taskbar answers. `portals.conf(5)` says where the portal looks. It
//! reads one file only, so ours starts as a copy of the one it read before.
//!
//! Before version 1.21 the portal reads the file that describes a window only
//! from the system's folders, where the package puts it.
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

pub const NAME: &str = "org.freedesktop.impl.portal.desktop.wiz";
const KEY: &str = "org.freedesktop.impl.portal.FileChooser";
const MADE: &str = "# wiz:made ";
const WAS: &str = "# wiz:was ";
const ADDED: &str = "# wiz:added";
const GROUP: &str = "# wiz:group";
/// The first line of the files that are wholly ours.
const OURS: &str = "# wiz\n";
const USUAL: &str = "org.freedesktop.impl.portal.desktop.gtk";
/// The same as `packaging/linux/wiz.portal`.
const PORTAL: &str = "# wiz\n[portal]\nDBusName=org.freedesktop.impl.portal.desktop.wiz\n\
                      Interfaces=org.freedesktop.impl.portal.FileChooser;\n";

pub struct Places {
    /// The folders of configuration files, the first one the person's own.
    config: Vec<PathBuf>,
    /// The data folders, the first one the person's own.
    data: Vec<PathBuf>,
    /// Such as `x-cinnamon`.
    desktops: Vec<String>,
}

fn list(name: &str, usual: &str) -> Vec<PathBuf> {
    let value = env::var_os(name).filter(|value| !value.is_empty());
    env::split_paths(&value.unwrap_or_else(|| usual.into()))
        .filter(|folder| folder.is_absolute())
        .collect()
}

pub fn places() -> Option<Places> {
    let own = |name: &str, under: &str| {
        shellwiz::native::absolute(name).or_else(|| Some(env::home_dir()?.join(under)))
    };
    let mut config = vec![own("XDG_CONFIG_HOME", ".config")?];
    config.extend(list("XDG_CONFIG_DIRS", "/etc/xdg"));
    config.push("/etc".into());
    let mut data = vec![own("XDG_DATA_HOME", ".local/share")?];
    data.extend(list("XDG_DATA_DIRS", "/usr/local/share:/usr/share"));
    data.push("/usr/share".into());
    let desktops = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktops = desktops
        .split(':')
        .filter(|name| !name.is_empty() && !name.contains('/'))
        .map(str::to_ascii_lowercase)
        .collect();
    Some(Places {
        config,
        data,
        desktops,
    })
}

impl Places {
    /// The file the portal reads: the first one there is.
    fn read_by_the_portal(&self) -> Option<PathBuf> {
        let names: Vec<String> = self
            .desktops
            .iter()
            .map(|desktop| format!("{desktop}-portals.conf"))
            .chain(["portals.conf".into()])
            .collect();
        let folders = self.config.iter().chain(&self.data);
        folders
            .flat_map(|folder| {
                let folder = folder.join("xdg-desktop-portal");
                names.iter().map(move |name| folder.join(name))
            })
            .find(|file| file.is_file())
    }

    /// The person's own file for this desktop, which is read before all others.
    fn target(&self) -> PathBuf {
        let name = match self.desktops.first() {
            Some(desktop) => format!("{desktop}-portals.conf"),
            None => "portals.conf".into(),
        };
        self.config[0].join("xdg-desktop-portal").join(name)
    }

    fn portal_file(&self) -> PathBuf {
        self.data[0].join("xdg-desktop-portal/portals/wiz.portal")
    }

    fn service_file(&self) -> PathBuf {
        let folder = self.data[0].join("dbus-1/services");
        folder.join(format!("{NAME}.service"))
    }
}

fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |sum, byte| {
        (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The value of a key in the group `[preferred]`, and the number of its line.
fn preferred<'a>(lines: &[&'a str], wanted: &str) -> Option<(usize, &'a str)> {
    let mut inside = false;
    for (at, line) in lines.iter().enumerate() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[preferred]";
        } else if inside
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == wanted
        {
            return Some((at, value.trim()));
        }
    }
    None
}

/// The backends a configuration names for file windows, ours left out.
fn backends(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let value = preferred(&lines, KEY).or_else(|| preferred(&lines, "default"));
    let names = value.map_or("", |(_, value)| value).split(';');
    names
        .map(str::trim)
        .filter(|name| !matches!(*name, "" | "wiz" | "none"))
        .map(str::to_owned)
        .collect()
}

/// The configuration with our window first for files, and what was there kept
/// in a comment.
fn with_ours(base: &str) -> String {
    let mut lines: Vec<String> = base.lines().map(str::to_owned).collect();
    if lines
        .iter()
        .any(|line| line.starts_with(WAS) || line == ADDED)
    {
        return base.to_owned();
    }
    let mut others = backends(base);
    if others.is_empty() {
        others.push("gtk".into());
    }
    let ours = format!("{KEY}=wiz;{};", others.join(";"));
    let found = preferred(&base.lines().collect::<Vec<_>>(), KEY).map(|(at, _)| at);
    let group = lines.iter().position(|line| line.trim() == "[preferred]");
    match (found, group) {
        (Some(at), _) => {
            let was = format!("{WAS}{}", lines[at]);
            lines.splice(at..=at, [was, ours]);
        }
        (None, Some(at)) => drop(lines.splice(at + 1..at + 1, [ADDED.into(), ours])),
        (None, None) => lines.extend([GROUP.into(), "[preferred]".into(), ADDED.into(), ours]),
    }
    lines.join("\n") + "\n"
}

/// Takes our lines away again. A line the person has changed since stays.
fn without_ours(text: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut lines = text.lines().peekable();
    let ours = |line: &&str| line.starts_with(&format!("{KEY}=wiz;"));
    while let Some(line) = lines.next() {
        if line == GROUP {
            lines.next_if(|line| *line == "[preferred]");
        } else if line == ADDED {
            lines.next_if(ours);
        } else if let Some(was) = line.strip_prefix(WAS) {
            if lines.next_if(ours).is_some() {
                kept.push(was);
            }
        } else {
            kept.push(line);
        }
    }
    let mut text = kept.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

fn text(file: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes through a new file, so a reader never sees half of one.
fn write(file: &Path, content: &str) -> io::Result<()> {
    let folder = file.parent().ok_or(io::ErrorKind::NotFound)?;
    fs::create_dir_all(folder)?;
    let new = file.with_extension("wiz-new");
    fs::write(&new, content)?;
    // A link of the person, such as into a folder of settings, stays a link.
    let place = fs::canonicalize(file).unwrap_or_else(|_| file.to_owned());
    fs::rename(&new, &place).or_else(|_| fs::write(&place, content))
}

/// A file of this name that someone else wrote stays as it is.
fn write_ours(file: &Path, content: &str) -> io::Result<()> {
    match text(file)? {
        Some(there) if !there.starts_with(OURS) => Err(io::ErrorKind::AlreadyExists.into()),
        Some(there) if there == content => Ok(()),
        _ => write(file, content),
    }
}

fn remove_ours(file: &Path) -> io::Result<()> {
    if text(file)?.is_some_and(|there| there.starts_with(OURS)) {
        fs::remove_file(file)?;
    }
    Ok(())
}

/// Whether the portal of this computer would find our window.
pub fn can(places: &Places) -> bool {
    let installed = places.data.iter().skip(1).any(|folder| {
        folder
            .join("xdg-desktop-portal/portals/wiz.portal")
            .is_file()
    });
    installed || reads_own_folders()
}

fn reads_own_folders() -> bool {
    ["/usr/libexec", "/usr/lib", "/usr/lib/xdg-desktop-portal"]
        .iter()
        .map(|folder| Path::new(folder).join("xdg-desktop-portal"))
        .find(|program| program.is_file())
        .and_then(|program| {
            std::process::Command::new(program)
                .arg("--version")
                .output()
                .ok()
        })
        .is_some_and(|said| new_enough(&String::from_utf8_lossy(&said.stdout)))
}

/// From a line such as `xdg-desktop-portal 1.20.0`.
fn new_enough(said: &str) -> bool {
    let version = said.split_whitespace().last().unwrap_or_default();
    let mut parts = version.split('.').map(|part| part.parse::<u32>().ok());
    matches!((parts.next().flatten(), parts.next().flatten()), (Some(major), Some(minor))
        if (major, minor) >= (1, 21))
}

pub fn is_on(places: &Places) -> bool {
    let target = text(&places.target()).ok().flatten().unwrap_or_default();
    let ours = |line: &str| line.starts_with(&format!("{KEY}=wiz;"));
    target.lines().any(ours)
}

/// The activation file, so a call finds someone even without a taskbar.
pub fn stand_in(places: &Places, program: &Path) -> io::Result<()> {
    let program = program.to_str().ok_or(io::ErrorKind::InvalidData)?;
    if program.contains(['"', '\\', '\n']) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let content =
        format!("{OURS}[D-BUS Service]\nName={NAME}\nExec=\"{program}\" --old-file-window\n");
    write_ours(&places.service_file(), &content)
}

pub fn on(places: &Places, program: &Path) -> io::Result<()> {
    stand_in(places, program)?;
    write_ours(&places.portal_file(), PORTAL)?;
    let target = places.target();
    let (base, made) = match text(&target)? {
        Some(own) => (own, false),
        None => {
            let read = places.read_by_the_portal();
            let base = read.map(fs::read_to_string).transpose()?;
            (base.unwrap_or_else(|| "[preferred]\n".into()), true)
        }
    };
    let mut content = with_ours(&base);
    if content == base {
        return Ok(());
    }
    if made {
        content = format!("{MADE}{:x}\n{content}", hash(&content));
    }
    write(&target, &content)
}

pub fn off(places: &Places) -> io::Result<()> {
    let target = places.target();
    if let Some(there) = text(&target)? {
        let made = there
            .strip_prefix(MADE)
            .and_then(|rest| rest.split_once('\n'));
        match made {
            // Untouched since we made it.
            Some((sum, body)) if sum == format!("{:x}", hash(body)) => fs::remove_file(&target)?,
            Some((_, body)) => write(&target, &without_ours(body))?,
            None if there != without_ours(&there) => write(&target, &without_ours(&there))?,
            None => {}
        }
    }
    // The stand-in stays until `tidy`: the portal that runs now goes on asking
    // for our window until the next sign-in.
    remove_ours(&places.portal_file())
}

/// Takes the stand-in away, once the switch has been off since the last start.
pub fn tidy(places: &Places) -> io::Result<()> {
    remove_ours(&places.service_file())
}

/// The D-Bus name of the window apps got before ours.
pub fn old_backend(places: &Places) -> String {
    let configuration = places
        .read_by_the_portal()
        .and_then(|file| fs::read_to_string(file).ok())
        .unwrap_or_default();
    let folders: Vec<PathBuf> = places
        .data
        .iter()
        .map(|folder| folder.join("xdg-desktop-portal/portals"))
        .collect();
    let mut names = backends(&configuration);
    if names.iter().any(|name| name == "*") {
        let files = folders
            .iter()
            .filter_map(|folder| fs::read_dir(folder).ok());
        names = files
            .flatten()
            .flatten()
            .filter_map(|file| {
                let name = file.file_name().into_string().ok()?;
                name.strip_suffix(".portal").map(str::to_owned)
            })
            .filter(|name| name != "wiz")
            .collect();
        names.sort();
    }
    let offers = |name: &String| {
        let portal = folders
            .iter()
            .find_map(|folder| fs::read_to_string(folder.join(format!("{name}.portal"))).ok())?;
        let value = |wanted: &str| {
            let mut lines = portal.lines().filter_map(|line| line.split_once('='));
            let (_, value) = lines.find(|(key, _)| key.trim() == wanted)?;
            Some(value.trim().to_owned())
        };
        let interfaces = value("Interfaces")?;
        interfaces
            .split(';')
            .any(|one| one == KEY)
            .then(|| value("DBusName"))?
    };
    names
        .iter()
        .find_map(offers)
        .unwrap_or_else(|| USUAL.into())
}

#[cfg(test)]
#[path = "portal_setup_tests.rs"]
mod tests;
