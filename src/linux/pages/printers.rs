//! Printers, through the command line tools of CUPS.
use crate::control;
use std::path::Path;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(10);
/// Looking around the network and setting a printer up take longer.
const SLOW: Duration = Duration::from_secs(60);
const LONGEST_NAME: usize = 63;

const NO_SERVICE: &str = "This system has no printing service.";
/// The page finds and adds printers itself.
pub const SEARCHES: bool = true;
pub const HAS_OPTIONS: bool = true;

pub fn open_add_page() -> Result<(), String> {
    Ok(())
}

pub fn hold(_: &str, _: bool) -> Result<(), String> {
    Err("A single document cannot be paused from here.".into())
}

/// The default printer stays as chosen.
pub fn default_note() -> Option<&'static str> {
    None
}

const NOT_ALLOWED: &str = "Nothing changed, because your account may not manage printers.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Ready,
    Printing,
    /// With what the printer or its queue says about why.
    Paused(String),
    /// Only Windows says what is wrong with a printer that is not paused.
    #[allow(dead_code)]
    Trouble(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Printer {
    pub name: String,
    pub status: Status,
    /// Turns new documents away.
    pub rejecting: bool,
    pub default: bool,
    /// Made by the system when it saw the printer, so it can come back.
    pub automatic: bool,
    /// The list is for those who may manage printers, so this stays false.
    pub needs_permission: bool,
    pub uri: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    /// What `cancel` takes, such as `Office-12`.
    pub id: String,
    pub printer: String,
    pub number: u32,
    pub size: String,
    pub since: String,
    /// `None` where a single document cannot be paused from here.
    pub paused: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub printers: Vec<Printer>,
    pub jobs: Vec<Waiting>,
}

/// A printer that could be added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub uri: String,
    pub title: String,
    device_id: String,
}

/// The options people change often, by the names printer drivers use.
const OPTIONS: [(&str, &str); 3] = [
    ("PageSize", "Paper size"),
    ("Duplex", "Two-sided"),
    ("ColorModel", "Color"),
];

/// One option of a printer with what it can be set to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub key: &'static str,
    pub title: &'static str,
    pub values: Vec<String>,
    pub current: String,
}

/// The administration tools live in `/usr/sbin`, which not every PATH has.
fn tool(name: &str, arguments: &[&str], limit: Duration) -> Result<String, String> {
    match control::run(name, arguments, limit) {
        Err(error) if error == format!("{name} is not installed.") => {
            control::run(&format!("/usr/sbin/{name}"), arguments, limit)
        }
        result => result,
    }
}

/// Why a tool did not do something, in plain words.
fn explain(error: &str) -> String {
    let says = |part: &str| error.contains(part);
    let sentence = if [
        "Forbidden",
        "Unauthorized",
        "Not authorized",
        "Password for",
    ]
    .into_iter()
    .any(says)
    {
        NOT_ALLOWED
    } else if says("Scheduler is not running") || says("Bad file descriptor") {
        "The printing service is not running."
    } else if says("did not finish in time") {
        "The printing service did not answer in time."
    } else if says("is not installed") {
        "This system is missing a printing tool."
    } else if says("Unable to query") || says("Unable to connect") {
        "The printer did not answer. Check that it is on and connected."
    } else {
        "The printing service could not do that."
    };
    sentence.to_owned()
}

fn change(tool_name: &str, arguments: &[&str]) -> Result<(), String> {
    tool(tool_name, arguments, SLOW)
        .map(drop)
        .map_err(|error| explain(&error))
}

/// `lpstat` fails instead of printing an empty list.
fn list(option: &str) -> Result<String, String> {
    match control::run("lpstat", &[option], LIMIT) {
        Err(error) if error.contains("No destinations added") => Ok(String::new()),
        result => result.map_err(|error| explain(&error)),
    }
}

pub fn read() -> Result<State, String> {
    let running = control::run("lpstat", &["-r"], LIMIT).map_err(|_| NO_SERVICE.to_owned())?;
    if running.contains("not running") {
        return Err("The printing service is not running.".into());
    }
    let mut printers = printers(&list("-p")?);
    let default = default_name(&list("-d")?);
    let devices = list("-v")?;
    let accepting = list("-a")?;
    for printer in &mut printers {
        printer.default = default.as_deref() == Some(&printer.name);
        printer.uri = uri_of(&devices, &printer.name);
        printer.automatic = printer.uri.starts_with("implicitclass:");
        printer.rejecting = rejecting(&accepting, &printer.name);
    }
    Ok(State {
        printers,
        jobs: jobs(&list("-o")?),
    })
}

