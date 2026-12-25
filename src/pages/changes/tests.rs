use super::{
    file::{self, Here, Pins},
    native::{self, Table, Write},
    ours::{OWN, Values},
    values, *,
};
use crate::{
    model::BarSize,
    pages::options::native::{Kind, Page as Read, Row, Shown as ReadCard},
};
use serde_json::{Value, json};
use std::collections::HashMap;

/// Every row of every table, as a computer with all of them would read it, with
/// the first value each row offers.
fn table(page: &'static str) -> Table {
    use crate::pages::options::native::cards as listed;
    let shown: Vec<_> = listed(page)
        .iter()
        .map(|card| ReadCard {
            card,
            rows: card.rows.to_vec(),
            more: card.more.to_vec(),
        })
        .collect();
    let mut printed = HashMap::new();
    for row in shown
        .iter()
        .flat_map(|one| one.rows.iter().chain(&one.more))
    {
        for (key, value) in usual(row) {
            printed.insert(format!("{} {key}", row.schema()), value);
        }
    }
    let mut empty = Read::default();
    empty.cards = shown;
    let now = empty.with_values(printed);
    Table {
        page,
        first: now.clone(),
        now,
    }
}

fn usual(row: &Row) -> Vec<(&'static str, String)> {
    let quoted = |text: &str| format!("'{text}'");
    let text = match row.kind {
        Kind::Switch | Kind::DoubleClick => "false".into(),
        Kind::Number(number) => number.min.to_string(),
        Kind::Time => "20.0".into(),
        Kind::Choice(choices) => quoted(choices[0].0),
        Kind::Members(_) => "@as []".into(),
        Kind::Together(choices) => {
            let keys = choices[0].1.iter();
            return keys.map(|(key, value)| (*key, quoted(value))).collect();
        }
        Kind::Font => quoted("Sans 10"),
        Kind::Sound(switch) => {
            let file = (row.key, quoted("/usr/share/sounds/bell.oga"));
            let switch = switch.map(|key| (key, "true".to_owned()));
            return [Some(file), switch].into_iter().flatten().collect();
        }
        Kind::Corner(_) => {
            "['expo:false:0', 'scale:false:0', 'scale:false:0', 'desktop:false:0']".into()
        }
        Kind::Gesture => quoted(""),
        Kind::Button(_) => return Vec::new(),
    };
    vec![(row.key, text)]
}

fn tables() -> Vec<Table> {
    native::PAGES.iter().map(|&page| table(page)).collect()
}

/// The place of a row that is kept under this key.
fn find(tables: &[Table], key: &str) -> (usize, Row) {
    let rows = file::rows(tables).into_iter();
    let mut found = rows.filter(|(_, _, row)| row.key == key);
    let (at, _, row) = found.next().unwrap();
    (at, row)
}

fn set(tables: &mut [Table], at: usize, row: &Row, value: &str) {
    assert!(tables[at].now.change(row, row.key, value).is_some());
}

fn here<'a>(ours: &'a Values, tables: &'a [Table], pins: &'a Pins) -> Here<'a> {
    Here {
        ours,
        tables,
        pins,
        apps: &[],
        zones: &[],
        hidden: &[],
        page_title: |_| "Page",
    }
}

#[test]
fn what_equals_its_default_is_not_listed() {
    let mut tables = tables();
    assert_eq!(system_changes(&tables).count(), 0);
    assert!(Values::default().changed().is_empty());
    let (at, row) = find(&tables, "night-light-temperature");
    set(&mut tables, at, &row, "3000");
    let found: Vec<_> = system_changes(&tables).collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].page, "display");
    assert_eq!(
        (found[0].now.as_str(), found[0].first.as_str()),
        ("3000 K", "1700 K")
    );
    // The same number written differently is the same value.
    set(&mut tables, at, &row, "1700.0");
    assert_eq!(system_changes(&tables).count(), 0);
}

#[test]
fn setting_a_row_back_writes_that_row_and_no_other() {
    let mut tables = tables();
    let (at, row) = find(&tables, "night-light-enabled");
    set(&mut tables, at, &row, "true");
    let changes: Vec<_> = system_changes(&tables).map(|one| one.back).collect();
    let mut ours = Values::default();
    let writes = set_back(&tables, &mut ours, &changes);
    assert_eq!(writes, [Write::Reset(row.schema(), "night-light-enabled")]);
    assert!(ours == Values::default());
}

