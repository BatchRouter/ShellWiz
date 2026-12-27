//! What the Settings pages ask the running desktop and its system services.
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::os::fd::FromRawFd;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::OwnedValue;

/// A stuck service must not hold up a page for longer than this.
const LIMIT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    Cinnamon,
    Gnome,
    Kde,
    Other,
}

pub fn desktop() -> Desktop {
    desktop_from(&std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default())
}

/// The value is a list, such as `ubuntu:GNOME`.
fn desktop_from(current: &str) -> Desktop {
    for name in current.split(':') {
        match name.to_ascii_lowercase().as_str() {
            "cinnamon" | "x-cinnamon" => return Desktop::Cinnamon,
            "gnome" => return Desktop::Gnome,
            "kde" => return Desktop::Kde,
            _ => {}
        }
    }
    Desktop::Other
}

pub fn wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland")
}

/// Runs `gsettings` with a time limit. Its output is small enough to read after exit.
fn gsettings(arguments: &[&str]) -> Result<String, String> {
    let mut child = Command::new("gsettings")
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not run gsettings. {error}"))?;
    let deadline = Instant::now() + LIMIT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(3)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(result.map_or_else(
                    |error| format!("Could not wait for gsettings. {error}"),
                    |_| "The desktop settings did not answer in time.".into(),
                ));
            }
        }
    };
    let mut text = String::new();
    let pipe: Option<&mut dyn Read> = if status.success() {
        child.stdout.as_mut().map(|pipe| pipe as _)
    } else {
        child.stderr.as_mut().map(|pipe| pipe as _)
    };
    if let Some(pipe) = pipe {
        let _ = pipe.read_to_string(&mut text);
    }
    let text = text.trim().to_owned();
    if status.success() {
        Ok(text)
    } else {
        Err(text)
    }
}

/// Whether the installed desktop has this setting. Schemas do not change while running.
pub fn has_key(schema: &'static str, key: &str) -> bool {
    static KEYS: OnceLock<Mutex<HashMap<&'static str, String>>> = OnceLock::new();
    let mut known = KEYS.get_or_init(Mutex::default).lock().unwrap();
    listed(&mut known, schema, key, || {
        gsettings(&["list-keys", schema])
    })
}

/// A failed call is not kept, so a slow start does not hide settings for good.
fn listed(
    known: &mut HashMap<&'static str, String>,
    schema: &'static str,
    key: &str,
    list: impl FnOnce() -> Result<String, String>,
) -> bool {
    if !known.contains_key(schema)
        && let Ok(keys) = list()
    {
        known.insert(schema, keys);
    }
    known
        .get(schema)
        .is_some_and(|keys| keys.lines().any(|line| line == key))
}

/// The value without the type and quotes that `gsettings get` prints around it.
pub fn get(schema: &str, key: &str) -> Result<String, String> {
    gsettings(&["get", schema, key]).map(|value| plain(&value).to_owned())
}

pub fn plain(value: &str) -> &str {
    let value = value.split_once(' ').map_or(value, |(kind, rest)| {
        if kind.starts_with("uint") || kind.starts_with("int") {
            rest
        } else {
            value
        }
    });
    value.trim_matches('\'')
}

/// Goes back to the value the desktop came with.
pub fn reset(schema: &str, key: &str) -> Result<(), String> {
    gsettings(&["reset", schema, key]).map(drop)
}

