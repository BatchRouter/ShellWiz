use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use eframe::egui::{self, Align, Frame, Layout, Margin, RichText, Stroke};
use wiz_ui::{CONTROL_HEIGHT, Product, fonts};

use crate::{catalog, download, listed, local, remove};

fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}
const PREVIEW: &str = "evidence/setup.png";

pub fn run(source: PathBuf, capture: bool) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([814.0, 888.0])
            .with_min_inner_size([686.0, 560.0])
            .with_icon(shellwiz::desktop_icon())
            .with_active(!capture),
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    let (capture_tx, capture_rx) = if capture {
        let (sender, receiver) = mpsc::channel();
        (Some(sender), Some(receiver))
    } else {
        (None, None)
    };
    wiz_ui::start::open(
        "ShellWiz Setup",
        options,
        Box::new(move |cc| {
            shellwiz::configure_ui(&cc.egui_ctx, capture);
            Ok(Box::new(Setup::new(&cc.egui_ctx, source, capture_tx)))
        }),
    )?;
    if let Some(result) = capture_rx {
        result
            .try_recv()
            .map_err(|_| "Setup closed before creating its preview.")??;
    }
    Ok(())
}

enum ToolState {
    Pending,
    Progress(&'static str),
    Ready {
        installed: download::Installed,
        tag: String,
    },
    Failed(String),
}

struct Choice {
    tool: &'static catalog::Tool,
    selected: bool,
    state: ToolState,
}

enum Message {
    Core(Result<PathBuf, String>),
    ToolProgress(usize, &'static str),
    ToolResult(usize, Result<(download::Installed, String), String>),
    Done,
}

type Capture = (mpsc::Sender<Result<(), String>>, u8);

struct Setup {
    source: PathBuf,
    target: String,
    mark: egui::TextureHandle,
    choices: Vec<Choice>,
    worker: Option<Receiver<Message>>,
    installed: Option<PathBuf>,
    /// Whether the taskbar starts when someone signs in.
    starts: bool,
    removable: bool,
    /// Whether the window was made to fit the screen.
    fits: bool,
    error: Option<String>,
    capture: Option<Capture>,
}

impl Setup {
    fn new(
        ctx: &egui::Context,
        source: PathBuf,
        capture: Option<mpsc::Sender<Result<(), String>>>,
    ) -> Self {
        let icon = shellwiz::desktop_icon();
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        Self {
            source,
            target: local::target()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|_| "%LOCALAPPDATA%\\Programs\\ShellWiz".into()),
            mark: ctx.load_texture("setup-shellwiz", image, egui::TextureOptions::LINEAR),
            choices: catalog::TOOLS
                .iter()
                .map(|tool| Choice {
                    tool,
                    selected: false,
                    state: ToolState::Pending,
                })
                .collect(),
            worker: None,
            installed: None,
            starts: capture.is_none() && listed::starts(),
            removable: capture.is_none() && local::installed(),
            fits: capture.is_some(),
            error: None,
            capture: capture.map(|sender| (sender, 0)),
        }
    }

    fn start(&mut self, ctx: &egui::Context) {
        let mut selected = Vec::new();
        for (index, choice) in self.choices.iter_mut().enumerate() {
            if matches!(choice.state, ToolState::Ready { .. }) {
                continue;
            }
            choice.state = ToolState::Pending;
            if choice.selected && choice.tool.repo.is_some() {
                selected.push((index, choice.tool));
            }
        }
        self.error = None;
        self.installed = None;
        let (send, receive) = mpsc::channel();
        let (source, starts) = (self.source.clone(), self.starts);
        let ctx = ctx.clone();
        let start = std::thread::Builder::new()
            .name("ShellWiz setup installation".into())
            .spawn(move || {
                let post = |message| {
                    let _ = send.send(message);
                    ctx.request_repaint();
                };
                let core = local::install(&source).and_then(|root| {
                    listed::add(&root)?;
                    listed::set_starts(&root, starts)?;
                    Ok(root)
                });
                let installed = core.is_ok();
                post(Message::Core(core));
                if installed {
                    for (index, tool) in selected {
                        post(Message::ToolProgress(index, "Finding latest release…"));
                        let result = catalog::discover(tool).and_then(|release| {
                            post(Message::ToolProgress(index, "Downloading and verifying…"));
                            download::install(tool, &release)
                                .map(|installed| (installed, release.tag))
                        });
                        post(Message::ToolResult(index, result));
                    }
                }
                post(Message::Done);
            });
        match start {
            Ok(_) => self.worker = Some(receive),
            Err(error) => self.error = Some(format!("Starting setup: {error}")),
        }
    }

