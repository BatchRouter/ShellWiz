//! Drives and how full they are.
use super::Shown;
use eframe::egui::Ui;
use shellwiz::catalog::Entry;
use wiz_ui::{Button, Icon};

use crate::Action;

pub const PAGE: super::Page = super::Page {
    id: "storage",
    title: "Storage",
    words: "disk space drives filesystem free capacity files usage clean up cleanup temporary cache junk delete",
    rows: &[],
    show,
};

/// Ours, or one the system brought along.
fn measuring(apps: &[Entry]) -> Option<&Entry> {
    let known = |entry: &&Entry| {
        let file = entry.path.file_name().and_then(|name| name.to_str());
        matches!(
            file,
            Some("org.gnome.baobab.desktop" | "org.kde.filelight.desktop")
        )
    };
    let ours = apps.iter().find(|entry| entry.label == "SpaceWiz");
    ours.or_else(|| apps.iter().find(known))
}

fn show(ui: &mut Ui, shown: &mut Shown) {
    shown.views.machine.show(ui, shown.id);
    if let Some(app) = measuring(&shown.model.apps) {
        ui.add_space(8.0);
        let button = Button::secondary(Icon::Drive, "See what takes the space");
        if ui.add(button).clicked() {
            shown.action = Some(Action::Launch(app.clone()));
        }
    }
    #[cfg(target_os = "linux")]
    super::cleanup::show(ui, shown);
}

#[cfg(test)]
mod tests {
    use super::*;
    use shellwiz::catalog::Kind;

    #[test]
    fn our_own_app_comes_first() {
        let app = |label: &str, file: &str| Entry {
            label: label.into(),
            path: format!("/usr/share/applications/{file}").into(),
            kind: Kind::App,
        };
        let theirs = app("Disk Usage Analyzer", "org.gnome.baobab.desktop");
        let both = [theirs.clone(), app("SpaceWiz", "spacewiz.desktop")];
        let label = |apps: &[Entry]| measuring(apps).map(|app| app.label.clone());
        assert_eq!(label(&both).as_deref(), Some("SpaceWiz"));
        assert_eq!(label(&[theirs]).as_deref(), Some("Disk Usage Analyzer"));
        assert_eq!(label(&[app("Files", "nemo.desktop")]), None);
    }
}
