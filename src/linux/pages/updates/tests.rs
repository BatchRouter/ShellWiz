use super::*;
use crate::packages::reason;

fn found(info: u32, name: &str) -> (u32, String, String) {
    (info, format!("{name};2.0;amd64;main"), "About it".into())
}

fn sample() -> Listing {
    let sources = HashMap::from([(("libfoo1".to_owned(), "amd64".to_owned()), "foo".to_owned())]);
    listing(
        vec![
            found(5, "zed"),
            found(8, "openssl"),
            found(9, "held"),
            found(6, "libfoo1"),
            found(5, "app"),
        ],
        &control::strings("['fo*', 'zed=1.0']"),
        &sources,
    )
}

#[test]
fn security_comes_first_and_skipped_or_held_stay_apart() {
    let listing = sample();
    let names = |list: &[Update]| list.iter().map(|u| u.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&listing.ready), ["openssl", "app", "zed"]);
    assert_eq!(names(&listing.held), ["held"]);
    // Skipped by its source package name.
    assert_eq!(names(&listing.ignored), ["libfoo1"]);
    assert!(listing.ready[0].security && !listing.ready[1].security);
}

#[test]
fn ignore_patterns_follow_the_update_manager() {
    let list = control::strings("['linux-*', 'vim=9.1', 'lib[a-c]?']");
    assert!(is_ignored(&list, "linux-meta", "1"));
    assert!(is_ignored(&list, "vim", "9.1"));
    assert!(!is_ignored(&list, "vim", "9.2"));
    assert!(is_ignored(&list, "libb2", "1"));
    assert!(!is_ignored(&list, "libd2", "1"));
    assert!(!is_ignored(&list, "linux", "1"));
    assert_eq!(control::strings("@as []"), Vec::<String>::new());
}

#[test]
fn a_plan_with_more_than_updates_is_asked_about() {
    let listing = sample();
    let plan = |lines: &[(u32, &str)]| {
        lines
            .iter()
            .filter_map(|(info, name)| change(*info, &format!("{name};2.0;amd64;x")))
            .collect::<Vec<_>>()
    };
    let only = plan(&[(11, "openssl"), (11, "app"), (10, "other"), (14, "x")]);
    assert_eq!(extras(&only, &listing), Ok(Vec::new()));
    let more = plan(&[(11, "app"), (12, "new"), (13, "old"), (11, "stranger")]);
    let kinds: Vec<_> = extras(&more, &listing)
        .unwrap()
        .into_iter()
        .map(|c| (c.kind, c.name))
        .collect();
    assert_eq!(
        kinds,
        [
            (ChangeKind::Install, "new".to_owned()),
            (ChangeKind::Remove, "old".to_owned()),
            (ChangeKind::Update, "stranger".to_owned()),
        ]
    );
    // Untrusted and unknown steps are never silent.
    assert_eq!(change(23, "a;1;amd64;x").unwrap().kind, ChangeKind::Other);
    // A held or skipped package is never touched.
    assert!(extras(&plan(&[(13, "held")]), &listing).is_err());
    assert!(extras(&plan(&[(11, "libfoo1")]), &listing).is_err());
}

#[test]
fn errors_are_put_in_plain_words() {
    assert_eq!(reason(26, "E: lock"), Failure::Busy);
    assert_eq!(
        reason(13, "\nbroken\nmore"),
        Failure::Other("broken".into())
    );
    assert_eq!(
        tool_failure("E: Could not get lock /var/lib/dpkg/lock"),
        Failure::Busy
    );
    assert_eq!(
        tool_failure("x\nE: No space\n"),
        Failure::Other("No space".into())
    );
    assert_eq!(restart(4), Some(Restart::Computer));
    assert_eq!(restart(3), Some(Restart::Session));
    assert_eq!(restart(1), None);
}

#[test]
fn apps_come_from_tab_separated_lines() {
    let printed = "Editor\torg.example.Editor\t2.0\tapp/org.example.Editor/x86_64/stable\n\
                       Bad\t-x\t1\t--all\n\
                       \torg.example.Platform\t\truntime/org.example.Platform/x86_64/23\n";
    let apps = parse_apps(printed, false);
    assert_eq!(apps.len(), 2);
    assert_eq!(apps[1].name, "org.example.Platform");
    assert!(app_ignored(&apps[0], &["org.example.Editor".into()]));
    assert!(app_ignored(
        &apps[0],
        &["org.example.Editor/x86_64/stable".into()]
    ));
    assert!(!app_ignored(&apps[1], &["org.example.Editor".into()]));
}

