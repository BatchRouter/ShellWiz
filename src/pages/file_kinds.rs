//! Which app opens each kind of file.
#[path = "../linux/pages/file_kinds.rs"]
mod native;

use super::Shown;
use crate::center::{self, Job};
use eframe::egui::{
    FontId, Rect, ScrollArea, Sense, Ui, WidgetInfo, WidgetType, pos2,
    text::{LayoutJob, TextWrapping},
};
use native::{App, Choices, Kind};
use std::collections::HashMap;
use wiz_ui::{Button, Icon, palette, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "file_kinds",
    title: "Open files with",
    words: "default app file type kind extension association mime jpg pdf mp3 txt double-click",
    rows: &[],
    show,
};

const ROW: f32 = 32.;

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let height = shown.height;
    shown.state::<Page>().show(ui, height);
}

#[derive(Default)]
struct Page {
    kinds: Option<Vec<Kind>>,
    read: Job<Vec<Kind>>,
    search: String,
    /// The name of the usual app, asked only for rows that were seen.
    usual: HashMap<String, String>,
    asking_usual: Job<HashMap<String, String>>,
    chosen: Option<String>,
    choices: Option<Choices>,
    asking_choices: Job<Choices>,
    /// The app whose every kind waits for a yes.
    all: Option<App>,
    change: Job<Result<(), String>>,
    error: Option<String>,
    drawn: u64,
}

/// The places of the kinds that have every typed word.
fn matching(kinds: &[Kind], search: &str) -> Vec<usize> {
    let search = search.to_lowercase();
    let found = |kind: &Kind| {
        search
            .split_whitespace()
            .all(|word| kind.words.contains(word))
    };
    let all = kinds.iter().enumerate();
    all.filter(|(_, kind)| found(kind))
        .map(|(at, _)| at)
        .collect()
}

impl Page {
    fn show(&mut self, ui: &mut Ui, height: f32) {
        self.update(ui);
        if let Some(error) = &self.error {
            center::warning(ui, error);
        }
        let Some(kinds) = self.kinds.take() else {
            return center::waiting(ui, "Reading the kinds of files");
        };
        if let Some(kind) = kinds
            .iter()
            .find(|kind| Some(&kind.mime) == self.chosen.as_ref())
        {
            self.chosen_card(ui, kind);
        }
        self.list(ui, &kinds, height);
        self.kinds = Some(kinds);
    }

    fn update(&mut self, ui: &Ui) {
        let pass = ui.ctx().cumulative_pass_nr();
        if pass > self.drawn + 1 {
            // Another program may have changed the apps since.
            self.usual.clear();
            self.all = None;
            self.error = None;
            if let Some(kind) = self.chosen.clone() {
                self.ask_choices(ui, kind);
            }
        }
        self.drawn = pass;
        if let Some(kinds) = self.read.finished() {
            self.kinds = Some(kinds);
        }
        if self.kinds.is_none() && !self.read.busy() {
            self.read.start(ui, native::kinds);
        }
        if let Some(usual) = self.asking_usual.finished() {
            self.usual.extend(usual);
        }
        if let Some(choices) = self.asking_choices.finished() {
            self.choices = Some(choices);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.usual.clear();
            // An answer from before the change would show the old app.
            self.asking_usual = Job::default();
            if let Some(kind) = self.chosen.clone() {
                self.ask_choices(ui, kind);
            }
        }
    }

    fn ask_choices(&mut self, ui: &Ui, kind: String) {
        self.asking_choices.start(ui, move || native::choices(kind));
    }

    fn choose(&mut self, ui: &Ui, kinds: Vec<String>, id: String) {
        self.error = None;
        self.change.start(ui, move || native::choose(&kinds, &id));
    }

    fn chosen_card(&mut self, ui: &mut Ui, kind: &Kind) {
        settings_card(ui, &kind.name, Some(&kind.extensions), |ui| {
            let choices = self.choices.take().filter(|one| one.mime == kind.mime);
            let Some(choices) = choices else {
                return center::waiting(ui, "Looking for apps");
            };
            if self.change.busy() {
                center::waiting(ui, "Changing");
            } else {
                let asked = self.all.clone();
                center::question(ui, "all kinds", asked.is_some(), |ui| {
                    if let Some(app) = asked {
                        self.ask_all(ui, &app);
                    } else if choices.apps.is_empty() {
                        center::muted(ui, "No installed app says it can open this kind.");
                    } else {
                        ScrollArea::vertical()
                            .id_salt("apps for a kind")
                            .max_height(132.)
                            .show(ui, |ui| {
                                for app in &choices.apps {
                                    self.app_row(ui, &choices, app);
                                }
                            });
                    }
                });
            }
            self.choices = Some(choices);
        });
    }

