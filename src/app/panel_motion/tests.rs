use super::*;
use eframe::egui::RawInput;

fn context(length: f32) -> Context {
    let context = Context::default();
    context.global_style_mut(|style| style.animation_time = length);
    context
}

fn place_of(x: f32) -> Rect {
    Rect::from_min_size(pos2(x, 100.0), vec2(400.0, 500.0))
}

fn open(panel: u8, x: f32) -> Option<(Content, Rect)> {
    Some(((panel, String::new()), place_of(x)))
}

/// Runs one frame and tells whether another one was asked for.
fn frame(
    context: &Context,
    state: &mut State,
    time: f64,
    wanted: Option<(Content, Rect)>,
) -> (Option<Shot>, bool) {
    let input = RawInput {
        time: Some(time),
        predicted_dt: 0.0,
        ..RawInput::default()
    };
    let (mut wanted, mut shot) = (Some(wanted), None);
    let output = context.run_ui(input, |ui| {
        if let Some(wanted) = wanted.take() {
            shot = state.advance(ui.ctx(), wanted, From::Bar(Some(150.0)), true);
        }
    });
    let delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
    (shot, delay.is_zero())
}

/// A context that has drawn a closed panel for a while.
fn closed(length: f32) -> (Context, State) {
    let (context, mut state) = (context(length), State::default());
    for time in [0.0, 0.1, 0.2] {
        frame(&context, &mut state, time, None);
    }
    (context, state)
}

fn shot(context: &Context, state: &mut State, time: f64, wanted: Option<(Content, Rect)>) -> Shot {
    frame(context, state, time, wanted).0.expect("a panel")
}

#[test]
fn it_opens_small_and_low_and_rests_without_asking_for_frames() {
    let (context, mut state) = closed(motion::LENGTH);
    let first = shot(&context, &mut state, 1.0, open(1, 100.0));
    assert_eq!((first.look, first.frame), (UNBORN, place_of(100.0)));
    let middle = shot(&context, &mut state, 1.05, open(1, 100.0)).look;
    assert!(middle.alpha > 0.0 && middle.alpha < 1.0);
    assert!(middle.scale > SMALL && middle.scale < 1.0);
    assert!(middle.drop > 0.0 && middle.drop < OPEN_DROP);
    let end = shot(&context, &mut state, 1.13, open(1, 100.0));
    assert_eq!((end.look, end.content_alpha, end.live), (REST, 1.0, true));
    frame(&context, &mut state, 1.3, open(1, 100.0));
    assert!(!frame(&context, &mut state, 1.4, open(1, 100.0)).1);
}

#[test]
fn it_leaves_faster_and_takes_no_clicks_on_the_way() {
    let (context, mut state) = closed(motion::LENGTH);
    shot(&context, &mut state, 1.0, open(1, 100.0));
    shot(&context, &mut state, 2.0, open(1, 100.0));
    let start = shot(&context, &mut state, 3.0, None);
    assert_eq!((start.look, start.live), (REST, false));
    let middle = shot(&context, &mut state, 3.04, None).look;
    assert!(middle.alpha > 0.0 && middle.alpha < 1.0);
    assert!(middle.scale == 1.0 && middle.drop > 0.0 && middle.drop < CLOSE_DROP);
    assert!(frame(&context, &mut state, 3.09, None).0.is_none());
    assert!(!frame(&context, &mut state, 3.2, None).1);
}

#[test]
fn turning_around_goes_on_from_where_it_is() {
    let (context, mut state) = closed(motion::LENGTH);
    shot(&context, &mut state, 1.0, open(1, 100.0));
    let part = shot(&context, &mut state, 1.03, open(1, 100.0)).look;
    // Closed while it opens, and opened again while it closes.
    let turned = shot(&context, &mut state, 1.03, None).look;
    assert!((turned.alpha - part.alpha).abs() < 0.01, "{turned:?}");
    assert!((turned.scale - part.scale).abs() < 0.01);
    let leaving = shot(&context, &mut state, 1.05, None).look;
    assert!(leaving.alpha < turned.alpha);
    let back = shot(&context, &mut state, 1.05, open(1, 100.0)).look;
    assert!((back.alpha - leaving.alpha).abs() < 0.01, "{back:?}");
    assert!((back.drop - leaving.drop).abs() < 0.2);
    assert_eq!(shot(&context, &mut state, 1.3, open(1, 100.0)).look, REST);
}

