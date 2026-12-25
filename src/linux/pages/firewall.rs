//! The firewall, through `ufw`. Its rules need administrator rights even to
//! read, so only what its two settings files say is shown without a password.
use crate::control;
use std::path::Path;

const UFW: &str = "/usr/sbin/ufw";
const CONFIG: &str = "/etc/ufw/ufw.conf";
const DEFAULTS: &str = "/etc/default/ufw";

/// A change to the rules and the new list, under one password. Both scripts are
/// fixed and take what varies as separate arguments, never as script text.
const ADD: &str =
    r#"for port; do /usr/sbin/ufw allow "$port" || exit; done; exec /usr/sbin/ufw show added"#;
const REMOVE: &str = r#"/usr/sbin/ufw "$@" || exit; exec /usr/sbin/ufw show added"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Policy {
    Block,
    Refuse,
    Allow,
}

impl Policy {
    fn word(self) -> &'static str {
        match self {
            Self::Block => "deny",
            Self::Refuse => "reject",
            Self::Allow => "allow",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Missing,
    /// Another firewall is in charge, and two must not fight.
    Other,
    Here {
        on: Option<bool>,
        incoming: Option<Policy>,
        outgoing: Option<Policy>,
        /// How much is written to the log, as `ufw` names it.
        logging: Option<&'static str>,
    },
}

pub fn status() -> Status {
    let other = control::system_bus()
        .and_then(|bus| {
            zbus::blocking::fdo::DBusProxy::new(&bus)?
                .name_has_owner("org.fedoraproject.FirewallD1".try_into()?)
                .map_err(Into::into)
        })
        .unwrap_or(false);
    if other {
        return Status::Other;
    }
    if !Path::new(UFW).exists() {
        return Status::Missing;
    }
    let read = |path| std::fs::read_to_string(path).unwrap_or_default();
    let (config, defaults) = (read(CONFIG), read(DEFAULTS));
    Status::Here {
        on: enabled(&config),
        incoming: policy(&defaults, "DEFAULT_INPUT_POLICY"),
        outgoing: policy(&defaults, "DEFAULT_OUTPUT_POLICY"),
        logging: logging(&config),
    }
}

/// The value of `NAME=value` in a shell style settings file.
fn setting<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix(name)?.strip_prefix('='))
        .next_back()
        .map(|value| value.trim().trim_matches(['"', '\'']))
}

fn enabled(text: &str) -> Option<bool> {
    match setting(text, "ENABLED")? {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    }
}

fn policy(text: &str, name: &str) -> Option<Policy> {
    match setting(text, name)? {
        "DROP" => Some(Policy::Block),
        "REJECT" => Some(Policy::Refuse),
        "ACCEPT" => Some(Policy::Allow),
        _ => None,
    }
}

pub const LOG_LEVELS: [&str; 5] = ["off", "low", "medium", "high", "full"];

fn logging(text: &str) -> Option<&'static str> {
    let level = setting(text, "LOGLEVEL")?;
    LOG_LEVELS.into_iter().find(|known| *known == level)
}

/// Whether the person uses this computer from another one right now.
pub fn remote_session() -> bool {
    std::env::var_os("SSH_CONNECTION").is_some()
}

pub fn turn(on: bool) -> Result<(), String> {
    let arguments: &[&str] = if on {
        &["--force", "enable"]
    } else {
        &["disable"]
    };
    control::run_as_admin(UFW, arguments).map(drop)
}

#[derive(Clone, Copy, Debug)]
pub enum Direction {
    Incoming,
    Outgoing,
}

pub fn set_default(direction: Direction, policy: Policy) -> Result<(), String> {
    let direction = match direction {
        Direction::Incoming => "incoming",
        Direction::Outgoing => "outgoing",
    };
    control::run_as_admin(UFW, &["default", policy.word(), direction]).map(drop)
}

pub fn set_logging(level: &'static str) -> Result<(), String> {
    control::run_as_admin(UFW, &["logging", level]).map(drop)
}

/// A rule as `ufw show added` prints it, without the leading `ufw`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule(pub Vec<String>);

pub fn rules() -> Result<Vec<Rule>, String> {
    control::run_as_admin(UFW, &["show", "added"]).map(|printed| parse_rules(&printed))
}

fn parse_rules(printed: &str) -> Vec<Rule> {
    printed
        .lines()
        .filter_map(|line| line.strip_prefix("ufw "))
        .map(|line| Rule(words(line)))
        .filter(|rule| !rule.0.is_empty())
        .collect()
}

