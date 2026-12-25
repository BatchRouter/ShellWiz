//! The tray icons that were dragged onto the bar, and the moving of all of them
//! between the bar and the panel.
use super::*;
use drag::{Drag, Goal, Grid, Row, goal};
use eframe::egui::{Context, Id, Key, LayerId, Modifiers, Order as Layer, Painter, Pos2};
use order::Order;
use wiz_ui::motion::{self, Speed};

/// From one tray icon on the bar to the next.
const PITCH: f32 = 32.0;
const ICON: f32 = 20.0;
const FILE: &str = "tray-order.json";

/// What a frame of the bar knows.
#[derive(Clone, Copy)]
pub(crate) struct Around {
    pub(crate) arrow: Rect,
    pub(crate) surface: Rect,
    /// The bar is a column, and the icons stand above the arrow.
    pub(crate) vertical: bool,
    pub(crate) open: bool,
    pub(crate) panel_closed: bool,
    pub(crate) active: isize,
    pub(crate) sunset: bool,
}

#[derive(Default)]
pub(crate) struct Shelf {
    order: Order,
    loading: Option<Receiver<Order>>,
    loaded: bool,
    saving: Option<Receiver<bool>>,
    /// Every icon that is there now.
    tiles: Vec<Tile>,
    scan: Option<Receiver<Reply>>,
    activation: Option<Receiver<Reply>>,
    #[cfg(target_os = "linux")]
    seen: Option<u64>,
    drag: Drag,
    row: Option<Row>,
    /// Where the panel showed its icons in the last frame.
    grid: Option<Grid>,
    /// The window that gets the keys back after a drag.
    before: isize,
    /// An app menu and an error for the panel to show.
    #[cfg(target_os = "linux")]
    pub(super) menu: Option<menu::Menu>,
    pub(super) error: Option<String>,
}

fn order_file() -> Option<std::path::PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join(FILE))
}

