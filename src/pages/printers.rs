//! Printers and their queues.
#[cfg_attr(target_os = "linux", path = "../linux/pages/printers.rs")]
#[cfg_attr(windows, path = "../windows/pages/printers.rs")]
mod native;
#[cfg(windows)]
pub(crate) use native::change_elevated;

use crate::center::{self, Job};
use eframe::egui::{self, Ui};
use native::{Choice, Found, Printer, State, Status, Waiting};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, motion, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "printers",
    title: "Printers",
    words: "print scanner queue paper default",
    rows: &[],
    show: |ui, shown| shown.state::<Printers>().show(ui),
};

const READ_INTERVAL: Duration = Duration::from_secs(5);

/// A printer being added under the name being typed.
struct Adding {
    printer: Found,
    name: String,
}

#[derive(Default)]
pub struct Printers {
    state: Option<Result<State, String>>,
    read: Job<Result<State, String>>,
    last_read: Option<Instant>,
    change: Job<Result<(), String>>,
    error: Option<String>,
    /// Said after a change that shows nothing else.
    note: Option<&'static str>,
    pending_note: Option<&'static str>,
    search: Job<Result<Vec<Found>, String>>,
    found: Option<Result<Vec<Found>, String>>,
    adding: Option<Adding>,
    /// The printer whose removal waits for a second click.
    removing: Option<String>,
    /// The printer whose options are open.
    open: Option<String>,
    options: Job<Result<Vec<Choice>, String>>,
    choices: Option<Result<Vec<Choice>, String>>,
}

