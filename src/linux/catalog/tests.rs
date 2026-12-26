use super::*;

fn app(label: &str, path: &str) -> Entry {
    Entry {
        label: label.into(),
        path: path.into(),
        kind: Kind::App,
    }
}

#[test]
fn task_manager_prefers_taskwiz_then_the_system_monitor() {
    let monitor = app("System Monitor", "/a/org.gnome.SystemMonitor.desktop");
    let mut apps = vec![app("Editor", "/a/xed.desktop"), monitor.clone()];
    assert_eq!(task_manager(&apps), Some(&monitor));
    apps.push(app("TaskWiz", "/a/taskwiz.desktop"));
    assert_eq!(task_manager(&apps).unwrap().label, "TaskWiz");
    assert!(task_manager(&apps[..1]).is_none());
}

#[test]
fn menu_entries_skip_hidden_helpers_and_exact_copies() {
    let entry = |id: &str, name: &str, shown| DesktopEntry {
        path: id.into(),
        name: name.into(),
        exec: "run".into(),
        shown,
        ..Default::default()
    };
    let apps = menu_entries(&[
        entry("/z", "zed", true),
        entry("/h", "Helper", false),
        entry("/a", "Alpha", true),
        entry("/b", "Alpha", true),
    ]);
    let labels: Vec<_> = apps.iter().map(|a| a.label.as_str()).collect();
    assert_eq!(labels, ["Alpha", "zed"]);
}

#[test]
fn launching_reports_a_missing_program() {
    let entry = |exec: &str| DesktopEntry {
        name: "Tool".into(),
        exec: exec.into(),
        ..Default::default()
    };
    let path = [PathBuf::from("/bin")];
    assert_eq!(
        launch_line(&entry("/opt/gone/tool %U"), &path).unwrap_err(),
        "Tool could not start. The program “tool” is not installed."
    );
    let line = launch_line(&entry("sh -c true"), &path).unwrap();
    assert_eq!(line, ["/bin/sh", "-c", "true"]);
}

#[test]
fn started_programs_get_their_own_session() {
    let mut command = Command::new("sh");
    // The session ID in /proc equals the process ID for a session leader.
    command.args(["-c", "read -r a b c d e f rest </proc/$$/stat; [ $f = $$ ]"]);
    let ended = start(command, "sh").unwrap();
    assert_eq!(ended.recv_timeout(Duration::from_secs(5)), Ok(Some(0)));
}

#[test]
fn user_folders_keep_their_names_on_disk() {
    let config = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Skrivbord\"\nXDG_MUSIC_DIR=\"$HOME/\"\nXDG_VIDEOS_DIR=\"/data/video\"\n";
    let folders = user_folders(config, Path::new("/h"));
    let of = |label| folders.iter().find(|f| f.0 == label).map(|f| f.1.clone());
    assert_eq!(of("Desktop"), Some("/h/Skrivbord".into()));
    assert_eq!(of("Documents"), Some("/h/Documents".into()));
    assert_eq!(of("Videos"), Some("/data/video".into()));
    assert_eq!(of("Music"), None);
}

#[test]
fn default_applications_keep_their_order() {
    let mut defaults = HashMap::new();
    add_defaults(
        "[Added Associations]\ntext/plain=no.desktop\n[Default Applications]\ntext/plain=one.desktop;two.desktop;\n",
        &mut defaults,
    );
    add_defaults(
        "[Default Applications]\ntext/plain=three.desktop",
        &mut defaults,
    );
    assert_eq!(
        defaults["text/plain"],
        ["one.desktop", "two.desktop", "three.desktop"]
    );
}

#[test]
fn search_output_is_filtered() {
    let results = parse_search_results(
        br#"{"results":[{"kind":"file","path":"/a/b.txt"},{"kind":"file","path":"rel"},{"kind":"other","path":"/x"},{"kind":"directory","path":"/a"},{"kind":"file","path":"/a/b.txt"}]}"#,
        &[],
    )
    .unwrap();
    let labels: Vec<_> = results.iter().map(|e| (e.label.as_str(), e.kind)).collect();
    assert_eq!(labels, [("b.txt", Kind::File), ("a", Kind::Folder)]);
    assert!(parse_search_results(b"no", &[]).is_err());
    for noisy in [
        "/h/.config/a",
        "/h/x/.hidden",
        "/var/cache/a",
        "/h/p/node_modules/a",
    ] {
        assert!(is_noise(noisy.as_bytes()), "{noisy}");
    }
    assert!(!is_noise(b"/h/Documents/cache notes.txt"));
    assert_eq!(locate_pattern("report"), "report");
    assert_eq!(locate_pattern("a[1]"), r"*a\[1\]*");
}

#[test]
fn the_state_of_the_index_is_read() {
    let output = br#"{"background_running":false,"database":{"path":"/x"},"entries":3,"indexed_roots":1,"roots":2}
"#;
    let status = parse_status(output).expect("status");
    assert_eq!((status.roots, status.indexed_roots), (2, 1));
    assert!(!status.background_running);
    assert_eq!(parse_status(&output[..20]), None);
    assert_eq!(parse_status(b"SearchWiz: no"), None);
    let roots = ["/h/Documents", "/h", "/data"].map(std::path::PathBuf::from);
    assert_eq!(
        outermost(roots.into()),
        ["/h", "/data"].map(std::path::PathBuf::from)
    );
}

#[test]
fn apps_for_a_type_are_read_with_the_usual_one_first() {
    let text = "Default application for “text/plain”: b.desktop\nRegistered applications:\n\ta.desktop\n\tb.desktop\nNo recommended applications\n";
    let ids = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(parse_apps(text), (true, ids(&["b.desktop", "a.desktop"])));
    let text = "No default applications for “a/b”\nRegistered applications:\n\ta.desktop\n";
    assert_eq!(parse_apps(text), (false, ids(&["a.desktop"])));
    assert_eq!(
        parse_apps("No default applications for “a/b”\n"),
        (false, vec![])
    );
}
