//! Screen and keyboard brightness.

use super::*;

#[derive(Default)]
pub(super) struct Slider {
    level: Option<u8>,
    /// Chosen, but not yet sent.
    wanted: Option<u8>,
    sent: Option<Instant>,
    job: Job<Result<(), String>>,
    error: Option<String>,
}

impl Slider {
    /// Sends the newest value, one call at a time and not too often.
    fn send(&mut self, ui: &Ui, light: Light) {
        if let Some(result) = self.job.finished() {
            self.error = result.err();
        }
        let Some(wanted) = self.wanted else {
            return;
        };
        ui.ctx().request_repaint_after(SLIDER_STEP);
        if !self.job.busy() && self.sent.is_none_or(|at| at.elapsed() >= SLIDER_STEP) {
            self.wanted = None;
            self.level = Some(wanted);
            self.sent = Some(Instant::now());
            self.job
                .start(ui, move || native::set_brightness(light, wanted));
        }
    }

    fn settled(&self) -> bool {
        self.wanted.is_none() && !self.job.busy()
    }
}

const LIGHTS: [(Light, &str, u8); 2] = [
    (Light::Screen, "Screen", 1),
    (Light::Keyboard, "Keyboard", 0),
];

impl Monitors {
    pub(super) fn brightness(&mut self, ui: &mut Ui) {
        if let Some(levels) = self.light_read.finished() {
            for (slider, level) in self.lights.iter_mut().zip(levels) {
                if slider.settled() {
                    slider.level = level;
                }
            }
        }
        if !self.light_read.busy()
            && self.lights.iter().all(Slider::settled)
            && self
                .lights_read_at
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.lights_read_at = Some(Instant::now());
            self.light_read
                .start(ui, || LIGHTS.map(|(light, ..)| native::brightness(light)));
        }
        if self.lights.iter().any(|slider| slider.level.is_some()) {
            settings_card(ui, "Brightness", None, |ui| {
                for (slider, (_, name, least)) in self.lights.iter_mut().zip(LIGHTS) {
                    let Some(level) = slider.level else {
                        continue;
                    };
                    let mut value = slider.wanted.unwrap_or(level);
                    let changed = center::row(ui, name, "", |ui| {
                        ui.spacing_mut().slider_width = 220.;
                        // The rail must be seen on the card.
                        let colors = palette(ui.ctx());
                        ui.visuals_mut().selection.bg_fill = colors.accent;
                        ui.visuals_mut().widgets.inactive.bg_fill = colors.line;
                        let bar = egui::Slider::new(&mut value, least..=100)
                            .suffix(" %")
                            .trailing_fill(true);
                        ui.add(bar).changed()
                    });
                    if changed {
                        slider.wanted = Some(value);
                    }
                    if let Some(error) = &slider.error {
                        center::warning(ui, error);
                    }
                }
            });
        }
        for (slider, (light, ..)) in self.lights.iter_mut().zip(LIGHTS) {
            slider.send(ui, light);
        }
    }
}
