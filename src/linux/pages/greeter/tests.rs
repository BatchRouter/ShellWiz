use super::*;

fn changes(pairs: &[(&'static str, &str)]) -> Values {
    pairs.iter().map(|(k, v)| (*k, (*v).to_owned())).collect()
}

#[test]
fn a_missing_file_gets_its_section() {
    assert_eq!(
        set("", "Greeter", "draw-grid", Some("false")),
        "[Greeter]\ndraw-grid=false\n"
    );
    assert_eq!(set("", "Greeter", "draw-grid", None), "");
}

#[test]
fn comments_unknown_keys_and_other_sections_stay() {
    let text =
        "# top\n[Greeter]\n#draw-grid=true\n mystery = 1\n\n# about other\n[Other]\ndraw-grid=true";
    let new = set(text, "Greeter", "draw-grid", Some("false"));
    assert_eq!(
        new,
        "# top\n[Greeter]\n#draw-grid=true\n mystery = 1\ndraw-grid=false\n\n# about other\n[Other]\ndraw-grid=true\n"
    );
    assert_eq!(get(&new, "Greeter", "draw-grid"), Some("false"));
    assert_eq!(get(&new, "Greeter", "mystery"), Some("1"));
    assert_eq!(set(&new, "Greeter", "draw-grid", None), format!("{text}\n"));
}

#[test]
fn the_last_of_a_repeated_key_counts_and_all_of_them_go() {
    let text = "[Greeter]\nlogo=a\n[X]\nlogo=x\n[Greeter]\nlogo = b\n";
    assert_eq!(get(text, "Greeter", "logo"), Some("b"));
    assert_eq!(
        set(text, "Greeter", "logo", Some("c")),
        "[Greeter]\nlogo=a\n[X]\nlogo=x\n[Greeter]\nlogo=c\n"
    );
    assert_eq!(
        set(text, "Greeter", "logo", None),
        "[Greeter]\n[X]\nlogo=x\n[Greeter]\n"
    );
}

#[test]
fn damaged_files_are_recognized() {
    assert!(readable("# a\n\n[Seat:*]\na=b\n"));
    assert!(!readable("a=b\n"));
    assert!(!readable("[Seat:*]\nnonsense\n"));
}

#[test]
fn values_are_escaped_as_the_files_want() {
    for value in ["", " lead", "a\\b", "%H:%M"] {
        assert_eq!(unescape(&escape(value)), value);
    }
    assert_eq!(escape(" a"), "\\sa");
}

#[test]
fn later_files_and_the_own_seat_win() {
    let files = Files {
        below: vec!["[Seat:*]\nallow-guest=false\nautologin-user=ann\n".into()],
        seat: "[SeatDefaults]\nautologin-user=bo\n[Seat:seat0]\nautologin-user-timeout=7\n[Seat:*]\nautologin-user-timeout=3\n[Seat:other]\nautologin-user=no\n"
            .into(),
        greeter: "[Greeter]\ndraw-grid=1\n".into(),
    };
    let values = values(&files, &changes(&[("theme-name", "Sea")]));
    assert_eq!(values["allow-guest"], "false");
    assert_eq!(values["autologin-user"], "bo");
    assert_eq!(values["autologin-user-timeout"], "7");
    assert_eq!(values["draw-grid"], "true");
    assert_eq!(values["theme-name"], "Sea");
    assert_eq!(values["content-align"], "left");

    let new = plan(&files, &changes(&[("autologin-user-timeout", "9")]));
    assert_eq!(
        seat_value(layers(&new), "autologin-user-timeout"),
        Some("9")
    );
    assert!(new.seat.contains("[Seat:other]\nautologin-user=no\n"));
    let new = plan(&files, &changes(&[("autologin-user", "cy")]));
    assert_eq!(seat_value(layers(&new), "autologin-user"), Some("cy"));
    assert_eq!(new.greeter, files.greeter);
}

#[test]
fn nobody_removes_the_line_unless_another_file_names_someone() {
    let none = changes(&[("autologin-user", "")]);
    let mut files = Files {
        seat: "[Seat:*]\n# keep\nautologin-user=ann\n".into(),
        ..Files::default()
    };
    assert_eq!(plan(&files, &none).seat, "[Seat:*]\n# keep\n");
    files.below = vec!["[Seat:*]\nautologin-user=bo\n".into()];
    let new = plan(&files, &none);
    assert_eq!(new.seat, "[Seat:*]\n# keep\nautologin-user=\n");
    assert_eq!(seat_value(layers(&new), "autologin-user"), Some(""));
}

fn status() -> Status {
    Status {
        values: values(&Files::default(), &Values::new()),
        accounts: vec![Account {
            name: "ann".into(),
            ..Account::default()
        }],
        themes: vec!["Sea".into()],
        monitors: vec!["DP-1".into()],
        ..Status::default()
    }
}

#[test]
fn only_sound_values_are_written() {
    let status = status();
    for good in [
        ("autologin-user", "ann"),
        ("autologin-user", ""),
        ("autologin-user-timeout", "600"),
        ("cursor-theme-size", "5"),
        ("background-color", "#00fF10"),
        ("theme-name", "Sea"),
        ("only-on-monitor", "DP-1"),
        ("draw-grid", "false"),
    ] {
        assert!(check(&status, &changes(&[good])).is_ok(), "{good:?}");
    }
    for bad in [
        ("autologin-user", "eve"),
        ("autologin-user-timeout", "601"),
        ("cursor-theme-size", "51"),
        ("background-color", "red"),
        ("theme-name", "Gone"),
        ("clock-format", "%H\n[Seat:*]"),
        ("background", "relative.png"),
        ("draw-grid", "yes"),
    ] {
        assert!(check(&status, &changes(&[bad])).is_err(), "{bad:?}");
    }
}

#[test]
fn people_are_told_apart_from_services() {
    let passwd = "root:x:0:0:root:/root:/bin/bash\nann:x:1000:1000:Ann Lee,,,:/home/ann:/bin/bash\nsvc:x:1001:1001::/x:/usr/sbin/nologin\nnobody:x:65534:65534::/:/bin/sh\nbroken\n";
    assert_eq!(
        accounts(passwd, &["ann".into()]),
        [Account {
            name: "ann".into(),
            full_name: "Ann Lee".into(),
            encrypted: true,
        }]
    );
}

#[test]
fn displays_and_defaults_are_read_from_tools() {
    assert_eq!(
        connected("Screen 0: x\neDP-1 connected primary 1x1\n  1x1 60\nHDMI-1 disconnected\n"),
        ["eDP-1"]
    );
    let found = parse_defaults(
        "x.dm.slick-greeter clock-format '%a, %H:%M'\nx.dm.slick-greeter cursor-theme-size 24\n",
    );
    assert_eq!(found["clock-format"], "%a, %H:%M");
    assert_eq!(found["cursor-theme-size"], "24");
    assert_eq!(layout_name("Full_Keys.onboard"), Some("Full Keys".into()));
    assert_eq!(layout_name("a.svg"), None);
}

struct Folder(PathBuf);
impl Folder {
    /// A made-up system that signs people in the usual way.
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("greeter-{name}-{}", std::process::id()));
        for folder in ["usr/sbin", "etc/lightdm", "etc/X11"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        for file in ["usr/sbin/lightdm", "usr/sbin/slick-greeter"] {
            fs::write(root.join(file), "").unwrap();
        }
        fs::write(
            root.join("etc/X11/default-display-manager"),
            "/usr/sbin/lightdm\n",
        )
        .unwrap();
        Self(root)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shell(arguments: &[&str], pictures: &[u8]) -> Result<String, String> {
    control::run_with(
        "/bin/sh",
        arguments,
        Some(pictures),
        Duration::from_secs(10),
    )
}

fn status_of(root: &Path) -> Status {
    let files = files(root).unwrap();
    Status {
        values: values(&files, &Values::new()),
        files,
        ..status()
    }
}

#[test]
fn another_sign_in_program_is_noticed() {
    let system = Folder::new("other");
    let root = &system.0;
    assert!(in_use(root, &files(root).unwrap()));
    let other = Files {
        seat: "[Seat:*]\ngreeter-session=other-greeter\n".into(),
        ..Files::default()
    };
    assert!(!in_use(root, &other));
    fs::create_dir_all(root.join("etc/systemd/system")).unwrap();
    std::os::unix::fs::symlink(
        "/lib/systemd/system/gdm.service",
        root.join("etc/systemd/system/display-manager.service"),
    )
    .unwrap();
    assert!(!in_use(root, &Files::default()));
}

#[test]
fn saving_writes_only_what_changed_and_keeps_the_rest() {
    let system = Folder::new("save");
    let root = &system.0;
    let greeter = root.join("etc/lightdm/slick-greeter.conf");
    let seat = root.join("etc/lightdm/lightdm.conf");

    // Nothing differs, so nothing runs and no file appears.
    let same = changes(&[("draw-grid", "true")]);
    save_with(root, &status_of(root), &same, |_, _| panic!("no run")).unwrap();
    assert!(!greeter.exists() && !seat.exists());

    let hide = changes(&[("greeter-hide-users", "true"), ("autologin-user", "ann")]);
    save_with(root, &status_of(root), &hide, shell).unwrap();
    assert!(!greeter.exists());
    let text = fs::read_to_string(&seat).unwrap();
    assert!(text.contains("greeter-show-manual-login=true\n"), "{text}");
    assert!(text.contains("autologin-user=ann\n"), "{text}");
    assert_eq!(
        fs::metadata(&seat).unwrap().permissions().mode() & 0o777,
        0o644
    );

    fs::write(&greeter, "# mine\n[Greeter]\nstrange='$(x)'\n\n\n").unwrap();
    let grid = changes(&[("draw-grid", "false")]);
    save_with(root, &status_of(root), &grid, shell).unwrap();
    assert_eq!(
        fs::read_to_string(&greeter).unwrap(),
        "# mine\n[Greeter]\nstrange='$(x)'\ndraw-grid=false\n\n\n"
    );
    // No drafts are left behind.
    assert_eq!(names_in(&root.join("etc/lightdm")).len(), 2);
}

#[test]
fn a_file_changed_meanwhile_is_not_overwritten() {
    let system = Folder::new("meanwhile");
    let root = &system.0;
    let greeter = root.join("etc/lightdm/slick-greeter.conf");
    let before = status_of(root);
    fs::write(&greeter, "[Greeter]\nlogo=/x\n").unwrap();
    let result = save_with(root, &before, &changes(&[("draw-grid", "false")]), shell);
    assert!(result.unwrap_err().starts_with("Something else"));
    assert_eq!(
        fs::read_to_string(&greeter).unwrap(),
        "[Greeter]\nlogo=/x\n"
    );
}

#[test]
fn a_private_picture_is_copied_and_others_are_refused() {
    let system = Folder::new("picture");
    let root = &system.0;
    let private = root.join("private");
    fs::create_dir_all(&private).unwrap();
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
    let photo = private.join("my photo.png");
    fs::write(&photo, b"\x89PNG\r\n\x1a\n made up").unwrap();
    let choose = changes(&[("background", photo.to_str().unwrap())]);
    save_with(root, &status_of(root), &choose, shell).unwrap();
    let stored = get(&status_of(root).files.greeter, "Greeter", "background")
        .unwrap()
        .to_owned();
    assert!(
        stored.starts_with("/usr/local/share/backgrounds/my photo-"),
        "{stored}"
    );
    let copy = under(root, &stored);
    assert_eq!(fs::read(&copy).unwrap(), fs::read(&photo).unwrap());
    assert_eq!(
        fs::metadata(&copy).unwrap().permissions().mode() & 0o777,
        0o644
    );

    let text = private.join("notes.jpg");
    fs::write(&text, "not a picture").unwrap();
    let choose = changes(&[("logo", text.to_str().unwrap())]);
    assert!(save_with(root, &status_of(root), &choose, |_, _| panic!("no run")).is_err());
}

#[test]
fn only_what_was_checked_is_copied() {
    let system = Folder::new("checked");
    let root = &system.0;
    let private = root.join("private");
    fs::create_dir_all(&private).unwrap();
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
    let other = private.join("other");
    fs::write(&other, "not a picture").unwrap();
    // More than is read at once, so the second one must start at its place.
    let mut large = b"\x89PNG\r\n\x1a\n".to_vec();
    large.resize(1_500_001, b'x');
    let pictures = [
        ("background", large),
        ("logo", b"\x89PNG\r\n\x1a\n small".to_vec()),
    ];
    let mut choose = Values::new();
    for (key, bytes) in &pictures {
        let file = private.join(key);
        fs::write(&file, bytes).unwrap();
        choose.insert(key, file.to_str().unwrap().to_owned());
    }
    // The files change while the person types the password.
    save_with(root, &status_of(root), &choose, |arguments, input| {
        for (key, _) in &pictures {
            fs::remove_file(private.join(key)).unwrap();
            std::os::unix::fs::symlink(&other, private.join(key)).unwrap();
        }
        shell(arguments, input)
    })
    .unwrap();
    let stored = status_of(root).files.greeter;
    for (key, bytes) in &pictures {
        let copy = under(root, get(&stored, "Greeter", key).unwrap());
        assert!(fs::read(copy).unwrap() == *bytes, "{key}");
    }
    assert_eq!(names_in(&under(root, COPIES)).len(), 2);

    // Half a picture leaves everything as it was.
    fs::remove_file(private.join("logo")).unwrap();
    fs::write(private.join("logo"), b"\x89PNG\r\n\x1a\n new").unwrap();
    let logo = private.join("logo");
    let choose = changes(&[("logo", logo.to_str().unwrap())]);
    let result = save_with(root, &status_of(root), &choose, |arguments, input| {
        shell(arguments, &input[1..])
    });
    assert!(result.unwrap_err().contains("did not arrive whole"));
    assert_eq!(status_of(root).files.greeter, stored);
    assert_eq!(names_in(&under(root, COPIES)).len(), 2);
}

#[test]
fn a_copy_is_shown_under_its_own_name() {
    let copy = format!("{COPIES}/our summer-0a1b2c3d.jpg");
    assert_eq!(shown_name(&copy), "our summer.jpg");
    assert_eq!(
        shown_name("/a/our-summer-0a1b2c3d.jpg"),
        "our-summer-0a1b2c3d.jpg"
    );
    assert_eq!(shown_name(""), "");
}

#[test]
fn a_public_picture_stays_where_it_is() {
    assert!(open_to_all(Path::new("/usr/bin/env")));
    assert!(!open_to_all(Path::new("/nonexistent")));
}
