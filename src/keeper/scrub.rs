//! Takes what is private out of lines of the log before they leave the
//! computer. When in doubt, it goes.

const GONE: &str = "[removed]";

/// `private` are names that must not stay: people, the computer, networks and
/// open windows.
pub fn line(line: &str, private: &[String]) -> String {
    let mut line = line.to_owned();
    // The longest first, so that a part of a name does not leave the rest.
    let mut private: Vec<_> = private.iter().map(|word| word.trim()).collect();
    private.sort_by_key(|word| std::cmp::Reverse(word.len()));
    for word in private {
        line = without(&line, word);
    }
    // A list of window names follows these words.
    if let Some(at) = line.find("Still open:") {
        line = format!("{}Still open: {GONE}", &line[..at]);
    }
    words(&unquoted(&line))
}

/// Replaces `private` where it stands as a word of its own, in any case.
fn without(text: &str, private: &str) -> String {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let wanted: Vec<char> = private.chars().map(lower).collect();
    if wanted.len() < 2 {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let word = |at: usize| chars.get(at).is_some_and(|c| c.is_alphanumeric());
    let mut kept = String::new();
    let mut at = 0;
    while at < chars.len() {
        let end = at + wanted.len();
        let found = end <= chars.len()
            && chars[at..end]
                .iter()
                .copied()
                .map(lower)
                .eq(wanted.iter().copied())
            && (at == 0 || !word(at - 1))
            && !word(end);
        if found {
            kept.push_str(GONE);
            at = end;
        } else {
            kept.push(chars[at]);
            at += 1;
        }
    }
    kept
}

/// Names are often quoted. A quote that never ends takes the rest of the line.
fn unquoted(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut kept = String::new();
    let mut at = 0;
    while at < chars.len() {
        let opened = chars[at];
        let starts = at == 0 || !chars[at - 1].is_alphanumeric();
        let closing = match opened {
            '"' | '`' => opened,
            '“' => '”',
            '‘' => '’',
            // Not the one in "doesn't".
            '\'' if starts => '\'',
            _ => {
                kept.push(opened);
                at += 1;
                continue;
            }
        };
        let ends = |end: &usize| {
            chars[*end] == closing
                && (closing != '\'' || chars.get(end + 1).is_none_or(|c| !c.is_alphanumeric()))
        };
        kept.push_str(GONE);
        match (at + 1..chars.len()).find(ends) {
            Some(end) => at = end + 1,
            None => break,
        }
    }
    kept
}

/// A place in our own source, as a panic names it.
fn source(word: &str) -> bool {
    let Some((file, at)) = word.split_once(".rs") else {
        return false;
    };
    file.starts_with("src/")
        && file
            .chars()
            .all(|c| c.is_ascii_lowercase() || "/_".contains(c))
        && at.chars().all(|c| c.is_ascii_digit() || c == ':')
}

/// Where a path or a home folder starts, after which nothing is kept: a name
/// with spaces would leave its other words behind.
fn path(word: &str) -> bool {
    let drive = word
        .as_bytes()
        .get(1..3)
        .is_some_and(|two| two == b":\\" || two == b":/");
    word.contains(['/', '\\']) || word.starts_with('~') || drive
}

fn address(word: &str) -> bool {
    let hex = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_hexdigit());
    // IPv6 and MAC. A part after % names the network card.
    let start = word.split(['%', '/']).next().unwrap_or_default();
    let v6 = start.matches(':').count() >= 2
        && start
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.');
    // Also inside a longer name, as Bluetooth writes it.
    let pairs: Vec<_> = word.split(['-', '_']).collect();
    let mac = pairs
        .windows(6)
        .any(|six| six.iter().all(|part| part.len() == 2 && hex(part)));
    let v4 = word
        .split(['.', '_', '-'])
        .collect::<Vec<_>>()
        .windows(4)
        .any(|four| {
            four.iter().all(|part| {
                let number = part.split([':', '%']).next().unwrap_or_default();
                number.parse::<u8>().is_ok()
            })
        });
    v6 || mac || v4
}

