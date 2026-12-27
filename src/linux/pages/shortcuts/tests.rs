use super::*;

fn row(name: &str, key: &str, keys: &[&str]) -> Row {
    Row {
        place: Place {
            schema: "s".into(),
            key: key.into(),
        },
        action: "",
        category: 0,
        name: name.into(),
        common: true,
        keys: keys.iter().map(|key| (*key).into()).collect(),
        default: Vec::new(),
        own: None,
        broken: None,
    }
}

#[test]
fn lists_are_read_as_gsettings_prints_them() {
    let text = "a.b close ['<Alt>F4']\na.b raise @as []\na.b help ['', '<Super>F1']\n";
    let values: Vec<_> = parse_listing(text)
        .into_iter()
        .map(|(key, value)| (key, keys_in(value)))
        .collect();
    assert_eq!(values[0], ("close", vec!["<Alt>F4".to_owned()]));
    assert_eq!(values[1], ("raise", vec![]));
    assert_eq!(values[2], ("help", vec!["<Super>F1".to_owned()]));
    assert_eq!(control::strings(r#""it's \"x\"""#), [r#"it's "x""#]);
    assert_eq!(control::strings(r"'a\'b\\c\u00e9'"), ["a'b\\cé"]);
    // A setting that holds one text.
    assert_eq!(keys_in("'<Super>e'"), ["<Super>e"]);
    assert!(keys_in("''").is_empty());
    assert_eq!(control::list(&[]), "@as []");
    assert_eq!(
        control::strings(&control::list(&["a'b".into(), "c".into()])),
        ["a'b", "c"]
    );
}

#[test]
fn combinations_are_written_as_the_desktop_writes_them() {
    assert_eq!(accelerator(CTRL | ALT, 0x74).unwrap(), "<Primary><Alt>t");
    assert_eq!(
        accelerator(SHIFT | SUPER, 0xff51).unwrap(),
        "<Shift><Super>Left"
    );
    assert_eq!(accelerator(0, 0x1008_ff12).unwrap(), "XF86AudioMute");
    assert_eq!(accelerator(0, 0xff61).unwrap(), "Print");
    assert_eq!(accelerator(SUPER, 0x20).unwrap(), "<Super>space");
    assert_eq!(accelerator(SUPER, 0xff55).unwrap(), "<Super>Page_Up");
    assert_eq!(parse("<Control><Mod4>a"), (CTRL | SUPER, "a"));
}

#[test]
fn combinations_are_compared_by_meaning() {
    assert!(same("<Control><Alt>t", "<Alt><Primary>T"));
    assert!(same("<Mod4>Prior", "<Super>Page_Up"));
    assert!(same("<Alt>Above_Tab", "<Alt>grave"));
    assert!(!same("<Super>t", "t"));
    assert!(!same("<Hyper>t", "t"));
    assert!(same_set(&[], &[]));
    assert!(!same_set(&["a".into()], &[]));
}

#[test]
fn a_conflict_names_every_other_user() {
    let rows = [
        row("Terminal", "terminal", &["<Primary><Alt>t"]),
        row("Mine", "mine", &["<Control><Alt>T"]),
        row("Close", "close", &["<Alt>F4"]),
    ];
    let found = users(&rows, &["<Primary><Alt>t".into()], &rows[0].place);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Mine");
    assert!(users(&rows, &["<Super>q".into()], &rows[0].place).is_empty());
}

#[test]
fn the_next_own_shortcut_never_reuses_a_number() {
    assert_eq!(next_custom(&[]), "custom0");
    assert_eq!(next_custom(&["custom0", "__dummy__", "custom2"]), "custom1");
    assert_eq!(GNOME.id_of(&GNOME.item("custom4")), "custom4");
}

#[test]
fn search_finds_names_and_keys() {
    let terminal = row("Terminal", "terminal", &["<Primary><Alt>t"]);
    for query in ["term", "ctrl alt t", "Ctrl+Alt+T", "control t"] {
        assert!(found(&terminal, query), "{query}");
    }
    for query in ["ctrl alt x", "super t", "mute"] {
        assert!(!found(&terminal, query), "{query}");
    }
    assert!(found(&row("Sound", "s", &["XF86AudioMute"]), "mute"));
    assert!(found(&row("Menu", "m", &["<Super>Return"]), "win enter"));
    assert_eq!(
        caps("<Shift>XF86AudioRandomPlay"),
        ["Shift", "Audio Random Play"]
    );
}

#[test]
fn every_action_names_a_setting_once() {
    for flavor in [&CINNAMON, &GNOME] {
        let mut seen = std::collections::HashSet::new();
        for entry in ACTIONS {
            let key = flavor.key(entry);
            assert!(entry.category < OWN);
            if !key.is_empty() {
                assert!(seen.insert((flavor.schema(entry.group), key)), "{key}");
            }
        }
    }
}

fn pressed(keys: &[(u8, u16, u32)], released: u8) -> Option<Heard> {
    let mut chord = Chord::default();
    for &(key, state, symbol) in keys {
        chord.press(key, state, symbol);
    }
    chord.release(released)
}

#[test]
fn presses_become_one_combination() {
    let keys = |text: &str| Some(Heard::Keys(text.into()));
    let super_key = (133, 0, 0xffeb);
    assert_eq!(pressed(&[super_key], 133), keys("Super_L"));
    assert_eq!(pressed(&[super_key, super_key], 133), keys("Super_L"));
    let left = (113, SUPER, 0xff51);
    assert_eq!(pressed(&[super_key, left], 113), keys("<Super>Left"));
    // Super let go first, and Super after another modifier.
    assert_eq!(pressed(&[super_key, left], 133), None);
    assert_eq!(pressed(&[(37, 0, 0xffe3), (133, CTRL, 0xffeb)], 133), None);
    // Num Lock and Caps Lock are not part of it.
    assert_eq!(
        pressed(&[(38, 1 << 4 | 2 | CTRL, 0x61)], 38),
        keys("<Primary>a")
    );
    assert_eq!(pressed(&[(9, 0, 0xff1b)], 9), Some(Heard::Cancelled));
    assert_eq!(
        pressed(&[(9, CTRL | ALT, 0xff1b)], 9),
        keys("<Primary><Alt>Escape")
    );
    for symbol in [0x61, 0x31, 0x20, 0xff0d, 0xff09, 0xff08, 0xff52, 0xffb1] {
        assert_eq!(
            pressed(&[(38, SHIFT, symbol)], 38),
            Some(Heard::Typing),
            "{symbol:x}"
        );
    }
    assert_eq!(pressed(&[(67, 0, 0xffbe)], 67), keys("F1"));
}

#[test]
fn a_command_must_start_with_a_program() {
    assert_eq!(program(" 'my tool' --x"), "my tool");
    assert_eq!(program_missing("sh -c true"), None);
    assert_eq!(program_missing("/bin/sh"), None);
    assert_eq!(
        program_missing("no-such-program-here x"),
        Some("no-such-program-here".into())
    );
    assert_eq!(program_missing(""), None);
}

#[test]
fn our_own_actions_can_be_started_from_anywhere() {
    let command = own_command("mute");
    assert!(command.ends_with(" --do mute"), "{command}");
    assert_eq!(program_missing(&command), None);
}
