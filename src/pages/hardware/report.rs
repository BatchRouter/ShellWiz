//! The hardware list, and the text that leaves the computer when it is copied.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub group: &'static str,
    pub name: String,
    pub detail: String,
    pub driver: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crash {
    pub program: String,
    /// Seconds since 1970.
    pub time: u64,
    /// The time as a person reads it.
    pub when: String,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub items: Vec<Item>,
    /// Missing when the system keeps no list of crashes.
    pub crashes: Option<Vec<Crash>>,
    /// Serial numbers and names of this computer and its people. Never shown.
    pub private: Vec<String>,
}

pub fn line(item: &Item) -> String {
    let mut parts = vec![item.detail.clone()];
    if !item.driver.is_empty() {
        parts.push(format!("driver {}", item.driver));
    }
    parts.retain(|part| !part.is_empty());
    parts.join(", ")
}

/// Six pairs of hex digits, such as a network card's own address.
fn is_address(word: &str) -> bool {
    let word = word.trim_matches(|c: char| !c.is_ascii_hexdigit());
    let parts: Vec<_> = word.split([':', '-']).collect();
    parts.len() == 6
        && parts
            .iter()
            .all(|part| part.len() == 2 && part.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Takes `private` out of `text` where it stands as a word of its own.
fn without(text: &str, private: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let private = private.to_ascii_lowercase();
    let mut kept = String::new();
    let mut from = 0;
    for (at, _) in lower.match_indices(&private) {
        let end = at + private.len();
        let inside = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        if at < from
            || inside(lower[..at].chars().next_back())
            || inside(lower[end..].chars().next())
        {
            continue;
        }
        kept.push_str(&text[from..at]);
        from = end;
    }
    kept.push_str(&text[from..]);
    kept
}

pub fn scrub(line: &str, private: &[String]) -> String {
    let mut line = line.to_owned();
    for word in private {
        if word.trim().chars().count() > 1 {
            line = without(&line, word.trim());
        }
    }
    line.split_whitespace()
        .filter(|word| !is_address(word) && !word.contains("/home/") && !word.contains("/root/"))
        // What is left of a name that owned something.
        .filter(|word| *word != "'s")
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn text(report: &Report) -> String {
    let mut lines = Vec::new();
    for item in &report.items {
        let detail = line(item);
        let between = if detail.is_empty() { "" } else { " - " };
        lines.push(format!("{}: {}{between}{detail}", item.group, item.name));
    }
    for crash in report.crashes.iter().flatten() {
        lines.push(format!(
            "Problem: {} stopped, {}",
            crash.program, crash.when
        ));
    }
    lines
        .iter()
        .map(|line| scrub(line, &report.private))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_text_has_nothing_private() {
        let item = |name: &str| Item {
            group: "USB device",
            name: name.into(),
            detail: String::new(),
            driver: "usbhid".into(),
        };
        let report = Report {
            items: vec![
                item("Stick SN12345678 by anna"),
                item("Anna's phone on ANNAS-PC aa:bb:cc:dd:ee:ff"),
                item("Disk /home/anna/disk.img Annapurna"),
            ],
            crashes: Some(vec![Crash {
                program: "annas-pc-tool".into(),
                time: 0,
                when: "1 January".into(),
            }]),
            private: ["SN12345678", "anna", "annas-pc", ""]
                .map(String::from)
                .to_vec(),
        };
        let text = text(&report);
        let lower = text.to_lowercase();
        for private in ["sn12345678", "annas-pc", "aa:bb", "/home", "anna "] {
            assert!(!lower.contains(private), "{private} in {text}");
        }
        assert!(!lower.contains("anna's"), "{text}");
        // A longer word that only starts like a name stays.
        assert!(text.contains("Annapurna"), "{text}");
        assert!(text.contains("driver usbhid"));
    }
}
