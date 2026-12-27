//! Quick settings.
use super::*;
use wiz_ui::Row;

/// The title and a button, while the batteries or the edit mode are shown.
const HEADER: f32 = 50.0;
/// The space above the first line when there is no title.
const TOP: f32 = 16.0;
const FOOTER: f32 = 52.0;
/// A line with a slider.
const LINE: f32 = 36.0;
/// The space under the last thing above the footer.
const PAD: f32 = 8.0;
/// The line that says why a switch was refused.
const NOTICE: f32 = 24.0;

impl Tray {
    /// How high the panel wants to be.
    pub fn quick_height(&self) -> f32 {
        self.quick_content.max(TOP + LINE + PAD + FOOTER)
    }

    pub fn quick_closed(&mut self) {
        self.tiles.set_open(false);
        self.players.set_open(false);
        self.batteries.set_open(false);
    }

    pub fn quick(&mut self, ui: &mut Ui) -> Option<Action> {
        self.tiles.start(ui.ctx());
        self.tiles.set_open(true);
        self.players.start(ui.ctx());
        self.players.set_open(true);
        self.batteries.start(ui.ctx());
        self.batteries.set_open(true);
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
        draw_surface(ui.painter(), surface);
        let title = match (self.batteries.viewing, self.tiles.editing) {
            (true, _) => Some("Battery"),
            (_, true) => Some("Choose what is shown"),
            _ => None,
        };
        let header = title.map_or(TOP, |_| HEADER);
        if let Some(title) = title {
            text(
                ui.painter(),
                pos2(left, top + 25.0),
                Align2::LEFT_CENTER,
                title,
                17.0,
                fonts::LABEL,
                colors().text,
            );
            let label = if self.batteries.viewing {
                "Back"
            } else {
                "Done"
            };
            if header_button(ui, right, label).clicked() {
                self.batteries.viewing = false;
                self.tiles.editing = false;
                ui.ctx().request_repaint();
            }
        }

        // Why a switch was refused stays in sight above the footer, wherever
        // the tiles are scrolled to.
        let notice = self.tiles.notice().filter(|_| !self.batteries.viewing);
        let said = if notice.is_some() { NOTICE } else { 0.0 };
        let bottom = footer - said;
        if let Some(notice) = notice {
            let color = ui.visuals().warn_fg_color;
            let place = pos2(left, footer - NOTICE * 0.5);
            text(
                ui.painter(),
                place,
                Align2::LEFT_CENTER,
                notice,
                11.5,
                fonts::REGULAR,
                color,
            );
        }
        let area = Rect::from_min_max(
            pos2(surface.left(), top + header),
            pos2(surface.right(), bottom),
        );
        let inside = area.shrink2(vec2(18.0, 0.0));
        // The scroll bar goes beside the content and not over it.
        let scrolled = Rect::from_min_max(inside.min, pos2(surface.right() - 6.0, bottom));
        let mut action = None;
        let mut content = 0.0;
        ui.scope_builder(UiBuilder::new().max_rect(scrolled), |ui| {
            ui.set_clip_rect(area.intersect(ui.clip_rect()));
            let scroll = egui::ScrollArea::vertical()
                .id_salt("quick-body")
                .auto_shrink(false)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.set_max_width(inside.width());
                    if self.batteries.viewing {
                        self.batteries.show(ui);
                        return;
                    }
                    if self.tiles.editing {
                        self.tiles.show(ui);
                        return;
                    }
                    action = volume(ui, worker, &mut status);
                    #[cfg(target_os = "linux")]
                    brightness(ui, &mut self.lights);
                    rule(ui);
                    let network = Row::new("Network")
                        .line(&status.network.label())
                        .icon(Icon::Network)
                        .clickable()
                        .show(ui);
                    if network.clicked() {
                        action = Some(Action::Network);
                    }
                    if self.tiles.any() {
                        action = self.tiles.show(ui).or(action.take());
                    }
                    if self.players.any() {
                        rule(ui);
                        self.players.show(ui);
                    }
                });
            content = scroll.content_size.y;
        });
        let height = header + content + PAD + said + FOOTER;
        if (height - self.quick_content).abs() > 0.5 {
            self.quick_content = height;
            ui.ctx().request_repaint();
        }
        if action.is_some() {
            return action;
        }
        let line = at(left, footer + 8.0, right - left, 34.0);
        battery_line(ui, &mut self.batteries, status.battery, line);
        let mut place = at(line.right() - 34.0, line.top(), 34.0, 34.0);
        if icon_button(ui, place, "tray_settings", "Settings", Icon::Settings).clicked() {
            return Some(Action::Settings);
        }
        place = place.translate(vec2(-40.0, 0.0));
        if self.tiles.any()
            && title.is_none()
            && icon_button(
                ui,
                place,
                "tray_edit_tiles",
                "Choose what is shown",
                Icon::Edit,
            )
            .clicked()
        {
            self.tiles.editing = true;
            ui.ctx().request_repaint();
        }
        None
    }
}

fn header_button(ui: &Ui, right: f32, label: &str) -> Response {
    let rect = at(right - 62.0, ui.max_rect().top() + 10.0, 62.0, 30.0);
    let response = button(ui, rect, "tray_header", label);
    text(
        ui.painter(),
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        12.5,
        fonts::LABEL,
        colors().accent,
    );
    response
}

fn icon_button(ui: &Ui, rect: Rect, id: &str, label: &str, icon: Icon) -> Response {
    let response = button(ui, rect, id, label);
    let place = Rect::from_center_size(rect.center(), vec2(18.0, 18.0));
    icons::paint(ui.painter(), place, icon, colors().accent, colors().accent);
    response
}

