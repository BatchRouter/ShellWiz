//! An app's tray menu, read over D-Bus and drawn inside the tray flyout.
use super::uia::Key;
use eframe::egui::{self, Rect, Sense, Ui, WidgetInfo, WidgetType, pos2, vec2};
use std::collections::HashMap;
use wiz_ui::{Icon, fonts, icons};
use zbus::zvariant::OwnedValue;

const MAX_ENTRIES: usize = 200;
const MAX_DEPTH: usize = 4;

/// One node of a `com.canonical.dbusmenu` layout.
pub(super) type Layout = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

#[derive(Debug, Default, PartialEq)]
pub(super) struct Entry {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub separator: bool,
    /// Set for checkmarks and radio entries.
    pub checked: Option<bool>,
    pub submenu: bool,
}

pub(super) struct Menu {
    pub key: Key,
    pub title: String,
    pub entries: Vec<Entry>,
}

/// What the person chose in the menu.
pub(super) enum Choice {
    Back,
    Open(i32, String),
    Click(i32),
}

/// The visible entries of one menu level, without repeated or trailing separators.
pub(super) fn parse((_, _, children): Layout) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for child in children.into_iter().take(MAX_ENTRIES) {
        let Some(entry) = entry(child, 0) else {
            continue;
        };
        if entry.separator && entries.last().is_none_or(|last| last.separator) {
            continue;
        }
        entries.push(entry);
    }
    if entries.last().is_some_and(|last| last.separator) {
        entries.pop();
    }
    entries
}

fn entry(value: OwnedValue, depth: usize) -> Option<Entry> {
    if depth > MAX_DEPTH {
        return None;
    }
    let (id, properties, children) = Layout::try_from(value).ok()?;
    let text = |name: &str| {
        properties
            .get(name)
            .and_then(|value| value.downcast_ref::<&str>().ok())
            .unwrap_or_default()
    };
    let flag = |name: &str| {
        properties
            .get(name)
            .and_then(|value| value.downcast_ref::<bool>().ok())
            .unwrap_or(true)
    };
    if !flag("visible") {
        return None;
    }
    let state = properties
        .get("toggle-state")
        .and_then(|value| value.downcast_ref::<i32>().ok());
    Some(Entry {
        id,
        label: mnemonic(text("label")),
        enabled: flag("enabled"),
        separator: text("type") == "separator",
        checked: (!text("toggle-type").is_empty()).then_some(state == Some(1)),
        submenu: text("children-display") == "submenu" || !children.is_empty(),
    })
}

/// A single underscore marks a keyboard shortcut. Two stand for one.
fn mnemonic(label: &str) -> String {
    let mut out = String::new();
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '_' {
            out.push(c);
        } else if chars.next_if_eq(&'_').is_some() {
            out.push('_');
        }
    }
    out.trim().chars().take(100).collect()
}

impl Menu {
    pub fn show(&self, ui: &mut Ui, interactive: bool) -> Option<Choice> {
        let p = wiz_ui::palette(ui.ctx());
        let mut choice = None;
        ui.horizontal(|ui| {
            if ui
                .add(wiz_ui::Button::secondary(Icon::Back, "Back"))
                .clicked()
            {
                choice = Some(Choice::Back);
            }
            ui.add(
                egui::Label::new(
                    fonts::weight(ui.ctx(), &self.title, fonts::LABEL)
                        .size(14.)
                        .color(p.text),
                )
                .truncate(),
            );
        });
        ui.add_space(4.);
        if self.entries.is_empty() {
            ui.colored_label(p.muted, "This menu is empty.");
        }
        egui::ScrollArea::vertical()
            .id_salt("tray-app-menu")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.;
                for entry in &self.entries {
                    if entry.separator {
                        let (line, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 9.), Sense::hover());
                        ui.painter().hline(
                            line.shrink2(vec2(8., 0.)).x_range(),
                            line.center().y,
                            egui::Stroke::new(1.0_f32, p.line),
                        );
                    } else if entry.show(ui, interactive) {
                        choice = Some(if entry.submenu {
                            Choice::Open(entry.id, entry.label.clone())
                        } else {
                            Choice::Click(entry.id)
                        });
                    }
                }
            });
        choice
    }
}

impl Entry {
    fn show(&self, ui: &mut Ui, interactive: bool) -> bool {
        let p = wiz_ui::palette(ui.ctx());
        let enabled = self.enabled && interactive;
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), sense);
        response.widget_info(|| match self.checked {
            Some(on) => WidgetInfo::selected(WidgetType::Checkbox, enabled, on, &self.label),
            None => WidgetInfo::labeled(WidgetType::Button, enabled, &self.label),
        });
        let painter = ui.painter();
        if enabled && (response.hovered() || response.has_focus()) {
            painter.rect_filled(rect, 7, p.hover);
        }
        let color = if self.enabled { p.text } else { p.muted };
        if self.checked == Some(true) {
            let mark = rect.left_center() + vec2(15., 0.);
            painter.add(egui::Shape::line(
                vec![
                    mark + vec2(-5., 0.),
                    mark + vec2(-1., 4.),
                    mark + vec2(6., -4.),
                ],
                egui::Stroke::new(1.8_f32, p.accent),
            ));
        }
        let mut job = egui::text::LayoutJob::simple_singleline(
            self.label.clone(),
            fonts::font(ui.ctx(), 13., fonts::LABEL),
            color,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 56.).max(1.));
        let galley = painter.layout_job(job);
        painter.galley(
            pos2(rect.left() + 30., rect.center().y - galley.size().y / 2.),
            galley,
            color,
        );
        if self.submenu {
            let arrow = Rect::from_center_size(rect.right_center() - vec2(14., 0.), vec2(14., 14.));
            icons::paint(painter, arrow, Icon::ChevronRight, color, color);
        }
        response.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn node(
        id: i32,
        properties: &[(&str, Value<'static>)],
        children: Vec<OwnedValue>,
    ) -> OwnedValue {
        let properties = properties
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.try_clone().unwrap()))
            .collect::<HashMap<_, _>>();
        let children = children
            .into_iter()
            .map(Value::from)
            .collect::<Vec<Value<'static>>>();
        OwnedValue::try_from(Value::from((id, properties, children))).unwrap()
    }

    #[test]
    fn menu_levels_are_read_with_their_states() {
        let line = || node(9, &[("type", "separator".into())], vec![]);
        let layout = (
            0,
            HashMap::new(),
            vec![
                line(),
                node(1, &[("label", "_Open a__b".into())], vec![]),
                line(),
                line(),
                node(
                    2,
                    &[
                        ("label", "Sync".into()),
                        ("toggle-type", "checkmark".into()),
                        ("toggle-state", 1i32.into()),
                        ("enabled", false.into()),
                    ],
                    vec![],
                ),
                node(
                    3,
                    &[("label", "Hidden".into()), ("visible", false.into())],
                    vec![],
                ),
                node(
                    4,
                    &[
                        ("label", "More".into()),
                        ("children-display", "submenu".into()),
                    ],
                    vec![],
                ),
                line(),
            ],
        );
        let entries = parse(layout);
        assert_eq!(
            entries.iter().map(|e| e.id).collect::<Vec<_>>(),
            [1, 9, 2, 4]
        );
        assert_eq!(entries[0].label, "Open a_b");
        assert!(entries[1].separator);
        assert_eq!(entries[2].checked, Some(true));
        assert!(!entries[2].enabled && entries[3].submenu && entries[3].enabled);
    }
}