/// Waits for changes and hands over each one as `key: value`. Returns when the
/// tool stops, so call this on a thread of its own.
pub fn watch(schema: &str, key: Option<&str>, mut changed: impl FnMut(&str)) {
    use std::{
        io::{BufRead, BufReader},
        os::unix::process::CommandExt,
        process::{Command, Stdio},
    };
    let mut monitor = Command::new("gsettings");
    monitor
        .args(["monitor", schema])
        .args(key)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // SAFETY: prctl only sets a flag of the new process. It then ends with us.
    unsafe {
        monitor.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    let Ok(mut monitor) = monitor.spawn() else {
        return;
    };
    // Something may have changed before the monitor listened.
    changed("");
    if let Some(changes) = monitor.stdout.take() {
        for line in BufReader::new(changes).lines().map_while(Result::ok) {
            changed(&line);
        }
    }
    let _ = monitor.wait();
}

/// A text as `gsettings set` wants it.
pub fn text(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('\'');
    for letter in value.chars() {
        match letter {
            '\'' | '\\' => quoted.extend(['\\', letter]),
            '\n' => quoted.push_str("\\n"),
            letter => quoted.push(letter),
        }
    }
    quoted.push('\'');
    quoted
}

/// The text inside the quotes that `gsettings` prints around a string.
pub fn unquote(printed: &str) -> Option<String> {
    let printed = printed.trim_end_matches('\n');
    let quote = printed.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    let inside = printed.strip_prefix(quote)?.strip_suffix(quote)?;
    let mut out = String::new();
    let mut chars = inside.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            'u' => code(&mut chars, 4)?,
            'U' => code(&mut chars, 8)?,
            other => other,
        });
    }
    Some(out)
}

fn code(chars: &mut std::str::Chars<'_>, digits: usize) -> Option<char> {
    let hex: String = chars.take(digits).collect();
    char::from_u32(u32::from_str_radix(&hex, 16).ok()?)
}

/// The strings of a list as `gsettings` prints it, such as `['a', 'b']`.
pub fn strings(printed: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = printed;
    while let Some(start) = rest.find(['\'', '"']) {
        rest = &rest[start..];
        let quote = rest.as_bytes()[0];
        let mut escaped = false;
        let end = rest.bytes().skip(1).position(|byte| {
            let end = byte == quote && !escaped;
            escaped = byte == b'\\' && !escaped;
            end
        });
        let Some(end) = end else { break };
        let (text, after) = rest.split_at(end + 2);
        found.extend(unquote(text));
        rest = after;
    }
    found
}

/// A list of strings as `gsettings set` wants it.
pub fn list(items: &[String]) -> String {
    if items.is_empty() {
        // An empty list does not say what it is a list of.
        return "@as []".into();
    }
    let items: Vec<_> = items.iter().map(|item| text(item)).collect();
    format!("[{}]", items.join(", "))
}

/// Everything in one schema and the ones below it, as `gsettings` prints it:
/// `schema key` and the value.
pub fn all(schema: &str) -> HashMap<String, String> {
    gsettings(&["list-recursively", schema])
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (schema, rest) = line.split_once(' ')?;
            let (key, value) = rest.split_once(' ')?;
            Some((format!("{schema} {key}"), value.to_owned()))
        })
        .collect()
}

pub fn set(schema: &str, key: &str, value: &str) -> Result<(), String> {
    gsettings(&["set", schema, key, value]).map(drop)
}

/// Runs a system tool and returns what it printed. The text is always English,
/// so pages can read it. Never waits longer than `limit`.
pub fn run(program: &str, arguments: &[&str], limit: Duration) -> Result<String, String> {
    run_with(program, arguments, None, limit)
}

/// Like [`run`], and hands `input` to the tool. Use this for secrets, because
/// other programs can read arguments.
///
/// What goes in and out is kept in private files. Pipes would close when this
/// program ends, and stop a tool in the middle of its work.
pub fn run_with(
    program: &str,
    arguments: &[&str],
    input: Option<&[u8]>,
    limit: Duration,
) -> Result<String, String> {
    let failed = |error| format!("Could not start {program}. {error}");
    let (output, output_end) = private_file(&[]).map_err(failed)?;
    let (errors, errors_end) = private_file(&[]).map_err(failed)?;
    let input = match input {
        Some(input) => private_file(input).map_err(failed)?.1.into(),
        None => Stdio::null(),
    };
    let mut child = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .stdin(input)
        .stdout(output_end)
        .stderr(errors_end)
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => format!("{program} is not installed."),
            _ => failed(error),
        })?;
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
            _ => {
                // One that runs as administrator cannot be stopped from here,
                // so nothing waits for its end.
                let _ = child.kill();
                std::thread::spawn(move || child.wait());
                return Err(format!("{program} did not finish in time."));
            }
        }
    };
    let output = contents(output);
    if status.success() {
        return Ok(output);
    }
    // pkexec uses these when the person cancels or may not do this.
    if program == "pkexec" && matches!(status.code(), Some(126 | 127)) {
        return Err(NO_PERMISSION.into());
    }
    let errors = contents(errors);
    let reason = [errors.trim(), output.trim()]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or("It gave no reason.")
        .to_owned();
    Err(reason)
}

