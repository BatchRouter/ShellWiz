//! The song that plays, with the buttons of its player. It listens to the
//! session bus and never asks by the clock.
mod listen;

use super::{layout::Size, *};
use crate::panels::players::{self, Command};
use eframe::egui::{Context, Sense, TextureHandle, TextureOptions, Ui, UiBuilder};
use std::sync::mpsc::{self, Receiver};
use wiz_ui::{Button, Icon, icons};

pub fn size(size: Size) -> Vec2 {
    of_size(
        size,
        [vec2(188., 112.), vec2(WIDTH, 152.), vec2(320., 320.)],
    )
}

/// Where the parts go: the cover, the middle of the title and of the artist,
/// and the middle of the buttons. All inside the card.
fn parts(rect: Rect, size: Size) -> (Option<Rect>, Pos2, Pos2, Pos2) {
    let at = |x: f32, y: f32| rect.min + vec2(x, y);
    let middle = rect.width() / 2.;
    match size {
        Size::Small => (None, at(middle, 40.), at(middle, 58.), at(middle, 88.)),
        Size::Medium => (
            Some(Rect::from_min_size(at(17., 34.), Vec2::splat(62.))),
            at(91., 55.),
            at(91., 75.),
            at(middle, 124.),
        ),
        Size::Large => (
            Some(Rect::from_min_size(
                at(middle - 96., 36.),
                Vec2::splat(192.),
            )),
            at(middle, 249.),
            at(middle, 269.),
            at(middle, 296.),
        ),
    }
}

#[derive(Default)]
pub struct Player {
    heard: Option<Receiver<listen::Heard>>,
    now: Option<players::Player>,
    cover: Option<TextureHandle>,
    pressed: Option<Receiver<bool>>,
    failed: bool,
    started: bool,
}

impl Player {
    fn listen(&mut self, ctx: &Context) {
        // Tests draw without asking this computer anything.
        if !self.started && !cfg!(test) {
            self.started = true;
            self.heard = Some(listen::start(ctx.clone()));
        }
        for heard in self.heard.iter().flat_map(Receiver::try_iter) {
            self.now = heard.player;
            if let Some(cover) = heard.cover {
                self.cover =
                    cover.map(|picture| ctx.load_texture("cover", picture, TextureOptions::LINEAR));
            }
            self.failed = false;
        }
        if let Some(answered) = self.pressed.as_ref().and_then(|done| done.try_recv().ok()) {
            self.failed = !answered;
            self.pressed = None;
        }
    }

    fn press(&mut self, ctx: &Context, command: Command) {
        let Some(player) = &mut self.now else {
            return;
        };
        if command == Command::Toggle {
            player.playing = !player.playing;
        }
        let id = player.id.clone();
        let (send, done) = mpsc::channel();
        let back = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(players::press(&id, command).is_ok());
            back.request_repaint();
        });
        self.pressed = Some(done);
        self.failed = false;
        ctx.request_repaint();
    }

    pub fn show(&mut self, ui: &mut Ui, rect: Rect, size: Size, editing: bool) {
        self.listen(ui.ctx());
        card(ui.painter(), rect, false);
        line(ui.painter(), rect, 20., "Player", "");
        let Some(player) = self.now.clone() else {
            let area = Rect::from_min_max(rect.min + vec2(14., 30.), rect.max - vec2(14., 10.));
            words(
                ui.painter(),
                area,
                "Nothing is playing.",
                13.,
                colors().muted,
            );
            return;
        };
        let (cover, title, artist, buttons) = parts(rect, size);
        let painter = ui.painter();
        if let Some(cover) = cover {
            match &self.cover {
                Some(texture) => {
                    eframe::egui::Image::new(texture)
                        .corner_radius(8)
                        .paint_at(ui, cover);
                }
                None => {
                    painter.rect_filled(cover, 8, colors().surface);
                    let sign = Rect::from_center_size(cover.center(), cover.size() * 0.4);
                    icons::paint(painter, sign, Icon::Audio, colors().muted, colors().muted);
                }
            }
        }
        let name = if player.title.is_empty() {
            &player.app
        } else {
            &player.title
        };
        let second = if self.failed {
            "The player did not answer."
        } else {
            &player.artist
        };
        // The medium card has its text beside the cover.
        let (align, width) = if size == Size::Medium {
            (Align2::LEFT_CENTER, rect.right() - 17. - title.x)
        } else {
            (Align2::CENTER_CENTER, rect.width() - 34.)
        };
        let ctx = painter.ctx();
        let font = fonts::font(ctx, 14., fonts::HEADING);
        short(painter, title, align, width, name, font, colors().text);
        let font = fonts::font(ctx, 12., fonts::REGULAR);
        short(painter, artist, align, width, second, font, colors().muted);
        let (icon, label) = if player.playing {
            (Icon::Pause, "Pause")
        } else {
            (Icon::Play, "Play")
        };
        let all = [
            (Icon::Back, "Previous", player.previous, Command::Previous),
            (icon, label, player.toggle, Command::Toggle),
            (Icon::Forward, "Next", player.next, Command::Next),
        ];
        for (index, (icon, label, enabled, command)) in all.into_iter().enumerate() {
            let at = buttons + vec2((index as f32 - 1.) * 48., 0.);
            let place = Rect::from_center_size(at, Vec2::splat(34.));
            let builder = UiBuilder::new()
                .max_rect(place)
                .id_salt(("player", label))
                .sense(Sense::hover());
            let mut child = ui.new_child(builder);
            if !enabled || editing {
                child.disable();
            }
            if child.put(place, Button::icon(icon, label)).clicked() {
                self.press(ui.ctx(), command);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_is_inside_its_card() {
        for kind in [Size::Small, Size::Medium, Size::Large] {
            let rect = Rect::from_min_size(pos2(10., 10.), size(kind));
            let (cover, title, artist, buttons) = parts(rect, kind);
            assert!(cover.is_none_or(|cover| rect.contains_rect(cover)));
            assert!(rect.contains(title) && rect.contains(artist));
            let row = Rect::from_center_size(buttons, vec2(34. + 2. * 48., 34.));
            assert!(rect.contains_rect(row), "{kind:?}");
        }
    }
}