/// Splits a line at spaces, keeping quoted text such as a profile name whole.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let (mut quote, mut any) = (None, false);
    for c in line.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some(_) => word.push(c),
            None if c == '\'' || c == '"' => (quote, any) = (Some(c), true),
            None if c.is_whitespace() => {
                if any || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                    any = false;
                }
            }
            None => word.push(c),
        }
    }
    if any || !word.is_empty() {
        words.push(word);
    }
    words
}

/// The arguments that delete exactly this rule. Rule numbers shift after a
/// removal, so they are never used.
fn removal(rule: &Rule) -> Option<Vec<&str>> {
    let mut words: Vec<&str> = rule.0.iter().map(String::as_str).collect();
    // A comment is not part of what makes a rule.
    if let Some(at) = words.iter().position(|word| *word == "comment") {
        words.truncate(at);
    }
    let route = words.first() == Some(&"route");
    if route {
        words.remove(0);
    }
    // Nothing from the list may be read as an option.
    if words.is_empty() || words.iter().any(|word| word.starts_with('-')) {
        return None;
    }
    let mut arguments = if route {
        vec!["route", "delete"]
    } else {
        vec!["delete"]
    };
    arguments.extend(words);
    Some(arguments)
}

fn with_list(script: &str, arguments: &[&str]) -> Result<Vec<Rule>, String> {
    let mut all = vec!["-c", script, "firewall"];
    all.extend(arguments);
    control::run_as_admin("/bin/sh", &all).map(|printed| parse_rules(&printed))
}

pub fn remove(rule: &Rule) -> Result<Vec<Rule>, String> {
    let arguments = removal(rule).ok_or("This rule cannot be removed from here.")?;
    with_list(REMOVE, &arguments)
}

/// Lets in the given ports, such as `22/tcp`.
pub fn allow(ports: &[String]) -> Result<Vec<Rule>, String> {
    if !ports.iter().all(|port| safe_port(port)) {
        return Err("This is not a port.".into());
    }
    let ports: Vec<&str> = ports.iter().map(String::as_str).collect();
    with_list(ADD, &ports)
}

/// Numbers, lists and ranges with a protocol, and nothing else.
fn safe_port(port: &str) -> bool {
    port.split_once('/').is_some_and(|(numbers, protocol)| {
        matches!(protocol, "tcp" | "udp")
            && numbers
                .split([',', ':'])
                .all(|n| n.parse::<u16>().is_ok_and(|n| n > 0))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_files_say_on_off_and_the_default() {
        let config = "# ENABLED=yes\nENABLED=no\nLOGLEVEL=low\n";
        assert_eq!(enabled(config), Some(false));
        assert_eq!(enabled(""), None);
        assert_eq!(
            policy("DEFAULT_INPUT_POLICY=\"DROP\"\n", "DEFAULT_INPUT_POLICY"),
            Some(Policy::Block)
        );
        assert_eq!(
            policy("DEFAULT_OUTPUT_POLICY=\"ACCEPT\"", "DEFAULT_OUTPUT_POLICY"),
            Some(Policy::Allow)
        );
        assert_eq!(logging("LOGLEVEL=medium"), Some("medium"));
        assert_eq!(logging("LOGLEVEL=odd"), None);
    }

    #[test]
    fn rules_are_removed_by_what_they_say() {
        let printed = "Added user rules (see 'ufw status' for running firewall):\n\
                       ufw allow 22/tcp\n\
                       ufw allow 'Nginx Full' comment 'web'\n\
                       ufw route allow in on eth0\n";
        let rules = parse_rules(printed);
        assert_eq!(rules.len(), 3);
        assert_eq!(removal(&rules[0]).unwrap(), ["delete", "allow", "22/tcp"]);
        assert_eq!(
            removal(&rules[1]).unwrap(),
            ["delete", "allow", "Nginx Full"]
        );
        assert_eq!(
            removal(&rules[2]).unwrap(),
            ["route", "delete", "allow", "in", "on", "eth0"]
        );
        assert_eq!(removal(&Rule(vec!["--force".into(), "reset".into()])), None);
        assert!(parse_rules("Added user rules:\n(None)\n").is_empty());
    }

    #[test]
    fn only_ports_are_added() {
        for good in ["22/tcp", "137,138/udp", "1714:1764/tcp"] {
            assert!(safe_port(good), "{good}");
        }
        for bad in [
            "0/tcp",
            "70000/tcp",
            "22",
            "22/icmp",
            "--force/tcp",
            "a/udp",
        ] {
            assert!(!safe_port(bad), "{bad}");
        }
    }
}
