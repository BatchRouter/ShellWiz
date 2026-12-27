//! Installed apps and removing them.

use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Installed for everyone from the system's packages.
    System,
    Flatpak {
        id: String,
        own: bool,
    },
    /// Only a launcher in the person's own folder.
    Launcher,
    /// From something this page cannot remove.
    Other,
}

#[derive(Clone)]
pub struct Installed {
    pub name: String,
    pub detail: String,
    pub path: PathBuf,
    pub source: Source,
    pub art: Option<icon_theme::Art>,
}

/// Every app in the menu, with its icon drawn `edge` pixels large.
pub fn installed(edge: u32) -> Vec<Installed> {
    let env = Environment::current();
    let own = own_data();
    let mut seen = HashSet::new();
    let mut apps: Vec<_> = desktop_entry::index()
        .entries
        .iter()
        // The pages of the desktop's own settings are launchers too.
        .filter(|entry| entry.shown && entry.program != "cinnamon-settings")
        .filter(|entry| seen.insert((entry.name.clone(), entry.exec.clone())))
        .map(|entry| Installed {
            name: entry.name.clone(),
            detail: comment(&entry.path, &env),
            source: source(&entry.path, &entry.program, own.as_deref()),
            path: entry.path.clone(),
            art: icon_theme::art(&entry.icon, edge),
        })
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

fn comment(path: &Path, env: &Environment) -> String {
    let text = read_text(path).unwrap_or_default();
    let keys = keys(&text);
    env.locales
        .iter()
        .find_map(|locale| keys.get(format!("Comment[{locale}]").as_str()))
        .or_else(|| keys.get("Comment"))
        .map(|value| unescape(value))
        .unwrap_or_default()
}

/// Whether the page can remove this app at all. Reads no file.
pub fn can_remove(path: &Path) -> bool {
    let own = own_data();
    catalog::own_page(path).is_none() && source(path, "", own.as_deref()) != Source::Other
}

fn own_data() -> Option<PathBuf> {
    shellwiz::native::absolute("XDG_DATA_HOME")
        .or_else(|| shellwiz::native::absolute("HOME").map(|home| home.join(".local/share")))
}

pub(super) fn source(path: &Path, program: &str, own: Option<&Path>) -> Source {
    let exported = "flatpak/exports/share/applications";
    let flatpak = |own| Source::Flatpak {
        id: program.to_owned(),
        own,
    };
    if path.starts_with(Path::new("/var/lib").join(exported)) {
        flatpak(false)
    } else if own.is_some_and(|own| path.starts_with(own.join(exported))) {
        flatpak(true)
    } else if own.is_some_and(|own| path.starts_with(own)) {
        Source::Launcher
    } else if path.starts_with("/usr/share/applications") {
        Source::System
    } else {
        Source::Other
    }
}

/// What removing an app would do. The first change is the app itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    package: String,
    pub changes: Vec<Change>,
}

/// Asks the system what would go, without changing anything.
pub fn plan(path: &Path) -> Result<Plan, String> {
    let file = path
        .to_str()
        .ok_or("This app has a name that cannot be used.")?;
    let mut owners = Vec::new();
    packages::transaction("SearchFiles", &(INSTALLED, &[file][..]), |event| {
        if let Event::Package(_, id, _) = event {
            owners.push(id);
        }
    })
    .map_err(reason)?;
    let [package] = <[String; 1]>::try_from(owners).map_err(|found| match found.len() {
        0 => "No package of the system owns this app, so it cannot be removed from here.",
        _ => "More than one package owns this app, so it cannot be removed from here.",
    })?;
    let changes = simulate(&package)?;
    Ok(Plan { package, changes })
}

fn simulate(package: &str) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    packages::transaction(
        "RemovePackages",
        &(ONLY_TRUSTED | SIMULATE, &[package][..], true, false),
        |event| {
            if let Event::Package(info, id, _) = event {
                changes.extend(packages::change(info, &id));
            }
        },
    )
    .map_err(reason)?;
    let name = packages::parts(package).0;
    if !changes
        .iter()
        .any(|c| c.kind == ChangeKind::Remove && c.name == name)
    {
        changes.insert(0, itself(package));
    }
    // The app first, then what goes with it.
    changes.sort_by_key(|change| change.name != name);
    allowed(&changes)?;
    Ok(changes)
}

pub(super) fn itself(package: &str) -> Change {
    let (name, version, arch) = packages::parts(package);
    Change {
        kind: ChangeKind::Remove,
        name,
        version,
        arch,
    }
}

pub(super) fn allowed(changes: &[Change]) -> Result<(), String> {
    let gone = |change: &&Change| {
        change.kind == ChangeKind::Remove
            && (NEEDED.contains(&change.name.as_str()) || change.name.starts_with("linux-image-"))
    };
    match changes.iter().find(gone) {
        Some(change) => Err(format!(
            "Removing this would also remove {}, which the system needs. Nothing changed.",
            change.name
        )),
        None => Ok(()),
    }
}

/// Removes what the person agreed to and nothing else.
pub fn remove_package(plan: &Plan) -> Result<(), String> {
    // Other software may have changed while the question was open.
    let now = simulate(&plan.package)?;
    if !now.iter().all(|change| plan.changes.contains(change)) {
        return Err("What would be removed has changed. Look at it again.".into());
    }
    packages::transaction(
        "RemovePackages",
        &(ONLY_TRUSTED, &[plan.package.as_str()][..], true, false),
        |_| {},
    )
    .map_err(reason)
}

/// The person's own files of the app stay.
pub fn remove_flatpak(id: &str, own: bool) -> Result<(), String> {
    let known = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if id.is_empty() || id.starts_with('-') || !id.chars().all(known) {
        return Err("This app has a name that cannot be used.".into());
    }
    let place = if own { "--user" } else { "--system" };
    packages::install_with(
        "flatpak",
        &["uninstall", place, "--noninteractive", "--", id],
    )
    .map_err(reason)
}

/// Moves the launcher to the Trash, so it can be put back.
pub fn remove_launcher(path: &Path) -> Result<(), String> {
    let file = path
        .to_str()
        .ok_or("This app has a name that cannot be used.")?;
    control::run("gio", &["trash", "--", file], QUICK)
        .map(drop)
        .map_err(|_| "The launcher could not be moved to the Trash.".into())
}

fn reason(failure: Failure) -> String {
    match failure {
        Failure::Busy => {
            "Another program is installing software. Try again when it is done.".into()
        }
        Failure::Other(text) => text,
    }
}

pub fn removable(source: &Source) -> bool {
    *source != Source::Other
}

/// Packages can take others with them, so the system is asked first.
pub fn needs_plan(source: &Source) -> bool {
    *source == Source::System
}

/// What is said before an app without a plan goes.
pub fn note(source: &Source) -> &'static str {
    match source {
        Source::Launcher => {
            "This moves only its menu entry to the Trash. The program itself stays."
        }
        _ => "Your own files from this app stay.",
    }
}

/// The names of what else goes, and of what else changes.
pub fn others(plan: &Plan) -> (String, String) {
    let names = |gone: bool| {
        plan.changes
            .iter()
            .skip(1)
            .filter(|change| (change.kind == ChangeKind::Remove) == gone)
            .map(|change| change.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    (names(true), names(false))
}

pub fn remove(path: &Path, source: &Source, plan: Option<Plan>) -> Result<bool, String> {
    match source {
        Source::Flatpak { id, own } => remove_flatpak(id, *own),
        Source::Launcher => remove_launcher(path),
        _ => remove_package(&plan.ok_or("This app cannot be removed from here.")?),
    }
    .map(|()| true)
}
