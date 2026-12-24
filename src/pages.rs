//! The control panel pages that change the system itself.
//!
//! Each page keeps its drawing apart from the `native` module that talks to
//! the system, so another system only needs its own `native`.
mod accounts;
mod apps;
mod background;
mod backup;
mod bluetooth;
mod date_time;
mod firewall;
mod language;
mod layouts;
mod lock_screen;
mod look;
mod notifications;
mod printers;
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
    bluetooth: bluetooth::Bluetooth,
    pub date_time: date_time::DateTime,
    firewall: firewall::Firewall,
    language: language::Language,
    pub layouts: layouts::Layouts,
    lock_screen: lock_screen::LockScreen,
    pub look: look::Look,
    notifications: notifications::Notifications,
    printers: printers::Printers,
    pub sound_devices: sound_devices::SoundDevices,
    updates: updates::Updates,
    vpn: vpn::Vpn,
}

impl Pages {
    pub fn show(&mut self, ui: &mut Ui, id: &str) {
        match id {
            "accounts" => self.accounts.show(ui),
            "apps" => self.apps.show(ui),
            "backup" => self.backup.show(ui),
            "bluetooth" => self.bluetooth.show(ui),
            "firewall" => self.firewall.show(ui),
            "language" => self.language.show(ui),
            "lock" => self.lock_screen.show(ui),
            "notifications" => self.notifications.show(ui),
            "printers" => self.printers.show(ui),
            "updates" => self.updates.show(ui),
            "vpn" => self.vpn.show(ui),
            _ => {}
        }
    }
}
