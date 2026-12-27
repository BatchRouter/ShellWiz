//! Live notification icons belong to the desktop's Explorer instance.
//! The service browser is independent and works without Explorer.
#[cfg_attr(target_os = "linux", path = "linux/tray_art.rs")]
mod art;
#[cfg(target_os = "linux")]
#[path = "linux/tray_menu.rs"]
mod menu;
#[cfg_attr(target_os = "linux", path = "linux/tray_items.rs")]
mod uia;

mod drag;
mod order;
mod shelf;
pub(crate) use shelf::{Around, Shelf};

use std::collections::HashMap;
use std::sync::{
    Arc,
    mpsc::{self, Receiver, TryRecvError},
};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, Rect, Sense, Ui, WidgetInfo, WidgetType, pos2, vec2,
};
use wiz_ui::{Button, Icon, fonts, icons};

use crate::{
    Action, desktop,
    services::Services,
    sunset::{self, NativeIcon},
    tray,
};

const REFRESH: Duration = Duration::from_secs(5);

struct Tile {
    /// What its place on the bar or in the panel is remembered by.
    id: String,
    art: Option<Arc<egui::ColorImage>>,
    target: Option<uia::Key>,
    name: String,
    image: Option<NativeIcon>,
    sunset_id: Option<&'static str>,
    enabled: bool,
}

enum Reply {
    Icons(Result<Vec<(uia::Item, art::Artwork)>, String>),
    Activated(Result<(), String>),
    /// Linux apps publish their menus for the tray to draw.
    #[cfg(target_os = "linux")]
    Menu(menu::Menu),
}

fn discover() -> Reply {
    Reply::Icons(uia::read().map(|items| {
        #[cfg(windows)]
        let pictures = art::icons(
            &items
                .iter()
                .map(|item| item.name.clone())
                .collect::<Vec<_>>(),
        );
        #[cfg(target_os = "linux")]
        let pictures = art::icons(&items);
        items.into_iter().zip(pictures).collect()
    }))
}

#[cfg(windows)]
fn activate(key: uia::Key, context: bool) -> Reply {
    Reply::Activated(uia::act(&key, context))
}

#[cfg(target_os = "linux")]
fn activate(key: uia::Key, context: bool) -> Reply {
    match uia::act(&key, context) {
        Ok(Some(menu)) => Reply::Menu(menu),
        Ok(None) => Reply::Activated(Ok(())),
        Err(message) => Reply::Activated(Err(message)),
    }
}

/// Connects the tray when the taskbar starts, so that apps can find it.
#[cfg(target_os = "linux")]
pub fn start(ctx: &egui::Context) {
    uia::start(ctx);
}

#[derive(Default)]
pub struct Flyout {
    services_tab: bool,
    services: Services,
    items: Vec<Tile>,
    scan: Option<Receiver<Reply>>,
    activation: Option<Receiver<Reply>>,
    last_scan: Option<Instant>,
    error: Option<String>,
    /// The open app menu, with the levels above it.
    #[cfg(target_os = "linux")]
    menus: Vec<menu::Menu>,
    #[cfg(target_os = "linux")]
    seen: u64,
}

/// A click, or a right click, on an icon.
fn pass_on(ui: &Ui, key: uia::Key, context: bool) -> Receiver<Reply> {
    #[cfg(target_os = "linux")]
    uia::remember_pointer(ui.ctx());
    run(ui, move || activate(key, context))
}

fn run(ui: &Ui, work: impl FnOnce() -> Reply + Send + 'static) -> Receiver<Reply> {
    let (tx, rx) = mpsc::channel();
    let ctx = ui.ctx().clone();
    let viewport = ctx.viewport_id();
    // A disconnected receiver also covers failure to create a worker. No
    // automation objects or app-owned windows cross into the paint thread.
    let _ = std::thread::Builder::new()
        .name("tray-apps".into())
        .spawn(move || {
            let _ = tx.send(work());
            ctx.request_repaint_of(viewport);
        });
    ui.ctx().request_repaint();
    rx
}

fn receive(slot: &mut Option<Receiver<Reply>>) -> Option<Reply> {
    let reply = match slot.as_ref()?.try_recv() {
        Ok(reply) => reply,
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => {
            Reply::Icons(Err("Unable to read tray apps. Try Refresh.".into()))
        }
    };
    *slot = None;
    Some(reply)
}