/// `printer Name is idle.  enabled since ...`, with reasons indented below.
fn printers(text: &str) -> Vec<Printer> {
    let mut printers: Vec<Printer> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("printer ") {
            let Some((name, state)) = rest.split_once(' ') else {
                continue;
            };
            let status = if state.starts_with("disabled") {
                Status::Paused(String::new())
            } else if state.starts_with("now printing") {
                Status::Printing
            } else {
                Status::Ready
            };
            printers.push(Printer {
                name: name.to_owned(),
                status,
                rejecting: false,
                default: false,
                automatic: false,
                needs_permission: false,
                uri: String::new(),
            });
        } else if line.starts_with(['\t', ' '])
            && let Some(Printer {
                status: Status::Paused(reason),
                ..
            }) = printers.last_mut()
            && reason.is_empty()
        {
            // "Paused" is what the queue says when nobody gave a reason.
            let text = line.trim();
            if !matches!(text, "Paused" | "reason unknown") {
                *reason = text.to_owned();
            }
        }
    }
    printers
}

fn default_name(text: &str) -> Option<String> {
    let name = text.trim().strip_prefix("system default destination: ")?;
    Some(name.to_owned())
}

/// `device for Name: uri`
fn uri_of(devices: &str, name: &str) -> String {
    let prefix = format!("device for {name}: ");
    devices
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn rejecting(accepting: &str, name: &str) -> bool {
    let prefix = format!("{name} not accepting");
    accepting.lines().any(|line| line.starts_with(&prefix))
}

/// `Office-12   someone   2048   Thu 24 Dec 2026 ...`
fn jobs(text: &str) -> Vec<Waiting> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let id = words.next()?;
            let (printer, number) = id.rsplit_once('-')?;
            let _owner = words.next()?;
            let bytes: u64 = words.next()?.parse().ok()?;
            Some(Waiting {
                id: id.to_owned(),
                printer: printer.to_owned(),
                number: number.parse().ok()?,
                size: size(bytes),
                since: words.collect::<Vec<_>>().join(" "),
                paused: None,
            })
        })
        .collect()
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} kB", bytes.div_ceil(1000)),
        _ => format!("{:.1} MB", bytes as f64 / 1e6),
    }
}

/// Names come from the system, but must never look like an option.
fn plain_argument(value: &str) -> Result<&str, String> {
    if value.is_empty() || value.starts_with('-') {
        Err("The printing service could not do that.".into())
    } else {
        Ok(value)
    }
}

/// The person's own default, which needs no permission.
pub fn set_default(name: &str) -> Result<(), String> {
    change("lpoptions", &["-d", plain_argument(name)?])
}

pub fn pause(name: &str) -> Result<(), String> {
    change("cupsdisable", &[plain_argument(name)?])
}

pub fn resume(name: &str) -> Result<(), String> {
    let name = plain_argument(name)?;
    change("cupsenable", &[name])?;
    change("cupsaccept", &[name])
}

pub fn remove(name: &str) -> Result<(), String> {
    change("lpadmin", &["-x", plain_argument(name)?])
}

pub fn cancel(job: &str) -> Result<(), String> {
    change("cancel", &[plain_argument(job)?])
}

pub fn options(name: &str) -> Result<Vec<Choice>, String> {
    tool("lpoptions", &["-p", plain_argument(name)?, "-l"], LIMIT)
        .map(|text| choices(&text))
        .map_err(|error| explain(&error))
}

/// `Duplex/2-Sided Printing: *None DuplexNoTumble`, the star marking the
/// current value.
fn choices(text: &str) -> Vec<Choice> {
    OPTIONS
        .into_iter()
        .filter_map(|(key, title)| {
            let values = text.lines().find_map(|line| {
                let (name, values) = line.split_once(": ")?;
                (name.split('/').next() == Some(key)).then_some(values)
            })?;
            let mut current = String::new();
            let values: Vec<_> = values
                .split_whitespace()
                .filter_map(|value| {
                    let chosen = value.strip_prefix('*');
                    let value = chosen.unwrap_or(value);
                    if chosen.is_some() {
                        current = value.to_owned();
                    }
                    // A size of one's own needs numbers this page does not ask for.
                    (!value.starts_with("Custom")).then(|| value.to_owned())
                })
                .collect();
            (values.len() > 1).then_some(Choice {
                key,
                title,
                values,
                current,
            })
        })
        .collect()
}

