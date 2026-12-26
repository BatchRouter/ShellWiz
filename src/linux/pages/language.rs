//! The person's and the computer's language and formats.
//!
//! What a sign-in really follows on Linux Mint, later ones winning: the
//! system's `/etc/default/locale`, then `~/.pam_environment` (read by the
//! sign-in screen), then `~/.xsessionrc` (read when the desktop starts).
//! Mint's own language tool writes those two, so writing only the account
//! service would change nothing for anyone who once used it.
use crate::control;
use std::path::{Path, PathBuf};
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedObjectPath;

const ACCOUNTS: &str = "org.freedesktop.Accounts";
const LOCALED: &str = "org.freedesktop.locale1";
const LOCALED_PATH: &str = "/org/freedesktop/locale1";
const SYSTEM_FILE: &str = "/etc/default/locale";
const DEFINITIONS: &str = "/usr/share/i18n/locales";
const LIMIT: Duration = Duration::from_secs(5);
/// The variables that decide how numbers, dates and money look.
const FORMATS: [&str; 9] = [
    "LC_NUMERIC",
    "LC_TIME",
    "LC_MONETARY",
    "LC_PAPER",
    "LC_NAME",
    "LC_ADDRESS",
    "LC_TELEPHONE",
    "LC_MEASUREMENT",
    "LC_IDENTIFICATION",
];

/// The page changes the language and the formats itself.
pub const CHANGES: bool = true;

/// Nothing on this system is left to a page elsewhere.
pub fn open_page() -> Result<(), String> {
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale {
    /// Such as `sv_SE.UTF-8`.
    pub id: String,
    /// Such as `Swedish (Sweden)`.
    pub name: String,
}

/// A display language and a formats locale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub language: String,
    pub formats: String,
    /// Dates and time, which follow `formats` unless chosen apart.
    pub times: String,
}

impl Choice {
    /// A new region takes dates and time along, unless they were set apart.
    pub fn set_formats(&mut self, formats: String) {
        if self.times == self.formats {
            self.times = formats.clone();
        }
        self.formats = formats;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub date: String,
    pub number: String,
    pub money: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub locales: Vec<Locale>,
    /// What the next sign-in of this person gets.
    pub mine: Choice,
    /// `None` without the system's locale service.
    pub system: Option<Choice>,
    pub preview: Option<Preview>,
    /// The formats name the region here.
    pub region: Option<String>,
}

/// `sv_SE.utf8` and `sv_SE.UTF-8` are the same. Only plain names pass, because
/// one of the files they go into is read by a shell.
fn normal(id: &str) -> Option<String> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_.@-".contains(c);
    let (name, rest) = id.split_once('.')?;
    let (charset, modifier) = match rest.split_once('@') {
        Some((charset, modifier)) => (charset, format!("@{modifier}")),
        None => (rest, String::new()),
    };
    let utf8 = charset.eq_ignore_ascii_case("utf8") || charset.eq_ignore_ascii_case("utf-8");
    (utf8 && !name.is_empty() && id.chars().all(plain)).then(|| format!("{name}.UTF-8{modifier}"))
}

/// The words of a locale definition, such as `language "Swedish"`.
fn word(definition: &str, key: &str) -> Option<String> {
    definition.lines().find_map(|line| {
        let value = line.strip_prefix(key)?;
        if !value.starts_with([' ', '\t']) {
            return None;
        }
        let value = value.trim().strip_prefix('"')?.split('"').next()?;
        (!value.is_empty() && !value.contains('<')).then(|| value.to_owned())
    })
}

/// `definition` is the text of the locale's own source file, if it can be read.
fn name(id: &str, definition: Option<&str>) -> String {
    let language = definition.and_then(|text| word(text, "language"));
    let territory = definition.and_then(|text| word(text, "territory"));
    let code = id.split('.').next().unwrap_or(id);
    let mut name = match (language, territory) {
        (Some(language), Some(territory)) => format!("{language} ({territory})"),
        (Some(language), None) => language,
        _ => code.to_owned(),
    };
    if let Some((_, modifier)) = id.split_once('@') {
        name = format!("{name}, {modifier}");
    }
    name
}