/// A thin line with room around it, between two groups.
fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 17.0), Sense::hover());
    let line = Stroke::new(1.0_f32, colors().line);
    ui.painter().hline(rect.x_range(), rect.center().y, line);
}

/// The computer's charge, or a sign that other things have a battery. It opens
/// the battery view where there is more to show.
fn battery_line(ui: &Ui, batteries: &mut Batteries, own: Option<Battery>, line: Rect) {
    let more = batteries.any();
    if own.is_none() && !more {
        return;
    }
    let words = own.map_or_else(|| "Batteries".to_owned(), Battery::detail);
    let size = 13.0;
    let font = fonts::font(ui.ctx(), size, fonts::REGULAR);
    let wide = ui
        .painter()
        .layout_no_wrap(words.clone(), font, colors().text)
        .size()
        .x;
    let rect = line.with_max_x((line.left() + wide + 42.0).min(line.right() - 80.0));
    if more {
        if button(ui, rect, "tray_battery", &words).clicked() {
            batteries.viewing = !batteries.viewing;
            ui.ctx().request_repaint();
        }
    } else {
        // With nothing more to see it is only read, and not a button.
        let response = ui.interact(rect, ui.make_persistent_id("tray_battery"), Sense::hover());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &words));
    }
    let shown = own.unwrap_or(Battery {
        percent: None,
        power: BatteryPower::Unknown,
        minutes: None,
    });
    battery_icon(
        ui.painter(),
        rect.left_center() + vec2(15.0, 0.0),
        17.0,
        shown,
    );
    text(
        &ui.painter().with_clip_rect(rect),
        rect.left_center() + vec2(32.0, 0.0),
        Align2::LEFT_CENTER,
        words,
        size,
        fonts::REGULAR,
        colors().text,
    );
}

/// The parts of a line with a slider: its button, the slider and the words.
struct Line {
    sign: Rect,
    track: Rect,
    /// The right end of the words.
    words: Pos2,
    more: Rect,
}

fn slider_line(ui: &mut Ui) -> Line {
    let size = vec2(ui.available_width(), LINE);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let larger = crate::sizes::text(ui.ctx()).max(1.0);
    let more = at(rect.right() - 28.0, rect.top() + 4.0, 28.0, 28.0);
    let words = pos2(more.left() - 4.0, rect.center().y);
    let from = rect.left() + 44.0;
    let track = at(
        from,
        rect.top() + 4.0,
        words.x - 42.0 * larger - from,
        LINE - 8.0,
    );
    Line {
        sign: at(rect.left(), rect.top(), 36.0, LINE),
        track,
        words,
        more,
    }
}

/// Draws the slider and its percent. The name is only for a screen reader.
fn slide(
    ui: &mut Ui,
    line: &Line,
    name: &str,
    value: &mut u8,
    range: std::ops::RangeInclusive<u8>,
    enabled: bool,
) -> bool {
    let builder = UiBuilder::new().max_rect(line.track).id_salt(name);
    let mut child = ui.new_child(builder);
    child.spacing_mut().interact_size.y = line.track.height();
    let slider = wiz_ui::Slider::new(value, range).width(line.track.width());
    let response = child.add_enabled(enabled, slider);
    let shown = f64::from(*value);
    response.widget_info(|| WidgetInfo::slider(enabled, shown, name));
    let words = if enabled {
        format!("{value}%")
    } else {
        "None".to_owned()
    };
    text(
        ui.painter(),
        line.words,
        Align2::RIGHT_CENTER,
        words,
        12.0,
        fonts::REGULAR,
        colors().muted,
    );
    response.changed()
}

fn volume(ui: &mut Ui, worker: &StatusWorker, status: &mut status::Status) -> Option<Action> {
    let line = slider_line(ui);
    if let Some(audio) = status.audio {
        let label = if audio.muted { "Unmute" } else { "Mute" };
        if button(ui, line.sign, "tray_mute", label).clicked() {
            worker.set_mute(!audio.muted);
            *status = worker.snapshot();
        }
    }
    speaker_icon(ui.painter(), line.sign.center(), 20.0, status.audio);
    let mut level = status.audio.map_or(0, |audio| audio.volume);
    let range = 0..=crate::mixer::loudest(level);
    if slide(
        ui,
        &line,
        "Volume",
        &mut level,
        range,
        status.audio.is_some(),
    ) {
        let _ = worker.update_volume(|_| level);
    }
    let mixer = button(ui, line.more, "tray_mixer", "Audio mixer");
    icons::paint(
        ui.painter(),
        line.more.shrink(6.0),
        Icon::ChevronRight,
        colors().muted,
        colors().muted,
    );
    mixer.clicked().then_some(Action::Mixer)
}

#[cfg(target_os = "linux")]
fn brightness(ui: &mut Ui, lights: &mut crate::pages::monitors::Lights) {
    // Tests draw the panel without asking this computer anything.
    if cfg!(test) {
        return;
    }
    lights.follow(ui);
    let Some(mut level) = lights.screen() else {
        return;
    };
    let line = slider_line(ui);
    let place = Rect::from_center_size(line.sign.center(), vec2(20.0, 20.0));
    icons::paint(
        ui.painter(),
        place,
        Icon::Sun,
        colors().accent,
        colors().accent,
    );
    // At nothing the screen would be black.
    if slide(ui, &line, "Brightness", &mut level, 1..=100, true) {
        lights.set_screen(ui, level);
    }
}
