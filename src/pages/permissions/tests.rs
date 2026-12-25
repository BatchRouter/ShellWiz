use super::*;

fn words(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}

#[test]
fn stored_answers_are_read() {
    assert_eq!(
        stored(Kind::Camera, &words(&["yes"])),
        (true, String::new())
    );
    assert_eq!(
        stored(Kind::Camera, &words(&["no"])),
        (false, String::new())
    );
    let (on, detail) = stored(Kind::Background, &words(&["ask"]));
    assert_eq!((on, detail.as_str()), (false, "Asks each time"));
    assert_eq!(stored(Kind::Screenshot, &[]), (false, String::new()));
}

#[test]
fn a_location_says_when_it_was_last_used() {
    let (on, detail) = stored(Kind::Location, &words(&["EXACT", "1798156800"]));
    assert_eq!((on, detail.as_str()), (true, "Last used 25 December 2026"));
    assert_eq!(
        stored(Kind::Location, &words(&["NONE", "0"])),
        (false, String::new())
    );
    // No time is made up.
    let (on, detail) = stored(Kind::Location, &words(&["CITY", "soon"]));
    assert_eq!((on, detail.as_str()), (true, ""));
    assert_eq!(day(0), "1 January 1970");
    assert_eq!(day(951_782_400), "29 February 2000");
}

#[test]
fn a_turned_switch_stores_the_answer_and_keeps_the_time() {
    assert_eq!(store_values(Kind::Camera, false, &[]), words(&["no"]));
    let old = words(&["EXACT", "77"]);
    assert_eq!(
        store_values(Kind::Location, false, &old),
        words(&["NONE", "77"])
    );
    assert_eq!(
        store_values(Kind::Location, true, &[]),
        words(&["EXACT", "0"])
    );
}

const SHIPPED: &str = "[Application]\nname=org.example.Chat\n\n[Context]\nshared=network;\n\
sockets=x11;pulseaudio;\ndevices=all;\n\
filesystems=xdg-download;xdg-pictures:ro;xdg-run/pipewire-0;xdg-config/kdeglobals:ro;\n\n\
[Session Bus Policy]\norg.freedesktop.Notifications=talk\n";

fn shipped() -> Context {
    let mut context = Context::default();
    context.apply(SHIPPED);
    context
}

#[test]
fn an_app_has_switches_for_what_it_asks_for() {
    let permissions = shipped().permissions();
    let found: Vec<_> = permissions.iter().map(|p| (p.kind, p.on)).collect();
    assert_eq!(
        found,
        [
            (Kind::Devices, true),
            (Kind::Sound, true),
            (Kind::Files, true)
        ]
    );
    assert_eq!(permissions[2].detail, "Downloads, Pictures (read only)");
    let mut quiet = Context::default();
    quiet.apply("[Context]\ndevices=dri;\nfilesystems=xdg-run/keyring;host-etc;\n");
    assert!(quiet.permissions().is_empty() && !quiet.escapes());
}

#[test]
fn later_files_win() {
    let mut context = shipped();
    context.apply("[Context]\ndevices=!all;\nfilesystems=!xdg-download;\n");
    assert!(!context.on(Kind::Devices) && context.on(Kind::Files));
    assert_eq!(context.permissions()[2].detail, "Pictures (read only)");
    context.apply("[Context]\nfilesystems=!xdg-pictures;\n");
    assert!(!context.on(Kind::Files));
    // Switched off, it still says which folders it asked for.
    assert_eq!(
        context.permissions()[2].detail,
        "Downloads, Pictures (read only)"
    );
    context.apply("[Context]\ndevices=all;\n");
    assert!(context.on(Kind::Devices));
}

#[test]
fn a_broken_file_changes_nothing() {
    let mut context = shipped();
    for bad in ["", "[Context]\ndevices", "devices=!all;", "[Cont", "\0;="] {
        context.apply(bad);
    }
    assert_eq!(context, shipped());
}

#[test]
fn an_app_that_can_leave_its_box_is_known() {
    let mut context = Context::default();
    context.apply("[Session Bus Policy]\norg.freedesktop.Flatpak=talk\n");
    assert!(context.escapes());
    context.apply("[Session Bus Policy]\norg.freedesktop.Flatpak=none\n");
    assert!(!context.escapes());
    context.apply("[Context]\nsockets=session-bus;\n");
    assert!(context.escapes());
}

#[test]
fn a_switch_changes_everything_behind_it() {
    let context = shipped();
    let change = |kind, on| context.change("org.example.Chat", kind, on)[2..].join(" ");
    assert_eq!(
        change(Kind::Devices, false),
        "--nodevice=all org.example.Chat"
    );
    assert_eq!(
        change(Kind::Sound, false),
        "--nofilesystem=xdg-run/pipewire-0 --nosocket=pulseaudio org.example.Chat"
    );
    assert_eq!(
        change(Kind::Files, true),
        "--filesystem=xdg-download --filesystem=xdg-pictures:ro org.example.Chat"
    );
}

#[test]
fn only_folders_of_the_person_are_their_files() {
    for (name, shown) in [
        ("host", Some("All files")),
        ("home", Some("Home folder")),
        ("~/Games", Some("~/Games")),
        ("/media/disk", Some("/media/disk")),
        ("xdg-download/in", Some("download/in")),
        ("xdg-run/keyring", None),
        ("xdg-config/kdeglobals", None),
        ("host-etc", None),
        ("/var/lib/flatpak", None),
    ] {
        assert_eq!(folder(name).as_deref(), shown, "{name}");
    }
}