    fn poll(&mut self) {
        while let Some(worker) = &self.worker {
            match worker.try_recv() {
                Ok(Message::Core(Ok(path))) => self.installed = Some(path),
                Ok(Message::Core(Err(error))) => self.error = Some(error),
                Ok(Message::ToolProgress(index, phase)) => {
                    self.choices[index].state = ToolState::Progress(phase)
                }
                Ok(Message::ToolResult(index, result)) => {
                    self.choices[index].state = match result {
                        Ok((installed, tag)) => ToolState::Ready { installed, tag },
                        Err(error) => ToolState::Failed(error),
                    }
                }
                Ok(Message::Done) => self.worker = None,
                Err(TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.error = Some("The installer stopped before completing.".into());
                }
                Err(TryRecvError::Empty) => break,
            }
        }
    }

    fn header(&self, ui: &mut egui::Ui) {
        card()
            .inner_margin(Margin::symmetric(20, 12))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    ui.add(egui::Image::new((self.mark.id(), egui::vec2(48.0, 48.0))));
                    ui.vertical(|ui| {
                        ui.label(
                            fonts::weight(ui.ctx(), "ShellWiz Setup", fonts::BRAND)
                                .size(30.0)
                                .color(colors().text),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Install the Wiz desktop and choose the tools you use.")
                                .color(colors().muted),
                        );
                    });
                });
            });
    }

    fn core(&mut self, ui: &mut egui::Ui, busy: bool) {
        ui.label(fonts::heading(ui.ctx(), "Included apps").size(19.0));
        ui.add_space(8.0);
        card().inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.columns(3, |columns| {
                for (column, (label, detail)) in columns.iter_mut().zip([
                    ("ShellWiz", "Desktop & Start"),
                    ("FileWiz", "File browser"),
                    ("KeyWiz", "Keyboard shortcuts"),
                ]) {
                    column.label(
                        fonts::weight(column.ctx(), label, fonts::LABEL).color(colors().accent),
                    );
                    column.add_space(4.0);
                    column.label(RichText::new(detail).color(colors().muted));
                }
            });
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
            ui.label(
                RichText::new("Installs for your account. Windows sign-in stays unchanged.")
                    .color(colors().text),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(&self.target)
                    .monospace()
                    .small()
                    .color(colors().muted),
            );
            ui.add_space(8.0);
            ui.add_enabled_ui(!busy && self.installed.is_none(), |ui| {
                wiz_ui::checkbox(ui, &mut self.starts, "Start when I sign in");
            });
        });
    }

    fn tools(&mut self, ui: &mut egui::Ui, busy: bool) {
        ui.label(fonts::heading(ui.ctx(), "Optional tools").size(19.0));
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Selected tools download their latest Windows release from BatchRouter on GitHub.",
            )
            .color(colors().muted),
        );
        ui.add_space(8.0);
        for (index, row) in self.choices.chunks_mut(2).enumerate() {
            if index != 0 {
                ui.add_space(8.0);
            }
            ui.columns(2, |columns| {
                for (column, choice) in columns.iter_mut().zip(row) {
                    tool_card(column, choice, busy);
                }
            });
        }

        for choice in &self.choices {
            if let ToolState::Failed(error) = &choice.state {
                ui.add_space(8.0);
                ui.label(
                    fonts::weight(ui.ctx(), choice.tool.name, fonts::LABEL).color(colors().warning),
                );
                ui.add(egui::Label::new(error).wrap());
            }
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui, busy: bool) {
        let has_tool_errors = self
            .choices
            .iter()
            .any(|choice| matches!(choice.state, ToolState::Failed(_)));
        let complete = self.installed.is_some() && self.error.is_none() && !has_tool_errors;
        ui.horizontal(|ui| {
            if busy {
                ui.spinner();
                ui.label(if self.installed.is_some() {
                    "Installing selected tools…"
                } else {
                    "Installing bundled apps…"
                });
            } else if self.error.is_some() || has_tool_errors {
                ui.label(
                    fonts::weight(ui.ctx(), "Setup needs attention", fonts::LABEL)
                        .color(colors().warning),
                );
            } else if complete {
                ui.label(
                    fonts::weight(ui.ctx(), "Installation complete", fonts::LABEL)
                        .color(colors().accent),
                );
            } else {
                ui.label(
                    RichText::new("No administrator access required")
                        .small()
                        .color(colors().muted),
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let action = if complete {
                    "Done"
                } else if self.error.is_some() || has_tool_errors {
                    "Retry installation"
                } else {
                    "Install ShellWiz"
                };
                let button = egui::Button::new(
                    fonts::weight(ui.ctx(), action, fonts::BRAND).color(colors().ink),
                )
                .fill(colors().accent)
                .min_size(egui::vec2(128.0, CONTROL_HEIGHT));
                if ui.add_enabled(!busy, button).clicked() && self.capture.is_none() {
                    if complete {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        self.start(ui.ctx());
                    }
                }
                if !busy {
                    if let Some(path) = &self.installed {
                        if ui.button("Open install folder").clicked()
                            && let Err(error) = open_folder(path)
                        {
                            self.error = Some(format!("Opening the install folder: {error}"));
                        }
                    } else if ui.button("Cancel").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if self.removable && self.installed.is_none() && ui.button("Remove").clicked() {
                        self.remove(ui.ctx());
                    }
                }
            });
        });
    }

    /// On a small screen the buttons at the bottom would be outside it.
    fn fit(&mut self, ctx: &egui::Context) {
        /// The title of the window and the taskbar.
        const AROUND: f32 = 104.0;
        if self.fits {
            return;
        }
        let (screen, inner) = ctx.input(|input| {
            let view = input.viewport();
            (view.monitor_size, view.inner_rect)
        });
        let (Some(screen), Some(inner)) = (screen, inner) else {
            return;
        };
        self.fits = true;
        let room = screen.y - AROUND;
        if inner.height() > room {
            let size = egui::vec2(inner.width(), room.max(400.0));
            ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(
                size.min(egui::vec2(686.0, 560.0)),
            ));
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            let left = ((screen.x - size.x) / 2.0).max(0.0);
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(left, 8.0)));
        }
    }

    /// The question and the work have a process of their own.
    fn remove(&mut self, ctx: &egui::Context) {
        let started = std::env::current_exe()
            .and_then(|setup| Command::new(setup).arg(remove::OPTION).spawn());
        match started {
            Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(error) => self.error = Some(format!("Could not start removing. {error}")),
        }
    }

    fn capture(&mut self, ctx: &egui::Context) {
        let Some((sender, frame)) = &mut self.capture else {
            return;
        };
        *frame = frame.saturating_add(1);
        if *frame < 3 {
            ctx.request_repaint();
        } else if *frame == 3 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        } else {
            let frame = ctx.input(|input| {
                input.events.iter().find_map(|event| {
                    if let egui::Event::Screenshot { image, .. } = event {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(image) = frame {
                let _ = sender.send(
                    shellwiz::save_screenshot(PREVIEW, &image).map_err(|error| error.to_string()),
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

impl eframe::App for Setup {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.fit(ui.ctx());
        self.poll();
        let busy = self.worker.is_some();
        if busy && ui.ctx().input(|input| input.viewport().close_requested()) {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        egui::Panel::bottom("setup-footer")
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(colors().panel)
                    .inner_margin(Margin::symmetric(20, 12)),
            )
            .show_inside(ui, |ui| self.footer(ui, busy));
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(colors().bg)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 0.0);
                        self.header(ui);
                        ui.add_space(16.0);
                        if let Some(error) = &self.error {
                            ui.label(RichText::new(error).color(colors().warning));
                            ui.add_space(8.0);
                        }
                        self.core(ui, busy);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                "ShellWiz asks Windows to pause next-window suggestions while keeping snap layouts available.",
                            )
                            .small()
                            .color(colors().muted),
                        );
                        ui.add_space(16.0);
                        self.tools(ui, busy);
                    });
            });
        self.capture(ui.ctx());
    }
}

