//! Direct system settings for the ShellWiz control center.

mod catalog;
#[cfg_attr(target_os = "linux", path = "linux/power.rs")]
mod power;
#[cfg_attr(target_os = "linux", path = "linux/preferences.rs")]
mod preferences;

use eframe::egui::{self, RichText, Ui};
use wiz_ui::{Button, CONTROL_HEIGHT, Icon, fonts, palette, settings::settings_card};

use self::catalog::{Backend, Editor, Spec};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Mouse,
    Keyboard,
    Accessibility,
    Power,
}

#[derive(Default)]
pub struct SystemControls {
    pages: [Option<Page>; 4],
}

impl SystemControls {
    pub fn show(&mut self, ui: &mut Ui, section: Section) {
        let page = self.pages[section as usize].get_or_insert_with(|| Page::load(section));
        ui.push_id(section, |ui| page.show(ui, section));
    }
}

struct Page {
    cards: Vec<Card>,
    plan: Result<power::Plan, String>,
    status: Option<&'static str>,
}

struct Card {
    title: &'static str,
    rows: Vec<Row>,
}

struct Row {
    spec: Spec,
    windows: Result<u32, String>,
    draft: Option<u32>,
    error: Option<String>,
}

impl Page {
    fn load(section: Section) -> Self {
        let is_power = section == Section::Power;
        let plan = if is_power {
            power::Plan::read()
        } else {
            Err("Open Power to read the active power plan.".into())
        };
        let cards = catalog::settings(section, is_power && power::has_battery())
            .into_iter()
            .map(|group| Card {
                title: group.title,
                rows: group
                    .settings
                    .into_iter()
                    .filter_map(Spec::here)
                    .map(|spec| Row {
                        spec,
                        windows: spec.backend.read(&plan),
                        draft: None,
                        error: None,
                    })
                    .collect(),
            })
            .filter(|card: &Card| !card.rows.is_empty())
            .collect();
        Self {
            cards,
            plan,
            status: None,
        }
    }

    fn show(&mut self, ui: &mut Ui, section: Section) {
        if self.cards.is_empty() {
            let text = "ShellWiz cannot change these settings on this desktop yet.";
            ui.label(RichText::new(text).color(palette(ui.ctx()).muted));
            return;
        }
        let pending = self
            .cards
            .iter()
            .flat_map(|card| &card.rows)
            .filter(|row| row.draft.is_some())
            .count();
        self.show_actions(ui, section, pending);
        if section == Section::Power {
            if let Ok(plan) = &self.plan {
                if let Some(name) = &plan.name {
                    let text = format!("Active power plan · {name}");
                    ui.label(RichText::new(text).color(palette(ui.ctx()).muted));
                }
            } else if let Err(error) = &self.plan {
                warning(
                    ui,
                    &format!("Could not read the active power plan. {error}"),
                );
            }
        }
        for card in &mut self.cards {
            ui.add_space(8.0);
            ui.push_id(card.title, |ui| {
                settings_card(ui, card.title, None, |ui| {
                    for (index, row) in card.rows.iter_mut().enumerate() {
                        if index != 0 {
                            ui.add_space(4.0);
                            ui.separator();
                            ui.add_space(4.0);
                        }
                        if ui.push_id(row.spec.title, |ui| row.show(ui)).inner {
                            self.status = None;
                        }
                    }
                });
            });
        }
    }

