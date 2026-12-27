//! Updates of Flatpak apps.

use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub id: String,
    pub version: String,
    /// What `flatpak update` takes.
    pub reference: String,
    /// Installed for one person only.
    pub own: bool,
}

/// `None` when this system has no Flatpak.
pub fn apps() -> Option<Result<Vec<App>, String>> {
    let mut apps = Vec::new();
    for (flag, own) in [("--system", false), ("--user", true)] {
        let columns = "--columns=name,application,version,ref";
        match control::run(
            "flatpak",
            &["remote-ls", flag, "--updates", columns],
            READ_LIMIT,
        ) {
            Ok(printed) => apps.extend(parse_apps(&printed, own)),
            Err(error) if error == "flatpak is not installed." => return None,
            Err(_) => return Some(Err("The app updates could not be read.".into())),
        }
    }
    let ignore = ignore_list();
    apps.retain(|app| !app_ignored(app, &ignore));
    Some(Ok(apps))
}

pub(super) fn parse_apps(printed: &str, own: bool) -> Vec<App> {
    printed
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t').map(str::trim);
            let (name, id) = (columns.next()?, columns.next()?);
            let (version, reference) = (columns.next()?, columns.next()?);
            safe_reference(reference).then(|| App {
                name: if name.is_empty() { id } else { name }.to_owned(),
                id: id.to_owned(),
                version: version.to_owned(),
                reference: reference.to_owned(),
                own,
            })
        })
        .collect()
}

fn safe_reference(reference: &str) -> bool {
    reference.contains('/')
        && !reference.starts_with('-')
        && reference
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
}

pub(super) fn app_ignored(app: &App, ignore: &[String]) -> bool {
    let bare = |reference: &str| {
        reference
            .trim_start_matches("app/")
            .trim_start_matches("runtime/")
            .to_owned()
    };
    ignore
        .iter()
        .any(|entry| *entry == app.id || bare(entry) == bare(&app.reference))
}

/// Updates exactly the listed apps, so skipped ones stay as they are.
pub fn update_apps(apps: Vec<App>) {
    start(Place::Apps, Activity::UpdatingApps, move || {
        for own in [false, true] {
            let references: Vec<&str> = apps
                .iter()
                .filter(|app| app.own == own)
                .map(|app| app.reference.as_str())
                .collect();
            if references.is_empty() {
                continue;
            }
            let flag = if own { "--user" } else { "--system" };
            let mut arguments = vec!["update", flag, "--noninteractive", "--"];
            arguments.extend(references);
            install_with("flatpak", &arguments)?;
        }
        Ok(Outcome::Done(Some("The apps were updated.")))
    });
}
