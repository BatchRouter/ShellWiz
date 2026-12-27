use super::*;

fn sources(ids: &[&str]) -> Vec<Source> {
    ids.iter().map(|id| Source::layout(id)).collect()
}

#[test]
fn lists_are_written_as_the_desktop_prints_them() {
    let mut list = sources(&["us", "se+nodeadkeys"]);
    list.push(Source {
        kind: "ibus".into(),
        id: "odd ' \" \\ \t name".into(),
    });
    let text = write_pairs(&list);
    assert!(text.starts_with("[('xkb', 'us'), ('xkb', 'se+nodeadkeys'), ('ibus', "));
    assert_eq!(parse_pairs(&text), Some(list));
    assert_eq!(write_pairs(&[]), "@a(ss) []");
    assert_eq!(parse_pairs("@a(ss) []"), Some(Vec::new()));
    assert_eq!(write_strings(&[]), "@as []");
    assert_eq!(parse_strings("@as []"), Some(Vec::new()));
    assert_eq!(
        parse_strings(r#"["it's", 'a\u00e9\tb']"#),
        Some(vec!["it's".into(), "aé\tb".into()])
    );
}

#[test]
fn broken_lists_are_not_guessed_at() {
    for text in [
        "",
        "['a'",
        "['a' 'b']",
        "['a'] x",
        "[('xkb')]",
        "'a'",
        "@as",
    ] {
        assert_eq!(parse_strings(text), None, "{text}");
        assert_eq!(parse_pairs(text), None, "{text}");
    }
}

#[test]
fn the_old_settings_keep_their_own_spelling() {
    let text = r"['us', 'se\tnodeadkeys']";
    let list = parse_sources(Store::Old, text).unwrap();
    assert_eq!(list, sources(&["us", "se+nodeadkeys"]));
    assert_eq!(write_sources(Store::Old, &list), text);
    let options = ["grp\tgrp:toggle".into(), "compose\tcompose:ralt".into()];
    assert_eq!(
        with_switch(Store::Old, &options, Some("grp:caps_toggle")),
        ["compose\tcompose:ralt", "grp\tgrp:caps_toggle"]
    );
}

#[test]
fn a_new_switch_combination_keeps_the_other_options() {
    let options = [
        "terminate:ctrl_alt_bksp".into(),
        "grp:toggle".into(),
        "grp_led:scroll".into(),
    ];
    assert_eq!(
        with_switch(Store::Cinnamon, &options, None),
        ["terminate:ctrl_alt_bksp", "grp_led:scroll"]
    );
    assert_eq!(switch_of("grp:toggle"), Some("grp:toggle"));
    assert_eq!(switch_of("grp_led:scroll"), None);
}

#[test]
fn the_list_moves_grows_and_never_loses_its_last_layout() {
    let method = Source {
        kind: "ibus".into(),
        id: "mozc".into(),
    };
    let mut list = sources(&["us", "se"]);
    list.push(method.clone());
    let run = |change| apply(&list, &change, Some(4));
    let us = Source::layout("us");
    let moved = run(Change::Move(us.clone(), false)).unwrap();
    assert_eq!(moved[..2], sources(&["se", "us"]));
    assert_eq!(moved[2], method);
    assert_eq!(run(Change::Move(us.clone(), true)).unwrap(), list);
    assert_eq!(run(Change::Move(method.clone(), false)).unwrap(), list);
    assert_eq!(run(Change::Add(us.clone())).unwrap(), list);
    assert_eq!(
        run(Change::Add(Source::layout("de"))).unwrap().len(),
        list.len() + 1
    );
    assert!(apply(&list, &Change::Add(Source::layout("de")), Some(3)).is_err());
    assert!(run(Change::Remove(Source::layout("fr"))).is_err());
    let one = [us.clone(), method];
    assert!(apply(&one, &Change::Remove(us), None).is_err());
}

#[test]
fn older_cinnamon_is_told_apart_by_its_own_code() {
    assert_eq!(
        cinnamon_store(Some("schema 'org.cinnamon.desktop.input-sources'")),
        Store::Cinnamon
    );
    assert_eq!(cinnamon_store(Some("libgnomekbd")), Store::Old);
    assert_eq!(cinnamon_store(None), Store::Cinnamon);
}

#[test]
fn layouts_variants_and_switches_come_from_the_rules() {
    let names = parse_rules(
        "! model\n  pc105 Generic\n! layout\n  se  Swedish\n  custom  Own\n\
             ! variant\n  nodeadkeys  se: Swedish (no dead keys)\n\
             ! option\n  grp  Switching\n  grp:toggle  Right Alt\n  grp:switch  Held\n",
    );
    assert_eq!(
        names.layouts,
        [
            ("se".into(), "Swedish".into()),
            ("se+nodeadkeys".into(), "Swedish (no dead keys)".into())
        ]
    );
    assert_eq!(
        names.switches,
        [("grp:toggle".to_owned(), "Right Alt".to_owned())]
    );
}

#[test]
fn option_groups_come_from_the_rules_with_the_common_ones_first() {
    let names = parse_rules(
        "! option\n  grp                  Switching\n  grp:toggle           Right Alt\n  \
             japan                Japanese\n  japan:kana_lock      Kana\n  \
             Compose key          Position of Compose key\n  compose:ralt         Right Alt\n  \
             caps                 Caps Lock behavior\n  caps:escape          Escape\n",
    );
    let found: Vec<_> = names
        .groups
        .iter()
        .map(|g| (g.code.as_str(), g.one_only, g.options.len()))
        .collect();
    assert_eq!(
        found,
        [
            ("caps", true, 1),
            ("Compose key", false, 1),
            ("japan", false, 1)
        ]
    );
}

#[test]
fn changing_one_option_leaves_the_others() {
    let options = ["caps:escape".into(), "compose:ralt".into()];
    let add = ("caps".to_owned(), "caps:none".to_owned());
    let drop = ["caps:escape".to_owned(), "caps:none".to_owned()];
    assert_eq!(
        with_options(Store::Cinnamon, &options, &drop, Some(&add)),
        ["compose:ralt", "caps:none"]
    );
    let old = ["caps\tcaps:escape".into()];
    assert_eq!(
        with_options(Store::Old, &old, &drop, Some(&add)),
        ["caps\tcaps:none"]
    );
    assert!(with_options(Store::Old, &old, &drop, None).is_empty());
}

#[test]
fn only_removing_the_layout_in_use_is_risky() {
    let source = |id: &str| Source {
        kind: "xkb".into(),
        id: id.into(),
    };
    let list = [source("se"), source("us")];
    assert!(turns_off(&list, &Change::Remove(source("se"))));
    assert!(!turns_off(&list, &Change::Remove(source("us"))));
    assert!(!turns_off(&list, &Change::Move(source("se"), false)));
}
