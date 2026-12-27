//! What `scanimage` prints, turned into what the page can show.

/// The list asks for one device on a line, as these parts.
pub const LIST_FORMAT: &str = "--formatted-device-list=%d|%v|%m%n";
/// Resolutions people know, offered when the device takes any in a range.
const STEPS: [u32; 7] = [75, 100, 150, 200, 300, 600, 1200];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// What `-d` takes.
    pub name: String,
    pub title: String,
}

/// A value for the program and the words for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub sources: Vec<Choice>,
    pub source: String,
    pub modes: Vec<Choice>,
    pub mode: String,
    pub resolutions: Vec<u32>,
    pub resolution: u32,
    /// The largest part that can be scanned, in millimetres.
    pub area: Option<(f32, f32)>,
}

/// One scanner is often found twice, by two ways of talking to it.
pub fn devices(text: &str) -> Vec<Device> {
    let mut found: Vec<Device> = Vec::new();
    for line in text.lines() {
        let mut parts = line.split('|');
        let (Some(name), Some(maker), Some(model)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (name, maker, model) = (name.trim(), maker.trim(), model.trim());
        if name.is_empty() {
            continue;
        }
        let generic = ["", "Noname", "eSCL", "WSD"].contains(&maker);
        let title = match (generic, model.is_empty()) {
            (_, true) => "Scanner".to_owned(),
            (true, false) => model.to_owned(),
            (false, false) if model.starts_with(maker) => model.to_owned(),
            (false, false) => format!("{maker} {model}"),
        };
        let way = |name: &str| name.split(':').next().unwrap_or_default().to_owned();
        let twice = found
            .iter()
            .any(|other| other.title == title && way(&other.name) != way(name));
        if !twice {
            found.push(Device {
                name: name.to_owned(),
                title,
            });
        }
    }
    // Two alike ones have to be told apart.
    let titles: Vec<_> = found.iter().map(|device| device.title.clone()).collect();
    for (index, device) in found.iter_mut().enumerate() {
        let before = titles[..index].iter().filter(|t| **t == device.title);
        let number = before.count();
        if number > 0 {
            device.title = format!("{} ({})", device.title, number + 1);
        }
    }
    found
}

/// The values of one option and the one it has now, as `--help` lists them:
/// `--mode Gray|Color [Gray]`. Nothing when it cannot be set now.
fn option<'a>(text: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    text.lines().find_map(|line| {
        let rest = line.strip_prefix("    ")?.strip_prefix(name)?;
        let rest = rest.strip_prefix(' ')?.trim();
        let (values, now) = rest.rsplit_once(" [")?;
        let now = now.strip_suffix(']')?;
        (now != "inactive").then_some((values, now))
    })
}

fn source_words(value: &str) -> String {
    let lower = value.to_lowercase();
    let feeder = lower.contains("adf") || lower.contains("feeder");
    match lower.as_str() {
        "flatbed" | "platen" => "On the glass".into(),
        _ if feeder && lower.contains("duplex") => "Paper feeder, both sides".into(),
        _ if feeder => "Paper feeder".into(),
        _ if lower.contains("transparency") => "Film".into(),
        _ => value.to_owned(),
    }
}

fn mode_words(value: &str) -> String {
    match value.to_lowercase().as_str() {
        "color" | "colour" => "Color".into(),
        "gray" | "grey" | "grayscale" => "Gray".into(),
        "lineart" | "binary" | "monochrome" | "black & white" | "black&white" => {
            "Black and white".into()
        }
        "halftone" => "Dots".into(),
        _ => value.to_owned(),
    }
}

fn choices(values: &str, words: fn(&str) -> String) -> Vec<Choice> {
    let mut found: Vec<Choice> = Vec::new();
    for value in values.split('|').filter(|value| !value.is_empty()) {
        let label = words(value);
        if !found.iter().any(|choice| choice.label == label) {
            found.push(Choice {
                value: value.to_owned(),
                label,
            });
        }
    }
    found
}