/// A file name, a computer on the net or an address of mail.
fn named(word: &str) -> bool {
    let inside = word.trim_matches('.');
    let letters = inside.chars().any(char::is_alphabetic);
    // Names of services of the system are about no person.
    word.contains('@') || (inside.contains('.') && letters && !inside.starts_with("org."))
}

fn words(line: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for word in line.split_whitespace() {
        let core = word.trim_matches(|c: char| "()[]{}<>,;!?\"'".contains(c));
        // Not at the front, where `::1` has its colons.
        let core = core.trim_end_matches(['.', ':']);
        if core == "removed" || source(core) {
            kept.push(word);
        } else if address(core) {
            kept.push(GONE);
        } else if path(core) {
            kept.push(GONE);
            break;
        } else if named(core) {
            kept.push(GONE);
        } else {
            kept.push(word);
        }
    }
    kept.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(text: &str) -> String {
        let private = [
            "anna",
            "Anna Berg",
            "annas-pc",
            "HomeNet 5G",
            "Secret plan",
            "a",
        ];
        line(text, &private.map(String::from))
    }

    fn gone(text: &str, private: &[&str]) {
        let left = clean(text).to_lowercase();
        for word in private {
            assert!(!left.contains(&word.to_lowercase()), "{word} in {left}");
        }
    }

    #[test]
    fn names_of_people_computers_networks_and_windows_go() {
        gone("Signed in ANNA on Annas-PC", &["anna", "annas"]);
        gone("Hello Anna Berg", &["berg", "anna"]);
        gone("Joined HomeNet 5G again", &["homenet"]);
        gone("Cannot focus Secret plan", &["secret", "plan"]);
        gone(
            "Still open: Tax 2025, Letter to Bo",
            &["tax", "bo", "letter"],
        );
        // A longer word that only starts like a name stays.
        assert_eq!(clean("Annapurna a b"), "Annapurna a b");
    }

    #[test]
    fn nothing_quoted_stays() {
        for text in [
            "Opening \"my diary\" failed",
            "Opening 'my diary' failed",
            "Opening “my diary” failed",
            "Opening ‘my diary’ failed",
            "Opening `my diary` failed",
            "Opening \"my diary and more",
        ] {
            gone(text, &["diary", "my "]);
        }
        assert_eq!(clean("It doesn't start"), "It doesn't start");
        assert_eq!(clean("Couldn’t load colors"), "Couldn’t load colors");
    }

    #[test]
    fn paths_take_the_rest_of_their_line() {
        for text in [
            "Reading /home/bo/My Secret file",
            "Reading (/var/lib/thing): no",
            "Reading ~/notes of bo",
            "folder=/tmp/bo now",
            r"Reading C:\Users\bo\x",
            r"Reading \\server\share of bo",
            "Reading Documents/bo secret",
            "file:///home/bo/x",
        ] {
            gone(text, &["bo", "secret", "users", "server"]);
        }
    }

    #[test]
    fn addresses_go() {
        for address in [
            "192.168.1.20",
            "10.0.0.1:8080",
            "(172.16.0.9),",
            "192.168.1.0/24",
            "fe80::1a2b:3c4d%wlan0",
            "2001:db8:0:0:0:0:2:1",
            "::1",
            "aa:bb:cc:dd:ee:ff",
            "AA-BB-CC-DD-EE-FF",
            "dev_AA_BB_CC_DD_EE_FF",
            "ip-192-168-1-20",
        ] {
            let left = clean(&format!("From {address} came nothing"));
            assert!(left.starts_with("From [removed]"), "{address}: {left}");
        }
    }

    #[test]
    fn mail_files_and_computers_on_the_net_go() {
        gone("Mail to bo@example.org sent", &["bo@", "example"]);
        gone("Saving taxes.pdf failed", &["taxes"]);
        gone("Cannot reach nas.local.", &["nas"]);
    }

    #[test]
    fn what_helps_stays() {
        let text = "panicked at src/app/draw.rs:12:5: index 3 (os error 2)";
        assert_eq!(clean(text), text);
        let text = "Starting --display-bar HDMI-1: No such thing. Version 1.5";
        assert_eq!(clean(text), text);
        let text = "org.freedesktop.DBus.Error.ServiceUnknown: gone";
        assert_eq!(clean(text), text);
    }
}
