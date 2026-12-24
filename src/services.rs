//! Read-only Windows services list for the tray flyout.
#[cfg_attr(target_os = "linux", path = "linux/services.rs")]
mod native;

use std::io;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Layout, RichText, Ui};
use wiz_ui::{Button, fonts, icons::Icon};

#[derive(Default)]
pub struct Services {
    query: String,
    snapshot: Option<Vec<Service>>,
    pending: Option<Receiver<io::Result<Vec<Service>>>>,
    error: Option<String>,
    last_read: Option<Instant>,
}

impl Services {
    pub fn sample(ui: &mut Ui) {
        let rows = [
            ("Audio Endpoint Builder", "AudioEndpointBuilder"),
            ("Background Tasks Infrastructure", "BrokerInfrastructure"),
            ("Bluetooth Support Service", "bthserv"),
            ("DNS Client", "Dnscache"),
            ("Print Spooler", "Spooler"),
            ("Windows Audio", "Audiosrv"),
            ("Windows Search", "WSearch"),
        ];
        Self {
            snapshot: Some(
                rows.into_iter()
                    .enumerate()
                    .map(|(i, (display, name))| Service {
                        name: name.into(),
                        display_name: display.into(),
                        state: "Running",
                        pid: Some(1480 + i as u32 * 128),
                    })
                    .collect(),
            ),
            ..Default::default()
        }
        .draw(ui);
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.receive();
        if self.pending.is_none() && self.error.is_none() {
            if self.snapshot.is_none() {
                self.refresh(ui);
            } else if let Some(last) = self.last_read {
                let delay = Duration::from_secs(5).saturating_sub(last.elapsed());
                if delay.is_zero() {
                    self.refresh(ui);
                } else {
                    ui.ctx().request_repaint_after(delay);
                }
            }
        }
        if self.draw(ui) && !ui.ctx().will_discard() {
            self.refresh(ui);
        }
    }

    fn refresh(&mut self, ui: &Ui) {
        self.error = None;
        let (sender, receiver) = mpsc::channel();
        let ctx = ui.ctx().clone();
        let viewport = ctx.viewport_id();
        match thread::Builder::new()
            .name("shellwiz-services".into())
            .spawn(move || {
                let _ = sender.send(native::active_services());
                ctx.request_repaint_of(viewport);
            }) {
            Ok(_) => self.pending = Some(receiver),
            Err(error) => self.error = Some(format!("Could not start the service scan. {error}")),
        }
        ui.ctx().request_repaint_of(viewport);
    }

    fn receive(&mut self) {
        let Some(pending) = &self.pending else {
            return;
        };
        match pending.try_recv() {
            Ok(Ok(snapshot)) => self.snapshot = Some(snapshot),
            Ok(Err(error)) => {
                self.error = Some(format!("Could not read Windows services. {error}"))
            }
            Err(TryRecvError::Disconnected) => {
                self.error = Some("The service scan ended early. Try Refresh.".into());
            }
            Err(TryRecvError::Empty) => return,
        }
        self.pending = None;
        self.last_read = Some(Instant::now());
    }

    fn draw(&mut self, ui: &mut Ui) -> bool {
        let p = wiz_ui::palette(ui.ctx());
        let search = wiz_ui::text_edit(ui, &mut self.query)
            .hint_text("Search service names or PID")
            .desired_width(f32::INFINITY);
        let search = ui.add(search);
        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            search.request_focus();
        }

        let rows = self.snapshot.as_deref().unwrap_or_default();
        let matching = find_services(rows, &self.query);
        let refresh = ui
            .allocate_ui_with_layout(
                egui::vec2(ui.available_width(), wiz_ui::CONTROL_HEIGHT),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let refresh = ui
                        .add_enabled(
                            self.pending.is_none(),
                            Button::secondary(Icon::Refresh, "Refresh"),
                        )
                        .clicked();
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        if let Some(snapshot) = &self.snapshot {
                            ui.colored_label(
                                p.muted,
                                service_count(snapshot.len(), matching.len()),
                            );
                        }
                        if self.pending.is_some() {
                            ui.spinner();
                            if self.snapshot.is_none() {
                                ui.colored_label(p.muted, "Reading Windows services…");
                            }
                        }
                    });
                    refresh
                },
            )
            .inner;

        if let Some(error) = &self.error {
            ui.colored_label(p.muted, error);
            if self.snapshot.is_some() {
                ui.colored_label(p.muted, "Showing the last successful scan.");
            }
        }
        if self.snapshot.is_some() && matching.is_empty() {
            let message = if rows.is_empty() {
                "No active services found."
            } else {
                "No services match your search."
            };
            ui.colored_label(p.muted, message);
        } else if !matching.is_empty() {
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt("service-list")
                .auto_shrink([false, false])
                .max_height(ui.available_height());
            if search.changed() {
                scroll = scroll.vertical_scroll_offset(0.0);
            }
            scroll.show(ui, |ui| {
                for service in matching {
                    service_row(ui, service);
                }
            });
        }
        refresh
    }
}

