//! The window with the words that were read in a picture.

use super::{
    picture::Picture,
    reader::{self, Reading, Trouble},
    window::{self, HEADER, close, pressed},
};
use eframe::egui::{self, Modifiers, OutputCommand, RichText, ScrollArea, vec2};
use std::thread::JoinHandle;
use wiz_ui::{Button, Dropdown, Icon};

const TITLE: &str = "Text in the picture";
const COPIED: &str = "Copied. Read it through, because letters can be mixed up.";

enum State {
    Reading(JoinHandle<Result<Reading, Trouble>>),
    Read,
    Missing,
    Installing(JoinHandle<Result<(), String>>),
    /// A sentence about why there is nothing.
    Nothing(String),
}

struct Words {
    picture: Picture,
    state: State,
    text: String,
    /// The one it was read in, and all there are.
    language: String,
    languages: Vec<String>,
    said: String,
    /// What this shows now has not had the keyboard yet.
    fresh: bool,
}

pub fn run(picture: Picture) -> Result<(), String> {
    let viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([560., 380. + HEADER])
        .with_min_inner_size([420., 240. + HEADER]);
    window::open(TITLE, viewport, false, move |cc| {
        Box::new(Words {
            state: read(&cc.egui_ctx, &picture, None),
            picture,
            text: String::new(),
            language: String::new(),
            languages: Vec::new(),
            said: String::new(),
            fresh: false,
        })
    })
}

fn read(ctx: &egui::Context, picture: &Picture, language: Option<String>) -> State {
    let (ctx, picture) = (ctx.clone(), picture.clone());
    let sharp = crate::native::dpi() >= 1.5;
    State::Reading(std::thread::spawn(move || {
        let read = reader::read(&picture, sharp, language);
        ctx.request_repaint();
        read
    }))
}

impl Words {
    fn copy(&mut self, text: &str) {
        self.said = match super::copy_text(text) {
            Ok(()) => COPIED.into(),
            Err(error) => error,
        };
    }

    /// Takes over what a thread has finished.
    fn look(&mut self, ctx: &egui::Context) {
        let done = match &self.state {
            State::Reading(work) => work.is_finished(),
            State::Installing(work) => work.is_finished(),
            _ => false,
        };
        if !done {
            return;
        }
        let failed = || State::Nothing("The picture could not be read.".into());
        self.state = match std::mem::replace(&mut self.state, State::Read) {
            State::Reading(work) => match work.join() {
                Ok(Ok(read)) => {
                    self.language = read.language;
                    self.languages = read.languages;
                    if read.text.is_empty() {
                        State::Nothing("No words were found in this picture.".into())
                    } else {
                        self.copy(&read.text);
                        self.text = read.text;
                        State::Read
                    }
                }
                Ok(Err(Trouble::Missing)) => State::Missing,
                Ok(Err(Trouble::Failed)) | Err(_) => failed(),
            },
            State::Installing(work) => match work.join() {
                Ok(Ok(())) => {
                    self.said.clear();
                    read(ctx, &self.picture, None)
                }
                Ok(Err(error)) => {
                    self.said = error;
                    // Without one of the languages, there is still the text.
                    if self.languages.is_empty() {
                        State::Missing
                    } else {
                        State::Read
                    }
                }
                Err(_) => failed(),
            },
            state => state,
        };
        self.fresh = true;
    }

    fn install(&mut self, ctx: &egui::Context) {
        self.said.clear();
        let ctx = ctx.clone();
        self.state = State::Installing(std::thread::spawn(move || {
            let done = crate::packages::install_named(&reader::packages(), reader::right);
            ctx.request_repaint();
            done.map_err(|failure| match failure {
                crate::packages::Failure::Busy => {
                    "Something else is installing software. Try again in a moment.".into()
                }
                crate::packages::Failure::Other(text) => text,
            })
        }));
    }