#[test]
fn another_panel_reshapes_the_frame_and_fades_in_without_closing() {
    let (context, mut state) = closed(motion::LENGTH);
    shot(&context, &mut state, 1.0, open(1, 100.0));
    shot(&context, &mut state, 2.0, open(1, 100.0));
    let start = shot(&context, &mut state, 3.0, open(2, 700.0));
    assert_eq!((start.look, start.frame), (REST, place_of(100.0)));
    assert_eq!(start.content_alpha, 0.0);
    let middle = shot(&context, &mut state, 3.05, open(2, 700.0));
    assert!(middle.frame.left() > 100.0 && middle.frame.left() < 700.0);
    assert!(middle.content_alpha > 0.0 && middle.content_alpha < 1.0);
    let end = shot(&context, &mut state, 3.2, open(2, 700.0));
    assert_eq!((end.frame, end.content_alpha), (place_of(700.0), 1.0));
    frame(&context, &mut state, 3.3, open(2, 700.0));
    assert!(!frame(&context, &mut state, 3.4, open(2, 700.0)).1);
    // After it was closed, a panel does not glide from where the last one was.
    frame(&context, &mut state, 4.0, None);
    frame(&context, &mut state, 5.0, None);
    let again = shot(&context, &mut state, 6.0, open(1, 100.0));
    assert_eq!((again.frame, again.content_alpha), (place_of(100.0), 1.0));
}

#[test]
fn without_animations_everything_is_in_place_at_once() {
    let (context, mut state) = closed(0.0);
    let first = shot(&context, &mut state, 1.0, open(1, 100.0));
    assert_eq!((first.look, first.content_alpha), (REST, 1.0));
    let other = shot(&context, &mut state, 2.0, open(2, 700.0));
    assert_eq!((other.frame, other.content_alpha), (place_of(700.0), 1.0));
    assert!(frame(&context, &mut state, 3.0, None).0.is_none());
    assert!(!frame(&context, &mut state, 3.1, None).1);
}

#[test]
fn a_panel_grows_out_of_its_button_and_stays_between_its_sides() {
    let frame = place_of(100.0);
    for button in [None, Some(120.0), Some(-50.0), Some(5000.0)] {
        let start = transform(UNBORN, frame, From::Bar(button), Dock::default()).mul_rect(frame);
        assert!((start.width() - 400.0 * SMALL).abs() < 0.01);
        assert!((start.bottom() - frame.bottom() - OPEN_DROP).abs() < 0.01);
        assert!(
            start.left() >= 99.99 && start.right() <= 500.01,
            "{start:?}"
        );
        assert_eq!(
            transform(REST, frame, From::Bar(button), Dock::default()),
            TSTransform::IDENTITY
        );
    }
    let left = transform(UNBORN, frame, From::Bar(Some(100.0)), Dock::default()).mul_rect(frame);
    assert!((left.left() - 100.0).abs() < 0.01);
}

#[test]
fn the_launcher_grows_in_its_place() {
    let frame = Rect::from_min_size(pos2(300.0, 100.0), vec2(600.0, 400.0));
    let start = transform(UNBORN, frame, From::Middle, Dock::default()).mul_rect(frame);
    assert_eq!(start.center(), frame.center());
    assert!(frame.contains_rect(start) && start.width() < frame.width());
    assert_eq!(
        transform(REST, frame, From::Middle, Dock::default()),
        TSTransform::IDENTITY
    );
}

#[test]
fn only_a_fresh_click_names_the_button_and_places_are_whole_pixels() {
    let mut state = State::default();
    state.clicked(40.0, 1.0);
    assert_eq!(state.click_at(1.1), Some(40.0));
    assert_eq!(state.click_at(2.0), None);
    let rect = Rect::from_min_max(pos2(10.3, 20.7), pos2(110.2, 90.1));
    assert_eq!(
        whole_pixels(rect, 1.0),
        Rect::from_min_max(pos2(10.0, 21.0), pos2(110.0, 90.0))
    );
    let scaled = whole_pixels(rect, 2.0);
    assert_eq!(scaled.min, pos2(10.5, 20.5));
}
