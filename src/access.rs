//! What a screen reader and the keyboard need beyond what `widget_info` says.
use eframe::egui::{
    self, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Response, WidgetInfo,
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
pub fn menu_place(ctx: &egui::Context, place: Pos2) {
    ctx.data_mut(|data| data.insert_temp(menu_place_id(), place));
}

/// Whether the menu that just opened was asked for with a key. Its first entry
/// takes the keyboard then.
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

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{CentralPanel, Context, Rect, vec2};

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
    fn one_and_many() {
        assert_eq!(counted(1, "result"), "1 result");
        assert_eq!(counted(0, "result"), "0 results");
    }
}