/// The file name of a locale definition: `ca_ES@valencia`.
fn definition_name(id: &str) -> String {
    match id.split_once(".UTF-8") {
        Some((name, modifier)) => format!("{name}{modifier}"),
        None => id.to_owned(),
    }
}

fn installed() -> Result<Vec<Locale>, String> {
    let list = control::run("locale", &["-a"], LIMIT)
        .map_err(|_| "This system cannot list its languages.".to_owned())?;
    let mut locales: Vec<_> = list
        .lines()
        .filter_map(normal)
        .filter(|id| !id.starts_with("C."))
        .map(|id| {
            let file = Path::new(DEFINITIONS).join(definition_name(&id));
            let definition = std::fs::read_to_string(file).ok();
            Locale {
                name: name(&id, definition.as_deref()),
                id,
            }
        })
        .collect();
    locales.sort_by(|a, b| a.name.cmp(&b.name));
    locales.dedup_by(|a, b| a.id == b.id);
    if locales.is_empty() {
        return Err("No languages are installed to choose from.".into());
    }
    Ok(locales)
}

/// The variable a line of these files sets, and its value without quotes.
fn assignment(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    let line = line.strip_prefix("export ").unwrap_or(line);
    let end = line.find(['=', ' ', '\t'])?;
    let (key, rest) = line.split_at(end);
    let rest = rest.trim_start();
    // `.pam_environment` also allows `LANG DEFAULT=value`.
    let value = rest
        .strip_prefix('=')
        .or_else(|| rest.strip_prefix("DEFAULT="))?;
    let value = value.trim();
    // `LANG=C sort list` runs a command, so it is not a setting.
    if !value.starts_with(['"', '\'']) && value.contains([' ', '\t', ';', '&', '|']) {
        return None;
    }
    let value = value.trim_matches(['"', '\'']);
    (!key.is_empty() && !key.starts_with('#')).then_some((key, value))
}

fn value<'a>(text: &'a str, wanted: &str) -> Option<&'a str> {
    text.lines()
        .filter_map(assignment)
        .rfind(|(key, _)| *key == wanted)
        .map(|(_, value)| value)
}

/// The choice after these files are read one after another.
fn choice(files: &[&str]) -> Choice {
    let last = |key| files.iter().rev().find_map(|text| value(text, key));
    let tidy = |id: &str| normal(id).unwrap_or_else(|| id.to_owned());
    let language = last("LANG").map(tidy).unwrap_or_default();
    let formats = last("LC_NUMERIC").map_or_else(|| language.clone(), tidy);
    let times = last("LC_TIME").map_or_else(|| formats.clone(), tidy);
    Choice {
        language,
        formats,
        times,
    }
}

/// The variables a choice stands for.
fn variables(choice: &Choice) -> Vec<(&'static str, String)> {
    let code = choice.language.split('.').next().unwrap_or_default();
    let short = code.split('_').next().unwrap_or_default();
    let mut variables = vec![
        ("LANG", choice.language.clone()),
        ("LANGUAGE", format!("{code}:{short}")),
    ];
    variables.extend(FORMATS.map(|key| {
        let value = if key == "LC_TIME" {
            &choice.times
        } else {
            &choice.formats
        };
        (key, value.clone())
    }));
    variables
}

/// The variables to write for `new`, when `files` are what a sign-in reads.
/// Only what was chosen anew is written, so separately chosen formats stay.
fn changes(files: &[&str], new: &Choice) -> Vec<(&'static str, String)> {
    let old = choice(files);
    variables(new)
        .into_iter()
        .filter_map(|(key, value)| {
            let (before, after) = match key {
                "LANG" | "LANGUAGE" => (&old.language, &new.language),
                "LC_TIME" => (&old.times, &new.times),
                _ => (&old.formats, &new.formats),
            };
            if before != after {
                return Some((key, value));
            }
            // A format without a line of its own would follow the language.
            let follows = key.starts_with("LC_")
                && old.language != new.language
                && !files.iter().any(|text| self::value(text, key).is_some());
            follows.then(|| (key, old.language.clone()))
        })
        .collect()
}