#[test]
fn drivers_are_read_with_the_recommended_one_marked() {
    let printed = "== /sys/devices/x ==\nmodalias : pci:v1\nvendor   : Maker\n\
                       model    : Graphics 3000\n\
                       driver   : nvidia-driver-535 - distro non-free recommended\n\
                       driver   : nvidia-driver-470 - distro non-free\n\
                       driver   : xserver-xorg-video-nouveau - distro free builtin\n\
                       driver   : --evil - distro free\n";
    let devices = parse_drivers(printed);
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Graphics 3000");
    assert_eq!(devices[0].drivers.len(), 2);
    assert!(devices[0].drivers[0].recommended && !devices[0].drivers[0].free);
    let listed =
        "nvidia-driver-535, (kernel modules provided by linux-modules-nvidia-535-generic)\n";
    assert_eq!(
        modules_for(listed, "nvidia-driver-535").as_deref(),
        Some("linux-modules-nvidia-535-generic")
    );
    assert_eq!(modules_for(listed, "nvidia-driver-53"), None);
    assert!(!valid_package("a b"));
    assert!(!valid_package("sudo-"));
    assert!(!valid_package("-y"));
    assert!(devices[0].own && devices[0].added().is_empty());
}

#[test]
fn what_runs_a_device_is_read_from_its_folder() {
    let folder = std::env::temp_dir().join(format!("shellwiz-driver-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    assert_eq!(in_use(&folder), None);
    std::os::unix::fs::symlink("../../bus/pci/drivers/nouveau", folder.join("driver")).unwrap();
    assert_eq!(in_use(&folder).as_deref(), Some("nouveau"));
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_driver_goes_with_what_came_along_and_nothing_else() {
    let all = "Remv nvidia-driver-470 [470.1]\nRemv libold:i386 [1.0]\n\
               Remv linux-image-old [6.1]\nRemv nvidia-dkms-470 [470.1]\n";
    let unrelated = parse_plan("Remv linux-image-old [6.1]\n");
    let changes = belonging(parse_plan(all), &unrelated);
    let names = ["nvidia-driver-470", "libold:i386", "nvidia-dkms-470"];
    assert_eq!(going(&changes), names);
    assert!(belonging(unrelated.clone(), &unrelated).is_empty());
}

#[test]
fn a_driver_is_installed_without_removing_unless_agreed() {
    let printed = "Reading package lists...\nInst libnew (1.0 distro [amd64])\n\
                       Inst libold:i386 [1.0] (1.1 distro [i386])\nRemv nvidia-470 [470.1]\n\
                       Conf libnew (1.0 distro [amd64])\n";
    let plan = parse_plan(printed);
    assert_eq!(plan.len(), 3);
    assert_eq!(plan[0].kind, ChangeKind::Install);
    assert_eq!(
        (plan[1].kind, plan[1].arch.as_str()),
        (ChangeKind::Update, "i386")
    );
    assert_eq!(plan[2].kind, ChangeKind::Remove);
    assert_eq!(plan[2].version, "470.1");
    let packages = ["nvidia-driver-535".to_owned()];
    assert!(driver_arguments(&packages, &plan[..2]).contains(&"--no-remove"));
    assert!(!driver_arguments(&packages, &plan).contains(&"--no-remove"));
}

#[test]
fn the_history_counts_what_each_run_did() {
    let log = "\nStart-Date: 2026-01-01  10:00:05\nUpgrade: a:amd64 (1, 2), b:amd64 (1, 2)\n\
                   Remove: c:amd64 (1)\nEnd-Date: 2026-01-01  10:01:00\n\n\
                   Start-Date: 2026-02-02  11:30:00\nInstall: d:amd64 (3, automatic)\n";
    let past = parse_history(log);
    assert_eq!(past.len(), 2);
    assert_eq!(past[0].when, "2026-02-02 11:30");
    assert_eq!(past[0].what, "1 added");
    assert_eq!(past[1].what, "2 updated, 1 removed");
    assert_eq!(past[1].names, "a, b, c");
}

#[test]
fn skip_entries_cannot_break_the_list() {
    assert!(valid_entry("linux-*"));
    assert!(valid_entry("vim=2:9.1~1"));
    for bad in ["", "a b", "a'", "-x", "a\nb"] {
        assert!(!valid_entry(bad), "{bad:?}");
    }
    assert_eq!(
        printed_list(&["a".into(), "b'c".into(), "d".into()]),
        "['a', 'd']"
    );
    assert_eq!(
        file_entries("# x\n\n a \nb\n").collect::<Vec<_>>(),
        ["a", "b"]
    );
}

#[test]
fn firmware_is_read_from_the_newest_release() {
    let printed = r#"{"Devices":[{"Name":"Dock","Releases":[{"Version":"2"},{"Version":"1"}]},{"Name":"Mouse"}]}"#;
    assert_eq!(
        parse_firmware(printed),
        Some(vec![Firmware {
            device: "Dock".into(),
            version: "2".into()
        }])
    );
    assert_eq!(parse_firmware(r#"{"Devices":[]}"#), Some(Vec::new()));
    assert_eq!(parse_firmware("No updates"), None);
}
