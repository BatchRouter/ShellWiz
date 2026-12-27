use super::{inbox::*, markup::plain, picture::file_path, quiet::*, *};
use zbus::zvariant::Value;

const NOON: Moment = Moment {
    minute: 12 * 60,
    fills_screen: false,
};

fn shown(transient: bool) -> Note {
    Note {
        transient,
        banner: Some(Banner::default()),
        ..Default::default()
    }
}

/// A chat message with a button, a default action and a reply field.
fn message(sender: &str) -> Note {
    Note {
        app: "Chat".into(),
        sender: sender.into(),
        actions: vec![("open".into(), "Open".into())],
        default_action: true,
        reply: Some("Answer".into()),
        ..shown(false)
    }
}

fn push(inbox: &mut Inbox, note: Note, replaces: u32) -> (u32, Vec<Signal>) {
    inbox.push(note, replaces, NOON)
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
    let (first, _) = push(&mut inbox, shown(false), 0);
    let (again, _) = push(&mut inbox, shown(false), first);
    assert_eq!((first, again, inbox.notes.len()), (1, 1, 1));
    assert_eq!(push(&mut inbox, shown(false), 0).0, 2);
}

#[test]
fn a_flood_stays_small_and_tells_the_apps() {
    let mut inbox = Inbox::default();
    let mut signals = Vec::new();
    for _ in 0..100 {
        signals.extend(push(&mut inbox, shown(false), 0).1);
    }
    assert_eq!(inbox.notes.len(), MAX_NOTES);
    assert_eq!(signals.len(), 100 - MAX_NOTES);
    assert!(signals.contains(&Signal::Closed(1, DROPPED)));
    // How many pop-ups show is decided when they are drawn.
    assert!(inbox.notes.iter().all(|n| n.banner.is_some()));
}

#[test]
fn actions_close_a_note_unless_it_is_resident() {
    let mut inbox = Inbox::default();
    let (id, _) = push(&mut inbox, message(":1.5"), 0);
    assert!(inbox.invoke(id, "never offered").is_empty());
    assert_eq!(
        inbox.invoke(id, "open"),
        [
            Signal::Action(id, "open".into()),
            Signal::Closed(id, DISMISSED)
        ]
    );
    let resident = Note {
        resident: true,
        ..message(":1.5")
    };
    let (id, _) = push(&mut inbox, resident, 0);
    assert_eq!(
        inbox.invoke(id, "default"),
        [Signal::Action(id, "default".into())]
    );
    assert_eq!(inbox.notes.len(), 1);
}

#[test]
fn a_sender_replaces_gets_a_reply_and_closes() {
    let mut inbox = Inbox::default();
    let (id, _) = push(&mut inbox, message(":1.5"), 0);
    inbox.notes[0].draft = "See you".into();
    push(&mut inbox, message(":1.5"), id);
    assert_eq!(inbox.notes[0].draft, "See you");
    assert_eq!(
        inbox.reply(id),
        [
            Signal::Reply(":1.5".into(), id, "See you".into()),
            Signal::Closed(id, DISMISSED)
        ]
    );
    let (id, _) = push(&mut inbox, message(":1.5"), 0);
    inbox.notes[0].draft = "   ".into();
    assert!(inbox.reply(id).is_empty());
    assert_eq!(inbox.remove(id, CLOSED), Some(Signal::Closed(id, CLOSED)));
    assert_eq!(inbox.remove(id, CLOSED), None);
}

#[test]
fn a_draft_never_goes_to_another_sender() {
    let mut inbox = Inbox::default();
    let (id, _) = push(&mut inbox, message(":1.5"), 0);
    inbox.notes[0].draft = "private".into();
    push(&mut inbox, message(":1.6"), id);
    assert!(inbox.notes[0].draft.is_empty());
}

#[test]
fn a_sender_that_has_left_has_no_actions() {
    let mut inbox = Inbox::default();
    let (id, _) = push(&mut inbox, message(":1.5"), 0);
    inbox.notes[0].draft = "late".into();
    assert!(inbox.left(":1.5"));
    assert!(!inbox.left(":1.9"));
    let note = &inbox.notes[0];
    assert!(note.live_actions().is_empty() && !note.opens());
    assert!(inbox.invoke(id, "open").is_empty());
    assert!(inbox.invoke(id, "default").is_empty());
    assert!(inbox.reply(id).is_empty());
    // It may leave before its last message is handled.
    push(&mut inbox, message(":1.9"), 0);
    assert!(inbox.notes[0].gone);
}

#[test]
fn quiet_mode_and_transient_notes() {
    let mut inbox = Inbox::default();
    let (id, _) = push(&mut inbox, shown(true), 0);
    assert_eq!(inbox.retire(id), Some(Signal::Closed(id, EXPIRED)));
    inbox.quiet.on = true;
    assert_eq!(push(&mut inbox, shown(true), 0).1.len(), 1);
    assert!(inbox.notes.is_empty());
    push(&mut inbox, shown(false), 0);
    assert!(inbox.notes[0].banner.is_none());
    let urgent = Note {
        urgency: 2,
        ..shown(false)
    };
    push(&mut inbox, urgent, 0);
    assert!(inbox.notes[0].banner.is_some());
}