/// Runs a system tool with administrator rights. The system asks for the
/// password. `program` must be a full path, or `pkexec` takes the first one of
/// that name on the person's own `PATH`.
pub fn run_as_admin(program: &str, arguments: &[&str]) -> Result<String, String> {
    let arguments: Vec<_> = std::iter::once(program)
        .chain(arguments.iter().copied())
        .collect();
    run("pkexec", &arguments, Duration::from_secs(600))
}

/// A file in memory that has no name, and a second handle for the tool. It
/// holds `bytes` and is read from the start.
fn private_file(bytes: &[u8]) -> std::io::Result<(File, File)> {
    // SAFETY: the name ends with a zero, and a new descriptor has no other owner.
    let mut file = unsafe {
        let new = libc::memfd_create(c"tool".as_ptr(), libc::MFD_CLOEXEC);
        if new < 0 {
            return Err(std::io::Error::last_os_error());
        }
        File::from_raw_fd(new)
    };
    file.write_all(bytes)?;
    file.rewind()?;
    let tool = file.try_clone()?;
    Ok((file, tool))
}

fn contents(mut file: File) -> String {
    let mut bytes = Vec::new();
    let _ = file.rewind().and_then(|()| file.read_to_end(&mut bytes));
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Writes a whole file or nothing, so a full disk cannot leave half of one. A
/// link stays, and the file it points at is written.
pub fn save_file(path: &Path, text: &str) -> std::io::Result<()> {
    let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut draft = real.clone().into_os_string();
    draft.push(".new");
    let draft = PathBuf::from(draft);
    let written = std::fs::write(&draft, text)
        .and_then(|()| match std::fs::metadata(&real) {
            Ok(old) => std::fs::set_permissions(&draft, old.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|()| std::fs::rename(&draft, &real));
    if written.is_err() {
        let _ = std::fs::remove_file(&draft);
    }
    written
}

/// Lets the person choose a file. `None` when they cancel. `patterns` are
/// file names such as `*.png`. Blocks until then, so call it from a job.
pub fn pick_file(title: &str, kind: &str, patterns: &[&str]) -> Result<Option<PathBuf>, String> {
    let title = format!("--title={title}");
    let filter = format!("--file-filter={kind} | {}", patterns.join(" "));
    let picked = Command::new("zenity")
        .args(["--file-selection", &title, &filter])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "No window for choosing files is installed.".to_owned())?;
    let path = String::from_utf8_lossy(&picked.stdout);
    let path = path.trim_end_matches('\n');
    Ok((picked.status.success() && !path.is_empty()).then(|| path.into()))
}

fn connect(
    cache: &Mutex<Option<Connection>>,
    builder: fn() -> zbus::Result<Builder<'static>>,
) -> zbus::Result<Connection> {
    let mut cache = cache.lock().unwrap();
    if let Some(connection) = cache.as_ref() {
        return Ok(connection.clone());
    }
    let connection = builder()?.method_timeout(LIMIT).build()?;
    *cache = Some(connection.clone());
    Ok(connection)
}

pub fn system_bus() -> zbus::Result<Connection> {
    static BUS: Mutex<Option<Connection>> = Mutex::new(None);
    connect(&BUS, Builder::system)
}

/// For changes that can wait for a password.
pub fn asking_bus() -> zbus::Result<Connection> {
    Builder::system()?
        .method_timeout(Duration::from_secs(300))
        .build()
}

const NO_PERMISSION: &str = "Nothing changed, because the system did not get permission.";

/// Whether nobody offers the service that was asked.
pub fn missing(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(name, _, _)
        if name.ends_with(".ServiceUnknown") || name.ends_with(".NameHasNoOwner"))
}

/// Why a system service did not make a change.
pub fn refused(error: &zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(name, _, _)
            if [
                "AccessDenied",
                "AuthFailed",
                "InteractiveAuthorizationRequired",
            ]
            .iter()
            .any(|reason| name.contains(reason)) =>
        {
            NO_PERMISSION.into()
        }
        zbus::Error::MethodError(_, Some(detail), _) => detail.clone(),
        error => error.to_string(),
    }
}