/// The number that a value such as `215.9mm` or `600dpi` starts with.
fn number(value: &str) -> Option<f32> {
    let end = value
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(value.len());
    value[..end].parse().ok().filter(|n: &f32| n.is_finite())
}

/// From `1..1200dpi (in steps of 1)` or `75|150|300dpi`.
fn resolutions(values: &str, now: u32) -> Vec<u32> {
    let values = values.split(" (").next().unwrap_or_default();
    let range = values.split('|').find_map(|part| {
        let (low, high) = part.split_once("..")?;
        Some((number(low)?, number(high)?))
    });
    let mut found: Vec<u32> = match range {
        Some((low, high)) => STEPS
            .into_iter()
            .filter(|&step| step as f32 >= low && step as f32 <= high)
            .collect(),
        None => values
            .split('|')
            .filter_map(|part| number(part).map(|n| n as u32))
            .collect(),
    };
    if found.is_empty() && now > 0 {
        found.push(now);
    }
    found
}

/// The far end of `0..215.9mm`.
fn far(text: &str, name: &str) -> Option<f32> {
    let (values, _) = option(text, name)?;
    let (_, high) = values.split_once("..")?;
    number(high).filter(|high| *high > 0.)
}

pub fn options(text: &str) -> Options {
    let mut found = Options::default();
    if let Some((values, now)) = option(text, "--source") {
        found.sources = choices(values, source_words);
        found.source = now.to_owned();
    }
    if let Some((values, now)) = option(text, "--mode") {
        found.modes = choices(values, mode_words);
        found.mode = now.to_owned();
    }
    if let Some((values, now)) = option(text, "--resolution") {
        let now = number(now).map_or(0, |n| n as u32);
        found.resolutions = resolutions(values, now);
        // The one a new page starts with: good to read, and not huge.
        found.resolution = closest(&found.resolutions, 200).unwrap_or(now);
    }
    found.area = far(text, "-x").zip(far(text, "-y"));
    found
}

pub fn closest(steps: &[u32], wanted: u32) -> Option<u32> {
    steps
        .iter()
        .copied()
        .min_by_key(|step| step.abs_diff(wanted))
}

/// The newest share of the page that `--progress` told, from 0 to 1.
pub fn progress(line: &str) -> Option<f32> {
    let share = line.trim().strip_prefix("Progress:")?.trim();
    let share = number(share.strip_suffix('%')?)?;
    Some((share / 100.).clamp(0., 1.))
}

/// Whether the paper feeder has no more sheets, which also ends a good run.
pub fn empty_feeder(text: &str) -> bool {
    text.contains("Document feeder out of documents")
}

/// One plain sentence for what `scanimage` said went wrong.
pub fn error(text: &str) -> &'static str {
    const KNOWN: [(&str, &str); 12] = [
        ("Scanner cover is open", "The cover of the scanner is open."),
        ("Document feeder jammed", "Paper is stuck in the scanner."),
        (
            "Document feeder out of documents",
            "There is no paper in the feeder.",
        ),
        (
            "Device busy",
            "The scanner is busy, maybe in another program.",
        ),
        (
            "Access to resource has been denied",
            "You are not allowed to use this scanner.",
        ),
        ("Error during device I/O", "The scanner stopped answering."),
        (
            "Out of memory",
            "The scanner ran out of memory. Try a lower resolution.",
        ),
        (
            "Invalid argument",
            "The scanner cannot be opened with these choices.",
        ),
        (
            "Operation was cancelled",
            "The scan was cancelled on the scanner.",
        ),
        ("Operation not supported", "The scanner cannot do this."),
        (
            "No space left on device",
            "There is no room left on the drive.",
        ),
        ("no SANE devices found", "No scanner was found."),
    ];
    KNOWN
        .iter()
        .find(|(said, _)| text.contains(said))
        .map_or("The scan did not work.", |(_, sentence)| sentence)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELP: &str = "
