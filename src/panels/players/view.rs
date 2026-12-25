//! One card for each player.
use super::{Command, Player, Players, lock};
use eframe::egui::{self, Frame, RichText, Stroke, Ui};
use wiz_ui::{Button, Icon, Row, palette, progress};

fn clock(microseconds: i64) -> String {
    let seconds = microseconds.max(0) / 1_000_000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// How far the song is, when the player says both numbers.
fn progress_of(player: &Player) -> Option<(f32, String)> {
    let length = player.length.filter(|&length| length > 0)?;
    let at = player.position?.clamp(0, length);
    let part = (at as f64 / length as f64) as f32;
    Some((part, format!("{} / {}", clock(at), clock(length))))
}

fn title(player: &Player) -> &str {
    if player.title.is_empty() {
        &player.app
    } else {
        &player.title
    }
}

impl Players {
    /// Draws nothing when nobody plays.
    pub fn show(&self, ui: &mut Ui) {
        let (players, covers, notice) = {
            let shared = lock(&self.shared);
            (
                shared.players.clone(),
                shared.covers.clone(),
                shared.notice.clone(),
            )
        };
        let colors = palette(ui.ctx());
        for player in &players {
            ui.add_space(6.0);
            Frame::new()
                .fill(colors.surface)
                .stroke(Stroke::new(1.0_f32, colors.line))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::symmetric(2, 4))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.push_id(&player.id, |ui| {
                        let cover = player.art.as_ref().and_then(|art| covers.get(art));
                        let mut row = Row::new(title(player));
                        row = match cover {
                            Some(texture) => row.picture(texture.id()),
                            None => row.icon(Icon::Audio),
                        };
                        if !player.artist.is_empty() {
                            row = row.line(&player.artist);
                        }
                        row.show_with(ui, |ui| self.buttons(ui, player));
                        ui.spacing_mut().interact_size.y = 14.0;
                        if let Some((part, times)) = progress_of(player) {
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                ui.allocate_ui(
                                    egui::vec2(ui.available_width() - 96.0, 8.0),
                                    |ui| progress(ui, &times, part),
                                );
                                ui.label(RichText::new(&times).small().color(colors.muted));
                            });
                        }
                    });
                });
        }
        if let Some(notice) = notice {
            let color = ui.visuals().warn_fg_color;
            ui.label(RichText::new(notice).small().color(color));
        }
    }

    /// Laid out from the right.
    fn buttons(&self, ui: &mut Ui, player: &Player) {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (icon, label) = if player.playing {
            (Icon::Pause, "Pause")
        } else {
            (Icon::Play, "Play")
        };
        let buttons = [
            (Icon::Forward, "Next", player.next, Command::Next),
            (icon, label, player.toggle, Command::Toggle),
            (Icon::Back, "Previous", player.previous, Command::Previous),
        ];
        for (icon, label, enabled, command) in buttons {
            if ui.add_enabled(enabled, Button::icon(icon, label)).clicked() {
                self.press(&player.id, command);
                ui.ctx().request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_needs_both_numbers_and_stays_in_the_bar() {
        let mut player = Player {
            position: Some(62_000_000),
            length: Some(248_000_000),
            ..Default::default()
        };
        assert_eq!(progress_of(&player), Some((0.25, "1:02 / 4:08".into())));
        player.position = Some(i64::MAX);
        assert_eq!(progress_of(&player).unwrap().0, 1.0);
        player.length = Some(0);
        assert_eq!(progress_of(&player), None);
        assert_eq!(clock(3_725_000_000), "1:02:05");
    }

    #[test]
    fn a_player_without_a_title_shows_its_name() {
        let mut player = Player {
            app: "Example Player".into(),
            ..Default::default()
        };
        assert_eq!(title(&player), "Example Player");
        player.title = "Song".into();
        assert_eq!(title(&player), "Song");
    }
}