/// A second icon with the same id gets a place of its own.
fn numbered(id: String, seen: &mut HashMap<String, usize>) -> String {
    let count = seen.entry(id.clone()).or_default();
    *count += 1;
    if *count == 1 {
        id
    } else {
        format!("{id} {count}")
    }
}

fn tiles_of(entries: Vec<(uia::Item, art::Artwork)>) -> Vec<Tile> {
    let mut seen = HashMap::new();
    entries
        .into_iter()
        .map(|(item, icon)| {
            #[cfg(target_os = "linux")]
            let id = item.id.clone();
            #[cfg(not(target_os = "linux"))]
            let id = String::new();
            let id = if id.is_empty() { item.name.clone() } else { id };
            let art = icon.image.map(Arc::new);
            Tile {
                id: numbered(id, &mut seen),
                target: Some(item.key),
                name: item.name,
                sunset_id: icon.sunset_id,
                image: art.clone().map(NativeIcon::new),
                art,
                enabled: item.enabled,
            }
        })
        .collect()
}

impl Flyout {
    fn poll(&mut self, shelf: &mut Shelf) -> Option<Action> {
        #[cfg(target_os = "linux")]
        self.menus.extend(shelf.menu.take());
        self.error = shelf.error.take().or(self.error.take());
        for reply in [receive(&mut self.scan), receive(&mut self.activation)]
            .into_iter()
            .flatten()
        {
            match reply {
                Reply::Icons(Ok(entries)) => {
                    self.last_scan = Some(Instant::now());
                    self.items = tiles_of(entries);
                    shelf.learn(&self.items);
                }
                Reply::Icons(Err(message)) => {
                    self.last_scan = Some(Instant::now());
                    self.error = Some(message);
                    self.items.clear();
                }
                Reply::Activated(Ok(())) => return Some(Action::Dismiss),
                Reply::Activated(Err(message)) => self.error = Some(message),
                #[cfg(target_os = "linux")]
                Reply::Menu(menu) => self.menus.push(menu),
            }
        }
        None
    }