pub fn session_bus() -> zbus::Result<Connection> {
    static BUS: Mutex<Option<Connection>> = Mutex::new(None);
    connect(&BUS, Builder::session)
}

pub type Properties = HashMap<String, OwnedValue>;

pub fn properties(
    bus: &Connection,
    service: &str,
    path: &str,
    interface: &str,
) -> zbus::Result<Properties> {
    bus.call_method(
        Some(service),
        path,
        Some("org.freedesktop.DBus.Properties"),
        "GetAll",
        &(interface,),
    )?
    .body()
    .deserialize()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charge {
    Charging,
    PluggedIn,
    OnBattery,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
    pub percent: Option<u8>,
    pub charge: Charge,
}

/// The computer's own battery. Mice and headsets do not count.
pub fn battery() -> Option<Battery> {
    upower().unwrap_or_else(|_| from_supplies(&supplies(Path::new("/sys/class/power_supply"))))
}

/// UPower's display device combines every battery that powers the computer.
fn upower() -> zbus::Result<Option<Battery>> {
    const SERVICE: &str = "org.freedesktop.UPower";
    let bus = system_bus()?;
    let device = properties(
        &bus,
        SERVICE,
        "/org/freedesktop/UPower/devices/DisplayDevice",
        "org.freedesktop.UPower.Device",
    )?;
    let number = |name: &str| {
        device
            .get(name)
            .and_then(|value| value.downcast_ref::<u32>().ok())
    };
    let present = device
        .get("IsPresent")
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false);
    // 2 is a battery and 3 an uninterruptible supply.
    if !present || !matches!(number("Type"), Some(2 | 3)) {
        return Ok(None);
    }
    let percent = device
        .get("Percentage")
        .and_then(|value| value.downcast_ref::<f64>().ok());
    let charge = match number("State") {
        Some(1) => Charge::Charging,
        // Full, or held below full while on the charger.
        Some(4 | 5) => Charge::PluggedIn,
        Some(2 | 6) => Charge::OnBattery,
        _ => Charge::Unknown,
    };
    Ok(Some(Battery {
        percent: percent.map(|percent| percent.clamp(0.0, 100.0).round() as u8),
        charge,
    }))
}

/// One entry of `/sys/class/power_supply`.
#[derive(Default)]
struct Supply {
    kind: String,
    scope: String,
    status: String,
    capacity: Option<u8>,
    online: bool,
}

fn supplies(root: &Path) -> Vec<Supply> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| {
            let read = |name: &str| {
                std::fs::read_to_string(entry.path().join(name))
                    .map(|text| text.trim().to_owned())
                    .unwrap_or_default()
            };
            Supply {
                kind: read("type"),
                scope: read("scope"),
                status: read("status"),
                capacity: read("capacity").parse().ok(),
                online: read("online") == "1",
            }
        })
        .collect()
}