    fn show_actions(&mut self, ui: &mut Ui, section: Section, mut pending: usize) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(pending > 0, Button::primary(Icon::Check, "Apply changes"))
                .clicked()
            {
                self.apply();
            }
            let (icon, label) = if pending == 0 {
                (
                    Icon::Refresh,
                    wording("Read from Windows", "Read current values"),
                )
            } else {
                (Icon::Close, "Discard changes")
            };
            if ui.add(Button::secondary(icon, label)).clicked() {
                *self = Self::load(section);
                pending = 0;
            }
        });
        if let Some(status) = self.status {
            ui.label(RichText::new(status).color(palette(ui.ctx()).muted));
        } else if pending > 0 {
            let text = if pending == 1 {
                "1 unapplied change".into()
            } else {
                format!("{pending} unapplied changes")
            };
            ui.label(RichText::new(text).color(palette(ui.ctx()).accent));
        }
    }

    fn apply(&mut self) {
        let mut failures = 0;
        for row in self.cards.iter_mut().flat_map(|card| &mut card.rows) {
            if row.draft.is_some() {
                let backend = row.spec.backend;
                row.apply(
                    || backend.read_current(&self.plan),
                    |before, after| backend.write(&self.plan, before, after),
                );
                failures += usize::from(row.error.is_some());
            }
        }
        self.status = Some(if failures == 0 {
            wording(
                "Changes applied and verified in Windows.",
                "Changes applied and verified.",
            )
        } else {
            "Review the settings marked below before applying again."
        });
    }
}

/// Windows text names Windows. Elsewhere the desktop keeps these values.
const fn wording(windows: &'static str, other: &'static str) -> &'static str {
    if cfg!(windows) { windows } else { other }
}

impl Spec {
    /// The row as this system offers it, or `None` to leave it out.
    #[cfg(not(target_os = "linux"))]
    fn here(self) -> Option<Self> {
        Some(self)
    }

    #[cfg(target_os = "linux")]
    fn here(mut self) -> Option<Self> {
        let available = match self.backend {
            Backend::Windows(setting) => setting.available(),
            Backend::Timeout(source, timeout) => power::has_timeout(source, timeout),
            Backend::Mode(source) => power::has_mode(source),
        };
        if matches!(self.backend, Backend::Mode(_)) && available && !power::has_performance() {
            self.editor = Editor::Choices(catalog::WITHOUT_PERFORMANCE);
        }
        available.then_some(self)
    }
}

impl Backend {
    fn plan(plan: &Result<power::Plan, String>) -> Result<&power::Plan, String> {
        plan.as_ref().map_err(Clone::clone)
    }

    fn read(self, plan: &Result<power::Plan, String>) -> Result<u32, String> {
        match self {
            Self::Windows(setting) => setting.read(),
            Self::Timeout(source, timeout) => Self::plan(plan)?.read_timeout(source, timeout),
            Self::Mode(source) => power::read_mode(source),
        }
    }

    fn read_current(self, plan: &Result<power::Plan, String>) -> Result<u32, String> {
        if !matches!(self, Self::Windows(_)) {
            Self::plan(plan)?.require_active()?;
        }
        self.read(plan)
    }

    fn write(
        self,
        plan: &Result<power::Plan, String>,
        before: u32,
        after: u32,
    ) -> Result<(), String> {
        match self {
            Self::Windows(setting) => setting.write(after),
            Self::Timeout(source, timeout) => {
                Self::plan(plan)?.set_timeout(source, timeout, before, after)
            }
            Self::Mode(source) => {
                Self::plan(plan)?.require_active()?;
                power::write_mode(source, after)
            }
        }
    }
}

impl Row {
    fn show(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        let spec = self.spec;
        let show_label = |ui: &mut Ui| {
            let label = ui.label(fonts::weight(ui.ctx(), spec.title, 600.0));
            ui.label(
                RichText::new(spec.detail)
                    .small()
                    .color(palette(ui.ctx()).muted),
            );
            label.id
        };
        if ui.available_width() >= 500.0 {
            ui.columns(2, |columns| {
                let id = show_label(&mut columns[0]);
                changed = self.edit(&mut columns[1], id);
            });
        } else {
            let id = show_label(ui);
            changed = self.edit(ui, id);
        }
        if let Some(error) = &self.error {
            warning(ui, error);
        }
        changed
    }