fn read_order() -> Order {
    order_file()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn write_order(order: &Order) -> bool {
    #[cfg(target_os = "linux")]
    if let Some(path) = order_file()
        && let Ok(bytes) = serde_json::to_vec_pretty(order)
    {
        return crate::widgets::replace(&path, &bytes).is_ok();
    }
    let _ = order;
    false
}

impl Shelf {
    /// Whether an icon is in the hand. Escape is for giving that up.
    pub(crate) fn moving(&self) -> bool {
        self.drag.moving()
    }

    pub(super) fn arrange(&self, tiles: &[Tile]) -> (Vec<usize>, Vec<usize>) {
        let ids: Vec<&str> = tiles.iter().map(|tile| tile.id.as_str()).collect();
        self.order.arrange(&ids)
    }

    /// The panel has read the icons anew.
    pub(super) fn learn(&mut self, tiles: &[Tile]) {
        self.tiles = tiles.iter().map(Tile::copy).collect();
    }

    /// Takes in what has arrived. The action opens the panel where an app has
    /// something to show there.
    fn poll(&mut self, ui: &Ui, around: Around) -> Option<Action> {
        // Tests draw the bar without asking this computer anything.
        if cfg!(test) || !cfg!(target_os = "linux") {
            return None;
        }
        if !self.loaded && self.loading.is_none() {
            let (tx, rx) = mpsc::channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(read_order());
                ctx.request_repaint();
            });
            self.loading = Some(rx);
        }
        if let Some(order) = self.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.order = order;
            self.loaded = true;
            self.loading = None;
        }
        if let Some(saved) = self.saving.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.saving = None;
            if !saved {
                self.error = Some("The new order could not be saved.".into());
            }
        }
        if let Some(Reply::Icons(Ok(entries))) = receive(&mut self.scan) {
            self.tiles = tiles_of(entries);
        }
        #[cfg(target_os = "linux")]
        if self.scan.is_none() && !self.order.empty_bar() {
            let now = uia::generation();
            if self.seen != Some(now) {
                self.seen = Some(now);
                self.scan = Some(run(ui, discover));
            }
        }
        match receive(&mut self.activation)? {
            Reply::Activated(Ok(())) => (!around.panel_closed).then_some(Action::Dismiss),
            Reply::Activated(Err(message)) => {
                self.error = Some(message);
                (!around.open).then_some(Action::TrayApps)
            }
            #[cfg(target_os = "linux")]
            Reply::Menu(menu) => {
                self.menu = Some(menu);
                (!around.open).then_some(Action::TrayApps)
            }
            Reply::Icons(_) => None,
        }
    }

    /// Follows the hand, and moves the icon when it was let go.
    fn follow(&mut self, ui: &Ui, around: Around) {
        let held = self.drag.moving();
        let (pointer, down, escape) = ui.input_mut(|input| {
            (
                input.pointer.latest_pos(),
                input.pointer.primary_down(),
                held && input.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        let grid = self.grid.take();
        if let Some((id, point)) = self.drag.update(pointer, down, escape)
            && let Some(goal) = goal(point, self.row, grid)
        {
            self.drop_at(ui.ctx(), &id, goal);
        }
        self.grid = grid;
        // The bar has no keys of its own, so it takes them for Escape.
        match (held, self.drag.moving()) {
            (false, true) if around.panel_closed => {
                self.before = around.active;
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            (true, false) if self.before != 0 => {
                crate::native::focus(std::mem::take(&mut self.before));
            }
            _ => {}
        }
    }

    fn drop_at(&mut self, ctx: &Context, id: &str, goal: Goal) {
        let (bar, hidden) = self.arrange(&self.tiles);
        let (list, on_bar, at) = match goal {
            Goal::Bar(at) => (bar, true, at),
            Goal::Hidden(at) => (hidden, false, at),
        };
        let ids: Vec<&str> = self.tiles.iter().map(|tile| tile.id.as_str()).collect();
        let before = list
            .into_iter()
            .map(|index| ids[index])
            .filter(|&other| other != id)
            .nth(at);
        let old = self.order.clone();
        self.order.put(&ids, id, on_bar, before);
        if self.order != old && !cfg!(test) {
            let (tx, rx) = mpsc::channel();
            let order = self.order.clone();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(write_order(&order));
                ctx.request_repaint();
            });
            self.saving = Some(rx);
        }
    }

    /// Where the icon in the hand would go, if it were let go now.
    pub(super) fn goal(&self) -> Option<Goal> {
        goal(self.drag.lifted()?.pointer, self.row, self.grid)
    }

    pub(super) fn lifted_id(&self) -> Option<&str> {
        self.drag.lifted().map(|held| held.id.as_str())
    }

    pub(super) fn press(&mut self, tile: &Tile, origin: Pos2, middle: Pos2) {
        if cfg!(target_os = "linux") {
            self.drag.press(&tile.id, origin, middle);
        }
    }

    pub(super) fn set_grid(&mut self, grid: Option<Grid>) {
        self.grid = grid;
    }

    /// Takes in the news, and returns the room that the icons take on the bar.
    pub(crate) fn begin(&mut self, ui: &Ui, around: Around) -> (f32, Option<Action>) {
        let action = self.poll(ui, around);
        self.follow(ui, around);
        let (bar, _) = self.arrange(&self.tiles);
        let lifted = self.lifted_id();
        let others = bar
            .iter()
            .filter(|&&at| Some(self.tiles[at].id.as_str()) != lifted)
            .count();
        // While an icon is in the hand, one slot more, to drop it in.
        let slots = others + usize::from(lifted.is_some());
        (slots as f32 * PITCH, action)
    }

    /// Draws the icons left of the arrow.
    pub(crate) fn show(&mut self, ui: &Ui, around: Around) {
        let (bar, _) = self.arrange(&self.tiles);
        let lifted = self.lifted_id().map(str::to_owned);
        let vertical = around.vertical;
        let along = |point: Pos2| if vertical { point.y } else { point.x };
        let end = along(around.arrow.min) - 4.0;
        let shown: Vec<usize> = bar
            .into_iter()
            .filter(|&at| Some(self.tiles[at].id.as_str()) != lifted.as_deref())
            .collect();
        let slots = shown.len() + usize::from(lifted.is_some());
        let first = end - slots as f32 * PITCH;
        let from = end - (shown.len() + 1) as f32 * PITCH - 8.0;
        let zone = if vertical {
            let surface = around.surface;
            Rect::from_min_max(pos2(surface.left(), from), pos2(surface.right(), end + 4.0))
        } else {
            let surface = around.surface;
            Rect::from_min_max(pos2(from, surface.top()), pos2(end + 4.0, surface.bottom()))
        };
        self.row = Some(Row {
            zone,
            right: end,
            pitch: PITCH,
            others: shown.len(),
            arrow: around.arrow,
            vertical,
        });
        let gap = match self.goal() {
            Some(Goal::Bar(at)) => Some(at),
            _ => None,
        };
        let mut press = None;
        let mut asked = None;
        for (index, &at) in shown.iter().enumerate() {
            let tile = &self.tiles[at];
            // Without a gap in the middle, the spare slot is the first one.
            let slot = match gap {
                Some(gap) => index + usize::from(index >= gap),
                None => index + slots - shown.len(),
            };
            let goal = first + slot as f32 * PITCH + PITCH * 0.5;
            let x = motion::number(ui.ctx(), ("tray icon", &tile.id), goal - end, Speed::Large);
            let center = around.surface.center();
            let middle = if vertical {
                pos2(center.x, end + x)
            } else {
                pos2(end + x, center.y)
            };
            let rect = Rect::from_center_size(middle, vec2(PITCH - 2.0, 32.0));
            let response = ui.interact(
                rect,
                Id::new(("bar tray", &tile.target, at)),
                Sense::click_and_drag(),
            );
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &tile.name));
            if response.is_pointer_button_down_on()
                && let Some(origin) = ui.input(|input| {
                    let primary = input.pointer.primary_down();
                    input.pointer.press_origin().filter(|_| primary)
                })
            {
                press = Some((at, origin, middle));
            }
            if response.hovered() || response.has_focus() {
                let colors = wiz_ui::palette(ui.ctx());
                ui.painter().rect_filled(rect, 8, colors.hover);
            }
            let icon = Rect::from_center_size(middle, vec2(ICON, ICON));
            tile.paint_icon(ui.painter(), icon, around.sunset);
            if !self.drag.moving() {
                if response.clicked() {
                    asked = tile.target.clone().map(|target| (target, false));
                } else if response.secondary_clicked() {
                    asked = tile.target.clone().map(|target| (target, true));
                }
                crate::bar_edge::chosen().tip(response, &tile.name);
            }
        }
        if let Some((at, origin, middle)) = press {
            let tile = &self.tiles[at];
            if cfg!(target_os = "linux") {
                self.drag.press(&tile.id, origin, middle);
            }
        }
        if let Some((key, context)) = asked
            && self.activation.is_none()
            && !ui.ctx().will_discard()
        {
            self.activation = Some(run(ui, move || activate(key, context)));
        }
        self.paint_lifted(ui.ctx(), around.sunset);
    }

    /// The icon in the hand, above the bar and the panel.
    fn paint_lifted(&self, ctx: &Context, sunset: bool) {
        let Some(held) = self.drag.lifted() else {
            return;
        };
        let Some(tile) = self.tiles.iter().find(|tile| tile.id == held.id) else {
            return;
        };
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let painter: Painter =
            ctx.layer_painter(LayerId::new(Layer::Tooltip, Id::new("tray lifted")));
        let middle = held.pointer - held.grip;
        let colors = wiz_ui::palette(ctx);
        let back = Rect::from_center_size(middle, vec2(32.0, 32.0));
        painter.rect(
            back,
            8,
            colors.surface,
            egui::Stroke::new(1.0_f32, colors.line),
            egui::StrokeKind::Inside,
        );
        tile.paint_icon(
            &painter,
            Rect::from_center_size(middle, vec2(ICON, ICON)),
            sunset,
        );
    }
}
