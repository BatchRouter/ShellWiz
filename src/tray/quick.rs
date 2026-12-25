//! Quick settings.
use super::*;

const HEADER: f32 = 45.0;
const FOOTER: f32 = 47.0;
/// The network and volume cards with the space between them.
const CARDS: f32 = 154.0;
/// The space under the last thing above the footer.
const PAD: f32 = 14.0;

impl Tray {
    /// How high the panel wants to be.
    pub fn quick_height(&self) -> f32 {
        self.quick_content.max(HEADER + CARDS + PAD + FOOTER)
    }

    pub fn quick_closed(&mut self) {
        self.tiles.set_open(false);
        self.players.set_open(false);
    }

    pub fn quick(&mut self, ui: &mut Ui) -> Option<Action> {
        self.tiles.start(ui.ctx());
        self.tiles.set_open(true);
        self.players.start(ui.ctx());
        self.players.set_open(true);
        self.worker(ui.ctx());
        let Some(worker) = &self.worker else {
            return None;
        };
        let mut status = worker.snapshot();
        let surface = ui.max_rect();
        let left = surface.left() + 18.0;
        let right = surface.right() - 18.0;
        let top = surface.top();
        let footer = surface.bottom() - FOOTER;
        draw_surface(ui.painter(), surface, footer);
        text(
            ui.painter(),
            pos2(left, top + 23.0),
            Align2::LEFT_CENTER,
            "Quick settings",
            17.0,
            fonts::LABEL,
            colors().text,
        );
        let battery_right = edit_button(ui, &mut self.tiles, right);
        if let Some(battery) = status.battery {
            let badge = at(battery_right - 66.0, top + 11.0, 66.0, 24.0);
            ui.painter().rect_filled(badge, 7.0, colors().surface);
            battery_icon(
                ui.painter(),
                badge.left_center() + vec2(15.0, 0.0),
                17.0,
                battery,
            );
            text(
                ui.painter(),
                badge.right_center() - vec2(8.0, 0.0),
                Align2::RIGHT_CENTER,
                battery
                    .percent
                    .map_or_else(|| "—".to_owned(), |value| format!("{value}%")),
                12.0,
                fonts::LABEL,
                colors().text,
            );
            ui.interact(badge, ui.make_persistent_id("tray_battery"), Sense::hover())
                .on_hover_text(battery.detail());
        }

        let area = Rect::from_min_max(
            pos2(surface.left(), top + HEADER),
            pos2(surface.right(), footer),
        );
        let inside = area.shrink2(vec2(18.0, 0.0));
        let mut action = None;
        let mut content = 0.0;
        ui.scope_builder(UiBuilder::new().max_rect(inside), |ui| {
            ui.set_clip_rect(area.intersect(ui.clip_rect()));
            let scroll = egui::ScrollArea::vertical()
                .id_salt("quick-body")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let origin = ui.cursor().min;
                    let cards = Rect::from_min_size(origin, vec2(inside.width(), CARDS));
                    ui.allocate_rect(cards, Sense::hover());
                    action = cards_of(ui, cards, worker, &mut status);
                    self.players.show(ui);
                    if self.tiles.any() {
                        ui.add_space(6.0);
                        action = self.tiles.show(ui).or(action.take());
                        ui.add_space(10.0);
                    }
                });
            content = scroll.content_size.y;
        });
        let height = HEADER + content + PAD + FOOTER;
        if (height - self.quick_content).abs() > 0.5 {
            self.quick_content = height;
            ui.ctx().request_repaint();
        }
        if action.is_some() {
            return action;
        }
        let mixer = at(left, footer + 8.0, 120.0, 31.0);
        let audio = button(ui, mixer, "tray_mixer", "Audio mixer");
        icons::paint(
            ui.painter(),
            Rect::from_center_size(mixer.left_center() + vec2(18., 0.), vec2(16., 16.)),
            Icon::Audio,
            colors().accent,
            colors().accent,
        );
        text(
            ui.painter(),
            mixer.left_center() + vec2(34., 0.),
            Align2::LEFT_CENTER,
            "Audio mixer",
            12.5,
            fonts::LABEL,
            colors().text,
        );
        if audio.clicked() {
            return Some(Action::Mixer);
        }
        let settings = at(right - 104.0, footer + 8.0, 104.0, 31.0);
        let response = button(ui, settings, "tray_settings", "Settings");
        let center = settings.left_center() + vec2(18.0, 0.0);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(center, vec2(16.0, 16.0)),
            Icon::Settings,
            colors().accent,
            colors().accent,
        );
        text(
            ui.painter(),
            settings.left_center() + vec2(34.0, 0.0),
            Align2::LEFT_CENTER,
            "Settings",
            12.5,
            fonts::LABEL,
            colors().text,
        );
        response.clicked().then_some(Action::Settings)
    }
}

