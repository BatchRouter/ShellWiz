use super::*;

fn env() -> Environment {
    Environment {
        desktops: vec!["X-Cinnamon".into()],
        locales: vec!["sv".into()],
        path: vec!["/bin".into()],
    }
}

#[test]
fn one_choice_covers_every_type_the_app_can_open() {
    assert_eq!(
        covered(
            &["image/jpeg", "image/"],
            "image/png;text/plain;image/jpeg;"
        ),
        ["image/jpeg", "image/png"]
    );
    assert_eq!(
        covered(&["application/pdf"], "application/pdfx;"),
        ["application/pdf"]
    );
}

#[test]
fn startup_files_follow_the_desktop_and_the_switches() {
    let read = |body: &str| {
        startup_from(
            &format!("[Desktop Entry]\n{body}"),
            "a.desktop",
            true,
            &env(),
        )
    };
    let found = read("Name=A\nName[sv]=Å\nExec=run --it\nX-GNOME-Autostart-Delay=5").unwrap();
    assert_eq!(
        (
            found.name.as_str(),
            found.detail.as_str(),
            found.on,
            found.delay
        ),
        ("Å", "run --it", true, 5)
    );
    assert!(!read("Exec=a\nHidden=true").unwrap().on);
    assert!(!read("Exec=a\nX-GNOME-Autostart-enabled=false").unwrap().on);
    for other in ["NoDisplay=true", "OnlyShowIn=KDE;", "NotShowIn=X-Cinnamon;"] {
        assert_eq!(read(&format!("Exec=a\n{other}")), None, "{other}");
    }
    assert!(read("Exec=a\nOnlyShowIn=GNOME;X-Cinnamon;").is_some());
}

#[test]
fn a_value_changes_only_in_the_main_group() {
    let text = "[Desktop Entry]\nName=A\nHidden=true\n[Desktop Action x]\nHidden=true\n";
    assert_eq!(
        with_key(text, "Hidden", "false"),
        "[Desktop Entry]\nName=A\nHidden=false\n[Desktop Action x]\nHidden=true\n"
    );
    assert_eq!(
        with_key(text, "X", "1"),
        "[Desktop Entry]\nName=A\nHidden=true\nX=1\n[Desktop Action x]\nHidden=true\n"
    );
    assert_eq!(
        with_key("[Desktop Entry]", "X", "1"),
        "[Desktop Entry]\nX=1\n"
    );
}

#[test]
fn a_typed_command_runs_as_typed() {
    let text = command_text(" Notes ", r#"sh -c "echo 100% \$HOME""#).unwrap();
    let entry = desktop_entry::parse(&text, "", Path::new("/"), &env()).unwrap();
    assert_eq!(entry.name, "Notes");
    assert_eq!(
        desktop_entry::command_line(&entry).unwrap(),
        ["sh", "-c", "echo 100% $HOME"]
    );
    assert!(command_text("a", "b\nExec=c").is_err());
    assert!(command_text("", "b").is_err());
    assert!(startup_name("../a.desktop").is_err());
    assert!(startup_name(".a.desktop").is_err());
}

#[test]
fn where_an_app_came_from_follows_its_folder() {
    let own = Some(Path::new("/home/me/.local/share"));
    let from = |path: &str| source(Path::new(path), "org.a.B", own);
    let flatpak = |own| Source::Flatpak {
        id: "org.a.B".into(),
        own,
    };
    assert_eq!(from("/usr/share/applications/a.desktop"), Source::System);
    assert_eq!(
        from("/var/lib/flatpak/exports/share/applications/a.desktop"),
        flatpak(false)
    );
    assert_eq!(
        from("/home/me/.local/share/flatpak/exports/share/applications/a.desktop"),
        flatpak(true)
    );
    assert_eq!(
        from("/home/me/.local/share/applications/a.desktop"),
        Source::Launcher
    );
    assert_eq!(
        from("/var/lib/snapd/desktop/applications/a.desktop"),
        Source::Other
    );
}

#[test]
fn needed_parts_are_never_removed() {
    let gone = |name: &str| itself(&format!("{name};1;amd64;installed"));
    assert!(allowed(&[gone("xed")]).is_ok());
    assert!(allowed(&[gone("xed"), gone("cinnamon")]).is_err());
    assert!(allowed(&[gone("linux-image-7.0.0-44-generic")]).is_err());
    assert!(remove_flatpak("--all", true).is_err());
}

/// Only asks. Nothing is removed.
#[test]
#[ignore = "asks this computer's package service"]
fn a_removal_is_planned_on_this_computer() {
    let file = std::env::var("APP_FILE").unwrap();
    println!("{:#?}", plan(Path::new(&file)));
}

#[test]
fn a_default_program_is_stored_so_that_it_is_found() {
    use std::os::unix::fs::PermissionsExt;
    let root = std::env::temp_dir().join(format!("shellwiz-exec-{}", std::process::id()));
    let (bin, apart, flatpaks) = (root.join("bin"), root.join("opt"), root.join("exports"));
    for file in [
        bin.join("calc"),
        apart.join("term"),
        flatpaks.join("org.a.Term"),
    ] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let entry = |exec: String, program: &str| DesktopEntry {
        exec,
        program: program.into(),
        ..Default::default()
    };
    let stored = |entry: &DesktopEntry| {
        command_in(
            entry,
            std::slice::from_ref(&bin),
            std::slice::from_ref(&flatpaks),
        )
    };
    let full = |file: PathBuf| file.to_str().map(str::to_owned);
    assert_eq!(
        stored(&entry("calc %F".into(), "calc")).as_deref(),
        Some("calc")
    );
    let term = apart.join("term");
    let outside = entry(format!("env A=1 {}", term.display()), "term");
    assert_eq!(stored(&outside), full(term));
    let flatpak = entry("/usr/bin/flatpak run org.a.Term".into(), "org.a.Term");
    assert_eq!(stored(&flatpak), full(flatpaks.join("org.a.Term")));
    std::fs::remove_dir_all(root).unwrap();
}
