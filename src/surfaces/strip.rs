//! The apps on the taskbar.
use super::*;
use wiz_ui::motion;

pub(super) struct BarApp<'a> {
    pub(super) key: String,
    pub(super) pin: Option<&'a Entry>,
    pub(super) windows: Vec<&'a Task>,
}

impl BarApp<'_> {
    pub(super) fn label(&self) -> &str {
        self.pin
            .map(|pin| pin.label.as_str())
            .or_else(|| self.windows.first().map(|window| window.app.as_str()))
            .filter(|label| !label.is_empty())
            .unwrap_or("Application")
    }

    pub(super) fn click_action(&self, active: isize, center_x: f32, cycle: bool) -> Option<Action> {
        if self.windows.len() > 1 && !cycle {
            return Some(Action::WindowGroup(self.key.clone(), center_x));
        }
        self.window_to_activate(active)
            .map(|window| Action::Task(window.id))
            .or_else(|| self.pin.map(|entry| Action::Launch(entry.clone())))
    }

    pub(super) fn window_to_activate(&self, active: isize) -> Option<&Task> {
        if let Some(index) = self.windows.iter().position(|window| window.id == active) {
            return self.windows.get((index + 1) % self.windows.len()).copied();
        }
        self.windows
            .iter()
            .find(|window| !window.minimized)
            .copied()
            .or_else(|| self.windows.first().copied())
    }
}

pub(super) fn bar_apps<'a>(data: &View<'a>) -> Vec<BarApp<'a>> {
    let mut groups: Vec<BarApp<'_>> = Vec::new();
    let pins = data.taskbar_pins.unwrap_or(data.pins);
    let limit = if data.taskbar_pins.is_some() {
        pins.len()
    } else {
        crate::model::DEFAULT_BAR_PINS
    };
    for pin in pins
        .iter()
        .filter(|entry| entry.kind == Kind::App)
        .take(limit)
    {
        let key = app_key(&pin.label);
        if groups.iter().all(|group| group.key != key) {
            groups.push(BarApp {
                key,
                pin: Some(pin),
                windows: Vec::new(),
            });
        }
    }
    for task in data.tasks {
        let key = app_key(&task.app);
        let existing = if key.is_empty() || key == "application" {
            None
        } else {
            groups
                .iter()
                .position(|group| group.key == key)
                .or_else(|| {
                    groups.iter().position(|group| {
                        group
                            .pin
                            .filter(|pin| !filewiz_named(&pin.label))
                            .and_then(|pin| pin.path.file_stem()?.to_str())
                            .is_some_and(|stem| app_key(stem) == key)
                    })
                })
        };
        if let Some(index) = existing {
            groups[index].windows.push(task);
        } else {
            let key = if key.is_empty() || key == "application" {
                format!("window-{}", task.id)
            } else {
                key
            };
            groups.push(BarApp {
                key,
                pin: None,
                windows: vec![task],
            });
        }
    }
    if !data.appearance.show_pins {
        groups.retain(|group| !group.windows.is_empty());
    }
    groups
}

pub(super) fn app_key(label: &str) -> String {
    let key: String = label
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    match key.as_str() {
        "chrome" => "googlechrome".into(),
        "code" => "visualstudiocode".into(),
        "msedge" | "edge" => "microsoftedge".into(),
        "calc" | "calculatorapp" => "calculator".into(),
        "explorer" => "fileexplorer".into(),
        "terminal" | "wt" => "windowsterminal".into(),
        "zipwizdesktop" => "zipwiz".into(),
        "filewizdesktop" | "shellwizfiles" => "filewiz".into(),
        _ => key,
    }
}

pub(super) fn bar_app(
    ui: &Ui,
    rect: Rect,
    app: &BarApp<'_>,
    data: &View<'_>,
    look: moves::Look,
    hovered: &mut Option<(String, f32)>,
) -> Option<Action> {
    let window = app
        .windows
        .iter()
        .find(|window| window.id == data.active)
        .copied()
        .or_else(|| app.windows.first().copied());
    let label = app.label();
    let response = control(ui, rect, ("app_group", &app.key), label);
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let real = rect;
    let rect = rect.translate(vec2(look.shift, 0.0));
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(look.shown);
    let painter = &painter;
    let active = window.is_some_and(|window| window.id == data.active && !window.minimized);
    let shown = if active { 1.0 } else { hover(&response) };
    if shown > 0.0 {
        let fill = if active {
            colors().surface
        } else {
            colors().panel
        };
        panel(
            painter,
            rect,
            8.0,
            fill.gamma_multiply(shown),
            colors().line.gamma_multiply(shown),
        );
    }
    focus_ring(painter, rect, &response);
    let center = rect.center() - vec2(0.0, 2.0);
    let held = response.is_pointer_button_down_on();
    let press = motion::number(
        ui.ctx(),
        response.id.with("press"),
        if held { 0.88 } else { 1.0 },
        motion::Speed::Small,
    );
    let size = 26.0 * press * (0.7 + 0.3 * look.shown);
    let mut lit = painter.clone();
    lit.multiply_opacity(look.light);
    if let Some(entry) = app.pin.filter(|entry| {
        filewiz_named(&entry.label)
            || product_named(&entry.label).is_some()
            || (data.appearance.sunset_icons && entry_id(entry, data).is_some())
            || data.app_icons.get(&entry.path).is_some_and(|pin| {
                let task = window.and_then(|task| data.icons.get(&task.id));
                pin.prefer_pin(task)
            })
    }) {
        entry_icon(&lit, center, size, entry, data);
    } else if let Some(window) = window {
        task_icon(&lit, center, size, window, data);
    } else if let Some(entry) = app.pin {
        entry_icon(&lit, center, size, entry, data);
    }
    if !app.windows.is_empty() {
        let multiple = app.windows.len() > 1;
        running_indicator(painter, rect, response.id, active, multiple);
    }
    let anchor = real.intersect(ui.clip_rect()).center().x;
    if response.secondary_clicked() {
        return Some(Action::TaskMenu(app.key.clone(), anchor, None));
    }
    if matches!(data.panel, Panel::Closed | Panel::Previews)
        && app.windows.len() > 1
        && response.hovered()
        && !ui.input(|i| i.pointer.any_down())
    {
        *hovered = Some((app.key.clone(), anchor));
    }
    let response = if data.panel == Panel::Closed && app.windows.len() <= 1 {
        response.on_hover_text(window.map_or(label, |task| task.title.as_str()))
    } else {
        response
    };
    if response.clicked() {
        let cycle = response.clicked_by(egui::PointerButton::Primary)
            && ui.input(|input| input.modifiers.ctrl);
        return app.click_action(data.active, anchor, cycle);
    }
    None
}

fn running_indicator(painter: &Painter, rect: Rect, id: Id, active: bool, multiple: bool) {
    let width = if active {
        17.0
    } else if multiple {
        9.0
    } else {
        6.0
    };
    let ctx = painter.ctx();
    let time = ctx.global_style().animation_time;
    let width = ctx.animate_value_with_time(id.with("running"), width, 1.5 * time);
    let color = if active {
        colors().accent
    } else {
        colors().muted
    };
    painter.rect_filled(
        at(
            rect.center().x - width * 0.5,
            rect.bottom() - 3.0,
            width,
            2.0,
        ),
        1.0,
        color,
    );
    if multiple {
        painter.circle_filled(
            pos2(rect.center().x + width * 0.5 + 3.5, rect.bottom() - 2.0),
            1.0,
            colors().accent,
        );
    }
}