/// The button that starts and ends changing the tiles. Returns where the
/// badge of the battery ends.
fn edit_button(ui: &mut Ui, tiles: &mut Tiles, right: f32) -> f32 {
    if !tiles.any() {
        return right;
    }
    let top = ui.max_rect().top();
    let rect = at(right - 62.0, top + 8.0, 62.0, 30.0);
    let label = if tiles.editing { "Done" } else { "Edit" };
    if button(ui, rect, "tray_edit_tiles", label).clicked() {
        tiles.editing = !tiles.editing;
        ui.ctx().request_repaint();
    }
    text(
        ui.painter(),
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        12.5,
        fonts::LABEL,
        colors().accent,
    );
    right - 70.0
}

/// The network and the volume, in a place as high as `CARDS`.
fn cards_of(
    ui: &mut Ui,
    place: Rect,
    worker: &StatusWorker,
    status: &mut status::Status,
) -> Option<Action> {
    let (left, right, top) = (place.left(), place.right(), place.top());
    let network = at(left, top, right - left, 62.0);
    let audio = at(left, top + 72.0, right - left, 82.0);
    for card in [network, audio] {
        ui.painter().rect_filled(card, 8.0, colors().surface);
        ui.painter().rect_stroke(
            card,
            8.0,
            Stroke::new(1.0_f32, colors().line),
            StrokeKind::Inside,
        );
    }
    let details = button(ui, network, "tray_network", "Network manager");
    icons::paint(
        ui.painter(),
        Rect::from_center_size(network.right_center() - vec2(20., 0.), vec2(16., 16.)),
        Icon::ChevronRight,
        colors().muted,
        colors().muted,
    );
    if details.clicked() {
        return Some(Action::Network);
    }
    let network_center = network.left_center() + vec2(28.0, 0.0);
    ui.painter()
        .circle_filled(network_center, 17.0, colors().bg);
    network_icon(ui.painter(), network_center, 19.0, status.network);
    text(
        ui.painter(),
        pos2(left + 54.0, top + 21.0),
        Align2::LEFT_CENTER,
        "Network",
        13.5,
        fonts::LABEL,
        colors().text,
    );
    text(
        ui.painter(),
        pos2(left + 54.0, top + 42.0),
        Align2::LEFT_CENTER,
        status.network.label(),
        12.0,
        fonts::REGULAR,
        colors().muted,
    );

    let mute = at(left + 9.0, top + 96.0, 36.0, 36.0);
    if let Some(audio) = status.audio {
        let label = if audio.muted { "Unmute" } else { "Mute" };
        if button(ui, mute, "tray_mute", label).clicked() {
            worker.set_mute(!audio.muted);
            *status = worker.snapshot();
        }
    }
    speaker_icon(ui.painter(), mute.center(), 20.0, status.audio);

    let mut volume = status.audio.map_or(0, |audio| audio.volume);
    let loudest = crate::mixer::loudest(volume);
    let track = at(left + 54.0, top + 101.0, right - left - 73.0, 28.0);
    let response = ui
        .scope_builder(UiBuilder::new().max_rect(track), |ui| {
            ui.spacing_mut().interact_size.y = track.height();
            ui.add_enabled(
                status.audio.is_some(),
                wiz_ui::Slider::new(&mut volume, 0..=loudest).width(track.width()),
            )
        })
        .inner;
    let volume_label = if status.audio.is_some() {
        format!("{volume}%")
    } else {
        "Unavailable".to_owned()
    };
    let label = ui
        .scope_builder(
            UiBuilder::new()
                .max_rect(at(left + 54.0, top + 80.0, 100.0, 18.0))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
            |ui| {
                ui.label(
                    fonts::weight(ui.ctx(), "Volume", fonts::LABEL)
                        .size(13.5)
                        .color(colors().text),
                )
            },
        )
        .inner;
    if response.labelled_by(label.id).changed() {
        let _ = worker.update_volume(|_| volume);
    }
    text(
        ui.painter(),
        pos2(right - 14.0, top + 89.0),
        Align2::RIGHT_CENTER,
        volume_label,
        12.0,
        fonts::REGULAR,
        colors().muted,
    );
    None
}