    fn edit(&mut self, ui: &mut Ui, label: egui::Id) -> bool {
        let current = match &self.windows {
            Ok(value) => *value,
            Err(error) => {
                warning(ui, error);
                return false;
            }
        };
        let mut value = self.draft.unwrap_or(current);
        let before = value;
        ui.scope(|ui| {
            ui.spacing_mut().interact_size.y = CONTROL_HEIGHT;
            match self.spec.editor {
                Editor::Slider(min, max, suffix) => slider(ui, &mut value, min, max, suffix, label),
                Editor::Choices(options) => {
                    let width = ui.available_width().clamp(60.0, 208.0);
                    egui::ComboBox::from_id_salt("value")
                        .width(width)
                        .selected_text(self.spec.value_label(value))
                        .show_ui(ui, |ui| {
                            for &(candidate, name) in options {
                                ui.selectable_value(&mut value, candidate, name);
                            }
                        })
                        .response
                        .labelled_by(label);
                }
                Editor::Wheel => {
                    let is_page = value == u32::MAX;
                    let mut page = is_page;
                    let picker = egui::ComboBox::from_id_salt("wheel-units")
                        .width(ui.available_width().clamp(60.0, 208.0))
                        .selected_text(if is_page {
                            "One page at a time"
                        } else {
                            "Lines at a time"
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut page, false, "Lines at a time");
                            ui.selectable_value(&mut page, true, "One page at a time");
                        });
                    picker.response.labelled_by(label);
                    if page != is_page {
                        value = if is_page {
                            if current == u32::MAX { 3 } else { current }
                        } else {
                            u32::MAX
                        };
                    }
                    if value != u32::MAX {
                        slider(ui, &mut value, 0, 100, " lines", label);
                    }
                }
            }
        });
        if value != before {
            self.draft = (current != value).then_some(value);
            self.error = None;
        }
        if self.draft.is_some() {
            let name = wording("Windows value", "Current value");
            let text = format!("{name} · {}", self.spec.value_label(current));
            ui.label(RichText::new(text).small().color(palette(ui.ctx()).muted));
        }
        value != before
    }

    fn apply(
        &mut self,
        read: impl Fn() -> Result<u32, String>,
        write: impl FnOnce(u32, u32) -> Result<(), String>,
    ) {
        let Some(draft) = self.draft else { return };
        self.error = None;
        let current = match read() {
            Ok(value) => value,
            Err(error) => {
                self.error = Some(format!("Could not read the current value. {error}"));
                return;
            }
        };
        if current == draft {
            self.draft = None;
            self.windows = Ok(current);
            return;
        }
        if self.windows != Ok(current) {
            self.windows = Ok(current);
            self.error = Some(wording(
                "This setting changed in Windows while you were editing. Review the current value below the control.",
                "This setting changed elsewhere while you were editing. Review the current value below the control.",
            ).into());
            return;
        }
        let result = write(current, draft);
        let readback = read();
        if let Ok(actual) = readback.as_ref() {
            self.windows = Ok(*actual);
            if *actual == draft {
                self.draft = None;
            }
        }
        self.error = match (result, readback) {
            (Err(error), _) => Some(format!("Could not apply this setting. {error}")),
            (Ok(()), Err(error)) => Some(format!("Could not verify the new value. {error}")),
            (Ok(()), Ok(value)) if value != draft => Some(format!(
                "{} reports {} after applying. Your change is still pending.",
                wording("Windows", "The system"),
                self.spec.value_label(value)
            )),
            (Ok(()), Ok(_)) => None,
        };
    }
}

fn slider(ui: &mut Ui, value: &mut u32, min: u32, max: u32, suffix: &str, label: egui::Id) {
    ui.spacing_mut().slider_width = (ui.available_width() - 88.0).clamp(48.0, 144.0);
    ui.add(
        egui::Slider::new(value, min..=max)
            .suffix(suffix)
            .clamping(egui::SliderClamping::Edits),
    )
    .labelled_by(label);
}

fn warning(ui: &mut Ui, message: &str) {
    ui.label(
        RichText::new(message)
            .small()
            .color(ui.visuals().warn_fg_color),
    );
}

#[cfg(test)]
mod tests;