#[test]
fn a_corner_is_set_back_without_the_other_three() {
    let mut tables = tables();
    let rows = file::rows(&tables);
    let corner = |wanted: usize| {
        let found = rows
            .iter()
            .find(|(_, _, row)| matches!(row.kind, Kind::Corner(at) if at == wanted));
        found.map(|(at, _, row)| (*at, *row)).unwrap()
    };
    let ((at, first), (_, second)) = (corner(0), corner(1));
    let mine = "['run me:true:0', 'expo:true:0', 'scale:false:0', 'desktop:false:0']";
    set(&mut tables, at, &first, mine);
    let mut page = tables[at].now.clone();
    let writes = values::back(&mut page, &tables[at].first, &second);
    assert_eq!(writes.len(), 1);
    assert_eq!(page.corner(&second, 1).action, "scale");
    assert_eq!(page.corner(&first, 0).action, "run me");
}

#[test]
fn a_saved_file_changes_nothing_where_it_was_saved() {
    let mut tables = tables();
    let (at, row) = find(&tables, "night-light-temperature");
    set(&mut tables, at, &row, "3000");
    let mut ours = Values::default();
    ours.look.bar_size = BarSize::Large;
    let pins = Pins {
        start: vec!["editor.desktop".into()],
        taskbar: Vec::new(),
    };
    let text = file::compose(&ours, &tables, Some(&pins));
    let plan = file::plan(&text, &here(&ours, &tables, &pins), false).unwrap();
    assert!(plan.lines.is_empty() && plan.writes.is_empty() && plan.skipped.is_empty());
    // A file of the person's own never travels.
    assert!(!text.contains("bell.oga"));
    assert!(!file::compose(&ours, &tables, None).contains("editor"));
}

#[test]
fn another_computer_sees_each_change_before_it_happens_and_can_undo() {
    let mut saved = tables();
    let (at, row) = find(&saved, "night-light-temperature");
    set(&mut saved, at, &row, "3000");
    let mut ours = Values::default();
    ours.look.bar_size = BarSize::Large;
    let pins = Pins {
        start: vec!["editor.desktop".into(), "gone.desktop".into()],
        taskbar: Vec::new(),
    };
    let text = file::compose(&ours, &saved, Some(&pins));

    let (there, none, first) = (tables(), Pins::default(), Values::default());
    let apps = [("editor.desktop".to_owned(), "Editor".to_owned())];
    let mut place = here(&first, &there, &none);
    place.apps = &apps;
    let plan = file::plan(&text, &place, false).unwrap();
    let names: Vec<_> = plan.lines.iter().map(|line| line.then.as_str()).collect();
    assert_eq!(names, ["Large", "3000 K", "Pinned"]);
    assert_eq!(plan.skipped, ["gone.desktop: not installed"]);
    assert_eq!(plan.writes.len(), 1);
    assert_eq!(plan.ours.look.bar_size, BarSize::Large);

    let mut after = tables();
    set(&mut after, at, &row, "3000");
    let pinned = plan.pin.clone();
    let mut place = here(&plan.ours, &after, &pinned);
    place.apps = &apps;
    let undo = file::plan(&plan.before, &place, true).unwrap();
    assert!(undo.ours == first);
    assert_eq!(undo.writes.len(), 1);
    assert_eq!(undo.unpin.start, ["editor.desktop"]);
    // Only our own file may take pins away.
    let foreign = file::plan(&plan.before, &place, false).unwrap();
    assert_eq!(foreign.unpin, Pins::default());
}

fn load(text: &str) -> Result<file::Plan, String> {
    let (tables, ours, pins) = (tables(), Values::default(), Pins::default());
    file::plan(text, &here(&ours, &tables, &pins), false)
}

fn with(system: Value, options: Value) -> file::Plan {
    let text = json!({"version": 1, "system": system, "options": options});
    load(&text.to_string()).unwrap()
}

#[test]
fn a_file_cannot_turn_on_the_new_lock_screen() {
    let (tables, pins, mut ours) = (tables(), Pins::default(), Values::default());
    let place = here(&ours, &tables, &pins);
    let on = json!({"version": 1, "options": {"own_lock": true}}).to_string();
    let plan = file::plan(&on, &place, false).unwrap();
    assert!(plan.lines.is_empty() && !plan.ours.look.own_lock);
    assert_eq!(plan.skipped.len(), 1);
    // The way back from a file that turned it off still works.
    assert!(file::plan(&on, &place, true).unwrap().ours.look.own_lock);
    ours.look.own_lock = true;
    let off = json!({"version": 1, "options": {"own_lock": false}}).to_string();
    let place = here(&ours, &tables, &pins);
    assert!(!file::plan(&off, &place, false).unwrap().ours.look.own_lock);
}

