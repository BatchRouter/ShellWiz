//! Lock, sleep, sign out, restart and shut down, from Start.
use crate::Action;
use eframe::egui::{self, Align, Layout, Rect, Ui, UiBuilder};
use wiz_ui::{Button, Icon, Row};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Lock,
    Sleep,
    SignOut,
    Restart,
    ShutDown,
}

const CHOICES: [(Power, &str); 5] = [
    (Power::Lock, "Lock"),
    (Power::Sleep, "Sleep"),
    (Power::SignOut, "Sign out"),
    (Power::Restart, "Restart"),
    (Power::ShutDown, "Shut down"),
];

/// Opens the menu as soon as its button is there.
pub fn open(ctx: &egui::Context) {
    ctx.data_mut(|data| data.insert_temp(wanted(), true));
}

fn wanted() -> egui::Id {
    egui::Id::new("open-power-menu")
}

fn icon(power: Power) -> Icon {
    match power {
        Power::Lock => Icon::Lock,
        Power::Sleep => Icon::Moon,
        Power::SignOut => Icon::Back,
        Power::Restart => Icon::Refresh,
        Power::ShutDown => Icon::Power,
    }
}

/// The Power button. Its menu opens above it.
pub fn button(ui: &mut Ui, rect: Rect) -> Option<Action> {
    let layout = Layout::right_to_left(Align::Center);
    let place = UiBuilder::new().max_rect(rect).layout(layout);
    let response = ui
        .new_child(place.id_salt("power"))
        .add(Button::quiet(Icon::Power, "Power"));
    let asked = ui.data_mut(|data| data.remove_temp::<bool>(wanted()));
    if asked.is_some() {
        egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&response));
        response.request_focus();
    }
    egui::Popup::menu(&response)
        .align(egui::RectAlign::TOP_END)
        .gap(6.0)
        .show(|ui| {
            ui.set_width(164.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            let mut chosen = None;
            for (power, label) in CHOICES {
                let row = Row::new(label).icon(icon(power)).clickable();
                if row.show(ui).clicked() {
                    chosen = Some(Action::Power(power));
                }
            }
            chosen
        })
        .and_then(|shown| shown.inner)
}