/// What a click asks for. Acted on after drawing.
enum Act {
    Default(String),
    Pause(String),
    Resume(String),
    TestPage(String, &'static str),
    Remove(String),
    Cancel(String),
    /// With whether the document is paused now.
    Hold(String, bool),
    AddElsewhere,
    Search,
    Add(String, Found),
    Options(String),
    Set(String, &'static str, String),
}

impl Printers {
    pub fn show(&mut self, ui: &mut Ui) {
        self.collect(ui);
        let state = match &self.state {
            Some(Ok(state)) => state.clone(),
            Some(Err(error)) => return center::muted(ui, error),
            None => return center::waiting(ui, "Looking for printers"),
        };
        if self.change.busy() {
            center::waiting(ui, "Talking to the printing service");
        } else if let Some(error) = &self.error {
            center::warning(ui, error);
        } else if let Some(note) = self.note {
            center::muted(ui, note);
        }
        let mut act = None;
        ui.add_enabled_ui(!self.change.busy(), |ui| {
            self.printers(ui, &state, &mut act);
            self.add_card(ui, &state, &mut act);
        });
        if let Some(act) = act {
            self.act(ui, act);
        }
    }

    fn collect(&mut self, ui: &mut Ui) {
        if let Some(state) = self.read.finished() {
            self.state = Some(state);
        }
        if let Some(result) = self.change.finished() {
            self.note = self.pending_note.take().filter(|_| result.is_ok());
            self.error = result.err();
            // A read that is still running may show the old state.
            self.read = Job::default();
            self.last_read = None;
            self.read_options(ui);
        }
        if let Some(choices) = self.options.finished() {
            self.choices = Some(choices);
        }
        if let Some(found) = self.search.finished() {
            self.found = Some(found);
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::read);
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn read_options(&mut self, ui: &Ui) {
        if let Some(name) = self.open.clone() {
            self.options.start(ui, move || native::options(&name));
        }
    }

    fn printers(&mut self, ui: &mut Ui, state: &State, act: &mut Option<Act>) {
        settings_card(ui, "Printers", None, |ui| {
            if state.printers.is_empty() {
                center::muted(
                    ui,
                    "No printers yet. Printers on your network often appear here by themselves.",
                );
            }
            for (index, printer) in state.printers.iter().enumerate() {
                if index > 0 {
                    ui.separator();
                }
                ui.push_id(&printer.name, |ui| {
                    self.printer(ui, printer, act);
                    for job in state.jobs.iter().filter(|j| j.printer == printer.name) {
                        waiting_job(ui, job, act);
                    }
                });
            }
        });
    }

    fn printer(&mut self, ui: &mut Ui, printer: &Printer, act: &mut Option<Act>) {
        let name = &printer.name;
        let title = name.replace('_', " ");
        center::row(ui, &title, &detail(printer), |ui| {
            if !printer.default
                && ui
                    .add(Button::secondary(Icon::Check, "Make default"))
                    .clicked()
            {
                *act = Some(Act::Default(name.clone()));
            }
        });
        let asked = self.removing.as_ref() == Some(name);
        center::question(ui, ("remove", name), asked, |ui| {
            if asked {
                self.confirm_remove(ui, printer, act);
            } else {
                self.actions(ui, printer, act);
            }
        });
        if asked {
            return;
        }
        let open = self.open.as_ref() == Some(name);
        let choices = self.choices.as_ref().filter(|_| open);
        if open && choices.is_none() {
            center::waiting(ui, "Reading the options");
        }
        motion::height(
            ui,
            ("options", name),
            choices.is_some(),
            |ui| match choices {
                Some(Ok(choices)) => option_rows(ui, name, choices, act),
                Some(Err(error)) => center::warning(ui, error),
                None => {}
            },
        );
    }

    fn actions(&mut self, ui: &mut Ui, printer: &Printer, act: &mut Option<Act>) {
        let name = &printer.name;
        ui.horizontal(|ui| {
            if matches!(printer.status, Status::Paused(_)) || printer.rejecting {
                if ui.add(Button::secondary(Icon::Play, "Resume")).clicked() {
                    *act = Some(Act::Resume(name.clone()));
                }
            } else if ui.add(Button::secondary(Icon::Stop, "Pause")).clicked() {
                *act = Some(Act::Pause(name.clone()));
            }
            if let Some(page) = native::test_page()
                && ui
                    .add(Button::secondary(Icon::Printer, "Print test page"))
                    .clicked()
            {
                *act = Some(Act::TestPage(name.clone(), page));
            }
            if ui.add(Button::quiet(Icon::Trash, "Remove")).clicked() {
                self.removing = Some(name.clone());
            }
            let open = self.open.as_ref() == Some(name);
            if native::HAS_OPTIONS && center::more_button(ui, open).clicked() {
                *act = Some(Act::Options(name.clone()));
            }
        });
    }

    fn confirm_remove(&mut self, ui: &mut Ui, printer: &Printer, act: &mut Option<Act>) {
        let mut warning = format!(
            "Remove {}? Its settings and waiting documents are lost.",
            printer.name.replace('_', " ")
        );
        if printer.automatic {
            warning.push_str(" The system found it by itself and may add it again.");
        }
        center::warning(ui, &warning);
        ui.horizontal(|ui| {
            if ui.add(Button::primary(Icon::Trash, "Remove")).clicked() {
                *act = Some(Act::Remove(printer.name.clone()));
                self.removing = None;
            }
            if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                self.removing = None;
            }
        });
    }

    fn add_card(&mut self, ui: &mut Ui, state: &State, act: &mut Option<Act>) {
        settings_card(ui, "Add a printer", None, |ui| {
            if !native::SEARCHES {
                let button = Button::secondary(Icon::Add, "Add a printer in Windows");
                if ui.add(button).clicked() {
                    *act = Some(Act::AddElsewhere);
                }
                return;
            }
            if self.search.busy() {
                center::waiting(ui, "Searching. This can take a moment.");
                return;
            }
            if ui
                .add(Button::secondary(Icon::Search, "Search for printers"))
                .clicked()
            {
                *act = Some(Act::Search);
            }
            let found = match &self.found {
                Some(Ok(found)) => found,
                Some(Err(error)) => return center::warning(ui, error),
                None => return,
            };
            let mut none = true;
            for printer in found {
                if state.printers.iter().any(|p| p.uri == printer.uri) {
                    continue;
                }
                none = false;
                ui.push_id(&printer.uri, |ui| {
                    let way = connection(&printer.uri);
                    center::row(ui, &printer.title, way, |ui| {
                        if ui.add(Button::secondary(Icon::Add, "Add")).clicked() {
                            self.adding = Some(Adding {
                                printer: printer.clone(),
                                name: native::suggest_name(&printer.title),
                            });
                        }
                    });
                    let adding = self
                        .adding
                        .as_mut()
                        .filter(|adding| adding.printer.uri == printer.uri);
                    let asked = adding.is_some();
                    let keep = center::question(ui, "name", asked, |ui| {
                        adding.is_none_or(|adding| name_form(ui, adding, &state.printers, act))
                    });
                    if !keep {
                        self.adding = None;
                    }
                });
            }
            if none {
                center::muted(
                    ui,
                    "No new printers were found. Check that the printer is on and connected.",
                );
            }
        });
    }

    fn act(&mut self, ui: &Ui, act: Act) {
        self.error = None;
        self.note = None;
        self.pending_note = match &act {
            Act::TestPage(..) => Some("The test page was sent to the printer."),
            Act::Default(_) => native::default_note(),
            _ => None,
        };
        match act {
            Act::Default(name) => self.change.start(ui, move || native::set_default(&name)),
            Act::Pause(name) => self.change.start(ui, move || native::pause(&name)),
            Act::Resume(name) => self.change.start(ui, move || native::resume(&name)),
            Act::TestPage(name, page) => self
                .change
                .start(ui, move || native::print_test_page(&name, page)),
            Act::Remove(name) => self.change.start(ui, move || native::remove(&name)),
            Act::Cancel(job) => self.change.start(ui, move || native::cancel(&job)),
            Act::Hold(job, paused) => self.change.start(ui, move || native::hold(&job, !paused)),
            Act::AddElsewhere => self.change.start(ui, native::open_add_page),
            Act::Search => {
                self.found = None;
                self.adding = None;
                self.search.start(ui, native::search);
            }
            Act::Options(name) => {
                self.open = (self.open.as_ref() != Some(&name)).then_some(name);
                self.options = Job::default();
                self.choices = None;
                self.read_options(ui);
            }
            Act::Set(name, key, value) => self
                .change
                .start(ui, move || native::set_option(&name, key, &value)),
            Act::Add(name, printer) => {
                self.adding = None;
                // The list would still offer the one being added.
                self.found = None;
                self.change.start(ui, move || native::add(&name, &printer));
            }
        }
    }
}

fn option_rows(ui: &mut Ui, printer: &str, choices: &[Choice], act: &mut Option<Act>) {
    if choices.is_empty() {
        center::muted(ui, "This printer has no options to change here.");
    }
    for choice in choices {
        ui.horizontal(|ui| {
            let label = ui.label(choice.title).id;
            egui::ComboBox::from_id_salt(choice.key)
                .selected_text(value_text(choice.key, &choice.current))
                .show_ui(ui, |ui| {
                    for value in &choice.values {
                        let current = *value == choice.current;
                        let text = value_text(choice.key, value);
                        if ui.selectable_label(current, text).clicked() && !current {
                            *act = Some(Act::Set(printer.to_owned(), choice.key, value.clone()));
                        }
                    }
                })
                .response
                .labelled_by(label);
        });
    }
}

/// Plain words for the values drivers use.
fn value_text<'a>(key: &str, value: &'a str) -> &'a str {
    match (key, value) {
        ("Duplex", "None") => "One side",
        ("Duplex", "DuplexNoTumble") => "Both sides, flip on the long edge",
        ("Duplex", "DuplexTumble") => "Both sides, flip on the short edge",
        ("ColorModel", "Gray" | "DeviceGray") => "Black and white",
        ("ColorModel", "RGB" | "CMYK" | "Color" | "DeviceRGB") => "Color",
        _ => value,
    }
}