#[test]
fn what_cannot_be_used_is_skipped_and_named() {
    let tables = tables();
    let id = |key: &str| values::id(&find(&tables, key).1);
    let plan = with(
        json!([
            {"row": "org.example.shell run-this", "value": "rm -rf"},
            {"row": "org.cinnamon.desktop.default-applications.terminal exec", "value": "sh"},
            {"row": id("night-light-enabled"), "value": "yes"},
            {"row": id("night-light-temperature"), "value": 100000},
            {"row": id("night-light-schedule-mode"), "value": "never heard of"},
            7,
        ]),
        json!({"bar_size": "Huge", "left": 3, "replace_taskbar": false, "run": "x",
               "painting": 9, "second_zone": "../../etc/passwd"}),
    );
    assert!(plan.lines.is_empty() && plan.writes.is_empty());
    assert_eq!(plan.skipped.len(), 12, "{:?}", plan.skipped);
    assert!(plan.ours == Values::default());
}

#[test]
fn a_command_or_a_path_in_a_file_stays_out() {
    let tables = tables();
    let id = |key: &str| values::id(&find(&tables, key).1);
    let rows = file::rows(&tables);
    let of = |wanted: fn(&Row) -> bool| {
        let found = rows.iter().find(|(_, _, row)| wanted(row)).unwrap();
        values::id(&found.2)
    };
    let plan = with(
        json!([
            {"row": of(|row| matches!(row.kind, Kind::Corner(0))), "value": "rm -rf /:true:0"},
            {"row": of(|row| matches!(row.kind, Kind::Gesture)), "value": "EXEC::sh::end"},
            {"row": of(|row| matches!(row.kind, Kind::Sound(Some(_)))), "value": "/tmp/x.oga"},
            {"row": id("font-name"), "value": "/etc/passwd 10"},
        ]),
        json!({}),
    );
    assert!(plan.writes.is_empty());
    assert_eq!(plan.skipped.len(), 4, "{:?}", plan.skipped);
}

#[test]
fn a_person_s_own_command_is_never_written_over() {
    let mut there = tables();
    let rows = file::rows(&there);
    let (at, _, row) = *rows
        .iter()
        .find(|(_, _, row)| matches!(row.kind, Kind::Corner(0)))
        .unwrap();
    set(&mut there, at, &row, "['mine:true:0', '', '', '']");
    let (ours, pins) = (Values::default(), Pins::default());
    let text = json!({"version": 1, "system": [{"row": values::id(&row), "value": "expo:true:0"}]});
    let plan = file::plan(&text.to_string(), &here(&ours, &there, &pins), false).unwrap();
    assert!(plan.writes.is_empty());
    assert!(plan.skipped[0].ends_with("your own choice stays"));
}

#[test]
fn a_newer_or_foreign_file_is_refused() {
    let newer = load(r#"{"version": 2, "options": {}}"#).err().unwrap();
    assert!(newer.contains("newer version"));
    for text in ["", "[]", "{}", r#"{"version": "1"}"#, r#"{"version": 0}"#] {
        assert!(load(text).is_err(), "{text}");
    }
    let large = format!("{{\"version\": 1}}{}", " ".repeat(1 << 20));
    assert!(load(&large).err().unwrap().contains("too large"));
}

#[test]
fn every_row_has_its_own_name_and_every_option_is_known() {
    let tables = tables();
    let rows = file::rows(&tables);
    let mut ids: Vec<_> = rows.iter().map(|(_, _, row)| values::id(row)).collect();
    ids.sort();
    let count = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), count);
    assert!(count > 150, "{count}");
    // Every table that has cards is read.
    for page in super::super::ALL {
        let listed = !crate::pages::options::native::cards(page.id).is_empty();
        assert!(!listed || native::PAGES.contains(&page.id), "{}", page.id);
    }
    // A new option has to be named here, or said to be one nobody sees.
    let look = serde_json::to_value(crate::model::Appearance::default()).unwrap();
    for field in look.as_object().unwrap().keys() {
        let known = OWN.iter().any(|own| own.field == field);
        assert!(known || field == "replace_taskbar", "{field}");
    }
}
