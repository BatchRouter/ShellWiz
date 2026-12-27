//! The part of the background card for a video.
use super::{Background, Change, Own, Picking};
use crate::{
    center::{self, Job},
    desktop::switch_row,
    packages,
    video::{MOST, RATE, SLOW_RATE},
    video_wall::player::{self, Trouble},
};
use eframe::egui::Ui;
use std::path::PathBuf;
use wiz_ui::{Button, Icon, palette, watch::Files};

pub const VIDEOS: &[&str] = &[
    "*.webm", "*.mp4", "*.m4v", "*.mkv", "*.mov", "*.ogv", "*.avi",
];

#[derive(Default)]
pub struct Video {
    /// The file that was looked at, and what is wrong with it.
    looked: Option<(PathBuf, Option<Trouble>)>,
    /// A file that was still being written is looked at again.
    file: Option<(PathBuf, Files)>,
    look: Job<(PathBuf, Option<Trouble>)>,
    install: Job<Result<(), String>>,
    failed: Option<String>,
}

/// What the sources of the known systems call what is missing.
fn packages(trouble: Trouble) -> &'static [&'static str] {
    match trouble {
        Trouble::NoPlayer => &[
            "gstreamer1.0-tools",
            "gstreamer1.0-plugins-base",
            "gstreamer1.0-plugins-good",
            "gstreamer1",
            "gstreamer1-plugins-base",
            "gstreamer1-plugins-good",
            "gstreamer",
            "gst-plugins-base",
            "gst-plugins-good",
            "gstreamer-utils",
            "gstreamer-plugins-base",
            "gstreamer-plugins-good",
        ],
        Trouble::NoDecoder => &[
            "gstreamer1.0-libav",
            "gstreamer1-plugin-libav",
            "gstreamer1-libav",
            "gst-libav",
            "gstreamer-plugins-libav",
        ],
        Trouble::Gone | Trouble::Slow | Trouble::Broken => &[],
    }
}

fn install(trouble: Trouble) -> Result<(), String> {
    let names: Vec<String> = packages(trouble).iter().map(|&name| name.into()).collect();
    packages::install_named(&names, |_, _| true).map_err(|failure| match failure {
        packages::Failure::Busy => {
            "Something else is installing software. Try again in a moment.".into()
        }
        packages::Failure::Other(text) => text,
    })
}

impl Background {
    pub(super) fn video(&mut self, ui: &mut Ui, own: &Own) {
        let shown = own
            .video
            .as_deref()
            .map_or_else(|| "No video is chosen.".into(), super::name);
        center::row(ui, "Video", &shown, |ui| {
            let button = Button::secondary(Icon::Image, "Choose a video");
            if ui.add_enabled(!self.pick.busy(), button).clicked() {
                self.choose(ui, Picking::Video);
            }
        });
        self.video.trouble(ui, own.video.as_ref());
        let mut battery = own.battery;
        switch_row(ui, "Stand still on battery", &mut battery);
        if battery != own.battery {
            let own = Own {
                battery,
                ..own.clone()
            };
            self.apply(ui, Change::Own(own));
        }
        let muted = palette(ui.ctx()).muted;
        let about = format!(
            "It plays without sound, in a loop, at up to {}×{} and {RATE:.0} pictures a second, \
             or {SLOW_RATE:.0} without a graphics card. It stands still while windows cover the \
             desktop, in full screen, in power saving, while the screen is off or locked and \
             with animations turned off.",
            MOST[0], MOST[1]
        );
        ui.label(eframe::egui::RichText::new(about).color(muted));
    }
}

impl Video {
    fn trouble(&mut self, ui: &mut Ui, chosen: Option<&PathBuf>) {
        if let Some(looked) = self.look.finished() {
            self.looked = Some(looked);
        }
        if let Some(done) = self.install.finished() {
            self.failed = done.err();
            // Looked at again, with what there is now.
            self.looked = None;
        }
        let Some(path) = chosen else {
            return;
        };
        if self
            .file
            .as_ref()
            .is_none_or(|(watched, _)| watched != path)
        {
            let files = Files::new(ui.ctx(), vec![path.clone()]);
            self.file = Some((path.clone(), files));
        }
        if self.file.as_mut().is_some_and(|(_, files)| files.changed()) {
            self.looked = None;
            // What is being looked at now is from before.
            self.look = Job::default();
        }
        let known = self.looked.as_ref().filter(|(looked, _)| looked == path);
        let Some(&(_, trouble)) = known else {
            if !self.look.busy() {
                let path = path.clone();
                self.look.start(ui, move || {
                    let trouble = player::probe(&path).err();
                    (path, trouble)
                });
            }
            return;
        };
        let Some(trouble) = trouble else {
            return;
        };
        center::warning(ui, trouble.sentence());
        if let Some(failed) = &self.failed {
            center::warning(ui, failed);
        }
        if !packages(trouble).is_empty() {
            let button = Button::secondary(Icon::Extract, "Install it");
            if ui.add_enabled(!self.install.busy(), button).clicked() {
                self.failed = None;
                self.install.start(ui, move || install(trouble));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_missing_part_can_be_installed() {
        assert!(packages(Trouble::NoDecoder).contains(&"gstreamer1.0-libav"));
        assert!(packages(Trouble::NoPlayer).contains(&"gstreamer1.0-tools"));
        assert!(packages(Trouble::Gone).is_empty());
        assert!(packages(Trouble::Broken).is_empty());
    }
}