    fn app_row(&mut self, ui: &mut Ui, choices: &Choices, app: &App) {
        let usual = choices.usual.as_deref() == Some(&app.id);
        let detail = if usual { "Opens this kind now" } else { "" };
        center::row(ui, &app.name, detail, |ui| {
            let count = app.opens.len();
            if count > 1 {
                let label = format!("All its {count} kinds");
                if ui.add(Button::quiet(Icon::Check, &label)).clicked() {
                    self.all = Some(app.clone());
                }
            }
            let button = Button::secondary(Icon::Check, "Use");
            if !usual && ui.add(button).clicked() {
                self.choose(ui, vec![choices.mime.clone()], app.id.clone());
            }
        });
    }

    fn ask_all(&mut self, ui: &mut Ui, app: &App) {
        let count = app.opens.len();
        center::warning(
            ui,
            &format!("Open all {count} kinds that {} can open with it?", app.name),
        );
        ui.horizontal(|ui| {
            if ui
                .add(Button::primary(Icon::Check, "Use for all"))
                .clicked()
            {
                self.all = None;
                self.choose(ui, app.opens.clone(), app.id.clone());
            }
            if ui.add(Button::quiet(Icon::Close, "Cancel")).clicked() {
                self.all = None;
            }
        });
    }

    fn list(&mut self, ui: &mut Ui, kinds: &[Kind], height: f32) {
        settings_card(ui, "Kinds of files", None, |ui| {
            let field = wiz_ui::text_edit(ui, &mut self.search)
                .hint_text("Search by name or extension, such as pdf");
            ui.add(field.desired_width(ui.available_width()));
            let found = matching(kinds, &self.search);
            if found.is_empty() {
                center::muted(ui, "No kind of file matches.");
                return;
            }
            let mut unknown = Vec::new();
            // Only the rows that can be seen are drawn.
            ScrollArea::vertical()
                .id_salt("kinds of files")
                .max_height((height - 150.).max(160.))
                .auto_shrink([false, true])
                .show_rows(ui, ROW, found.len(), |ui, rows| {
                    for at in rows {
                        let kind = &kinds[found[at]];
                        let app = self.usual.get(&kind.mime);
                        if app.is_none() {
                            unknown.push(kind.mime.clone());
                        }
                        if line(ui, kind, app, self.chosen.as_ref() == Some(&kind.mime)) {
                            self.chosen = Some(kind.mime.clone());
                            self.all = None;
                            self.ask_choices(ui, kind.mime.clone());
                        }
                    }
                });
            if !unknown.is_empty() && !self.asking_usual.busy() && !self.change.busy() {
                self.asking_usual.start(ui, move || native::usual(unknown));
            }
        });
    }
}

/// One kind: its name, extensions and app. True when it was clicked.
fn line(ui: &mut Ui, kind: &Kind, app: Option<&String>, chosen: bool) -> bool {
    let (area, response) = ui.allocate_exact_size(
        eframe::egui::vec2(ui.available_width(), ROW),
        Sense::click(),
    );
    let app = match app.map(String::as_str) {
        None => "",
        Some("") => "Not chosen",
        Some(name) => name,
    };
    let spoken = format!("{} {} {app}", kind.name, kind.extensions);
    response
        .widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, chosen, &spoken));
    let colors = palette(ui.ctx());
    if chosen || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(area, 6, colors.surface);
    }
    // Long names are cut where the next column starts.
    let column = |from: f32, to: f32, text: &str, color| {
        let part = Rect::from_min_max(
            pos2(area.left() + area.width() * from, area.top()),
            pos2(area.left() + area.width() * to - 8., area.bottom()),
        );
        let font = FontId::proportional(13.);
        let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.wrap = TextWrapping::truncate_at_width(part.width() - 8.);
        let words = ui.painter().layout_job(job);
        let at = part.left_center() + eframe::egui::vec2(8., -words.size().y / 2.);
        ui.painter().galley(at, words, color);
    };
    column(0., 0.48, &kind.name, colors.text);
    column(0.48, 0.72, &kind.extensions, colors.muted);
    column(0.72, 1., app, colors.muted);
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_typed_word_has_to_match() {
        let kind = |words: &str| Kind {
            mime: String::new(),
            name: String::new(),
            extensions: String::new(),
            words: words.into(),
        };
        let kinds = [kind("jpeg image .jpg"), kind("png image .png")];
        assert_eq!(matching(&kinds, ""), [0, 1]);
        assert_eq!(matching(&kinds, "Image png"), [1]);
        assert_eq!(matching(&kinds, "music"), [0usize; 0]);
    }
}
