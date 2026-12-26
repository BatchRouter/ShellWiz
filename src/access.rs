//! What a screen reader and the keyboard need beyond what `widget_info` says.
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Response, WidgetInfo,
    WidgetType, accesskit,
};

/// The name of the window, which is read when it gets the keyboard.
pub fn window(ctx: &egui::Context, name: &str) {
    ctx.accesskit_node_builder(egui::accesskit_root_id(), |node| node.set_label(name));
}

/// Gives a control that somebody else drew another name.
pub fn name(response: &Response, name: &str) {
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_label(name));
}

/// The name of a button that shows only a sign.
pub fn button(response: Response, name: &str) -> Response {
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, response.enabled(), name));
    response
}

/// For each picture of a new window that nobody clicked for, such as one that a
/// corner of the screen opened: on X11 the keyboard stays where it is until
/// somebody asks. Returns whether it is worth to go on.
pub fn ask_for_keys(ctx: &egui::Context, since: Instant) -> bool {
    let asks = cfg!(target_os = "linux") && since.elapsed() < Duration::from_secs(1);
    if asks {
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint_after(Duration::from_millis(50));
    }
    asks
}

/// Read once and politely when it appears or changes. It is not seen.
pub fn say(ctx: &egui::Context, id: impl std::hash::Hash, text: &str) {
    ctx.accesskit_node_builder(Id::new("said").with(id), |node| {
        node.set_role(accesskit::Role::Label);
        node.set_value(text);
        node.set_live(accesskit::Live::Polite);
    });
}

/// "1 result" and "12 results".
pub fn counted(number: usize, one: &str) -> String {
    let many = if number == 1 { "" } else { "s" };
    format!("{number} {one}{many}")
}

/// Where a menu opens for the keyboard when no control has it, such as the
/// desktop with a chosen icon.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn menu_place(ctx: &egui::Context, place: Pos2) {
    ctx.data_mut(|data| data.insert_temp(menu_place_id(), place));
}

/// Whether the menu that just opened was asked for with a key. Its first entry
/// takes the keyboard then.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn menu_by_key(ctx: &egui::Context) -> bool {
    ctx.data_mut(|data| data.remove_temp::<bool>(by_key_id()))
        .is_some()
}

fn menu_place_id() -> Id {
    Id::new("menu place")
}

fn by_key_id() -> Id {
    Id::new("menu by key")
}

/// Shift+F10 is the right mouse button on the control that has the keyboard, so
/// every menu of the mouse has a key. A text field has its own.
pub fn menu_key(ctx: &egui::Context, input: &mut RawInput) {
    let asked = |event: &Event| {
        matches!(event, Event::Key { key: Key::F10, pressed: true, modifiers, .. }
            if *modifiers == Modifiers::SHIFT)
    };
    if !input.events.iter().any(asked) || ctx.text_edit_focused() {
        return;
    }
    let focused = ctx.memory(|memory| memory.focused());
    let place = focused
        .and_then(|id| ctx.read_response(id))
        .map(|response| response.rect.center())
        .or_else(|| ctx.data(|data| data.get_temp(menu_place_id())));
    let Some(place) = place else {
        return;
    };
    input.events.retain(|event| !asked(event));
    input.events.extend(right_click(place));
    ctx.data_mut(|data| data.insert_temp(by_key_id(), true));
}

fn right_click(place: Pos2) -> [Event; 3] {
    let button = |pressed| Event::PointerButton {
        pos: place,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    [Event::PointerMoved(place), button(true), button(false)]
}

thread_local! {
    /// The options drawn in this pass, each with its name.
    static ROWS: RefCell<Vec<(Rect, String)>> = const { RefCell::new(Vec::new()) };
}

/// The controls inside this area are about the option with this name.
pub fn row(area: Rect, name: &str) {
    ROWS.with_borrow_mut(|rows| rows.push((area, name.to_owned())));
}

/// Gives a name to the controls that have none of their own: that of the option
/// beside them, or else the words that stand in an empty text field.
pub struct Names;

impl egui::Plugin for Names {
    fn debug_name(&self) -> &'static str {
        "names of controls"
    }

    fn output_hook(&mut self, output: &mut egui::FullOutput) {
        let rows = ROWS.take();
        if let Some(update) = &mut output.platform_output.accesskit_update {
            for (_, node) in &mut update.nodes {
                name_from(node, &rows);
            }
        }
    }
}

