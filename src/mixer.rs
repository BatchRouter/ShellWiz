use std::collections::HashMap;
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Ui};
use wiz_ui::fonts;

#[cfg_attr(target_os = "linux", path = "linux/mixer_audio.rs")]
mod audio;
mod devices;
use devices::{Choices, Devices};

const REFRESH_INTERVAL: Duration = Duration::from_millis(300);

/// Lazily opens the playback mixer when its content is shown.
#[derive(Default)]
pub struct Mixer {
    worker: Option<Worker>,
    last_refresh: Option<Instant>,
}

impl Mixer {
    pub fn show(&mut self, ui: &mut Ui) {
        let worker = self
            .worker
            .get_or_insert_with(|| Worker::start(ui.ctx().clone()));

        let now = Instant::now();
        if self
            .last_refresh
            .is_none_or(|last| now.duration_since(last) >= REFRESH_INTERVAL)
        {
            worker.refresh();
            self.last_refresh = Some(now);
        }
        ui.ctx().request_repaint_after(
            REFRESH_INTERVAL - now.duration_since(self.last_refresh.unwrap()),
        );

        let (chosen, (revision, view, snapshot, pending, failed)) = {
            let mut shared = worker.shared.lock().unwrap();
            // The settings window has its own lists above this mixer.
            let flyout = ui.ctx().viewport_id() == egui::ViewportId::ROOT;
            let chosen = shared
                .snapshot
                .clone()
                .filter(|_| flyout)
                .and_then(|snapshot| {
                    let (side, name) = devices::show(ui, &snapshot.devices, &shared.choices)?;
                    shared.choices.choose(side, name);
                    Some(())
                });
            (
                chosen,
                (
                    shared.revision,
                    shared.view.clone(),
                    shared.snapshot.clone(),
                    shared.pending.clone(),
                    shared.edit_failed,
                ),
            )
        };
        if chosen.is_some() {
            worker.refresh();
        }
        let selection = Selection {
            view: &view,
            snapshot: snapshot.as_deref(),
            ready: snapshot.as_ref().is_some_and(|s| s.revision == revision),
            pending: &pending,
            edit_failed: failed,
        };
        let actions = show_content(ui, selection);
        if !ui.ctx().will_discard() && !actions.is_empty() {
            worker.submit(revision, actions);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum OutputView {
    #[default]
    Default,
    Device(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Target {
    endpoint: String,
    // The session identifier distinguishes sessions that share a process or app
    // name.
    session_instance: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Level {
    volume: u8,
    muted: bool,
}

impl Level {
    fn new(scalar: f32, muted: bool) -> Self {
        Self {
            volume: (scalar.clamp(0.0, 1.0) * 100.0).round() as u8,
            muted,
        }
    }
}

struct Output {
    id: String,
    name: String,
}

struct Session {
    id: String,
    name: String,
    level: Level,
}

struct DeviceMix {
    id: String,
    master: Option<Level>,
    sessions: Option<Vec<Session>>,
}

#[derive(Default)]
struct Snapshot {
    revision: u64,
    default_id: Option<String>,
    outputs: Vec<Output>,
    mix: Option<DeviceMix>,
    unavailable: bool,
    devices: Devices,
}

#[derive(Clone, Copy)]
enum Edit {
    Volume(u8),
    Mute(bool),
}

enum Action {
    Select(OutputView),
    Adjust(Target, Edit),
}

#[derive(Clone, Copy, Default)]
struct Changes {
    volume: Option<(u8, u64)>,
    mute: Option<(bool, u64)>,
}

impl Changes {
    fn update(&mut self, sequence: u64, edit: Edit) {
        match edit {
            Edit::Volume(value) => self.volume = Some((value, sequence)),
            Edit::Mute(value) => self.mute = Some((value, sequence)),
        }
    }

    fn overlay(self, level: Level) -> Level {
        Level {
            volume: self.volume.map_or(level.volume, |(value, _)| value),
            muted: self.mute.map_or(level.muted, |(value, _)| value),
        }
    }

    fn acknowledge(&mut self, sequence: u64) -> bool {
        self.volume = self.volume.filter(|(_, written)| *written > sequence);
        self.mute = self.mute.filter(|(_, written)| *written > sequence);
        self.volume.is_some() || self.mute.is_some()
    }
}

#[derive(Default)]
struct Exchange {
    view: OutputView,
    revision: u64,
    sequence: u64,
    pending: HashMap<Target, Changes>,
    snapshot: Option<Arc<Snapshot>>,
    edit_failed: bool,
    choices: Choices,
}

impl Exchange {
    fn submit(&mut self, revision: u64, actions: Vec<Action>) {
        if self.revision != revision {
            return;
        }
        for action in actions {
            match action {
                Action::Select(view) if self.view != view => {
                    self.view = view;
                    self.revision += 1;
                    self.pending.clear();
                    self.edit_failed = false;
                    // Any remaining actions were generated against the old view.
                    break;
                }
                Action::Select(_) => {}
                Action::Adjust(target, edit) => {
                    self.sequence += 1;
                    self.pending
                        .entry(target)
                        .or_default()
                        .update(self.sequence, edit);
                }
            }
        }
    }
}

struct Worker {
    shared: Arc<Mutex<Exchange>>,
    wake: SyncSender<()>,
}

impl Worker {
    fn start(ctx: egui::Context) -> Self {
        let shared = Arc::new(Mutex::new(Exchange::default()));
        let (wake, requests) = mpsc::sync_channel(1);
        let state = Arc::clone(&shared);
        if std::thread::Builder::new()
            .name("shellwiz-audio-mixer".into())
            .spawn(move || {
                let apartment = audio::Apartment::enter().ok();
                let mut backend = None;
                while requests.recv().is_ok() {
                    let (view, revision, sequence, edits, chosen) = {
                        let mut state = state.lock().unwrap();
                        let chosen = state.choices.take();
                        (
                            state.view.clone(),
                            state.revision,
                            state.sequence,
                            state.pending.clone(),
                            chosen,
                        )
                    };
                    if apartment.is_some() && backend.is_none() {
                        backend = audio::Backend::new().ok();
                    }
                    // Before the read, so it shows the new device.
                    let done: Vec<_> = chosen
                        .iter()
                        .map(|(side, name)| (*side, devices::set(*side, name)))
                        .collect();
                    let (mut snapshot, edit_failed) = if let Some(backend) = &backend {
                        let edit_failed = !edits.is_empty() && !backend.apply(&view, &edits);
                        (backend.snapshot(&view), edit_failed)
                    } else {
                        (
                            Snapshot {
                                unavailable: true,
                                ..Snapshot::default()
                            },
                            !edits.is_empty(),
                        )
                    };
                    snapshot.revision = revision;
                    snapshot.devices = devices::read();

                    let mut state = state.lock().unwrap();
                    state.choices.answered(&done);
                    if revision == state.revision {
                        state.snapshot = Some(Arc::new(snapshot));
                        state
                            .pending
                            .retain(|_, changes| changes.acknowledge(sequence));
                        if !edits.is_empty() {
                            state.edit_failed = edit_failed;
                        }
                        drop(state);
                        ctx.request_repaint();
                    }
                }
            })
            .is_err()
        {
            shared.lock().unwrap().snapshot = Some(Arc::new(Snapshot {
                unavailable: true,
                ..Snapshot::default()
            }));
        }
        Self { shared, wake }
    }

    fn refresh(&self) {
        // A single queued wake is enough to process all the latest edits or polls.
        let _ = self.wake.try_send(());
    }

    fn submit(&self, revision: u64, actions: Vec<Action>) {
        self.shared.lock().unwrap().submit(revision, actions);
        self.refresh();
    }
}

struct Selection<'a> {
    view: &'a OutputView,
    snapshot: Option<&'a Snapshot>,
    ready: bool,
    pending: &'a HashMap<Target, Changes>,
    edit_failed: bool,
}

fn show_content(ui: &mut Ui, selection: Selection<'_>) -> Vec<Action> {
    let mut actions = Vec::new();
    egui::ScrollArea::vertical()
        .id_salt("mixer")
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let palette = wiz_ui::palette(ui.ctx());
            ui.spacing_mut().item_spacing.y = 8.0;
            let Some(snapshot) = selection.snapshot else {
                ui.spinner();
                ui.label("Reading audio devices…");
                return;
            };
            if snapshot.unavailable {
                ui.label(unavailable_text());
                return;
            }

            if let Some(view) = output_picker(ui, selection.view, snapshot) {
                actions.push(Action::Select(view));
                return;
            }
            if !selection.ready {
                ui.spinner();
                ui.label("Reading output levels…");
                return;
            }
            let Some(mix) = &snapshot.mix else {
                ui.label(match selection.view {
                    OutputView::Default if snapshot.outputs.is_empty() => {
                        "No active playback devices."
                    }
                    OutputView::Default => "Choose an output to mix.",
                    OutputView::Device(_) => "The selected output is unavailable.",
                });
                return;
            };

            if let Some(level) = mix.master {
                volume_card(
                    ui,
                    Target {
                        endpoint: mix.id.clone(),
                        session_instance: None,
                    },
                    "Master volume",
                    level,
                    selection.pending,
                    &mut actions,
                );
            } else {
                ui.label("Master volume is unavailable for this output.");
            }
            if selection.edit_failed {
                ui.colored_label(
                    palette.muted,
                    format!("{} could not apply the last adjustment.", shellwiz::OS),
                );
            }

            ui.add_space(4.0);
            ui.label(fonts::weight(ui.ctx(), "Apps", fonts::LABEL).color(palette.text));
            match mix.sessions.as_deref() {
                None => {
                    ui.colored_label(palette.muted, "App audio is unavailable for this output.");
                }
                Some([]) => {
                    ui.colored_label(palette.muted, "Play audio in an app to show it here.");
                }
                Some(sessions) => {
                    for session in sessions {
                        volume_card(
                            ui,
                            Target {
                                endpoint: mix.id.clone(),
                                session_instance: Some(session.id.clone()),
                            },
                            &session.name,
                            session.level,
                            selection.pending,
                            &mut actions,
                        );
                    }
                }
            }
        });
    actions
}

fn unavailable_text() -> String {
    #[cfg(target_os = "linux")]
    if let Some(problem) = crate::sound::problem() {
        return problem.into();
    }
    format!("{} audio is unavailable.", shellwiz::OS)
}

fn output_picker(ui: &mut Ui, view: &OutputView, snapshot: &Snapshot) -> Option<OutputView> {
    let output_name = |id: &str| {
        snapshot
            .outputs
            .iter()
            .find(|output| output.id == id)
            .map(|output| output.name.as_str())
    };
    let default = snapshot
        .default_id
        .as_deref()
        .and_then(output_name)
        .map_or_else(
            || "System default".into(),
            |name| format!("System default · {name}"),
        );
    let selected = match view {
        OutputView::Default => default.as_str(),
        OutputView::Device(id) => output_name(id).unwrap_or("Unavailable output"),
    };
    let mut choice = None;
    let palette = wiz_ui::palette(ui.ctx());
    let label =
        ui.label(fonts::weight(ui.ctx(), "Output to mix", fonts::LABEL).color(palette.text));
    egui::ComboBox::from_id_salt("mixer_output")
        .width(ui.available_width())
        .truncate()
        .selected_text(selected)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(*view == OutputView::Default, &default)
                .clicked()
            {
                choice = Some(OutputView::Default);
            }
            for output in &snapshot.outputs {
                let is_selected = matches!(view, OutputView::Device(id) if *id == output.id);
                if ui.selectable_label(is_selected, &output.name).clicked() {
                    choice = Some(OutputView::Device(output.id.clone()));
                }
            }
        })
        .response
        .labelled_by(label.id)
        .on_hover_text(selected);
    choice.filter(|choice| choice != view)
}

/// The end of a volume slider that now shows `volume`. A level from somewhere
/// else can be above the limit, and must not be lowered by only showing it.
pub fn loudest(volume: u8) -> u8 {
    #[cfg(target_os = "linux")]
    let limit = crate::sound::limit();
    #[cfg(not(target_os = "linux"))]
    let limit = 100;
    limit.max(volume)
}

fn volume_card(
    ui: &mut Ui,
    target: Target,
    name: &str,
    level: Level,
    pending: &HashMap<Target, Changes>,
    actions: &mut Vec<Action>,
) {
    let palette = wiz_ui::palette(ui.ctx());
    let level = pending
        .get(&target)
        .map_or(level, |edits| edits.overlay(level));
    let mut volume = level.volume;
    let mut muted = level.muted;
    ui.push_id(&target, |ui| {
        egui::Frame::new()
            .fill(palette.surface)
            .stroke(egui::Stroke::new(1.0_f32, palette.line))
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let heading = ui
                    .add(
                        egui::Label::new(
                            fonts::weight(ui.ctx(), name, fonts::LABEL).color(palette.text),
                        )
                        .truncate(),
                    )
                    .on_hover_text(name);
                ui.horizontal(|ui| {
                    // Wide enough for "100%" and "Unmute".
                    let (percent_width, mute_width) = (42.0, 80.0);
                    let width = ui.available_width()
                        - percent_width
                        - mute_width
                        - 2.0 * ui.spacing().item_spacing.x;
                    ui.add(
                        wiz_ui::Slider::new(&mut volume, 0..=loudest(level.volume)).width(width),
                    )
                    .labelled_by(heading.id);
                    ui.add_sized(
                        [percent_width, wiz_ui::CONTROL_HEIGHT],
                        egui::Label::new(
                            egui::RichText::new(format!("{volume}%")).color(palette.muted),
                        ),
                    );
                    let (mute_label, mute_color) = if muted {
                        ("Unmute", palette.ink)
                    } else {
                        ("Mute", palette.text)
                    };
                    if ui
                        .add_sized(
                            [mute_width, wiz_ui::CONTROL_HEIGHT],
                            egui::Button::new(egui::RichText::new(mute_label).color(mute_color))
                                .selected(muted),
                        )
                        .labelled_by(heading.id)
                        .clicked()
                    {
                        muted = !muted;
                    }
                });
            });
    });
    if volume != level.volume {
        actions.push(Action::Adjust(target.clone(), Edit::Volume(volume)));
    }
    if muted != level.muted {
        actions.push(Action::Adjust(target, Edit::Mute(muted)));
    }
}

