use super::*;

const SYSTEM: &str =
    "[preferred]\ndefault=xapp;gtk;\norg.freedesktop.impl.portal.Screenshot=xapp;gtk;\n";

struct Root(PathBuf);

impl Root {
    fn new(name: &str) -> (Self, Places) {
        let root = env::temp_dir().join(format!("wiz-portal-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let places = Places {
            config: vec![root.join("home"), root.join("etc")],
            data: vec![root.join("data"), root.join("usr")],
            desktops: vec!["x-cinnamon".into()],
        };
        (Self(root), places)
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn put(file: PathBuf, content: &str) {
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, content).unwrap();
}

#[test]
fn turning_off_takes_away_a_file_that_was_made() {
    let (root, places) = Root::new("made");
    put(
        root.0
            .join("etc/xdg-desktop-portal/x-cinnamon-portals.conf"),
        SYSTEM,
    );
    assert!(!is_on(&places));
    on(&places, Path::new("/opt/a b/program")).unwrap();
    on(&places, Path::new("/opt/a b/program")).unwrap();
    assert!(is_on(&places));
    let made = fs::read_to_string(places.target()).unwrap();
    assert!(made.contains("org.freedesktop.impl.portal.FileChooser=wiz;xapp;gtk;"));
    assert!(made.contains("Screenshot=xapp;gtk;"));
    let service = fs::read_to_string(places.service_file()).unwrap();
    assert!(service.contains("Exec=\"/opt/a b/program\" --old-file-window"));
    off(&places).unwrap();
    assert!(!is_on(&places));
    assert!(places.service_file().exists());
    tidy(&places).unwrap();
    for file in [places.target(), places.portal_file(), places.service_file()] {
        assert!(!file.exists(), "{file:?}");
    }
}

#[test]
fn turning_off_puts_back_the_persons_own_file() {
    let (_root, places) = Root::new("own");
    for own in [
        SYSTEM,
        "[preferred]\norg.freedesktop.impl.portal.FileChooser=kde\ndefault=gtk\n",
        "# mine\n[other]\na=b\n",
    ] {
        put(places.target(), own);
        on(&places, Path::new("/bin/program")).unwrap();
        assert!(is_on(&places), "{own}");
        off(&places).unwrap();
        assert_eq!(fs::read_to_string(places.target()).unwrap(), own);
    }
}

#[test]
fn a_change_of_the_person_while_on_stays() {
    let (root, places) = Root::new("changed");
    put(root.0.join("usr/xdg-desktop-portal/portals.conf"), SYSTEM);
    on(&places, Path::new("/bin/program")).unwrap();
    let mut changed = fs::read_to_string(places.target()).unwrap();
    changed.push_str("org.freedesktop.impl.portal.Secret=keyring;\n");
    put(places.target(), &changed);
    off(&places).unwrap();
    let left = fs::read_to_string(places.target()).unwrap();
    assert_eq!(
        left,
        format!("{SYSTEM}org.freedesktop.impl.portal.Secret=keyring;\n")
    );
}

#[test]
fn the_old_window_is_the_one_named_before_ours() {
    let (root, places) = Root::new("old");
    let conf = root.0.join("etc/xdg-desktop-portal/portals.conf");
    put(conf, "[preferred]\ndefault=none;*\n");
    assert_eq!(old_backend(&places), USUAL);
    let portals = root.0.join("usr/xdg-desktop-portal/portals");
    put(
        portals.join("aa.portal"),
        "[portal]\nDBusName=x.aa\nInterfaces=y;\n",
    );
    let interfaces = format!("[portal]\nDBusName=x.kde\nInterfaces=y;{KEY};\n");
    put(portals.join("kde.portal"), &interfaces);
    assert_eq!(old_backend(&places), "x.kde");
}

#[test]
fn an_older_portal_needs_the_installed_file() {
    assert!(!new_enough("xdg-desktop-portal 1.20.0\n"));
    assert!(new_enough("xdg-desktop-portal 1.21.2\n"));
    assert!(new_enough("xdg-desktop-portal 2.0"));
    assert!(!new_enough(""));
    assert_eq!(PORTAL, include_str!("../../packaging/linux/wiz.portal"));
}