    /// The panel on its own, without a bar to drag icons to.
    #[cfg(test)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        shared: bool,
        capture: bool,
        sunset: bool,
    ) -> Option<Action> {
        self.show_beside(ui, shared, capture, sunset, &mut Shelf::default())
    }

    pub(crate) fn show_beside(
        &mut self,
        ui: &mut Ui,
        shared: bool,
        capture: bool,
        sunset: bool,
        shelf: &mut Shelf,
    ) -> Option<Action> {
        let shared = shared || capture;
        if let Some(action) = self.poll(shelf) {
            return Some(action);
        }
        let bounds = ui.max_rect();
        let footer = bounds.bottom() - 54.;
        tray::draw_surface(ui.painter(), bounds);
        let x = bounds.left() + 14.;
        let y = bounds.top() + 13.;
        let width = bounds.width() - 28.;
        let tab_width = ((width - 51.) / 2.).min(151.);
        let first = Rect::from_min_size(pos2(x, y), vec2(tab_width, 34.));
        let second = first.translate(vec2(tab_width + 7., 0.));
        if desktop::place(
            ui,
            first,
            Align::Min,
            Button::tab(!self.services_tab, Icon::Grid, "Tray apps"),
        ) {
            self.services_tab = false;
        }
        if desktop::place(
            ui,
            second,
            Align::Min,
            Button::tab(self.services_tab, Icon::List, "Services"),
        ) {
            self.services_tab = true;
        }
        let close = Rect::from_min_size(pos2(bounds.right() - 47., y), vec2(34., 34.));
        let color = wiz_ui::palette(ui.ctx()).muted;
        let dismiss = tray::button(ui, close, "close-tray", "Close");
        icons::paint(ui.painter(), close.shrink(8.), Icon::Close, color, color);
        if dismiss.clicked() {
            return Some(Action::Dismiss);
        }
        let body = Rect::from_min_max(pos2(x, y + 46.), pos2(x + width, footer - 9.));
        let mut content = crate::region(ui, body, "tray-content");
        if self.services_tab {
            if capture {
                Services::sample(&mut content);
            } else {
                self.services.show(&mut content);
            }
        } else {
            self.apps(&mut content, shared, capture, sunset, shelf);
        }
        let left = Rect::from_min_size(pos2(x, footer + 10.), vec2(166., 34.));
        if desktop::place(
            ui,
            left,
            Align::Min,
            Button::quiet(Icon::Application, "Desktop shortcuts"),
        ) {
            return Some(Action::Shortcuts);
        }
        let right = Rect::from_min_size(pos2(x + width - 146., footer + 10.), vec2(146., 34.));
        if cfg!(windows)
            && shared
            && desktop::place(
                ui,
                right,
                Align::Max,
                Button::quiet(Icon::More, "Windows tray"),
            )
        {
            return Some(Action::WindowsTray);
        }
        None
    }

    fn apps(&mut self, ui: &mut Ui, shared: bool, capture: bool, sunset: bool, shelf: &mut Shelf) {
        if capture && self.items.is_empty() {
            self.items = sample_icons();
        }
        #[cfg(target_os = "linux")]
        if !self.menus.is_empty() {
            return self.menu(ui);
        }
        let p = wiz_ui::palette(ui.ctx());
        let waiting = self.scan.is_some() || self.activation.is_some();
        let refresh = ui
            .horizontal(|ui| {
                let count = self.items.len();
                let summary = if self.activation.is_some() {
                    "Opening tray app…".into()
                } else if self.last_scan.is_none() && !capture {
                    "Reading tray apps…".into()
                } else if count == 1 {
                    "1 tray icon".into()
                } else {
                    format!("{count} tray icons")
                };
                ui.label(
                    fonts::weight(ui.ctx(), summary, fonts::LABEL)
                        .size(14.)
                        .color(p.text),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled(
                        !waiting,
                        wiz_ui::Button::secondary(Icon::Refresh, "Refresh"),
                    )
                    .clicked()
                })
                .inner
            })
            .inner;
        if !capture && !waiting && !ui.ctx().will_discard() {
            let delay = self.last_scan.map_or(Duration::ZERO, |last| {
                REFRESH.saturating_sub(last.elapsed())
            });
            // Linux apps report changes, so those show without waiting.
            #[cfg(target_os = "linux")]
            let delay = if self.seen == uia::generation() {
                delay
            } else {
                self.seen = uia::generation();
                Duration::ZERO
            };
            if refresh || delay.is_zero() {
                self.error = None;
                self.scan = Some(run(ui, discover));
            } else {
                ui.ctx().request_repaint_after(delay);
            }
        }
        if let Some(message) = &self.error {
            ui.colored_label(p.muted, message);
        }
        if self.items.is_empty() {
            if self.scan.is_some() {
                ui.spinner();
            } else if cfg!(not(windows)) {
                ui.colored_label(
                    p.muted,
                    "No running app has a tray icon. Select Services to see active services.",
                );
            } else if shared {
                ui.colored_label(p.muted, "No tray icons found. Open Windows tray, expand the hidden icons once, then try Refresh.");
            } else {
                ui.colored_label(p.muted, "No Windows tray icons on this desktop. Select Services to see active Windows services.");
            }
            return;
        }
        ui.colored_label(
            p.muted,
            if cfg!(target_os = "linux") {
                "Click to open, right-click for the menu, drag to move."
            } else {
                "Click an app to open it. Right-click for its menu."
            },
        );
        ui.add_space(3.);
        let requested = self.list(ui, sunset, shelf);
        if let Some((key, context)) = requested
            && !ui.ctx().will_discard()
        {
            self.error = None;
            self.activation = Some(pass_on(ui, key, context));
        }
    }

    /// The icons behind the arrow, with a gap where the one in the hand would
    /// go. Returns the icon that was clicked.
    fn list(&mut self, ui: &mut Ui, sunset: bool, shelf: &mut Shelf) -> Option<(uia::Key, bool)> {
        let interactive = self.activation.is_none();
        let (_, hidden) = shelf.arrange(&self.items);
        let lifted = shelf.lifted_id().map(str::to_owned);
        let mut cells: Vec<Option<usize>> = hidden
            .into_iter()
            .filter(|&at| Some(self.items[at].id.as_str()) != lifted.as_deref())
            .map(Some)
            .collect();
        let others = cells.len();
        if let Some(drag::Goal::Hidden(at)) = shelf.goal() {
            cells.insert(at.min(others), None);
        }
        let mut requested = None;
        let mut press = None;
        let mut grid = None;
        egui::ScrollArea::vertical()
            .id_salt("tray-app-list")
            .auto_shrink([false, false])
            // A drag moves an icon and not the list.
            .scroll_source(egui::scroll_area::ScrollSource {
                drag: !cfg!(target_os = "linux"),
                ..Default::default()
            })
            .show(ui, |ui| {
                let columns = if ui.available_width() >= 302. { 2 } else { 1 };
                let gap = 6.;
                let width =
                    ((ui.available_width() - gap * (columns - 1) as f32) / columns as f32).floor();
                let pitch = vec2(width + gap, 37. + gap);
                let lines = cells.len().div_ceil(columns);
                let height = (lines as f32 * pitch.y - gap).max(0.);
                let size = vec2(ui.available_width(), height);
                let (area, _) = ui.allocate_exact_size(size, Sense::hover());
                grid = Some(drag::Grid {
                    zone: ui.clip_rect(),
                    first: area.min,
                    pitch,
                    columns,
                    others,
                });
                for (cell, at) in cells.iter().enumerate() {
                    let Some(tile) = at.map(|at| &self.items[at]) else {
                        continue;
                    };
                    let place = vec2((cell % columns) as f32, (cell / columns) as f32) * pitch;
                    let slide = |axis: &str, goal: f32| {
                        let id = ("tray tile", axis, &tile.id);
                        wiz_ui::motion::number(ui.ctx(), id, goal, wiz_ui::motion::Speed::Large)
                    };
                    let place = vec2(slide("x", place.x), slide("y", place.y));
                    let rect = Rect::from_min_size(area.min + place, vec2(width, 37.));
                    if let Some(context) = tile.show(ui, rect, interactive, sunset, &mut press)
                        && !shelf.moving()
                        && let Some(target) = tile.target.clone()
                    {
                        requested = Some((target, context));
                    }
                }
            });
        if let Some((id, origin, middle)) = press
            && let Some(tile) = self.items.iter().find(|tile| tile.id == id)
        {
            shelf.press(tile, origin, middle);
        }
        shelf.set_grid(grid);
        requested
    }

    #[cfg(target_os = "linux")]
    fn menu(&mut self, ui: &mut Ui) {
        let Some(open) = self.menus.last() else {
            return;
        };
        if let Some(message) = &self.error {
            ui.colored_label(wiz_ui::palette(ui.ctx()).muted, message);
        }
        let Some(choice) = open.show(ui, self.activation.is_none()) else {
            return;
        };
        if ui.ctx().will_discard() {
            return;
        }
        let key = open.key.clone();
        self.error = None;
        match choice {
            menu::Choice::Back => {
                self.menus.pop();
            }
            menu::Choice::Open(id, title) => {
                self.activation = Some(run(ui, move || match uia::menu(&key, id) {
                    Ok(menu) => Reply::Menu(menu::Menu { title, ..menu }),
                    Err(message) => Reply::Activated(Err(message)),
                }));
            }
            menu::Choice::Click(id) => {
                self.activation = Some(run(ui, move || Reply::Activated(uia::click(&key, id))));
            }
        }
        ui.ctx().request_repaint();
    }

    pub fn sample_services(&mut self) {
        self.services_tab = true;
    }
}

