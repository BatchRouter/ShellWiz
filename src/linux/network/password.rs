//! A typed password that is wiped after use.

use super::*;

/// A Wi-Fi password, overwritten when dropped. Never printed or logged.
pub(crate) struct Secret(pub(super) String);

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

pub(super) fn wipe(text: &mut String) {
    // Zero bytes are valid UTF-8.
    unsafe { text.as_bytes_mut() }.fill(0);
    std::hint::black_box(&*text);
    text.clear();
}

/// WPA passphrases are 8 to 63 characters, or 64 hex digits. WPA3 has no minimum.
pub(super) fn usable_password(password: &str, psk: bool) -> bool {
    match password.len() {
        0 => false,
        _ if !psk => true,
        8..=63 => true,
        64 => password.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    }
}

/// The password box under a new secured network.
#[derive(Default)]
pub(crate) struct PasswordField {
    text: RefCell<String>,
    ctx: RefCell<Option<egui::Context>>,
}

impl Drop for PasswordField {
    fn drop(&mut self) {
        // The panel can close while the box is still open.
        if let Some(ctx) = self.ctx.take() {
            self.clear(&ctx);
        }
        wipe(self.text.get_mut());
    }
}

impl PasswordField {
    const ID: &str = "wifi-password";

    pub fn clear(&self, ctx: &egui::Context) {
        wipe(&mut self.text.borrow_mut());
        let id = egui::Id::new(Self::ID);
        ctx.data_mut(|data| {
            // The text field keeps an undo history, which holds the password.
            data.remove::<egui::text_edit::TextEditState>(id);
            data.remove::<bool>(id);
        });
    }

    /// `Some(Some(_))` joins with that password, `Some(None)` cancels.
    pub fn ask(&self, ui: &mut Ui, row: &Nearby, enabled: bool) -> Option<Option<Secret>> {
        self.ctx.replace(Some(ui.ctx().clone()));
        let mut text = self.text.borrow_mut();
        // Reserve once, so typing never leaves copies behind in freed memory.
        if text.capacity() < 256 {
            text.reserve(256);
        }
        let id = egui::Id::new(Self::ID);
        // Focus the box when it opens, then leave focus alone.
        let new = ui.ctx().data(|data| data.get_temp::<bool>(id)).is_none();
        let field = ui.add(
            egui::TextEdit::singleline(&mut *text)
                .id(id)
                .password(true)
                .char_limit(64)
                .hint_text("Wi-Fi password")
                .desired_width(f32::INFINITY),
        );
        if new && !field.has_focus() {
            field.request_focus();
        }
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let usable = usable_password(&text, row.requires.psk);
        let (join, cancel) = ui
            .horizontal_wrapped(|ui| {
                (
                    ui.add_enabled(enabled && usable, Button::primary(Icon::Link, "Join"))
                        .clicked(),
                    ui.add(Button::quiet(Icon::Back, "Cancel")).clicked(),
                )
            })
            .inner;
        if new {
            // A box opened near the bottom would hide its own buttons.
            ui.scroll_to_cursor(None);
        }
        ui.ctx().data_mut(|data| data.insert_temp(id, true));
        let secret = (join || (entered && enabled && usable)).then(|| Secret(text.clone()));
        drop(text);
        if secret.is_none() && !cancel {
            return None;
        }
        self.clear(ui.ctx());
        Some(secret)
    }
}