fn tool_card(ui: &mut egui::Ui, choice: &mut Choice, busy: bool) {
    let available = choice.tool.repo.is_some();
    let selectable = available && !busy && !matches!(choice.state, ToolState::Ready { .. });
    let surface = if !available {
        colors().bg
    } else if choice.selected {
        colors().active
    } else {
        colors().panel
    };
    let border = if choice.selected {
        colors().accent
    } else {
        colors().line
    };

    card()
        .fill(surface)
        .stroke(Stroke::new(1.0_f32, border))
        .inner_margin(Margin::symmetric(12, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(CONTROL_HEIGHT * 2.0);
            let toggled = ui
                .add_enabled_ui(selectable, |ui| {
                    wiz_ui::checkbox(ui, &mut choice.selected, choice.tool.name).changed()
                })
                .inner;
            if toggled {
                ui.ctx().request_repaint();
            }
            match &choice.state {
                ToolState::Pending => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(choice.tool.summary)
                                .small()
                                .color(colors().muted),
                        )
                        .wrap(),
                    );
                }
                ToolState::Progress(phase) => {
                    ui.label(RichText::new(*phase).small().color(colors().accent));
                }
                ToolState::Failed(error) => {
                    ui.label(
                        RichText::new("Installation failed")
                            .small()
                            .color(colors().warning),
                    )
                    .on_hover_text(error);
                }
                ToolState::Ready { installed, tag } => {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Folder").clicked() {
                            show_launch_error(ui, open_folder(&installed.directory));
                        }
                        if let Some(path) = &installed.launch_path
                            && ui.button("Open").clicked()
                        {
                            show_launch_error(
                                ui,
                                shellwiz::catalog::desktop_command(path)
                                    .current_dir(&installed.directory)
                                    .spawn(),
                            );
                        }
                        let label = format!("Installed {tag}");
                        ui.add(
                            egui::Label::new(RichText::new(&label).small().color(colors().accent))
                                .truncate(),
                        )
                        .on_hover_text(label);
                    });
                }
            }
        });
}