fn from_supplies(supplies: &[Supply]) -> Option<Battery> {
    let batteries = supplies
        .iter()
        .filter(|supply| supply.kind == "Battery" && supply.scope != "Device")
        .collect::<Vec<_>>();
    if batteries.is_empty() {
        return None;
    }
    let levels = batteries
        .iter()
        .filter_map(|battery| battery.capacity.map(|level| u32::from(level.min(100))))
        .collect::<Vec<_>>();
    let percent = (!levels.is_empty())
        .then(|| (levels.iter().sum::<u32>() as f32 / levels.len() as f32).round() as u8);
    let any = |status: &str| batteries.iter().any(|battery| battery.status == status);
    let mains = supplies
        .iter()
        .any(|supply| supply.kind == "Mains" && supply.online);
    let charge = if any("Charging") {
        Charge::Charging
    } else if any("Discharging") {
        Charge::OnBattery
    } else if mains || any("Full") || any("Not charging") {
        Charge::PluggedIn
    } else {
        Charge::Unknown
    };
    Some(Battery { percent, charge })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_names_come_from_a_colon_separated_list() {
        assert_eq!(desktop_from("X-Cinnamon"), Desktop::Cinnamon);
        assert_eq!(desktop_from("ubuntu:GNOME"), Desktop::Gnome);
        assert_eq!(desktop_from("KDE"), Desktop::Kde);
        assert_eq!(desktop_from("XFCE"), Desktop::Other);
        assert_eq!(desktop_from(""), Desktop::Other);
    }

    #[test]
    fn a_failed_lookup_is_tried_again() {
        let mut known = HashMap::new();
        let late = || Err("no answer".to_owned());
        assert!(!listed(&mut known, "a", "b", late));
        assert!(listed(&mut known, "a", "b", || Ok("b".into())));
        assert!(listed(&mut known, "a", "b", late));
    }

    #[test]
    fn texts_are_quoted_for_gsettings() {
        assert_eq!(text("plain"), "'plain'");
        assert_eq!(text(r"it's a \ b"), r"'it\'s a \\ b'");
    }

    #[test]
    fn a_tool_returns_its_text_or_its_reason() {
        let second = Duration::from_secs(5);
        assert_eq!(run("printf", &["a b"], second), Ok("a b".into()));
        assert_eq!(
            run_with("cat", &[], Some(b"typed"), second),
            Ok("typed".into())
        );
        assert_eq!(
            run("sh", &["-c", "echo why >&2; exit 3"], second),
            Err("why".into())
        );
        assert_eq!(
            run("no-such-tool", &[], second),
            Err("no-such-tool is not installed.".into())
        );
        // A pipe would stop a tool as soon as this program ends.
        let files = "[ ! -p /dev/stdin ] && [ ! -p /dev/stdout ] && [ ! -p /dev/stderr ]";
        assert!(run_with("sh", &["-c", files], Some(b"typed"), second).is_ok());
        // Nothing waits for a program that a tool leaves running.
        let start = Instant::now();
        assert_eq!(
            run("sh", &["-c", "sleep 3 & echo a"], second),
            Ok("a\n".into())
        );
        assert!(start.elapsed() < Duration::from_secs(2));
        // More than a pipe holds must not block.
        let typed = vec![b'a'; 300_000];
        let long = run_with("sh", &["-c", "sleep 0.1; cat"], Some(&typed), second).unwrap();
        assert_eq!(long.len(), 300_000);
        let long = run("sh", &["-c", "yes | head -c 300000"], second).unwrap();
        assert_eq!(long.len(), 300_000);
        assert!(run("sleep", &["5"], Duration::from_millis(50)).is_err());
    }

    #[test]
    fn printed_values_lose_their_type_and_quotes() {
        assert_eq!(plain("uint32 900"), "900");
        assert_eq!(plain("-0.5"), "-0.5");
        assert_eq!(plain("'rgba'"), "rgba");
        assert_eq!(plain("true"), "true");
    }

    fn supply(kind: &str, scope: &str, status: &str, capacity: Option<u8>) -> Supply {
        Supply {
            kind: kind.into(),
            scope: scope.into(),
            status: status.into(),
            capacity,
            online: false,
        }
    }

    #[test]
    fn a_desktop_computer_ignores_mouse_and_headset_batteries() {
        let mouse = supply("Battery", "Device", "Discharging", Some(40));
        let mains = supply("Mains", "", "", None);
        assert_eq!(from_supplies(&[mouse, mains]), None);
    }

    #[test]
    fn two_laptop_batteries_are_averaged() {
        let mut mains = supply("Mains", "", "", None);
        mains.online = true;
        let held = supply("Battery", "", "Not charging", Some(100));
        let full = supply("Battery", "", "Full", Some(89));
        assert_eq!(
            from_supplies(&[mains, held, full]),
            Some(Battery {
                percent: Some(95),
                charge: Charge::PluggedIn
            })
        );
        let draining = supply("Battery", "", "Discharging", None);
        assert_eq!(
            from_supplies(&[draining]),
            Some(Battery {
                percent: None,
                charge: Charge::OnBattery
            })
        );
    }

    #[test]
    fn a_file_is_saved_whole_and_a_link_stays() {
        let folder = std::env::temp_dir().join(format!("save-file-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (file, link) = (folder.join("a"), folder.join("b"));
        std::fs::write(&file, "old").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        save_file(&link, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2);
        assert!(save_file(&folder.join("none/c"), "x").is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
