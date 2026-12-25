use super::*;

fn env() -> Environment {
    Environment {
        desktops: vec!["X-Cinnamon".into()],
        locales: locales("sv_SE.UTF-8"),
        path: vec!["/bin".into()],
    }
}

fn entry(id: &str, body: &str) -> Option<DesktopEntry> {
    let text = format!("[Desktop Entry]\nType=Application\n{body}\n");
    parse(&text, id, Path::new("/apps").join(id).as_path(), &env())
}

#[test]
fn names_follow_the_locale_and_later_groups_are_ignored() {
    assert_eq!(
        locales("sr_RS.UTF-8@latin"),
        ["sr_RS@latin", "sr_RS", "sr@latin", "sr"]
    );
    assert!(locales("C.UTF-8").is_empty());
    let found = entry(
        "a.desktop",
        "Name=Files\nName[sv]=Filer\nExec=sh\n[Desktop Action x]\nName=Other\nExec=no",
    )
    .unwrap();
    assert_eq!((found.name.as_str(), found.exec.as_str()), ("Filer", "sh"));
}

#[test]
fn visibility_keys_decide_what_menus_show() {
    let shown = |extra: &str| entry("a.desktop", &format!("Name=A\nExec=sh\n{extra}"));
    assert!(shown("").unwrap().shown);
    assert!(shown("OnlyShowIn=GNOME;X-Cinnamon;").unwrap().shown);
    for hidden in ["NoDisplay=true", "OnlyShowIn=KDE;", "NotShowIn=X-Cinnamon;"] {
        assert!(!shown(hidden).unwrap().shown, "{hidden}");
    }
    assert!(shown("Hidden=true").is_none());
    assert!(shown("TryExec=shellwiz-not-installed").is_none());
    assert!(shown("TryExec=sh").is_some());
}

#[test]
fn broken_entries_are_skipped() {
    for body in [
        "Exec=sh",
        "Name=A",
        "Name=A\nExec=sh \"open",
        "Name=A\nExec=sh %z",
        "Name=A\nExec=A=1 sh",
    ] {
        assert!(entry("a.desktop", body).is_none(), "{body}");
    }
    assert!(parse("Name=A\nExec=sh", "a.desktop", Path::new("/a"), &env()).is_none());
}