/// Changes the lines that set these variables and leaves every other line.
fn with_variables(text: &str, wanted: &[(&str, String)]) -> String {
    let mut written = Vec::new();
    let mut out = String::new();
    for line in text.lines() {
        let found =
            assignment(line).and_then(|(key, _)| wanted.iter().find(|(wanted, _)| *wanted == key));
        match found {
            Some((key, value)) => {
                if !written.contains(key) {
                    let export = if line.trim_start().starts_with("export ") {
                        "export "
                    } else {
                        ""
                    };
                    out.push_str(&format!("{export}{key}={value}\n"));
                    written.push(*key);
                }
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    for (key, value) in wanted {
        if !written.contains(key) {
            out.push_str(&format!("{key}={value}\n"));
        }
    }
    out
}

/// The `.dmrc` file with its language set. The sign-in screen and Mint's
/// language tool read it.
fn with_dmrc_language(text: &str, language: &str) -> String {
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| !matches!(assignment(line), Some(("Language", _))))
        .map(str::to_owned)
        .collect();
    let section = lines.iter().position(|line| line.trim() == "[Desktop]");
    let after = section.unwrap_or_else(|| {
        lines.push("[Desktop]".into());
        lines.len() - 1
    });
    lines.insert(after + 1, format!("Language={language}"));
    lines.join("\n") + "\n"
}

fn home(file: &str) -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(file))
        .ok_or_else(|| "Your home folder was not found.".into())
}

/// Empty when there is no such file. A file that cannot be read is an error,
/// so it is never written over.
fn text(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err("A language file in your home folder could not be read.".into())
        }
        result => Ok(result.unwrap_or_default()),
    }
}

fn system_file() -> String {
    std::fs::read_to_string(SYSTEM_FILE).unwrap_or_default()
}

fn mine() -> Result<Choice, String> {
    Ok(choice(&[
        &system_file(),
        &text(&home(".pam_environment")?)?,
        &text(&home(".xsessionrc")?)?,
    ]))
}

fn system_variables(bus: &Connection) -> zbus::Result<Vec<String>> {
    Proxy::new(bus, LOCALED, LOCALED_PATH, LOCALED)?.get_property("Locale")
}

fn system() -> Option<Choice> {
    let variables = system_variables(&control::system_bus().ok()?).ok()?;
    Some(choice(&[&variables.join("\n")]))
}

/// The values of `locale -k`: `name="text"` or `name=3`.
fn keyword<'a>(output: &'a str, name: &str) -> &'a str {
    output
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
        .map_or("", |value| value.trim_matches('"'))
}

/// Puts `separator` between groups of digits, counted from the right. The
/// sizes are such as `3;3` or `3;2`, and the last one repeats.
fn grouped(digits: &str, separator: &str, grouping: &str) -> String {
    let sizes: Vec<usize> = grouping
        .split(';')
        .filter_map(|size| size.parse().ok())
        .filter(|size| (1..100).contains(size))
        .collect();
    let mut groups = Vec::new();
    let mut end = digits.len();
    let mut sizes = sizes.iter().copied();
    let mut size = sizes.next();
    while let Some(wanted) = size.filter(|&size| end > size) {
        groups.push(&digits[end - wanted..end]);
        end -= wanted;
        size = sizes.next().or(size);
    }
    groups.push(&digits[..end]);
    groups.reverse();
    groups.join(separator)
}

/// A sample number and price, from what `locale -k` prints.
fn samples(output: &str) -> (String, String) {
    let get = |name| keyword(output, name);
    let number = format!(
        "{}{}89",
        grouped("1234567", get("thousands_sep"), get("grouping")),
        get("decimal_point"),
    );
    let digits = grouped("1234", get("mon_thousands_sep"), get("mon_grouping"));
    let amount = match get("frac_digits").parse::<usize>() {
        Ok(places @ 1..=4) => {
            let point = get("mon_decimal_point");
            format!("{digits}{point}{}", &"5000"[..places])
        }
        _ => digits,
    };
    let symbol = get("currency_symbol");
    let space = if get("p_sep_by_space") == "1" {
        " "
    } else {
        ""
    };
    let money = if get("p_cs_precedes") == "1" {
        format!("{symbol}{space}{amount}")
    } else {
        format!("{amount}{space}{symbol}")
    };
    (number, money)
}