fn name_from(node: &mut accesskit::Node, rows: &[(Rect, String)]) {
    use accesskit::Role;
    let set_or_typed = matches!(
        node.role(),
        Role::ComboBox
            | Role::Slider
            | Role::SpinButton
            | Role::TextInput
            | Role::PasswordInput
            | Role::ColorWell
    );
    if !set_or_typed || node.label().is_some_and(|label| !label.is_empty()) {
        return;
    }
    let beside = node.bounds().and_then(|at| {
        let middle = egui::pos2(((at.x0 + at.x1) / 2.) as f32, ((at.y0 + at.y1) / 2.) as f32);
        rows.iter().find(|(area, _)| area.contains(middle))
    });
    let name = beside.map(|(_, name)| name.clone());
    let name = name.or_else(|| node.placeholder().map(str::to_owned));
    if let Some(name) = name {
        node.set_label(name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{CentralPanel, Context, vec2};

    fn shift_f10() -> Event {
        Event::Key {
            key: Key::F10,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        }
    }

    /// One button, and whether its menu was asked for.
    fn frame(ctx: &Context, events: Vec<Event>, focus: bool) -> bool {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200., 100.))),
            events,
            ..Default::default()
        };
        menu_key(ctx, &mut input);
        let mut asked = false;
        let _ = ctx.run_ui(input, |ui| {
            CentralPanel::default().show_inside(ui, |ui| {
                let button = ui.button("One");
                if focus {
                    button.request_focus();
                }
                asked = button.secondary_clicked();
            });
        });
        asked
    }

    #[test]
    fn shift_f10_is_the_right_button_on_the_focused_control() {
        let ctx = Context::default();
        assert!(!frame(&ctx, vec![], true));
        assert!(!frame(&ctx, vec![], false));
        assert!(frame(&ctx, vec![shift_f10()], false));
        assert!(menu_by_key(&ctx));
        assert!(!menu_by_key(&ctx));
    }

    #[test]
    fn nothing_happens_without_a_control_or_a_place() {
        let ctx = Context::default();
        assert!(!frame(&ctx, vec![], false));
        assert!(!frame(&ctx, vec![shift_f10()], false));
        assert!(!menu_by_key(&ctx));
    }

    #[test]
    fn a_control_without_a_name_gets_that_of_its_option() {
        use accesskit::{Node, Role};
        let at = |role, top: f64| {
            let mut node = Node::new(role);
            node.set_bounds(accesskit::Rect {
                x0: 100.,
                y0: top,
                x1: 160.,
                y1: top + 30.,
            });
            node
        };
        let rows = [(
            Rect::from_min_size(Pos2::ZERO, vec2(300., 32.)),
            "Speed".to_owned(),
        )];
        let mut slider = at(Role::Slider, 0.);
        name_from(&mut slider, &rows);
        assert_eq!(slider.label(), Some("Speed"));
        let mut field = at(Role::TextInput, 200.);
        field.set_placeholder("Search");
        name_from(&mut field, &rows);
        assert_eq!(field.label(), Some("Search"));
        let mut button = at(Role::Button, 0.);
        name_from(&mut button, &rows);
        assert_eq!(button.label(), None);
    }

    #[test]
    fn one_and_many() {
        assert_eq!(counted(1, "result"), "1 result");
        assert_eq!(counted(0, "result"), "0 results");
    }
}
