use super::*;
use zbus::zvariant::Value;

fn shown(transient: bool) -> Note {
    Note {
        transient,
        banner: Some(Banner { left: None }),
        ..Default::default()
    }
}

#[test]
fn markup_is_removed_and_other_text_stays() {
    assert_eq!(
        plain("<b>Done</b> &amp; <a href=\"https://example.com\">read</a><br/>x"),
        "Done & read\nx"
    );
    assert_eq!(
        plain("a < b > c & d &bogus; &#65;"),
        "a < b > c & d &bogus; A"
    );
    assert_eq!(
        plain("<img src=\"http://example.com/x\" alt=\"Map\"/>"),
        "Map"
    );
    assert_eq!(plain("<script>no</script>"), "<script>no</script>");
    // Without a limit, each of these looked through the whole text.
    let huge = "<".repeat(64 * 1024 * 1024);
    let start = std::time::Instant::now();
    assert!(plain(&huge).starts_with("<<<"));
    assert!(start.elapsed() < std::time::Duration::from_secs(2));
}

#[test]
fn replacing_keeps_one_note_and_its_id() {
    let mut inbox = Inbox::default();
    let (first, _) = inbox.push(shown(false), 0);
    let (again, _) = inbox.push(shown(false), first);
    assert_eq!((first, again, inbox.notes.len()), (1, 1, 1));
    assert_eq!(inbox.push(shown(false), 0).0, 2);
}

#[test]
fn a_flood_stays_small_and_tells_the_apps() {
    let mut inbox = Inbox::default();
    let mut closed = 0;
    for _ in 0..100 {
        closed += inbox.push(shown(false), 0).1.len();
    }
    assert_eq!((inbox.notes.len(), closed), (MAX_NOTES, 100 - MAX_NOTES));
    assert_eq!(
        inbox.notes.iter().filter(|n| n.banner.is_some()).count(),
        MAX_BANNERS
    );
}

#[test]
fn actions_close_a_note_unless_it_is_resident() {
    let mut inbox = Inbox::default();
    let (id, _) = inbox.push(shown(false), 0);
    assert_eq!(
        inbox.invoke(id, "open"),
        [
            Signal::Action(id, "open".into()),
            Signal::Closed(id, DISMISSED)
        ]
    );
    let (id, _) = inbox.push(
        Note {
            resident: true,
            ..shown(false)
        },
        0,
    );
    assert_eq!(inbox.invoke(id, "open").len(), 1);
    assert_eq!(inbox.notes.len(), 1);
}

#[test]
fn do_not_disturb_and_transient_notes() {
    let mut inbox = Inbox::default();
    let (id, _) = inbox.push(shown(true), 0);
    assert_eq!(inbox.retire(id), Some(Signal::Closed(id, EXPIRED)));
    inbox.do_not_disturb = true;
    assert_eq!(inbox.push(shown(true), 0).1.len(), 1);
    assert!(inbox.notes.is_empty());
    inbox.push(shown(false), 0);
    assert!(inbox.notes[0].banner.is_none());
}

#[test]
fn hints_and_actions_are_read_within_limits() {
    let owned = |value: Value<'static>| OwnedValue::try_from(value).unwrap();
    let mut hints = HashMap::from([
        ("urgency".to_owned(), owned(2u8.into())),
        (
            "image-data".to_owned(),
            owned(Value::from((
                1i32,
                2i32,
                4i32,
                false,
                8i32,
                3i32,
                vec![9u8; 7],
            ))),
        ),
    ]);
    let actions: Vec<String> = ["default", "", "a", "A", "b", "B", "odd"]
        .map(String::from)
        .into();
    let note = note("App", "", &"x".repeat(500), "", &actions, &mut hints, -1);
    assert!(note.critical && note.default_action);
    assert_eq!(note.actions.len(), 2);
    assert_eq!(note.title.len(), MAX_TITLE);
    assert_eq!(note.picture.unwrap().size, [1, 2]);
    assert_eq!(note.banner.unwrap().left, None);
    assert_eq!(shown_for(-1, false), Some(SHOWN_FOR));
    assert_eq!(shown_for(10, false), Some(Duration::from_secs(1)));
}

#[test]
fn only_local_files_are_named() {
    assert_eq!(file_path("/a%20b.png"), Some("/a b.png".into()));
    assert_eq!(file_path("otherhost/x.png"), None);
}
