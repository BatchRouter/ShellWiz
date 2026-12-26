//! The person's own account and the other accounts, for a system that changes
//! them in pages of its own.
#[path = "../../windows/pages/accounts.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{ColorImage, Image, TextureHandle, TextureOptions, Ui, vec2};
use native::{Account, Status};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "accounts",
    title: "Accounts",
    words: "user name picture password administrator sign-in login family add",
    rows: &[],
    show: |ui, shown| shown.state::<Accounts>().show(ui),
};

const READ_INTERVAL: Duration = Duration::from_secs(10);
const PICTURE: f32 = 32.;

#[derive(Default)]
pub struct Accounts {
    status: Option<Result<Status, String>>,
    read: Job<Result<Status, String>>,
    last_read: Option<Instant>,
    open: Job<Result<(), String>>,
    error: Option<String>,
    picture: Option<TextureHandle>,
}

impl Accounts {
    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let status = match &self.status {
            Some(Ok(status)) => status.clone(),
            Some(Err(error)) => return center::muted(ui, error),
            None => return center::waiting(ui, "Reading the accounts"),
        };
        if let Some(error) = &self.error {
            center::warning(ui, error);
        }
        let mut open = None;
        self.own(ui, &status, &mut open);
        others(ui, &status.others);
        settings_card(ui, "Add an account", None, |ui| {
            if button(ui, Icon::Plus, "New account") {
                open = Some(native::Elsewhere::Others);
            }
        });
        if let Some(page) = open {
            self.error = None;
            self.open.start(ui, move || native::open(page));
        }
    }

    fn update(&mut self, ui: &Ui) {
        if let Some(status) = self.read.finished() {
            if let Ok(status) = &status
                && self.picture.is_none()
            {
                self.picture = status.picture.as_ref().map(|(pixels, size)| {
                    let image = ColorImage::from_rgba_unmultiplied(*size, pixels);
                    ui.ctx()
                        .load_texture("own picture", image, TextureOptions::LINEAR)
                });
            }
            self.status = Some(status);
        }
        if let Some(result) = self.open.finished() {
            self.error = result.err();
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::read);
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn own(&self, ui: &mut Ui, status: &Status, open: &mut Option<native::Elsewhere>) {
        settings_card(ui, "Your account", None, |ui| {
            let me = &status.me;
            ui.horizontal(|ui| {
                let size = vec2(PICTURE, PICTURE);
                match &self.picture {
                    Some(picture) => {
                        let image = Image::new(picture).fit_to_exact_size(size);
                        ui.add(image.corner_radius(16));
                    }
                    None => {
                        ui.add_space(PICTURE + ui.spacing().item_spacing.x);
                    }
                }
                center::row(ui, me.title(), &me.name, |_| {});
            });
            center::row(ui, "Account type", "", |ui| ui.label(type_name(me.admin)));
            if let Some(kind) = me.kind() {
                center::row(ui, "Signs in with", "", |ui| ui.label(kind));
            }
            ui.horizontal_wrapped(|ui| {
                if button(ui, Icon::Image, "Name and picture") {
                    *open = Some(native::Elsewhere::Own);
                }
                if button(ui, Icon::Lock, "Password and sign-in options") {
                    *open = Some(native::Elsewhere::SignIn);
                }
            });
        });
    }
}

fn others(ui: &mut Ui, accounts: &[Account]) {
    if accounts.is_empty() {
        return;
    }
    settings_card(ui, "Other accounts", None, |ui| {
        for account in accounts {
            let detail = format!("{}, {}", account.name, type_name(account.admin));
            center::row(ui, account.title(), &detail, |ui| {
                if let Some(kind) = account.kind() {
                    ui.label(kind);
                }
            });
        }
    });
}

fn button(ui: &mut Ui, icon: Icon, label: &str) -> bool {
    ui.add(Button::secondary(icon, label)).clicked()
}

fn type_name(admin: bool) -> &'static str {
    if admin { "Administrator" } else { "Standard" }
}
