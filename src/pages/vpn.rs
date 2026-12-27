//! VPN connections and the system proxy.
#[path = "../linux/pages/vpn.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::Ui;
use native::{Link, Mode, Proxy, Vpn as Connection};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "vpn",
    title: "VPN & proxy",
    words: "virtual private network wireguard openvpn tunnel proxy server privacy",
    rows: &[],
    show: |ui, shown| shown.state::<Vpn>().show(ui),
};

const READ_INTERVAL: Duration = Duration::from_secs(3);

struct Read {
    list: Result<Vec<Connection>, String>,
    proxy: Option<Result<Proxy, String>>,
}

#[derive(Default)]
pub struct Vpn {
    state: Option<Read>,
    read: Job<Read>,
    last_read: Option<Instant>,
    change: Job<Result<(), String>>,
    /// What the running change is, while it runs.
    doing: &'static str,
    error: Option<String>,
    removing: Option<String>,
    /// The proxy being edited. `None` while it follows the system.
    draft: Option<Proxy>,
}

impl Vpn {
    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        if self.state.is_none() {
            return center::waiting(ui, "Reading the connections");
        }
        if self.change.busy() {
            center::waiting(ui, self.doing);
        } else if let Some(error) = &self.error {
            center::failed(ui, error);
        }
        ui.add_enabled_ui(!self.change.busy(), |ui| {
            self.vpn_card(ui);
            self.proxy_card(ui);
        });
    }

    fn update(&mut self, ui: &Ui) {
        if let Some(read) = self.read.finished() {
            self.state = Some(read);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            // An answer from before the change would show the old state.
            self.read = Job::default();
            self.last_read = None;
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, || Read {
                list: native::list(),
                proxy: native::proxy(),
            });
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn start(
        &mut self,
        ui: &Ui,
        doing: &'static str,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        self.doing = doing;
        self.error = None;
        self.change.start(ui, work);
    }

    fn vpn_card(&mut self, ui: &mut Ui) {
        let Some(list) = self.state.as_ref().map(|state| state.list.clone()) else {
            return;
        };
        settings_card(ui, "VPN", None, |ui| {
            let list = match list {
                Ok(list) => list,
                Err(error) => return center::caution(ui, &error),
            };
            if list.is_empty() {
                center::muted(ui, "No VPN has been added yet.");
            }
            for vpn in &list {
                self.connection(ui, vpn);
            }
            if ui
                .add(Button::secondary(Icon::Plus, "Add from a file"))
                .clicked()
            {
                self.start(ui, "Waiting for a file", || native::import().map(drop));
            }
        });
    }

    fn connection(&mut self, ui: &mut Ui, vpn: &Connection) {
        let detail = match vpn.link {
            Link::Off => "Not connected",
            Link::Connecting => "Connecting",
            Link::On => "Connected",
            Link::Disconnecting => "Disconnecting",
        };
        let (uuid, on) = (vpn.uuid.clone(), vpn.link != Link::Off);
        let (mut toggle, mut remove) = (false, false);
        center::row(ui, &vpn.name, detail, |ui| {
            remove = ui.add(Button::secondary(Icon::Trash, "Remove")).clicked();
            toggle = if on {
                ui.add(Button::secondary(Icon::Stop, "Disconnect"))
                    .clicked()
            } else {
                ui.add(Button::primary(Icon::Play, "Connect")).clicked()
            };
        });
        if vpn.wireguard {
            let mut automatic = vpn.automatic;
            ui.push_id(&vpn.uuid, |ui| {
                crate::desktop::switch_row(ui, "Connect automatically", &mut automatic);
            });
            if automatic != vpn.automatic {
                let uuid = uuid.clone();
                self.start(ui, "Saving. It may ask for your password.", move || {
                    native::set_automatic(&uuid, automatic)
                });
            }
        }
        if toggle {
            let uuid = uuid.clone();
            if on {
                self.start(ui, "Disconnecting", move || native::disconnect(&uuid));
            } else {
                self.start(ui, "Connecting. It may ask for a password.", move || {
                    native::connect(&uuid)
                });
            }
        }
        if remove {
            self.removing = Some(vpn.uuid.clone());
        }
        let asked = self.removing.as_ref() == Some(&vpn.uuid);
        center::question(ui, ("remove", &vpn.uuid), asked, |ui| {
            if asked {
                self.ask_remove(ui, vpn);
            }
        });
    }

    fn ask_remove(&mut self, ui: &mut Ui, vpn: &Connection) {
        let uuid = vpn.uuid.clone();
        center::warning(
            ui,
            &format!(
                "Remove {}? Its settings and saved password are lost. To use it again you need the file or the details.",
                vpn.name
            ),
        );
        ui.horizontal(|ui| {
            if ui.add(Button::primary(Icon::Trash, "Remove it")).clicked() {
                self.removing = None;
                self.start(ui, "Removing. It may ask for your password.", move || {
                    native::remove(&uuid)
                });
            }
            if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                self.removing = None;
            }
        });
    }

    fn proxy_card(&mut self, ui: &mut Ui) {
        let Some(proxy) = self.state.as_ref().and_then(|state| state.proxy.clone()) else {
            return;
        };
        settings_card(ui, "Proxy", None, |ui| {
            let saved = match proxy {
                Ok(saved) => saved,
                Err(error) => return center::caution(ui, &error),
            };
            let mut draft = self.draft.clone().unwrap_or_else(|| saved.clone());
            ui.horizontal_wrapped(|ui| {
                for (mode, name) in [
                    (Mode::None, "No proxy"),
                    (Mode::Manual, "Set by hand"),
                    (Mode::Automatic, "Automatic"),
                ] {
                    wiz_ui::radio_value(ui, &mut draft.mode, mode, name);
                }
            });
            match draft.mode {
                Mode::None => {}
                Mode::Automatic => {
                    ui.label("Address of the proxy settings");
                    field(ui, &mut draft.address, "Leave empty to find it", 360.);
                }
                Mode::Manual => {
                    for (server, name) in draft.servers.iter_mut().zip(["HTTP", "HTTPS", "SOCKS"]) {
                        ui.horizontal(|ui| {
                            ui.add_sized([60., 20.], eframe::egui::Label::new(name));
                            field(ui, &mut server.host, "Server", 240.);
                            field(ui, &mut server.port, "Port", 70.);
                        });
                    }
                    ui.label("Addresses that go around the proxy");
                    field(ui, &mut draft.exceptions, "localhost, *.local", 360.);
                }
            }
            if draft == saved {
                self.draft = None;
                return;
            }
            let problem = native::check(&draft).err();
            if let Some(problem) = problem {
                center::muted(ui, problem);
            }
            self.draft = Some(draft.clone());
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(problem.is_none(), Button::primary(Icon::Check, "Apply"))
                    .clicked()
                {
                    self.draft = None;
                    self.start(ui, "Saving", move || native::save_proxy(&draft));
                }
                if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                    self.draft = None;
                }
            });
        });
    }
}

fn field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) {
    wiz_ui::text_edit(ui, text)
        .hint_text(hint)
        .desired_width(width.min(ui.available_width()))
        .show(ui);
}
