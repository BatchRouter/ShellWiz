//! Screen and keyboard brightness.

use super::*;

#[derive(Default)]
struct Slider {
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

    fn shown(&self) -> Option<u8> {
        self.wanted.or(self.level)
    }

    fn settled(&self) -> bool {
        self.wanted.is_none() && !self.job.busy()
    }
}

const LIGHTS: [(Light, &str, u8); 2] = [
    (Light::Screen, "Screen", 1),
    (Light::Keyboard, "Keyboard", 0),
];

/// The lights of this computer, read and changed beside the drawing.
#[derive(Default)]
pub(crate) struct Lights {
    sliders: [Slider; 2],
    read: Job<[Option<u8>; 2]>,
    read_at: Option<Instant>,
}

impl Lights {
    /// Takes in what the system says and sends what was chosen. Call it once
    /// in every frame that shows a light.
    pub(crate) fn follow(&mut self, ui: &Ui) {
        if let Some(levels) = self.read.finished() {
            for (slider, level) in self.sliders.iter_mut().zip(levels) {
                if slider.settled() {
                    slider.level = level;
                }
            }
        }
        for (slider, (light, ..)) in self.sliders.iter_mut().zip(LIGHTS) {
            slider.send(ui, light);
        }
        if !self.read.busy()
            && self.sliders.iter().all(Slider::settled)
            && self
                .read_at
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.read_at = Some(Instant::now());
            self.read
                .start(ui, || LIGHTS.map(|(light, ..)| native::brightness(light)));
        }
    }

    /// The brightness of the screen, or nothing where it cannot be changed.
    pub(crate) fn screen(&self) -> Option<u8> {
        self.sliders[0].shown()
    }

    pub(crate) fn set_screen(&mut self, ui: &Ui, level: u8) {
        self.sliders[0].wanted = Some(level);
        ui.ctx().request_repaint();
    }
}

impl Monitors {
    pub(super) fn brightness(&mut self, ui: &mut Ui) {
        self.lights.follow(ui);
        let sliders = &mut self.lights.sliders;
        if sliders.iter().all(|slider| slider.level.is_none()) {
            return;
        }
        settings_card(ui, "Brightness", None, |ui| {
            for (slider, (_, name, least)) in sliders.iter_mut().zip(LIGHTS) {
                let Some(mut value) = slider.shown() else {
                    continue;
                };
                let changed = center::row(ui, name, "", |ui| {
                    let bar = wiz_ui::Slider::new(&mut value, least..=100)
                        .width(220.)
                        .unit(" %");
                    ui.add(bar).changed()
                });
                if changed {
                    slider.wanted = Some(value);
                    ui.ctx().request_repaint();
                }
                if let Some(error) = &slider.error {
                    center::warning(ui, error);
                }
            }
        });
    }
}
