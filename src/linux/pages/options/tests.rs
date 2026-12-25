use super::*;

const PAGES: &[&str] = &[
    "access",
    "clock",
    "display",
    "fonts",
    "gestures",
    "keyboard",
    "mouse",
    "multitasking",
    "notifications",
    "power",
    "privacy",
    "shell",
    "sound",
    "themes",
];

/// Every row with the card it is on.
fn rows() -> impl Iterator<Item = (&'static str, &'static Row)> {
    PAGES
        .iter()
        .flat_map(|id| tables::cards(id))
        .flat_map(|card| {
            let rows = card.rows.iter().chain(card.more);
            rows.map(move |row| (card.title, row))
        })
}

fn page(values: &[(&str, &str)]) -> Page {
    Page {
        values: values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        ..Default::default()
    }
}

#[test]
fn every_row_can_be_shown_and_changed() {
    let mut seen = Vec::new();
    for (card, row) in rows() {
        assert!(!row.title.is_empty() && !row.title.ends_with('.'), "{card}");
        assert!(
            row.detail.is_empty() || row.detail.ends_with('.'),
            "{}",
            row.title
        );
        assert!(!seen.contains(&(card, row.id())), "{card} {}", row.title);
        seen.push((card, row.id()));
        match row.kind {
            Kind::Number(number) => {
                assert!(number.min < number.max && number.step > 0., "{}", row.title);
            }
            Kind::Choice(choices) => assert!(choices.len() > 1, "{}", row.title),
            Kind::Together(choices) => {
                let keys = |keys: &[(&'static str, &str)]| {
                    keys.iter().map(|key| key.0).collect::<Vec<_>>()
                };
                assert!(
                    choices
                        .iter()
                        .all(|(_, set)| keys(set) == keys(choices[0].1)),
                    "{} must write the same keys for every choice",
                    row.title
                );
            }
            Kind::Button(action) => assert!(!action.label.is_empty()),
            _ => {}
        }
    }
    assert!(seen.len() > 150, "{}", seen.len());
}

/// Run on a computer with the desktop: every option must exist there, with
/// the values the page offers.
#[test]
#[ignore = "needs an installed Cinnamon"]
fn the_desktop_has_every_option() {
    let ask = |arguments: &[&str]| {
        control::run("gsettings", arguments, Duration::from_secs(5)).unwrap_or_default()
    };
    let mut wrong = Vec::new();
    for (card, row) in rows() {
        if matches!(row.schema, "" | TIMER | MODE | INTERNET) {
            continue;
        }
        let mut wanted: Vec<(&str, Option<&str>)> = Vec::new();
        match row.kind {
            Kind::Choice(choices) => {
                wanted.extend(choices.iter().map(|(value, _)| (row.key, Some(*value))));
            }
            Kind::Together(choices) => wanted.extend(
                choices
                    .iter()
                    .flat_map(|(_, keys)| *keys)
                    .map(|(key, value)| (*key, Some(*value))),
            ),
            Kind::Sound(Some(switch)) => wanted.extend([(switch, None), (row.key, None)]),
            _ => wanted.push((row.key, None)),
        }
        for (key, value) in wanted {
            let range = ask(&["range", row.schema, key]);
            let listed = !range.starts_with("enum")
                || value.is_none_or(|value| range.contains(&format!("'{value}'")));
            if range.is_empty() || !listed {
                wrong.push(format!("{card}: {} {key} {value:?}", row.schema));
            }
        }
        if let Some(need) = row.needs
            && ask(&["range", need.schema, need.key]).is_empty()
        {
            wrong.push(format!("{card}: needs {} {}", need.schema, need.key));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_change_keeps_the_kind_of_the_old_value() {
    let row = |schema, key| Row {
        title: "A",
        detail: "",
        schema,
        key,
        kind: Kind::Switch,
        scene: None,
        needs: None,
    };
    let mut page = page(&[
        ("timer sleep-ac", "300"),
        ("timer word", "'left'"),
        ("timer warmth", "uint32 2700"),
    ]);
    let store = |change: Option<Change>| change.map(|change| change.value);
    let (word, warmth) = (row(TIMER, "word"), row(TIMER, "warmth"));
    assert_eq!(page.number(&warmth), Some(2700.));
    assert_eq!(
        store(page.change(&word, "word", "it's")).as_deref(),
        Some("'it\\'s'")
    );
    assert_eq!(page.text(&word), "it's");
    assert_eq!(
        store(page.change(&warmth, "warmth", "3000")).as_deref(),
        Some("3000")
    );
    assert_eq!(page.change(&word, "gone", "1"), None);
}

#[test]
fn gnome_uses_its_own_names() {
    let gnome = |schema| here(schema, Desktop::Gnome).unwrap();
    assert_eq!(
        gnome("org.cinnamon.desktop.interface"),
        "org.gnome.desktop.interface"
    );
    assert_eq!(gnome("org.cinnamon.muffin.x11"), "org.gnome.mutter.x11");
    assert_eq!(here("org.cinnamon.muffin", Desktop::Kde), None);
    assert_eq!(here("org.cinnamon", Desktop::Gnome), None);
}

#[test]
fn corners_keep_commands_with_colons() {
    let corner = Corner::parse("xdg-open https://example.com:true:250");
    assert_eq!(corner.action, "xdg-open https://example.com");
    assert!(corner.on && corner.delay == 250);
    assert_eq!(corner.stored(), "xdg-open https://example.com:true:250");
    assert_eq!(Corner::parse(""), Corner::default());
}

#[test]
fn gestures_round_trip() {
    for stored in [
        "WORKSPACE_NEXT::end",
        "ZOOM_IN::50::start",
        "EXEC::a b::end",
        "",
    ] {
        assert_eq!(Gesture::parse(stored).stored(), stored);
    }
    assert_eq!(Gesture::new("ZOOM_OUT").stored(), "ZOOM_OUT::50::end");
}

#[test]
fn fonts_split_into_family_and_size() {
    let font = Font::parse("Ubuntu Medium 10");
    assert_eq!((font.family.as_str(), font.size), ("Ubuntu Medium", 10.));
    assert_eq!(font.stored(), "Ubuntu Medium 10");
    assert_eq!(Font::parse("Noto Sans 10.5").stored(), "Noto Sans 10.5");
    assert_eq!(Font::parse("Sans").stored(), "Sans 10");
}

#[test]
fn touch_devices_are_told_apart() {
    let pad = "N: Name=\"A\"\nB: PROP=5\nB: EV=b\nB: ABS=2608000\n\nN: Name=\"B\"\nB: PROP=0\n";
    let stick = "N: Name=\"C\"\nB: PROP=21\nB: EV=7\n";
    let screen = "N: Name=\"D\"\nB: PROP=2\nB: ABS=2618000\n";
    let is_pad = |properties, absolute| properties & 1 != 0 && absolute;
    assert!(any_device(pad, is_pad));
    assert!(!any_device(stick, is_pad));
    assert!(!any_device(screen, is_pad));
}

#[test]
fn a_list_keeps_names_that_others_added() {
    let names = &["a", "b"];
    let row = Row {
        title: "A",
        detail: "",
        schema: "timer",
        key: "list",
        kind: Kind::Members(names),
        scene: None,
        needs: None,
    };
    let mut page = page(&[("timer list", "['other', 'b']")]);
    assert!(!page.has_all(&row, names));
    let on = page.set_members(&row, names, true).unwrap();
    assert_eq!(on.value, "['other', 'a', 'b']");
    assert!(page.has_all(&row, names));
    let off = page.set_members(&row, names, false).unwrap();
    assert_eq!(off.value, "['other']");
}