impl Tile {
    /// Another one like it, for the bar.
    fn copy(&self) -> Self {
        Self {
            id: self.id.clone(),
            target: self.target.clone(),
            name: self.name.clone(),
            image: self.art.clone().map(NativeIcon::new),
            art: self.art.clone(),
            sunset_id: self.sunset_id,
            enabled: self.enabled,
        }
    }

    /// The picture of the app, or the first letter of its name.
    fn paint_icon(&self, painter: &egui::Painter, icon: Rect, sunset: bool) {
        let painted =
            sunset && sunset::paint_sunset_app(painter, icon, self.sunset_id, self.image.as_ref());
        if !painted && let Some(image) = &self.image {
            image.paint_tray_snapshot(painter, icon);
        } else if !painted {
            let letter = self
                .name
                .chars()
                .find(|c| c.is_alphanumeric())
                .unwrap_or('?');
            let colors = [
                Color32::from_rgb(93, 200, 224),
                Color32::from_rgb(250, 173, 124),
                Color32::from_rgb(181, 166, 247),
                Color32::from_rgb(104, 217, 178),
                Color32::from_rgb(253, 153, 176),
                Color32::from_rgb(238, 207, 112),
            ];
            painter.rect_filled(icon, 7, colors[letter as usize % colors.len()]);
            painter.text(
                icon.center(),
                Align2::CENTER_CENTER,
                letter.to_uppercase(),
                fonts::font(painter.ctx(), 13., fonts::HEADING),
                Color32::from_rgb(25, 27, 36),
            );
        }
    }