#[test]
fn times_also_across_midnight() {
    let at = |quiet: &Quiet, hour: u16, minute: u16| {
        let now = Moment {
            minute: hour * 60 + minute,
            fills_screen: false,
        };
        shows_banner(now, quiet, 1, "Chat")
    };
    let mut quiet = Quiet {
        schedule: true,
        ..Quiet::default()
    };
    assert!(at(&quiet, 21, 59) && !at(&quiet, 22, 0) && !at(&quiet, 0, 0));
    assert!(!at(&quiet, 6, 59) && at(&quiet, 7, 0) && at(&quiet, 12, 0));
    (quiet.from, quiet.to) = (9 * 60, 17 * 60);
    assert!(at(&quiet, 8, 59) && !at(&quiet, 9, 0) && at(&quiet, 17, 0));
    quiet.to = quiet.from;
    assert!(at(&quiet, 9, 0));
    quiet.schedule = false;
    (quiet.from, quiet.to) = (0, 23 * 60);
    assert!(at(&quiet, 1, 0));
}

#[test]
fn critical_exceptions_and_full_screen() {
    let filled = Moment {
        fills_screen: true,
        ..NOON
    };
    let mut quiet = Quiet::default();
    assert!(shows_banner(filled, &quiet, 1, "Chat"));
    quiet.fullscreen = true;
    assert!(!shows_banner(filled, &quiet, 1, "Chat"));
    assert!(shows_banner(NOON, &quiet, 1, "Chat"));
    assert!(shows_banner(filled, &quiet, 2, "Chat"));
    quiet.on = true;
    assert!(!shows_banner(NOON, &quiet, 0, "Chat"));
    quiet.always_show("Chat", true);
    assert!(shows_banner(filled, &quiet, 1, "Chat"));
    assert!(!shows_banner(filled, &quiet, 1, "Mail"));
    quiet.always_show("Chat", false);
    assert!(!shows_banner(NOON, &quiet, 1, "Chat"));
}

#[test]
fn the_choices_survive_a_new_sign_in() {
    let folder = std::env::temp_dir().join(format!("quiet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    assert_eq!(read(&folder), Quiet::default());
    std::fs::write(folder.join("do-not-disturb"), "").unwrap();
    assert!(read(&folder).on, "the earlier switch is kept");
    let mut quiet = Quiet {
        schedule: true,
        from: 75,
        fullscreen: true,
        ..Quiet::default()
    };
    assert!(quiet.saw("Chat") && !quiet.saw("Chat"));
    quiet.always_show("Chat", true);
    write(&folder, &quiet).unwrap();
    assert_eq!(read(&folder), quiet);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn only_so_many_apps_are_remembered() {
    let mut quiet = Quiet::default();
    quiet.saw("Kept");
    quiet.always_show("Kept", true);
    for n in 0..100 {
        quiet.saw(&n.to_string());
    }
    assert_eq!(quiet.seen.len(), 40);
    assert_eq!(quiet.seen[0], "Kept");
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
    let title = "x".repeat(500);
    let read = note("App", "", &title, "", &actions, &mut hints, -1);
    assert!(read.critical() && read.default_action && read.reply.is_none());
    assert_eq!(read.actions.len(), 2);
    assert_eq!(read.title.len(), MAX_TITLE);
    assert_eq!(read.picture.unwrap().size, [1, 2]);
    assert_eq!(read.banner.unwrap().left, None);
    assert_eq!(shown_for(-1, false), Some(SHOWN_FOR));
    assert_eq!(shown_for(10, false), Some(Duration::from_secs(1)));
}

#[test]
fn a_reply_is_offered_by_action_or_hint() {
    let actions: Vec<String> = ["inline-reply", "Reply"].map(String::from).into();
    let read = note("App", "", "", "", &actions, &mut HashMap::new(), -1);
    assert_eq!(read.reply.as_deref(), Some(""));
    assert!(read.actions.is_empty());
    let hint = OwnedValue::try_from(Value::from("y".repeat(300))).unwrap();
    let mut hints = HashMap::from([("x-kde-reply-placeholder-text".to_owned(), hint)]);
    let read = note("App", "", "", "", &[], &mut hints, -1);
    assert_eq!(read.reply.unwrap().len(), MAX_HINT);
}

#[test]
fn only_local_files_are_named() {
    assert_eq!(file_path("/a%20b.png"), Some("/a b.png".into()));
    assert_eq!(file_path("otherhost/x.png"), None);
}

#[test]
fn others_hear_only_what_came_after_and_may_pop_up() {
    let mut inbox = Inbox::default();
    let from = |app: &str, order, urgency| Note {
        app: app.into(),
        order,
        urgency,
        ..shown(false)
    };
    for note in [from("Old", 3, 1), from("Mail", 5, 1), from("Alarm", 6, 2)] {
        push(&mut inbox, note, 0);
    }
    let apps = |inbox: &Inbox, order| -> Vec<String> {
        let notes = arrived(inbox, order, NOON).into_iter();
        notes.map(|note| note.app).collect()
    };
    assert_eq!(apps(&inbox, 4), ["Alarm", "Mail"]);
    assert!(apps(&inbox, 6).is_empty());
    // A pop-up that has gone is still news, and quiet mode keeps it back.
    for note in &mut inbox.notes {
        note.banner = None;
    }
    assert_eq!(apps(&inbox, 4), ["Alarm", "Mail"]);
    inbox.quiet.on = true;
    assert_eq!(apps(&inbox, 4), ["Alarm"]);
    inbox.quiet.always_show("Mail", true);
    assert_eq!(apps(&inbox, 4), ["Alarm", "Mail"]);
}