    fn sentence(&self, ui: &mut egui::Ui) {
        if !self.said.is_empty() {
            let muted = wiz_ui::palette(ui.ctx()).muted;
            ui.label(RichText::new(&self.said).color(muted));
        }
    }
}

impl eframe::App for Words {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.look(&ctx);
        ui.painter()
            .rect_filled(ui.max_rect(), 0., wiz_ui::palette(&ctx).bg);
        if pressed(&ctx, Modifiers::NONE, egui::Key::Escape) {
            close(&ctx);
        }
        egui::Frame::NONE.inner_margin(16).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 10.;
            match &self.state {
                State::Reading(_) | State::Installing(_) => {
                    let reading = matches!(self.state, State::Reading(_));
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(if reading {
                            "Reading…"
                        } else {
                            "Installing…"
                        });
                    });
                }
                State::Missing => {
                    ui.label("Reading words needs Tesseract, which is not installed.");
                    ui.label("It is free, works without internet and is about 10 MB.");
                    self.sentence(ui);
                    let install = ui.add(Button::primary(Icon::Plus, "Install"));
                    self.first(&install);
                    if install.clicked() {
                        self.install(&ctx);
                    }
                }
                State::Nothing(why) => {
                    ui.label(why);
                    ui.horizontal(|ui| {
                        let done = ui.add(Button::primary(Icon::Check, "Close"));
                        self.first(&done);
                        if done.clicked() {
                            close(&ctx);
                        }
                        self.language(ui);
                    });
                }
                State::Read => self.found(ui),
            }
        });
        self.keep_copied(&ctx);
    }
}

impl Words {
    /// Gives it the keyboard once, before the buttons of the header.
    fn first(&mut self, response: &egui::Response) {
        if std::mem::take(&mut self.fresh) {
            response.request_focus();
        }
    }

    fn found(&mut self, ui: &mut egui::Ui) {
        let room = vec2(ui.available_width(), ui.available_height() - 76.);
        ScrollArea::vertical()
            .max_height(room.y)
            .auto_shrink(false)
            .show(ui, |ui| {
                let field = egui::TextEdit::multiline(&mut self.text)
                    .desired_width(f32::INFINITY)
                    .min_size(vec2(0., room.y));
                let field = ui.add(field);
                crate::access::name(&field, TITLE);
                self.first(&field);
            });
        self.sentence(ui);
        ui.horizontal(|ui| {
            if ui.add(Button::primary(Icon::Copy, "Copy")).clicked() {
                let text = self.text.clone();
                self.copy(&text);
            }
            let lines = Button::quiet(Icon::Text, "Join lines");
            if ui.add(lines).clicked() {
                self.text = reader::joined(&self.text);
                let text = self.text.clone();
                self.copy(&text);
            }
            self.language(ui);
        });
    }

    fn language(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.languages.len() > 1 {
            let names = self.languages.iter();
            let options: Vec<_> = names
                .map(|language| (language.clone(), reader::name(language)))
                .collect();
            let mut chosen = self.language.clone();
            ui.add(Dropdown::new("Language", &mut chosen, &options).width(190.));
            if chosen != self.language {
                self.state = read(&ctx, &self.picture, Some(chosen));
            }
        }
        if !self.languages.is_empty()
            && let Some(own) = reader::absent(&self.languages)
        {
            let get = format!("Get {}", reader::name(own));
            if ui.add(Button::quiet(Icon::Plus, &get)).clicked() {
                self.install(&ctx);
            }
        }
    }

    /// Ctrl+C in the field must also hold after this window is closed.
    fn keep_copied(&mut self, ctx: &egui::Context) {
        let copied = ctx.output_mut(|output| {
            let at = output
                .commands
                .iter()
                .position(|command| matches!(command, OutputCommand::CopyText(_)))?;
            match output.commands.remove(at) {
                OutputCommand::CopyText(text) => Some(text),
                _ => None,
            }
        });
        if let Some(text) = copied {
            self.copy(&text);
        }
    }
}