/// Kept for this person only, which needs no permission.
pub fn set_option(name: &str, key: &str, value: &str) -> Result<(), String> {
    let option = format!("{key}={value}");
    change("lpoptions", &["-p", plain_argument(name)?, "-o", &option])
}

pub fn test_page() -> Option<&'static str> {
    [
        "/usr/share/cups/data/testprint",
        "/usr/share/cups/data/default-testpage.pdf",
    ]
    .into_iter()
    .find(|path| Path::new(path).is_file())
}

pub fn print_test_page(name: &str, page: &str) -> Result<(), String> {
    change("lp", &["-d", plain_argument(name)?, "--", page])
}

/// Printers on the network and on USB. Takes a while.
pub fn search() -> Result<Vec<Found>, String> {
    tool("lpinfo", &["--timeout", "10", "-l", "-v"], SLOW)
        .map(|text| found(&text))
        .map_err(|error| explain(&error))
}

/// Blocks of `Device: uri = ...` followed by indented `key = value` lines.
fn found(text: &str) -> Vec<Found> {
    let mut found: Vec<Found> = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key == "Device: uri" {
            found.push(Found {
                uri: value.to_owned(),
                title: String::new(),
                device_id: String::new(),
            });
        } else if let Some(last) = found.last_mut() {
            match key {
                "info" => last.title = value.to_owned(),
                "device-id" => last.device_id = value.to_owned(),
                _ => {}
            }
        }
    }
    // Entries without an address are kinds of connection, not printers.
    found.retain(|printer| printer.uri.contains("://") && !printer.uri.starts_with("cups-brf"));
    for printer in &mut found {
        if printer.title.is_empty() {
            printer.title = "Printer".into();
        }
    }
    found
}

/// Network printers that take documents without a driver.
fn driverless(uri: &str) -> bool {
    uri.starts_with("ipp://")
        || uri.starts_with("ipps://")
        || (uri.starts_with("dnssd://") && uri.contains("._ipp"))
}

/// A queue name from what the printer calls itself.
pub fn suggest_name(title: &str) -> String {
    let words: Vec<_> = title
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|word| !word.is_empty())
        .collect();
    let name: String = words.join("_").chars().take(LONGEST_NAME).collect();
    let name = name.trim_start_matches('-');
    if name.is_empty() {
        "Printer".into()
    } else {
        name.to_owned()
    }
}

/// Why a name cannot be used. `lpadmin` would change a printer that has it.
pub fn name_problem(name: &str, taken: &[Printer]) -> Option<&'static str> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if name.is_empty() {
        Some("Give the printer a name.")
    } else if name.len() > LONGEST_NAME {
        Some("The name is too long.")
    } else if name.starts_with('-') || !name.chars().all(allowed) {
        Some("Use letters, numbers, - and _ only.")
    } else if taken.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
        Some("Another printer already has this name.")
    } else {
        None
    }
}

pub fn add(name: &str, printer: &Found) -> Result<(), String> {
    let driver = if driverless(&printer.uri) {
        "everywhere".to_owned()
    } else {
        driver(&printer.device_id)?
    };
    let name = plain_argument(name)?;
    change(
        "lpadmin",
        &["-p", name, "-E", "-v", &printer.uri, "-m", &driver],
    )
}

/// The installed driver that fits best, which is listed first.
fn driver(device_id: &str) -> Result<String, String> {
    const NONE: &str = "No driver for this printer is installed.";
    if device_id.is_empty() {
        return Err(NONE.into());
    }
    let list =
        tool("lpinfo", &["--device-id", device_id, "-m"], SLOW).map_err(|error| explain(&error))?;
    first_driver(&list).ok_or_else(|| NONE.into())
}

