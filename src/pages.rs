//! The control panel pages that change the system itself.
//!
//! Each page keeps its drawing apart from the `native` module that talks to
//! the system, so another system only needs its own `native`.
mod accounts;
mod apps;
mod background;
mod backup;
mod batteries;
mod bluetooth;
mod connections;
mod date_time;
mod firewall;
mod greeter;
mod language;
mod layouts;
mod lock_screen;
mod look;
mod monitors;
mod notifications;
mod options;
mod printers;
mod shortcuts;
mod sound_devices;
mod updates;
mod vpn;

use eframe::egui::Ui;

#[derive(Default)]
pub struct Pages {
    accounts: accounts::Accounts,
    apps: apps::Apps,
    pub background: background::Background,
    backup: backup::Backup,
    batteries: batteries::Batteries,
    bluetooth: bluetooth::Bluetooth,
    pub connections: connections::Connections,
    pub date_time: date_time::DateTime,
    firewall: firewall::Firewall,
    greeter: greeter::Greeter,
    language: language::Language,
    pub layouts: layouts::Layouts,
    lock_screen: lock_screen::LockScreen,
    pub look: look::Look,
    pub monitors: monitors::Monitors,
    notifications: notifications::Notifications,
    pub options: options::Options,
    printers: printers::Printers,
    pub shortcuts: shortcuts::Shortcuts,
    pub sound_devices: sound_devices::SoundDevices,
    updates: updates::Updates,
    vpn: vpn::Vpn,
}

impl Pages {
    pub fn show(&mut self, ui: &mut Ui, id: &'static str) {
        match id {
            "accounts" => self.accounts.show(ui),
            "apps" => self.apps.show(ui),
            "backup" => self.backup.show(ui),
            "bluetooth" => self.bluetooth.show(ui),
            "firewall" => self.firewall.show(ui),
            "greeter" => self.greeter.show(ui),
            "language" => self.language.show(ui),
            "lock" => self.lock_screen.show(ui),
            "gestures" => {
                self.options
                    .page(ui, id, "This computer has no touchpad or touchscreen.")
            }
            "notifications" => {
                self.notifications.show(ui);
                self.options.show(ui, id);
            }
            "power" => {
                self.batteries.show(ui);
                self.options.show(ui, id);
            }
            "printers" => self.printers.show(ui),
            "updates" => self.updates.show(ui),
            "vpn" => self.vpn.show(ui),
            _ => self
                .options
                .page(ui, id, "This desktop does not have these settings."),
        }
    }
}