struct Service {
    name: String,
    display_name: String,
    state: &'static str,
    pid: Option<u32>,
}

fn find_services<'a>(rows: &'a [Service], query: &str) -> Vec<&'a Service> {
    let query = query.trim().to_lowercase();
    let pid = query.parse::<u32>().ok();
    rows.iter()
        .filter(|row| {
            query.is_empty()
                || row.display_name.to_lowercase().contains(&query)
                || row.name.to_lowercase().contains(&query)
                || (pid.is_some() && row.pid == pid)
        })
        .collect()
}

fn service_count(total: usize, matching: usize) -> String {
    if matching != total {
        format!("{matching} of {total} active services")
    } else if total == 1 {
        "1 active service".into()
    } else {
        format!("{total} active services")
    }
}

fn service_row(ui: &mut Ui, service: &Service) {
    let p = wiz_ui::palette(ui.ctx());
    let id = ui.make_persistent_id(("active-service", &service.name));
    let pid = service
        .pid
        .map_or_else(|| "PID unavailable".into(), |pid| format!("PID {pid}"));
    let radius = 7;
    let row = egui::Frame::new()
        .fill(p.surface)
        .stroke(egui::Stroke::new(1.0_f32, p.line))
        .corner_radius(radius)
        .inner_margin(egui::Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(92.0, 0.0),
                        Layout::top_down(Align::Max),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.colored_label(p.text, RichText::new(service.state).size(12.0));
                            ui.colored_label(p.muted, RichText::new(&pid).size(12.0));
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(ui.available_width(), 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(
                                egui::Label::new(
                                    fonts::weight(ui.ctx(), &service.display_name, fonts::LABEL)
                                        .color(p.text),
                                )
                                .truncate()
                                .selectable(false),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&service.name).size(12.0).color(p.muted),
                                )
                                .truncate()
                                .selectable(false),
                            );
                        },
                    );
                },
            );
        });
    let response = ui.interact(
        row.response.rect,
        id,
        egui::Sense::focusable_noninteractive(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Label,
            true,
            format!(
                "{}, {}, {}, {pid}",
                service.display_name, service.name, service.state
            ),
        )
    });
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            radius,
            egui::Stroke::new(1.0_f32, p.accent),
            egui::StrokeKind::Inside,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service(display_name: &str, name: &str, pid: Option<u32>) -> Service {
        Service {
            name: name.into(),
            display_name: display_name.into(),
            state: if pid.is_some() { "Running" } else { "Starting" },
            pid,
        }
    }

    #[test]
    fn searches_both_names_and_exact_pid() {
        let rows = [
            service("Échantillon Audio", "WizAudio", Some(1223)),
            service("Example Network", "WizNet", Some(223)),
            service("Pending Example", "WizPending", None),
        ];
        assert_eq!(find_services(&rows, "  ÉCHANTILLON ")[0].name, "WizAudio");
        assert_eq!(find_services(&rows, "wIzNeT")[0].name, "WizNet");
        assert_eq!(find_services(&rows, "223").len(), 1);
        assert_eq!(find_services(&rows, "223")[0].name, "WizNet");
        assert!(find_services(&rows, "0").is_empty());
        assert_eq!(find_services(&rows, "   example").len(), 2);
        assert_eq!(find_services(&rows, "  ").len(), rows.len());
    }

    #[test]
    fn count_reports_active_total_and_filtered_matches() {
        assert_eq!(service_count(0, 0), "0 active services");
        assert_eq!(service_count(1, 1), "1 active service");
        assert_eq!(service_count(12, 12), "12 active services");
        assert_eq!(service_count(12, 0), "0 of 12 active services");
        assert_eq!(service_count(12, 4), "4 of 12 active services");
    }

    #[test]
    fn services_fit_the_flyout_with_long_names_and_many_rows() {
        for (width, height) in [(366.0, 350.0), (415.0, 440.0)] {
            let ctx = egui::Context::default();
            wiz_ui::configure(&ctx);
            let mut services = Services {
                snapshot: Some(
                    (1..=48)
                        .map(|index| {
                            service(
                                &"Synthetic Display Name ".repeat(12),
                                &format!("Wiz{}{index}", "Service".repeat(32)),
                                (index % 2 == 0).then_some(u32::MAX),
                            )
                        })
                        .collect(),
                ),
                ..Services::default()
            };
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, height),
                )),
                ..egui::RawInput::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                let bounds = ui.max_rect();
                services.show(ui);
                assert!(ui.min_rect().right() <= bounds.right() + 1.0);
                assert!(ui.min_rect().bottom() <= bounds.bottom() + 1.0);
            });
        }
    }
}