    fn show(
        &self,
        ui: &Ui,
        rect: Rect,
        interactive: bool,
        sunset: bool,
        press: &mut Option<(String, egui::Pos2, egui::Pos2)>,
    ) -> Option<bool> {
        let p = wiz_ui::palette(ui.ctx());
        let enabled = self.enabled && interactive;
        let id = ui.make_persistent_id(("tray-icon", &self.target, &self.name));
        let res = ui.interact(
            rect,
            id,
            if enabled {
                Sense::click_and_drag()
            } else {
                Sense::hover()
            },
        );
        res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, &self.name));
        if res.is_pointer_button_down_on()
            && let Some(origin) = ui.input(|input| {
                let primary = input.pointer.primary_down();
                input.pointer.press_origin().filter(|_| primary)
            })
        {
            *press = Some((self.id.clone(), origin, rect.left_center() + vec2(20., 0.)));
        }
        let res = res.on_hover_text(&self.name);
        let painter = ui.painter();
        painter.rect_filled(
            rect,
            8,
            if enabled && (res.hovered() || res.has_focus()) {
                p.hover
            } else {
                p.surface
            },
        );
        if res.has_focus() {
            painter.rect_stroke(
                rect,
                8,
                egui::Stroke::new(1.0_f32, p.accent),
                egui::StrokeKind::Inside,
            );
        }

        let name = self.name.trim().lines().next().unwrap_or_default();
        let icon = Rect::from_center_size(rect.left_center() + vec2(20., 0.), vec2(23., 23.));
        self.paint_icon(painter, icon, sunset);
        let mut job = egui::text::LayoutJob::simple_singleline(
            name.into(),
            fonts::font(ui.ctx(), 13., fonts::LABEL),
            if self.enabled { p.text } else { p.muted },
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.width() - 48.).max(1.));
        let galley = painter.layout_job(job);
        painter.galley(
            rect.left_center() + vec2(39., -galley.size().y / 2.),
            galley,
            p.text,
        );
        if enabled && res.secondary_clicked() {
            Some(true)
        } else if enabled && res.clicked() {
            Some(false)
        } else {
            None
        }
    }
}

fn sample_icons() -> Vec<Tile> {
    [
        "Windows Security",
        "Audio manager",
        "OneDrive",
        "Bluetooth devices",
        "FileWiz",
        "Battery monitor",
        "Microsoft Edge",
        "Screen recorder",
        "Terminal",
        "Display control",
        "Task Manager",
        "Calendar",
        "VPN",
        "Media Player",
        "Phone Link",
        "Backup and sync",
        "Print queue",
    ]
    .into_iter()
    .map(|name| Tile {
        id: name.into(),
        art: None,
        name: name.into(),
        image: None,
        sunset_id: wiz_icons::identity::app(name),
        target: None,
        enabled: true,
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_icons_of_one_app_have_places_of_their_own() {
        let mut seen = HashMap::new();
        let ids = ["mail", "chat", "chat", "mail", "chat"];
        let ids = ids.map(|id| numbered(id.to_owned(), &mut seen));
        assert_eq!(ids, ["mail", "chat", "chat 2", "mail 2", "chat 3"]);
    }

    #[test]
    #[ignore = "read-only count of the live notification icons and local artwork"]
    fn live_icons_and_artwork() {
        let Reply::Icons(Ok(entries)) = discover() else {
            panic!("Windows tray unavailable")
        };
        let artwork = entries
            .iter()
            .filter(|(_, picture)| picture.image.is_some())
            .count();
        println!(
            "{} live tray items, {artwork} matching cached images",
            entries.len()
        );
        assert_eq!(
            entries.len(),
            entries
                .iter()
                .map(|(item, _)| &item.key)
                .collect::<std::collections::HashSet<_>>()
                .len()
        );
    }

    #[test]
    fn empty_or_unavailable_tray_still_exposes_services() {
        let ctx = egui::Context::default();
        wiz_ui::configure(&ctx);
        for result in [Ok(vec![]), Err("Offline".to_owned())] {
            let (tx, rx) = mpsc::channel();
            tx.send(Reply::Icons(result)).unwrap();
            let mut view = Flyout {
                items: sample_icons(),
                scan: Some(rx),
                ..Default::default()
            };
            let _ = ctx.run_ui(Default::default(), |ui| {
                assert!(view.show(ui, false, false, true).is_none());
                assert!(view.items.is_empty());
                assert!(view.last_scan.is_some() && view.scan.is_none());
                view.services_tab = true;
                assert!(view.show(ui, false, true, true).is_none());
            });
        }
    }
}
