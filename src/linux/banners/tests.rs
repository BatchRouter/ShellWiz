use super::*;
use eframe::egui::{
    Context, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2,
};

fn line(order: u64) -> Line {
    Line {
        message: format!("Saved {order}"),
        time: "11:15".into(),
        order,
    }
}

fn note(id: u32, app: &str) -> Note {
    Note {
        id,
        order: id.into(),
        app: app.into(),
        sender: format!(":1.{id}"),
        title: format!("Message {id}"),
        actions: vec![("open".into(), format!("Open {id}"))],
        ..Default::default()
    }
}

fn inbox() -> Inbox {
    Inbox {
        notes: vec![note(5, "Chat"), note(4, "Mail"), note(2, "Chat")],
        ..Default::default()
    }
}

#[test]
fn groups_are_by_app_and_the_newest_first() {
    let own = VecDeque::from([line(3), line(1)]);
    let found: Vec<_> = groups(&own, &inbox().notes)
        .into_iter()
        .map(|group| (group.key.1, group.items))
        .collect();
    assert_eq!(
        found,
        [
            ("Chat".to_owned(), vec![Item::App(5), Item::App(2)]),
            ("Mail".to_owned(), vec![Item::App(4)]),
            (OWN_NAME.to_owned(), vec![Item::Own(3), Item::Own(1)]),
        ]
    );
}

#[test]
fn a_group_and_a_single_one_can_be_cleared() {
    let mut inbox = inbox();
    let mut own = VecDeque::from([line(3), line(1)]);
    let all = groups(&own, &inbox.notes);
    assert_eq!(
        clear_group(&mut inbox, &mut own, &all[0]),
        [Signal::Closed(5, 2), Signal::Closed(2, 2)]
    );
    assert_eq!(inbox.notes.len(), 1);
    assert!(clear_group(&mut inbox, &mut own, &all[2]).is_empty());
    assert!(own.is_empty());
    assert_eq!(act(&mut inbox, 4, Hit::Dismiss), [Signal::Closed(4, 2)]);
    assert!(inbox.notes.is_empty());
}

struct Screen {
    context: Context,
    inbox: Inbox,
    own: VecDeque<Line>,
}

impl Screen {
    fn new() -> Self {
        let context = Context::default();
        wiz_ui::configure_product_local(&context, wiz_ui::Product::CoreWiz);
        context.enable_accesskit();
        Self {
            context,
            inbox: inbox(),
            own: VecDeque::new(),
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> (Vec<Signal>, FullOutput) {
        let mut signals = Vec::new();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(366., 700.))),
            events,
            ..Default::default()
        };
        let output = self.context.run_ui(input, |ui| {
            signals = show(ui, &mut self.inbox, &mut self.own, true);
        });
        (signals, output)
    }

    fn find(output: &FullOutput, label: &str) -> Option<Pos2> {
        let update = output.platform_output.accesskit_update.as_ref()?;
        let bounds = update.nodes.iter().find_map(|(_, node)| {
            (node.label() == Some(label))
                .then(|| node.bounds())
                .flatten()
        })?;
        Some(pos2(
            (bounds.x0 + bounds.x1) as f32 / 2.,
            (bounds.y0 + bounds.y1) as f32 / 2.,
        ))
    }

    fn has(&mut self, label: &str) -> bool {
        let output = self.frame(Vec::new()).1;
        Self::find(&output, label).is_some()
    }

    fn click(&mut self, label: &str) -> Vec<Signal> {
        self.frame(Vec::new());
        let output = self.frame(Vec::new()).1;
        let at = Self::find(&output, label).unwrap_or_else(|| panic!("No {label}"));
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![Event::PointerMoved(at), button(true)]);
        self.frame(vec![button(false)]).0
    }
}

#[test]
fn older_ones_open_and_close_and_their_actions_work() {
    let mut screen = Screen::new();
    assert!(screen.has("Open 5") && !screen.has("Open 2"));
    screen.click("1 more");
    assert!(screen.has("Open 2"));
    screen.click("Show less");
    assert!(!screen.has("Open 2"));
    assert_eq!(
        screen.click("Open 5"),
        [Signal::Action(5, "open".into()), Signal::Closed(5, 2)]
    );
}

#[test]
fn a_sender_that_has_left_gets_no_buttons() {
    let mut screen = Screen::new();
    screen.inbox.notes[1].reply = Some(String::new());
    assert!(screen.has("Open 4") && screen.has("Send"));
    screen.inbox.left(":1.4");
    assert!(!screen.has("Open 4") && !screen.has("Send"));
}

#[test]
fn five_fit_and_the_rest_go_into_one_line() {
    use super::super::stack::fit;
    assert_eq!(fit(&[100.; 3], 800.), 3);
    assert_eq!(fit(&[100.; 5], 800.), 5);
    assert_eq!(fit(&[100.; 9], 800.), 5);
    // Room for four cards, but not for the line below them as well.
    assert_eq!(fit(&[100.; 6], 440.), 3);
    assert_eq!(fit(&[900.; 2], 400.), 1);
}

#[test]
fn a_third_of_the_width_throws_it_away() {
    use super::super::stack::thrown;
    assert!(!thrown(100., 0., 340.) && !thrown(-100., 0., 340.));
    assert!(thrown(120., 0., 340.) && thrown(-200., 0., 340.));
    // A flick is enough, but not one that goes back.
    assert!(thrown(30., 900., 340.) && thrown(-30., -900., 340.));
    assert!(!thrown(150., -900., 340.) && !thrown(4., 900., 340.));
}

#[test]
fn time_stands_still_under_the_pointer() {
    use super::super::super::server::Banner;
    use super::super::stack::count;
    use std::time::{Duration, Instant};
    let mut inbox = inbox();
    inbox.notes[0].banner = Some(Banner {
        left: Some(Duration::from_secs(6)),
        ..Default::default()
    });
    let start = Instant::now();
    let after = |seconds| start + Duration::from_secs(seconds);
    // The first frame counts nothing, however long ago the last one was.
    assert_eq!(
        count(&mut inbox, start, false).1,
        Some(Duration::from_secs(6))
    );
    assert_eq!(
        count(&mut inbox, after(4), false).1,
        Some(Duration::from_secs(2))
    );
    assert_eq!(count(&mut inbox, after(60), true), (Vec::new(), None));
    assert_eq!(
        count(&mut inbox, after(61), false).1,
        Some(Duration::from_secs(1))
    );
    assert_eq!(count(&mut inbox, after(62), false).0, [5]);
}
