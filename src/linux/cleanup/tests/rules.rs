//! Which files count.
use super::*;

#[test]
fn only_the_named_folders_count() {
    let home = Home::new("folders");
    let chrome = ".config/google-chrome/Default";
    for path in [
        ".cache/thumbnails/large/a.png",
        ".cache/thumbnails/large/notes.txt",
        ".cache/fontconfig/f",
        ".cache/qtshadercache-x86/s",
        ".cache/nvidia/GLCache/n",
        ".cache/nvidia/other",
        ".cache/unknown-app/u",
        ".cache/mozilla/firefox/x.default/cache2/entries/1",
        ".cache/mozilla/firefox/x.default/startupCache/s",
        ".cache/google-chrome/Profile 2/Cache/Cache_Data/c",
        ".cache/google-chrome/Crash Reports/Cache/not-a-profile",
    ] {
        home.file(path, "x");
    }
    for name in [
        "GPUCache/g",
        "Code Cache/js/j",
        "Cookies",
        "History",
        "Sessions/s",
        "Local Storage/leveldb/l",
        "Service Worker/CacheStorage/w",
    ] {
        home.file(format!("{chrome}/{name}"), "x");
    }
    let groups = home.look(8);
    assert_eq!(
        found(&groups, Kind::Pictures),
        [".cache/thumbnails/large/a.png"]
    );
    assert_eq!(
        found(&groups, Kind::Apps),
        [
            ".cache/fontconfig/f",
            ".cache/nvidia/GLCache/n",
            ".cache/qtshadercache-x86/s",
        ]
    );
    assert_eq!(
        found(&groups, Kind::Browser("Firefox")),
        [".cache/mozilla/firefox/x.default/cache2/entries/1"]
    );
    assert_eq!(
        found(&groups, Kind::Browser("Chrome")),
        [
            ".cache/google-chrome/Profile 2/Cache/Cache_Data/c",
            ".config/google-chrome/Default/Code Cache/js/j",
            ".config/google-chrome/Default/GPUCache/g",
        ]
    );
}

#[test]
fn a_running_app_keeps_its_files() {
    let home = Home::new("running");
    home.file(".cache/mozilla/firefox/x/cache2/a", "x");
    home.file(".cache/pip/http/b", "x");
    let running = Running {
        programs: ["firefox-bin".to_owned(), "pip3".to_owned()].into(),
        ..Running::default()
    };
    let groups = scan(&home.places(), later(8), &running);
    assert!(groups.iter().all(|group| group.items.is_empty()));
    let close: Vec<_> = groups.iter().flat_map(|group| &group.close).collect();
    assert_eq!(close, [&"Firefox", &"pip"]);
    // Started after the look, it keeps them as well.
    let items = items(home.look(8));
    let moving: Vec<_> = items.iter().collect();
    let result = store::clean(
        &home.places(),
        &moving,
        &[],
        later(8),
        || Running {
            programs: ["firefox".to_owned(), "pip".to_owned()].into(),
            ..Running::default()
        },
        &AtomicBool::new(false),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert_eq!((result.moved, result.stayed), (0, 2));
    assert!(store::rows(&home.places()).unwrap().rows.is_empty());
}

#[test]
fn an_open_file_stays() {
    let home = Home::new("open");
    let path = home.file(".cache/fontconfig/held", "x");
    let _held = fs::File::open(path).unwrap();
    let running = Running::now();
    assert!(scan(&home.places(), later(8), &running).is_empty());
}

#[test]
fn files_of_the_last_seven_days_stay() {
    let home = Home::new("days");
    let path = home.file(".cache/fontconfig/f", "x");
    let written = fs::metadata(path).unwrap().modified().unwrap();
    let written = written
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let count = |now| items(scan(&home.places(), now, &Running::default())).len();
    assert_eq!(count(written + 7 * DAY), 0);
    assert_eq!(count(written + 7 * DAY + 1), 1);
}

#[test]
fn links_special_files_and_hard_links_stay() {
    let home = Home::new("links");
    let outside = Home::new("links-outside");
    outside.file("secret", "s");
    home.file(".cache/fontconfig/plain", "x");
    let kept = home.file("Documents/kept", "k");
    let folder = home.0.join(".cache/fontconfig");
    symlink(&kept, folder.join("link")).unwrap();
    symlink(&outside.0, folder.join("folder-link")).unwrap();
    fs::hard_link(&kept, folder.join("hard")).unwrap();
    let pipe = std::ffi::CString::new(folder.join("pipe").as_os_str().as_bytes()).unwrap();
    // SAFETY: the name lives through the call.
    assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
    // A whole folder of copies that is a link is not entered.
    fs::create_dir_all(home.0.join(".cache/mozilla/firefox/p")).unwrap();
    symlink(&outside.0, home.0.join(".cache/mozilla/firefox/p/cache2")).unwrap();
    assert_eq!(
        found(&home.look(8), Kind::Apps),
        [".cache/fontconfig/plain"]
    );
    assert!(found(&home.look(8), Kind::Browser("Firefox")).is_empty());
}

#[test]
fn a_folder_outside_the_home_folder_is_not_looked_at() {
    let home = Home::new("outside-home");
    let other = Home::new("outside-cache");
    other.file("fontconfig/f", "x");
    let at = |path: &str| home.0.join(path);
    let places = Places::new(
        &home.0,
        &other.0,
        &home.0.join("../x"),
        &at(".local/share"),
        &at(".local/state"),
    )
    .unwrap();
    assert!(places.cache.is_none() && places.config.is_none());
    assert!(scan(&places, later(8), &Running::default()).is_empty());
    assert!(Places::new(&home.0, &other.0, &other.0, &other.0, &other.0).is_none());
}

#[test]
fn block_files_go_together_or_not_at_all() {
    let home = Home::new("blocks");
    let folder = ".config/chromium/Default/GPUCache";
    for name in ["index", "data_0", "data_1"] {
        home.file(format!("{folder}/{name}"), "x");
    }
    assert_eq!(found(&home.look(8), Kind::Browser("Chromium")).len(), 3);
    fs::hard_link(home.0.join(folder).join("data_1"), home.0.join("other")).unwrap();
    assert!(found(&home.look(8), Kind::Browser("Chromium")).is_empty());
}

#[test]
fn logs_are_old_logs_and_not_journals_of_a_database() {
    let home = Home::new("logs");
    for name in [
        "app/app.log",
        "app/app.log.1",
        "app/app.log.2.gz",
        "app/app.old.log",
        "app/notes.txt",
        "app/000003.log",
        "db/CURRENT",
        "db/journal.log",
    ] {
        home.file(format!(".local/state/{name}"), "x");
    }
    assert!(found(&home.look(29), Kind::Logs).is_empty());
    assert_eq!(
        found(&home.look(31), Kind::Logs),
        [
            ".local/state/app/app.log",
            ".local/state/app/app.log.1",
            ".local/state/app/app.log.2.gz",
            ".local/state/app/app.old.log",
        ]
    );
}

#[test]
fn a_name_is_one_name_and_a_path_stays_below() {
    let home = Home::new("below");
    home.file("a/f", "x");
    let folder = fsx::Folder::root(&home.0).unwrap();
    assert!(folder.open(Path::new("..")).is_err());
    assert!(folder.open(Path::new("/etc")).is_err());
    assert!(folder.stat(OsStr::new("a/f")).is_err());
    assert!(folder.stat(OsStr::new("..")).is_err());
    symlink("a", home.0.join("l")).unwrap();
    assert!(folder.open(Path::new("l")).is_err());
}