fn card() -> Frame {
    Frame::new()
        .fill(colors().panel)
        .stroke(Stroke::new(1.0_f32, colors().line))
        .corner_radius(8)
}

fn open_folder(path: &Path) -> std::io::Result<std::process::Child> {
    let explorer = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .map(|path| path.join("explorer.exe"))
        .ok_or_else(|| std::io::Error::other("Windows did not provide the system directory"))?;
    Command::new(explorer).arg(path).spawn()
}

fn show_launch_error(ui: &mut egui::Ui, outcome: std::io::Result<std::process::Child>) {
    if let Err(error) = outcome {
        ui.label(
            RichText::new(error.to_string())
                .small()
                .color(colors().warning),
        );
    }
}

#[test]
fn optional_tools_fit_narrow_and_default_widths_and_start_unchecked() {
    for width in [626., 774.] {
        let context = egui::Context::default();
        context.enable_accesskit();
        wiz_ui::configure_product_local(&context, Product::CoreWiz);
        let mut setup = Setup::new(&context, PathBuf::new(), None);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 1200.),
            )),
            ..Default::default()
        };
        let rendered = context.run_ui(input, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8., 0.);
            setup.tools(ui, false);
        });
        let nodes = rendered.platform_output.accesskit_update.unwrap().nodes;
        let mut last = None;
        for choice in &setup.choices {
            let node = &nodes
                .iter()
                .find(|(_, n)| n.label() == Some(choice.tool.name))
                .unwrap()
                .1;
            assert_eq!(node.role(), egui::accesskit::Role::CheckBox);
            assert_eq!(node.toggled(), Some(egui::accesskit::Toggled::False));
            assert_eq!(node.is_disabled(), choice.tool.repo.is_none());
            let bounds = node.bounds().unwrap();
            assert!(bounds.x0 >= 0. && bounds.x1 <= f64::from(width));
            assert!(bounds.y1 - bounds.y0 >= f64::from(CONTROL_HEIGHT));
            if let Some(previous) = last {
                let previous: egui::accesskit::Rect = previous;
                assert!(previous.x1 <= bounds.x0 || previous.y1 <= bounds.y0);
            }
            last = Some(bounds);
        }
    }
}