#[test]
fn exec_follows_quoting_and_field_codes() {
    let command = |exec: &str| {
        let entry = DesktopEntry {
            name: "My App".into(),
            path: "/apps/a.desktop".into(),
            icon: "my-icon".into(),
            exec: unescape(exec),
            ..Default::default()
        };
        command_line(&entry).unwrap()
    };
    assert_eq!(command("app %U --new %f"), ["app", "--new"]);
    assert_eq!(
        command(r#""/opt/My App/run" --title=%c %i 100%% %k"#),
        [
            "/opt/My App/run",
            "--title=My App",
            "--icon",
            "my-icon",
            "100%",
            "/apps/a.desktop"
        ]
    );
    // A literal backslash takes four in the file, a dollar sign two.
    assert_eq!(command(r#"app "a\\\\b \\$HOME""#), ["app", r"a\b $HOME"]);
    // Nothing is expanded or run by a shell.
    assert_eq!(command("app $HOME;rm `x`"), ["app", "$HOME;rm", "`x`"]);
    assert_eq!(
        command("sh -c 'echo %s; run %U'"),
        ["sh", "-c", "echo %s; run "]
    );
}

#[test]
fn files_go_where_the_app_asks_for_them() {
    let lines = |exec: &str, files: &[&str]| {
        let entry = DesktopEntry {
            name: "App".into(),
            exec: exec.into(),
            ..Default::default()
        };
        let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
        command_lines(&entry, &files)
    };
    let two = ["/a b", "/$(x);y"];
    assert_eq!(
        lines("app %U --new", &two).unwrap(),
        [["app", "/a b", "/$(x);y", "--new"]]
    );
    assert_eq!(
        lines("app --open=%f", &two).unwrap(),
        [["app", "--open=/a b"], ["app", "--open=/$(x);y"]]
    );
    for exec in ["app", "app --new", "sh -c 'run %f'"] {
        assert_eq!(
            lines(exec, &two).unwrap_err(),
            "App cannot open files this way.",
            "{exec}"
        );
    }
}

#[test]
fn an_app_offers_the_tasks_that_it_lists() {
    let text = "[Desktop Entry]\nName=A\nExec=a\nActions=two;one;gone;\n\
        [Desktop Action one]\nName=One\nName[sv]=Ett\nExec=a --one\n\
        [Desktop Action unlisted]\nName=No\nExec=no\n\
        [Desktop Action two]\nName=Two\nExec=a --two %u";
    let found = actions(text, &env());
    let shown: Vec<_> = found
        .iter()
        .map(|task| (task.name.as_str(), task.exec.as_str()))
        .collect();
    assert_eq!(shown, [("Two", "a --two %u"), ("Ett", "a --one")]);
}

#[test]
fn the_program_looks_past_launch_wrappers() {
    let found = entry("a.desktop", "Name=A\nExec=env LANG=C /usr/bin/tool %F").unwrap();
    assert_eq!(found.program, "tool");
    assert!(!found.has_arguments);
    let flatpak = entry(
        "b.desktop",
        "Name=B\nExec=/usr/bin/flatpak run --branch=stable org.example.B\nX-Flatpak=org.example.B",
    )
    .unwrap();
    assert_eq!(flatpak.program, "org.example.B");
}

#[test]
fn the_first_folder_wins_and_can_delete_an_app() {
    let root = std::env::temp_dir().join(format!("shellwiz-apps-{}", std::process::id()));
    let (user, system) = (root.join("user"), root.join("system"));
    for folder in [&user, &system.join("kde")] {
        fs::create_dir_all(folder).unwrap();
    }
    let file = |name: &str| format!("[Desktop Entry]\nType=Application\nName={name}\nExec=sh");
    fs::write(user.join("one.desktop"), file("Mine")).unwrap();
    fs::write(system.join("one.desktop"), file("Theirs")).unwrap();
    fs::write(user.join("two.desktop"), file("Gone") + "\nHidden=true").unwrap();
    fs::write(system.join("two.desktop"), file("Two")).unwrap();
    // Not a desktop entry at all, so the system file still counts.
    fs::write(user.join("three.desktop"), [0xff, 0xfe]).unwrap();
    fs::write(system.join("three.desktop"), file("Three")).unwrap();
    fs::write(system.join("kde/four.desktop"), file("Four")).unwrap();
    let index = Index::load(&[user.clone(), system.clone()], &env());
    let mut found: Vec<_> = index
        .entries
        .iter()
        .map(|e| (e.id.as_str(), e.name.as_str()))
        .collect();
    found.sort_unstable();
    assert_eq!(
        found,
        [
            ("kde-four.desktop", "Four"),
            ("one.desktop", "Mine"),
            ("three.desktop", "Three")
        ]
    );
    assert!(!index.changed());
    fs::remove_dir_all(&root).unwrap();
    assert!(index.changed());
}

#[test]
fn windows_find_their_entry() {
    let index = Index {
        entries: [
            (
                "web.desktop",
                "Name=Web app\nExec=browser --app=x\nStartupWMClass=crx_x",
            ),
            (
                "helper.desktop",
                "Name=Helper\nExec=browser\nStartupWMClass=browser-x\nNoDisplay=true",
            ),
            (
                "browser.desktop",
                "Name=Browser\nExec=browser %U\nStartupWMClass=browser-x",
            ),
            (
                "org.gnome.Calculator.desktop",
                "Name=Calculator\nExec=gnome-calculator",
            ),
            ("editor.desktop", "Name=Editor\nExec=xed %U"),
            ("tool.desktop", "Name=Tool\nExec=sh"),
        ]
        .into_iter()
        .map(|(id, body)| entry(id, body).unwrap())
        .collect(),
        stamps: Vec::new(),
    };
    let name = |app_id: &str, exe: Option<&str>| {
        index
            .for_window(app_id, exe.map(Path::new))
            .map(|e| e.name.as_str())
    };
    assert_eq!(name("Browser-x", None), Some("Browser"));
    assert_eq!(name("crx_x", None), Some("Web app"));
    assert_eq!(name("org.gnome.calculator", None), Some("Calculator"));
    assert_eq!(name("Calculator", None), Some("Calculator"));
    assert_eq!(name("Gnome-calculator", None), Some("Calculator"));
    assert_eq!(name("Xed", None), Some("Editor"));
    assert_eq!(name("Odd", Some("/usr/bin/xed")), Some("Editor"));
    assert_eq!(name("Odd", Some("/usr/bin/browser")), Some("Browser"));
    assert_eq!(name("Odd", Some("/usr/bin/sh")), None);
    assert_eq!(name("", None), None);
}