fn waiting_job(ui: &mut Ui, job: &Waiting, act: &mut Option<Act>) {
    let title = format!("Waiting document {}", job.number);
    let detail = format!("{} · {}", job.size, job.since);
    ui.push_id(&job.id, |ui| {
        center::row(ui, &title, &detail, |ui| {
            if ui
                .add(Button::secondary(Icon::Close, "Cancel printing"))
                .clicked()
            {
                *act = Some(Act::Cancel(job.id.clone()));
            }
            if let Some(paused) = job.paused {
                let button = if paused {
                    Button::secondary(Icon::Play, "Resume")
                } else {
                    Button::secondary(Icon::Stop, "Pause")
                };
                if ui.add(button).clicked() {
                    *act = Some(Act::Hold(job.id.clone(), paused));
                }
            }
        });
    });
}

/// Asks for the name. False when the person gave up.
fn name_form(ui: &mut Ui, adding: &mut Adding, taken: &[Printer], act: &mut Option<Act>) -> bool {
    let label = ui.label("Name");
    wiz_ui::text_edit(ui, &mut adding.name)
        .desired_width(ui.available_width().min(320.))
        .show(ui)
        .response
        .response
        .labelled_by(label.id);
    let problem = native::name_problem(&adding.name, taken);
    if let Some(problem) = problem {
        center::warning(ui, problem);
    }
    let mut open = true;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                problem.is_none(),
                Button::primary(Icon::Check, "Add printer"),
            )
            .clicked()
        {
            *act = Some(Act::Add(adding.name.clone(), adding.printer.clone()));
        }
        if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
            open = false;
        }
    });
    open
}

fn connection(uri: &str) -> &'static str {
    if uri.starts_with("usb:") || uri.starts_with("hp:/usb") {
        "Connected by cable"
    } else {
        "On the network"
    }
}

/// The line under a printer's name.
fn detail(printer: &Printer) -> String {
    let mut detail = match &printer.status {
        Status::Ready => "Ready".to_owned(),
        Status::Printing => "Printing".to_owned(),
        Status::Paused(reason) if reason.is_empty() => "Paused".to_owned(),
        Status::Paused(reason) => format!("Paused: {reason}"),
        Status::Trouble(what) => what.clone(),
    };
    if printer.rejecting {
        detail.push_str(" · Not taking new documents");
    }
    if printer.default {
        detail.push_str(" · Default printer");
    }
    if printer.needs_permission {
        detail.push_str(" · Changing it asks for permission");
    }
    detail
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_printer_line_says_its_state() {
        let mut printer = Printer {
            name: "x".into(),
            status: Status::Paused("Out of paper".into()),
            rejecting: true,
            default: true,
            automatic: false,
            needs_permission: false,
            uri: String::new(),
        };
        assert_eq!(
            detail(&printer),
            "Paused: Out of paper · Not taking new documents · Default printer"
        );
        printer = Printer {
            status: Status::Ready,
            rejecting: false,
            default: false,
            ..printer
        };
        assert_eq!(detail(&printer), "Ready");
        assert_eq!(connection("usb://a/b"), "Connected by cable");
        assert_eq!(connection("ipp://a"), "On the network");
        assert_eq!(value_text("Duplex", "None"), "One side");
        assert_eq!(value_text("PageSize", "A4"), "A4");
    }
}