/// Lines are `driver description`.
fn first_driver(list: &str) -> Option<String> {
    let driver = list.split_whitespace().next()?;
    (!driver.starts_with('-')).then(|| driver.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printers_their_state_and_reasons_are_read() {
        let list = printers(
            "printer Office is idle.  enabled since Thu 24 Dec 2026\n\
             printer Hall now printing Hall-4.  enabled since Thu 24 Dec 2026\n\
             printer Attic disabled since Thu 24 Dec 2026 -\n\tPaused\n\
             printer Desk disabled since Thu 24 Dec 2026 -\n\tOut of paper\n",
        );
        let states: Vec<_> = list.iter().map(|p| (p.name.as_str(), &p.status)).collect();
        assert_eq!(
            states,
            [
                ("Office", &Status::Ready),
                ("Hall", &Status::Printing),
                ("Attic", &Status::Paused(String::new())),
                ("Desk", &Status::Paused("Out of paper".into())),
            ]
        );
        assert_eq!(printers(""), []);
    }

    #[test]
    fn default_address_and_acceptance_are_read() {
        assert_eq!(
            default_name("system default destination: Office\n"),
            Some("Office".into())
        );
        assert_eq!(default_name("no system default destination\n"), None);
        let devices = "device for Office: ipp://a/b\ndevice for Office2: usb://c\n";
        assert_eq!(uri_of(devices, "Office"), "ipp://a/b");
        assert_eq!(uri_of(devices, "Missing"), "");
        let accepting =
            "Office accepting requests since x\nHall not accepting requests since x -\n";
        assert!(rejecting(accepting, "Hall"));
        assert!(!rejecting(accepting, "Office"));
    }

    #[test]
    fn waiting_jobs_are_read() {
        let found = jobs(
            "Front-Desk-12   someone   2048   Thu 24 Dec 2026 10:00\n\
             Hall-3   someone   2500000   Thu\nnot a job\n",
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].printer, "Front-Desk");
        assert_eq!((found[0].number, found[0].size.as_str()), (12, "3 kB"));
        assert_eq!(found[0].since, "Thu 24 Dec 2026 10:00");
        assert_eq!(found[1].size, "2.5 MB");
    }

    #[test]
    fn only_real_printers_are_offered() {
        let text = "Device: uri = ipp\n        info = Internet Printing\n\
                    Device: uri = dnssd://Example._ipp._tcp.local/\n        class = network\n\
                    \x20       info = Example Laser\n        device-id = MFG:Ex;MDL:L;\n\
                    Device: uri = usb://Ex/Ink?serial=1\n        info = \n";
        let list = found(text);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "Example Laser");
        assert_eq!(list[0].device_id, "MFG:Ex;MDL:L;");
        assert_eq!(list[1].title, "Printer");
        assert!(driverless(&list[0].uri));
        assert!(!driverless(&list[1].uri));
        assert!(!driverless("dnssd://Old._pdl-datastream._tcp.local/"));
        assert_eq!(
            first_driver("drv:///a.ppd Example\n"),
            Some("drv:///a.ppd".into())
        );
        assert_eq!(first_driver(""), None);
    }

    #[test]
    fn common_options_and_their_current_values_are_read() {
        let found = choices(
            "PageSize/Media Size: Letter *A4 Custom.WIDTHxHEIGHT\n\
             Duplex/2-Sided Printing: *None DuplexNoTumble\n\
             ColorModel/Output Mode: *Gray\n\
             Resolution/Resolution: *600dpi 1200dpi\n",
        );
        assert_eq!(found.len(), 2, "one value is no choice");
        assert_eq!(found[0].title, "Paper size");
        assert_eq!(found[0].values, ["Letter", "A4"]);
        assert_eq!(found[0].current, "A4");
        assert_eq!(found[1].key, "Duplex");
    }

    #[test]
    fn names_are_checked_and_suggested() {
        let taken = printers("printer Office is idle.\n");
        assert_eq!(name_problem("Hall_2", &taken), None);
        for bad in ["", "-x", "a b", "a/b", "a#", "office", &"a".repeat(64)] {
            assert!(name_problem(bad, &taken).is_some(), "{bad}");
        }
        assert_eq!(
            suggest_name("Example Laser (USB) #2"),
            "Example_Laser_USB_2"
        );
        assert_eq!(suggest_name("--"), "Printer");
        assert!(plain_argument("-x").is_err());
    }

    #[test]
    fn refusals_become_plain_sentences() {
        assert_eq!(explain("lpadmin: Forbidden"), NOT_ALLOWED);
        assert_eq!(
            explain("cupsdisable: Operation failed: Unauthorized"),
            NOT_ALLOWED
        );
        assert_eq!(explain("lpadmin: Not authorized to do this"), NOT_ALLOWED);
        assert!(explain("lpadmin: Unable to connect to x").contains("did not answer"));
        assert!(explain("something odd").contains("could not"));
    }
}
