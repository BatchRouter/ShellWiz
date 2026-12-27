//! Wi-Fi, cables and the details of a connection.
use super::Shown;
use eframe::egui::Ui;

pub const PAGE: super::Page = super::Page {
    id: "network",
    title: "Network",
    words: "wifi wi-fi wireless ethernet internet connection ip address adapter signal lan connect",
    rows: if cfg!(target_os = "linux") {
        &["Wi-Fi", "Airplane mode", "Count data used"]
    } else {
        &[]
    },
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    #[cfg(target_os = "linux")]
    {
        let connections = shown.state::<super::connections::Connections>();
        connections.switches(ui);
        if connections.take_radios_changed() {
            shown.views.radios_changed();
        }
    }
    shown.views.show(ui, shown.id);
    #[cfg(target_os = "linux")]
    {
        let company = shown.views.wanted_company();
        let connections = shown.state::<super::connections::Connections>();
        if let Some(ssid) = company {
            connections.join_company(ui, ssid);
        }
        connections.show(ui);
        let mut counting = shown.model.appearance.count_data;
        shown
            .state::<super::data_used::Card>()
            .show(ui, &mut counting);
        shown.model.appearance.count_data = counting;
    }
}