/// The isolated renderer uses synthetic levels and never opens a mixer worker.
pub fn sample(ui: &mut Ui) {
    let snapshot = Snapshot {
        default_id: Some("demo".into()),
        outputs: vec![Output {
            id: "demo".into(),
            name: "Speakers".into(),
        }],
        mix: Some(DeviceMix {
            id: "demo".into(),
            master: Some(Level::new(0.65, false)),
            sessions: Some(
                [
                    ("Music", 0.48, false),
                    ("Browser", 0.8, false),
                    ("System sounds", 0.27, true),
                ]
                .into_iter()
                .map(|(name, volume, mute)| Session {
                    id: name.into(),
                    name: name.into(),
                    level: Level::new(volume, mute),
                })
                .collect(),
            ),
        }),
        ..Default::default()
    };
    let _ = show_content(
        ui,
        Selection {
            view: &OutputView::Default,
            snapshot: Some(&snapshot),
            ready: true,
            pending: &HashMap::new(),
            edit_failed: false,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(session_instance: Option<&str>) -> Target {
        Target {
            endpoint: "fixture-speakers".into(),
            session_instance: session_instance.map(str::to_owned),
        }
    }

    #[test]
    fn pending_controls_coalesce_independently_and_preserve_newer_input() {
        let mut exchange = Exchange::default();
        let master = target(None);
        let app = target(Some("fixture-app"));
        exchange.submit(
            0,
            vec![
                Action::Adjust(master.clone(), Edit::Volume(70)),
                Action::Adjust(app.clone(), Edit::Mute(true)),
                Action::Adjust(master.clone(), Edit::Volume(75)),
            ],
        );
        let original = Level::new(0.4, false);
        assert_eq!(exchange.pending[&master].overlay(original).volume, 75);
        assert!(!exchange.pending[&master].overlay(original).muted);
        assert_eq!(exchange.pending[&app].overlay(original).volume, 40);
        assert!(exchange.pending[&app].overlay(original).muted);

        let acknowledged = exchange.sequence;
        exchange.submit(0, vec![Action::Adjust(app.clone(), Edit::Volume(20))]);
        exchange
            .pending
            .retain(|_, changes| changes.acknowledge(acknowledged));
        assert!(!exchange.pending.contains_key(&master));
        assert_eq!(exchange.pending[&app].overlay(original).volume, 20);
        assert!(!exchange.pending[&app].overlay(original).muted);
    }

    #[test]
    fn changing_output_discards_old_edits() {
        let mut exchange = Exchange::default();
        let master = target(None);
        exchange.submit(0, vec![Action::Adjust(master.clone(), Edit::Volume(70))]);
        let next = OutputView::Device("fixture-headset".into());
        exchange.submit(
            0,
            vec![
                Action::Select(next.clone()),
                Action::Adjust(master.clone(), Edit::Mute(true)),
            ],
        );
        exchange.submit(0, vec![Action::Adjust(master, Edit::Volume(80))]);
        assert_eq!(exchange.view, next);
        assert_eq!(exchange.revision, 1);
        assert!(exchange.pending.is_empty());
    }

    #[test]
    fn passive_render_fits_available_space_and_emits_no_edits() {
        let snapshot = Snapshot {
            default_id: Some("fixture-speakers".into()),
            outputs: vec![Output {
                id: "fixture-speakers".into(),
                name: "Synthetic long output name ".repeat(12),
            }],
            mix: Some(DeviceMix {
                id: "fixture-speakers".into(),
                master: Some(Level::new(0.0, true)),
                sessions: (0..20)
                    .map(|index| Session {
                        id: format!("fixture-session-{index}"),
                        name: "Synthetic long app name ".repeat(12),
                        level: Level::new(1.0, false),
                    })
                    .collect::<Vec<_>>()
                    .into(),
            }),
            ..Snapshot::default()
        };
        let pending = HashMap::new();
        for size in [egui::vec2(320.0, 300.0), egui::vec2(900.0, 460.0)] {
            let context = egui::Context::default();
            let _ = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ui| {
                    let available = ui.available_rect_before_wrap();
                    let actions = show_content(
                        ui,
                        Selection {
                            view: &OutputView::Default,
                            snapshot: Some(&snapshot),
                            ready: true,
                            pending: &pending,
                            edit_failed: false,
                        },
                    );
                    assert!(actions.is_empty());
                    assert!(ui.min_rect().right() <= available.right());
                    assert!(ui.min_rect().bottom() <= available.bottom());
                    assert!(ui.min_rect().bottom() >= available.bottom() - 1.0);
                },
            );
        }
    }
}