fn preview(choice: &Choice) -> Option<Preview> {
    let locale = format!("LC_ALL={}", normal(&choice.formats)?);
    let times = format!("LC_ALL={}", normal(&choice.times)?);
    let date = [&times, "date", "-u", "-d", "2026-12-31 14:05", "+%A %x, %X"];
    let date = control::run("env", &date, LIMIT).ok()?;
    let keywords = [&locale, "locale", "-k", "LC_NUMERIC", "LC_MONETARY"];
    // Some locales group with a narrow space, which the window's font lacks.
    let output = control::run("env", &keywords, LIMIT)
        .ok()?
        .replace('\u{202f}', "\u{a0}");
    let (number, money) = samples(&output);
    Some(Preview {
        date: date.trim().to_owned(),
        number,
        money,
    })
}

pub fn read() -> Result<Status, String> {
    let locales = installed()?;
    let mine = mine()?;
    let preview = preview(&mine);
    Ok(Status {
        locales,
        system: system(),
        preview,
        mine,
        region: None,
    })
}

/// Tells the account service, which the sign-in screen asks.
fn tell_accounts(bus: &Connection, choice: &Choice) -> zbus::Result<()> {
    let accounts = Proxy::new(bus, ACCOUNTS, "/org/freedesktop/Accounts", ACCOUNTS)?;
    // SAFETY: getuid has no conditions and cannot fail.
    let uid = i64::from(unsafe { libc::getuid() });
    let path: OwnedObjectPath = accounts.call("FindUserById", &(uid,))?;
    let user = Proxy::new(bus, ACCOUNTS, path, "org.freedesktop.Accounts.User")?;
    user.call::<_, _, ()>("SetLanguage", &(&choice.language,))?;
    // Only Ubuntu and its relatives have this one.
    match user.call::<_, _, ()>("SetFormatsLocale", &(&choice.formats,)) {
        Err(zbus::Error::MethodError(name, _, _)) if name.ends_with("UnknownMethod") => Ok(()),
        result => result,
    }
}

/// Whether the service is simply not there, so the files alone must do.
fn absent(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(name, _, _) if name.ends_with("ServiceUnknown"))
}

fn checked(choice: &Choice) -> Result<Choice, String> {
    let plain = || {
        Some(Choice {
            language: normal(&choice.language)?,
            formats: normal(&choice.formats)?,
            times: normal(&choice.times)?,
        })
    };
    plain().ok_or_else(|| "This language cannot be used.".into())
}

/// For this person, from the next sign-in.
pub fn set_mine(choice: &Choice) -> Result<(), String> {
    let choice = checked(choice)?;
    // Read everything first, so nothing is half written.
    let pam = home(".pam_environment")?;
    let xsessionrc = home(".xsessionrc")?;
    let dmrc = home(".dmrc")?;
    let (old_pam, old_rc, old_dmrc) = (text(&pam)?, text(&xsessionrc)?, text(&dmrc)?);
    if let Err(error) = control::asking_bus().and_then(|bus| tell_accounts(&bus, &choice))
        && !absent(&error)
    {
        return Err(control::refused(&error));
    }
    let wanted = changes(&[&system_file(), &old_pam, &old_rc], &choice);
    for (path, new) in [
        (pam, with_variables(&old_pam, &wanted)),
        (xsessionrc, with_variables(&old_rc, &wanted)),
        (dmrc, with_dmrc_language(&old_dmrc, &choice.language)),
    ] {
        control::save_file(&path, &new)
            .map_err(|_| "A language file in your home folder could not be saved.".to_owned())?;
    }
    Ok(())
}