All options specific to device `test:0':
  Scan Mode:
    --mode Gray|Color [Gray]
        Selects the scan mode.
    --resolution 1..1200dpi (in steps of 1) [50]
    --source Flatbed|Automatic Document Feeder [Flatbed]
    --three-pass[=(yes|no)] [inactive]
  Geometry:
    -l 0..200mm (in steps of 1) [0]
    -x 0..200mm (in steps of 1) [80]
    -y 0..297.18mm [100]
";

    fn labels(choices: &[Choice]) -> Vec<&str> {
        choices.iter().map(|c| c.label.as_str()).collect()
    }

    #[test]
    fn a_device_says_what_it_can_do() {
        let options = options(HELP);
        assert_eq!(labels(&options.modes), ["Gray", "Color"]);
        assert_eq!(labels(&options.sources), ["On the glass", "Paper feeder"]);
        assert_eq!(options.sources[1].value, "Automatic Document Feeder");
        assert_eq!(options.resolutions, STEPS);
        assert_eq!(options.resolution, 200);
        assert_eq!(options.area, Some((200., 297.18)));
    }

    #[test]
    fn lists_and_missing_options_are_read() {
        let text = "    --mode Lineart|Color|Halftone [Color]\n\
                    \x20   --resolution 75|150|600dpi [75]\n\
                    \x20   --source ADF|ADF Duplex [inactive]\n";
        let options = options(text);
        assert_eq!(labels(&options.modes), ["Black and white", "Color", "Dots"]);
        assert_eq!(options.resolutions, [75, 150, 600]);
        assert_eq!(options.resolution, 150);
        assert!(options.sources.is_empty());
        assert_eq!(options.area, None);
        assert_eq!(source_words("ADF Duplex"), "Paper feeder, both sides");
        assert_eq!(super::options("nonsense [x]"), Options::default());
    }

    #[test]
    fn a_scanner_found_twice_is_listed_once() {
        let text = "escl:http://printer.example|Brand|M1\n\
                    airscan:e0:Brand M1|eSCL|Brand M1\n\
                    test:0|Noname|frontend-tester\n\
                    test:1|Noname|frontend-tester\n\
                    broken line\n";
        let found = devices(text);
        let titles: Vec<_> = found.iter().map(|d| d.title.as_str()).collect();
        assert_eq!(
            titles,
            ["Brand M1", "frontend-tester", "frontend-tester (2)"]
        );
        assert_eq!(found[0].name, "escl:http://printer.example");
    }

    #[test]
    fn progress_is_read_and_other_lines_are_not() {
        assert_eq!(progress("Progress: 35.5%"), Some(0.355));
        assert_eq!(progress("Progress: 120.0%"), Some(1.));
        assert_eq!(progress("Progress: "), None);
        assert_eq!(progress("Scanning page 1"), None);
    }

    #[test]
    fn every_error_is_one_sentence() {
        for (said, sentence) in [
            ("Scanner cover is open", "cover"),
            ("Document feeder jammed", "stuck"),
            ("Document feeder out of documents", "no paper"),
            ("Device busy", "busy"),
            ("Access to resource has been denied", "not allowed"),
            ("Error during device I/O", "stopped answering"),
            ("Out of memory", "memory"),
            ("Invalid argument", "cannot be opened"),
            ("Operation was cancelled", "cancelled"),
            ("Operation not supported", "cannot do this"),
            ("No space left on device", "no room"),
            ("something new", "did not work"),
        ] {
            let text = format!("scanimage: sane_read: {said}");
            assert!(error(&text).contains(sentence), "{said}");
        }
        assert!(empty_feeder(
            "scanimage: sane_start: Document feeder out of documents"
        ));
        assert!(!empty_feeder("scanimage: sane_start: Device busy"));
    }
}