/// The new list for the system service, which drops what it is not given.
fn system_list(old: &[String], choice: &Choice) -> Vec<String> {
    let old = old.join("\n");
    let new = with_variables(&old, &changes(&[&old], choice));
    new.lines().map(str::to_owned).collect()
}

/// For the sign-in screen and everyone without a choice of their own. The
/// system asks for a password.
pub fn set_system(choice: &Choice) -> Result<(), String> {
    let choice = checked(choice)?;
    let change = || {
        let bus = control::asking_bus()?;
        let old = system_variables(&bus)?;
        Proxy::new(&bus, LOCALED, LOCALED_PATH, LOCALED)?
            .call::<_, _, ()>("SetLocale", &(system_list(&old, &choice), true))
    };
    change().map_err(|error| control::refused(&error))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(language: &str, formats: &str) -> Choice {
        Choice {
            language: language.into(),
            formats: formats.into(),
            times: formats.into(),
        }
    }

    #[test]
    fn only_plain_utf8_locale_names_are_used() {
        assert_eq!(normal("sv_SE.utf8").as_deref(), Some("sv_SE.UTF-8"));
        assert_eq!(
            normal("ca_ES.utf8@valencia").as_deref(),
            Some("ca_ES.UTF-8@valencia")
        );
        for bad in [
            "C",
            "POSIX",
            "en_AG",
            "sv_SE.latin1",
            "a b.utf8",
            "x.utf8;rm",
        ] {
            assert_eq!(normal(bad), None, "{bad}");
        }
        assert_eq!(definition_name("ca_ES.UTF-8@valencia"), "ca_ES@valencia");
    }

    #[test]
    fn locales_are_named_in_words() {
        let file = "LC_IDENTIFICATION\nlanguage   \"Swedish\"\nterritory  \"Sweden\"\n";
        assert_eq!(name("sv_SE.UTF-8", Some(file)), "Swedish (Sweden)");
        assert_eq!(name("sv_SE.UTF-8", None), "sv_SE");
        assert_eq!(
            name("ca_ES.UTF-8@valencia", Some("language \"Catalan\"\n")),
            "Catalan, valencia"
        );
    }

    #[test]
    fn later_files_win_at_sign_in() {
        let system = "LANG=\"en_US.UTF-8\"\nLC_NUMERIC=sv_SE.utf8\n";
        assert_eq!(choice(&[system]), pair("en_US.UTF-8", "sv_SE.UTF-8"));
        let pam = "LANG DEFAULT=de_DE.UTF-8\n# LANG=no\n";
        let rc = "export LC_NUMERIC='fr_FR.UTF-8'\n";
        assert_eq!(
            choice(&[system, pam, rc]),
            pair("de_DE.UTF-8", "fr_FR.UTF-8")
        );
        assert_eq!(choice(&["LANG=C"]), pair("C", "C"));
    }

    #[test]
    fn dates_and_time_can_be_set_apart() {
        let file = "LANG=en_US.UTF-8\nLC_NUMERIC=sv_SE.UTF-8\nLC_TIME=en_GB.UTF-8\n";
        let mut chosen = choice(&[file]);
        assert_eq!(chosen.times, "en_GB.UTF-8");
        assert!(variables(&chosen).contains(&("LC_TIME", "en_GB.UTF-8".into())));
        chosen.set_formats("de_DE.UTF-8".into());
        assert_eq!(chosen.times, "en_GB.UTF-8");
        let mut together = pair("en_US.UTF-8", "sv_SE.UTF-8");
        together.set_formats("de_DE.UTF-8".into());
        assert_eq!(together.times, "de_DE.UTF-8");
    }

    #[test]
    fn only_the_language_lines_of_a_file_change() {
        let old = "# mine\nexport PATH=$HOME/bin\nexport LANG=en_US.UTF-8\nLANG=x\n";
        let wanted = [
            ("LANG", "sv_SE.UTF-8".to_owned()),
            ("LC_TIME", "sv_SE.UTF-8".to_owned()),
        ];
        assert_eq!(
            with_variables(old, &wanted),
            "# mine\nexport PATH=$HOME/bin\nexport LANG=sv_SE.UTF-8\nLC_TIME=sv_SE.UTF-8\n"
        );
        let all = variables(&pair("pt_BR.UTF-8", "sv_SE.UTF-8"));
        assert_eq!(all[1], ("LANGUAGE", "pt_BR:pt".to_owned()));
        assert_eq!(all.len(), 11);
    }

    #[test]
    fn a_new_language_keeps_the_other_formats() {
        let file = "LANG=en_US.UTF-8\nLC_NUMERIC=en_US.UTF-8\nLC_PAPER=sv_SE.UTF-8\n";
        let mut chosen = choice(&[file]);
        chosen.language = "de_DE.UTF-8".into();
        let new = with_variables(file, &changes(&[file], &chosen));
        assert_eq!(value(&new, "LANG"), Some("de_DE.UTF-8"));
        assert_eq!(value(&new, "LC_PAPER"), Some("sv_SE.UTF-8"));
        assert_eq!(value(&new, "LC_NUMERIC"), Some("en_US.UTF-8"));
        // It had no line, so it followed the language and now gets one.
        assert_eq!(value(&new, "LC_MONETARY"), Some("en_US.UTF-8"));

        chosen = choice(&[file]);
        chosen.set_formats("de_DE.UTF-8".into());
        let new = with_variables(file, &changes(&[file], &chosen));
        assert_eq!(value(&new, "LC_PAPER"), Some("de_DE.UTF-8"));
        assert_eq!(value(&new, "LANG"), Some("en_US.UTF-8"));
    }

    #[test]
    fn the_session_file_keeps_its_session() {
        assert_eq!(
            with_dmrc_language("[Desktop]\nSession=cinnamon\nLanguage=a\n", "b"),
            "[Desktop]\nLanguage=b\nSession=cinnamon\n"
        );
        assert_eq!(with_dmrc_language("", "b"), "[Desktop]\nLanguage=b\n");
    }

    #[test]
    fn the_system_list_keeps_variables_it_does_not_manage() {
        let old = ["LANG=en_US.UTF-8".into(), "LC_COLLATE=C".into()];
        let new = system_list(&old, &pair("sv_SE.UTF-8", "sv_SE.UTF-8"));
        assert_eq!(new[..2], ["LANG=sv_SE.UTF-8", "LC_COLLATE=C"]);
        assert_eq!(new.len(), 12);
    }

    #[test]
    fn sample_numbers_follow_the_locale() {
        assert_eq!(grouped("1234567", " ", "3;3"), "1 234 567");
        assert_eq!(grouped("12345678", ",", "3;2"), "1,23,45,678");
        assert_eq!(grouped("1234", ",", "-1"), "1234");
        assert_eq!(grouped("123", ",", "3"), "123");
        let swedish = "decimal_point=\",\"\nthousands_sep=\" \"\ngrouping=3;3\n\
            currency_symbol=\"kr\"\nmon_decimal_point=\",\"\nmon_thousands_sep=\" \"\n\
            mon_grouping=3;3\nfrac_digits=2\np_cs_precedes=0\np_sep_by_space=1\n";
        assert_eq!(
            samples(swedish),
            ("1 234 567,89".into(), "1 234,50 kr".into())
        );
        let american = "decimal_point=\".\"\nthousands_sep=\",\"\ngrouping=3\n\
            currency_symbol=\"$\"\nmon_decimal_point=\".\"\nmon_thousands_sep=\",\"\n\
            mon_grouping=3\nfrac_digits=2\np_cs_precedes=1\np_sep_by_space=0\n";
        assert_eq!(
            samples(american),
            ("1,234,567.89".into(), "$1,234.50".into())
        );
    }

    #[test]
    fn a_line_that_runs_a_command_is_left_alone() {
        let wanted = [("LANG", "sv_SE.UTF-8".to_owned())];
        assert_eq!(
            with_variables("LANG=C sort list\nexport LANG=\"en_US.UTF-8\"\n", &wanted),
            "LANG=C sort list\nexport LANG=sv_SE.UTF-8\n"
        );
    }
}
