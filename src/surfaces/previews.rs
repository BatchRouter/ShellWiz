use std::{
    collections::{HashMap, hash_map::Entry},
    time::Instant,
};

use eframe::egui::{Align, Rect, Ui, pos2, vec2};
use wiz_ui::{Icon, fonts};

use super::badges;
use super::{
    Action, BarApp, Task, View, at, bar_apps, clipped_text, colors, control, icon_control, panel,
    row_background, task_icon,
};
use crate::{
    native,
    panels::players::{Command, Player, Players},
    tasks::ops::Op,
};

#[path = "peek.rs"]
mod peek;
#[cfg_attr(target_os = "linux", path = "../linux/thumbnail.rs")]
mod thumbnail;
pub(super) use thumbnail::Thumbnail;

const INSET: f32 = 8.0;
const GAP: f32 = 8.0;
const CARD_WIDTH: f32 = 210.0;
const MIN_CARD_WIDTH: f32 = 170.0;
const MAX_COLUMNS: usize = 6;
const CARD_HEIGHT: f32 = 150.0;
const TITLE_HEIGHT: f32 = 34.0;
const PAGER_HEIGHT: f32 = 30.0;
/// The buttons of a music player.
const PLAYER_HEIGHT: f32 = 36.0;

pub(super) type WindowId = (isize, u32);

/// A pointer-opened gallery. Thumbnails live only while their cards are visible.
pub(crate) struct Previews {
    key: String,
    center_x: f32,
    page: usize,
    destination: isize,
    thumbnails: HashMap<WindowId, Thumbnail>,
    /// Asked only while the previews of an app with a player are open.
    players: Players,
    peek: peek::Peek,
}

impl Previews {
    pub fn new(key: String, center_x: f32) -> Self {
        Self {
            key,
            center_x,
            page: 0,
            destination: 0,
            thumbnails: HashMap::new(),
            players: Players::default(),
            peek: Default::default(),
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    /// The middle of the taskbar button these windows belong to.
    pub fn center_x(&self) -> f32 {
        self.center_x
    }

    pub fn live_count(&self) -> usize {
        self.thumbnails.len()
    }

    fn app<'a>(&self, data: &View<'a>) -> Option<BarApp<'a>> {
        bar_apps(data)
            .into_iter()
            .find(|app| app.key == self.key && !app.windows.is_empty())
    }

    pub fn rect(&self, bar: Rect, bounds: Rect, data: &View<'_>) -> Rect {
        let app = self.app(data);
        let player = app.as_ref().is_some_and(|app| {
            let ids = badges::ids(app);
            badges::shown().has_player(&ids) || self.players.of_app(&ids).is_some()
        });
        let player = if player { PLAYER_HEIGHT } else { 0.0 };
        let count = app.map_or(1, |app| app.windows.len());
        let margin = INSET.min(bounds.width() * 0.25);
        let available = (bounds.width() - 2.0 * margin).max(0.0);
        let columns = columns(available, count);
        let width = available.min(2.0 * INSET + row_width(columns, CARD_WIDTH));
        let bottom = (bar.top() - GAP).clamp(bounds.top(), bounds.bottom());
        let pager = if count > columns { PAGER_HEIGHT } else { 0.0 };
        let height = (CARD_HEIGHT + 2.0 * INSET + pager + player)
            .min((bottom - bounds.top() - INSET).max(0.0));
        let min_left = bounds.left() + margin;
        let max_left = (bounds.right() - margin - width).max(min_left);
        let left = (self.center_x - width * 0.5).clamp(min_left, max_left);
        at(left, bottom - height, width, height)
    }

    pub fn show(&mut self, ui: &mut Ui, data: &View<'_>, destination: isize) -> Option<Action> {
        if self.destination != destination {
            self.thumbnails.clear();
            self.destination = destination;
        }
        let Some(app) = self.app(data) else {
            self.thumbnails.clear();
            return Some(Action::Dismiss);
        };
        let surface = ui.max_rect();
        let inset = INSET.min(surface.width().min(surface.height()) * 0.25);
        let content = surface.shrink(inset);
        let count = app.windows.len();
        let columns = columns(surface.width(), count);
        let pages = count.div_ceil(columns);
        let mut cards = content;
        let palette = colors();
        panel(ui.painter(), surface, 11.0, palette.panel, palette.line);
        self.page = self.page.min(pages - 1);
        if pages > 1 {
            let height = PAGER_HEIGHT.min(content.height() * 0.4);
            cards.max.y -= height;
            let pager = at(content.left(), cards.bottom(), content.width(), height);
            let next = page_controls(ui, pager, self.page, pages);
            if self.page != next {
                self.page = next;
                ui.ctx().request_repaint();
            }
        }

        let ids = badges::ids(&app);
        if badges::shown().has_player(&ids) {
            self.players.start(ui.ctx());
            self.players.set_open(true);
        }
        if let Some(player) = self.players.of_app(&ids) {
            let height = PLAYER_HEIGHT.min(cards.height() * 0.3);
            cards.max.y -= height;
            let row = at(cards.left(), cards.bottom(), cards.width(), height);
            if let Some(command) = player_buttons(ui, row, &player) {
                self.players.press(&player.id, command);
                ui.ctx().request_repaint();
            }
        }

        let first = self.page * columns;
        let visible = &app.windows[first..(first + columns).min(count)];
        let client_size = native::dim(destination);
        self.thumbnails
            .retain(|&(id, pid), _| visible.iter().any(|task| task.id == id && task.pid == pid));
        let width = (cards.width() - (columns - 1) as f32 * GAP).max(0.0) / columns as f32;
        let left = cards.center().x - row_width(visible.len(), width) * 0.5;
        let mut action = None;
        let pointer = ui.input(|input| input.pointer.hover_pos());
        let mut over = None;
        for (index, task) in visible.iter().enumerate() {
            let rect = at(
                left + index as f32 * (width + GAP),
                cards.top(),
                width,
                cards.height(),
            );
            // Cards touch here, so the peek goes straight to the next one.
            let reach = rect.expand2(vec2(GAP * 0.5, 0.0));
            if pointer.is_some_and(|at| reach.contains(at) && ui.clip_rect().contains(at)) {
                over = Some(task.id);
            }
            let thumb = thumbnail_area(rect);
            let live = self.show_thumbnail(ui, task, thumb, client_size);
            let choice = window_card(ui, rect, thumb, task, data, live);
            action = action.or(match choice {
                Some(Choice::Window(op)) => Some(Action::WindowOp(op, task.id, task.pid)),
                Some(Choice::Menu) => Some(Action::TaskMenu(
                    self.key.clone(),
                    self.center_x,
                    Some((task.id, task.pid)),
                )),
                None => None,
            });
        }
        if matches!(action, Some(Action::WindowOp(Op::Activate, ..))) {
            self.peek.hand_over();
        } else if let Some(wait) = self
            .peek
            .over(Instant::now(), over.filter(|_| data.appearance.peek))
        {
            ui.ctx().request_repaint_after(wait);
        }
        action
    }

    fn show_thumbnail(
        &mut self,
        ui: &Ui,
        task: &Task,
        area: Rect,
        client_size: (i32, i32),
    ) -> bool {
        let id = (task.id, task.pid);
        if client_size.0 <= 0
            || client_size.1 <= 0
            || area.width().min(area.height()) < 16.0
            || !ui.clip_rect().contains_rect(area)
            || !native::alive(task.id, task.pid)
        {
            self.thumbnails.remove(&id);
            return false;
        }
        let thumb = match self.thumbnails.entry(id) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let Some(thumb) = Thumbnail::register(self.destination, task.id) else {
                    return false;
                };
                entry.insert(thumb)
            }
        };
        if thumb.show(ui, area, client_size) {
            true
        } else {
            self.thumbnails.remove(&id);
            false
        }
    }
}

fn columns(surface_width: f32, count: usize) -> usize {
    let columns = ((surface_width - 2.0 * INSET + GAP) / (MIN_CARD_WIDTH + GAP)) as usize;
    columns.clamp(1, count.clamp(1, MAX_COLUMNS))
}

fn row_width(count: usize, card_width: f32) -> f32 {
    count as f32 * card_width + (count - 1) as f32 * GAP
}

/// Only the buttons that the player says it can do.
fn player_buttons(ui: &Ui, row: Rect, player: &Player) -> Option<Command> {
    let (icon, label) = if player.playing {
        (Icon::Pause, "Pause")
    } else {
        (Icon::Play, "Play")
    };
    let buttons: Vec<_> = [
        (Icon::Back, "Previous", player.previous, Command::Previous),
        (icon, label, player.toggle, Command::Toggle),
        (Icon::Forward, "Next", player.next, Command::Next),
    ]
    .into_iter()
    .filter(|button| button.2)
    .collect();
    let side = 32.0_f32.min(row.height());
    let width = buttons.len() as f32 * (side + GAP) - GAP;
    let mut pressed = None;
    for (index, (icon, label, _, command)) in buttons.into_iter().enumerate() {
        let left = row.center().x - width * 0.5 + index as f32 * (side + GAP);
        let rect = at(left, row.center().y - side * 0.5, side, side);
        let color = colors().text;
        if icon_control(ui, rect, ("preview_player", label), label, icon, color).clicked() {
            pressed = Some(command);
        }
    }
    pressed
}

fn page_controls(ui: &mut Ui, rect: Rect, page: usize, pages: usize) -> usize {
    let button = rect.height().min(27.0).min(rect.width() * 0.25);
    let offset = (rect.width() * 0.36).min(55.0);
    let center = rect.center();
    let left = Rect::from_center_size(center - vec2(offset, 0.0), vec2(button, button));
    let right = Rect::from_center_size(center + vec2(offset, 0.0), vec2(button, button));
    let palette = colors();
    let previous = ui
        .add_enabled_ui(page > 0, |ui| {
            icon_control(
                ui,
                left,
                "prev_page",
                "Previous windows",
                Icon::Back,
                palette.muted,
            )
            .clicked()
        })
        .inner;
    let next = ui
        .add_enabled_ui(page + 1 < pages, |ui| {
            icon_control(
                ui,
                right,
                "next_page",
                "Next windows",
                Icon::Forward,
                palette.muted,
            )
            .clicked()
        })
        .inner;
    let page = if previous {
        page - 1
    } else if next {
        page + 1
    } else {
        page
    };
    clipped_text(
        ui.painter(),
        Rect::from_min_max(
            pos2(left.right(), rect.top()),
            pos2(right.left(), rect.bottom()),
        ),
        &format!("{} / {pages}", page + 1),
        11.0,
        fonts::REGULAR,
        palette.muted,
        Align::Center,
    );
    page
}

pub(super) fn thumbnail_area(card: Rect) -> Rect {
    let pad = (INSET * 0.75).min(card.width() * 0.08);
    Rect::from_min_max(
        card.left_top() + vec2(pad, TITLE_HEIGHT.min(card.height())),
        card.right_bottom() - vec2(pad, pad.min(card.height() * 0.1)),
    )
}

pub(super) enum Choice {
    Window(Op),
    Menu,
}

pub(super) fn window_card(
    ui: &Ui,
    rect: Rect,
    thumb: Rect,
    task: &Task,
    data: &View<'_>,
    live: bool,
) -> Option<Choice> {
    let title = if task.title.is_empty() {
        &task.app
    } else {
        &task.title
    };
    let title = if title.is_empty() { "Window" } else { title };
    let active = task.id == data.active && !task.minimized;
    let label = if task.minimized {
        format!("{title}, Minimized")
    } else if active {
        format!("{title}, Active")
    } else {
        title.to_owned()
    };
    let painter = ui.painter();
    let palette = colors();
    let card = control(ui, rect, ("preview_activate", task.id, task.pid), &label);
    row_background(painter, rect, &card, active, true);

    let header = TITLE_HEIGHT.min(rect.height());
    let center_y = rect.top() + header * 0.5;
    let button = 26.0_f32
        .min((header - 4.0).max(0.0))
        .min(rect.width() * 0.35);
    let close = at(
        rect.right() - button - 3.0,
        center_y - button * 0.5,
        button,
        button,
    );
    let icon_size = 18.0_f32.min(button);
    let left = rect.left() + icon_size + 15.0;
    if icon_size > 0.0 {
        task_icon(
            painter,
            pos2(rect.left() + 8.0 + icon_size * 0.5, center_y),
            icon_size,
            task,
            data,
        );
    }
    let cut = clipped_text(
        painter,
        at(left, rect.top(), close.left() - left - 3.0, header),
        title,
        12.0,
        fonts::LABEL,
        palette.text,
        Align::Min,
    );
    // It covers the taskbar, so it only shows when it says more than the card.
    let card = if cut { card.on_hover_text(label) } else { card };
    let close = icon_control(
        ui,
        close,
        ("preview_close", task.id, task.pid),
        &format!("Close {title}"),
        Icon::Close,
        palette.muted,
    );

    if thumb.is_positive() {
        panel(painter, thumb, 4.0, palette.bg, palette.line);
        if !live && thumb.width().min(thumb.height()) >= 26.0 {
            let show_label = thumb.height() >= 72.0;
            let center = thumb.center() - vec2(0.0, if show_label { 9.0 } else { 0.0 });
            task_icon(painter, center, thumb.height().min(30.0), task, data);
            if show_label {
                clipped_text(
                    painter,
                    at(
                        thumb.left() + 4.0,
                        center.y + 21.0,
                        thumb.width() - 8.0,
                        16.0,
                    ),
                    if task.minimized {
                        "Minimized"
                    } else {
                        "Preview unavailable"
                    },
                    11.0,
                    fonts::REGULAR,
                    palette.muted,
                    Align::Center,
                );
            }
        }
    }
    if close.clicked() {
        Some(Choice::Window(Op::Close))
    } else if card.secondary_clicked() || close.secondary_clicked() {
        Some(Choice::Menu)
    } else if card.clicked() {
        Some(Choice::Window(Op::Activate))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Appearance, Panel};
    use eframe::egui::{Context, Event, FullOutput, Modifiers, PointerButton, Pos2, RawInput};

    fn task(id: isize) -> Task {
        Task {
            id,
            pid: 40 + id as u32,
            title: format!("Editor document {id}"),
            app: "Editor".into(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        }
    }

    fn with_view<T>(tasks: &[Task], run: impl FnOnce(View<'_>) -> T) -> T {
        run(View {
            appearance: Appearance::default(),
            apps: &[],
            places: &[],
            pins: &[],
            taskbar_pins: None,
            files: &[],
            tasks,
            active: 0,
            icons: &HashMap::new(),
            app_icons: &HashMap::new(),
            shortcut_ids: &HashMap::new(),
            hotkey: "",
            clock: "",
            date: "",
            panel: Panel::Closed,
            session: false,
            shared: true,
            status: None,
            searching: false,
            file_search: false,
        })
    }

    fn context() -> Context {
        let ctx = Context::default();
        wiz_ui::configure_product_local(&ctx, wiz_ui::Product::ShellWiz);
        ctx.enable_accesskit();
        ctx
    }

    fn frame(
        ctx: &Context,
        previews: &mut Previews,
        tasks: &[Task],
        events: impl IntoIterator<Item = Event>,
    ) -> (Option<Action>, FullOutput) {
        let bounds = at(0.0, 0.0, 440.0, 490.0);
        let bar = at(0.0, 442.0, 440.0, 48.0);
        with_view(tasks, |view| {
            let rect = previews.rect(bar, bounds, &view);
            let mut action = None;
            let output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(bounds),
                    events: events.into_iter().collect(),
                    ..RawInput::default()
                },
                |ui| {
                    let mut pane = crate::region(ui, rect, "test_previews");
                    action = previews.show(&mut pane, &view, 0).or_else(|| action.take());
                },
            );
            (action, output)
        })
    }

    fn button_center(output: &FullOutput, label: &str) -> Option<Pos2> {
        let bounds = output
            .platform_output
            .accesskit_update
            .as_ref()?
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.label() == Some(label))
                    .then(|| node.bounds())
                    .flatten()
            })?;
        Some(pos2(
            ((bounds.x0 + bounds.x1) * 0.5) as f32,
            ((bounds.y0 + bounds.y1) * 0.5) as f32,
        ))
    }

    fn click(
        ctx: &Context,
        previews: &mut Previews,
        tasks: &[Task],
        point: Pos2,
        button: PointerButton,
    ) -> (Option<Action>, FullOutput) {
        assert!(
            frame(ctx, previews, tasks, [Event::PointerMoved(point)])
                .0
                .is_none()
        );
        let event = |pressed| Event::PointerButton {
            pos: point,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        assert!(frame(ctx, previews, tasks, [event(true)]).0.is_none());
        frame(ctx, previews, tasks, [event(false)])
    }

    #[test]
    fn fits_above_bar_and_pages_when_display_is_narrow() {
        let tasks: Vec<_> = (1..=12).map(task).collect();
        with_view(&tasks, |view| {
            for (bounds, expected_columns) in [
                (at(40.0, 80.0, 170.0, 140.0), 1),
                (at(40.0, 80.0, 440.0, 490.0), 2),
                (at(40.0, 80.0, 1920.0, 1080.0), MAX_COLUMNS),
            ] {
                let bar = at(bounds.left(), bounds.bottom() - 48.0, bounds.width(), 48.0);
                for x in [bounds.left(), bounds.center().x, bounds.right()] {
                    let rect = Previews::new("editor".into(), x).rect(bar, bounds, &view);
                    assert!(bounds.contains_rect(rect));
                    assert_eq!(rect.bottom(), bar.top() - GAP);
                    assert_eq!(columns(rect.width(), tasks.len()), expected_columns);
                    if x == bounds.center().x {
                        assert_eq!(rect.center().x, x);
                    }
                }
            }
        });
    }

    #[test]
    fn preview_actions_target_the_card_window_and_hover_leaves_focus_alone() {
        let ctx = context();
        let tasks = [
            task(1),
            Task {
                minimized: true,
                ..task(2)
            },
        ];
        let mut previews = Previews::new("editor".into(), 210.0);
        let (_, output) = frame(&ctx, &mut previews, &tasks, []);
        let second = button_center(&output, "Editor document 2, Minimized").unwrap();
        let close_first = button_center(&output, "Close Editor document 1").unwrap();
        assert!(
            frame(&ctx, &mut previews, &tasks, [Event::PointerMoved(second)])
                .0
                .is_none()
        );
        assert_eq!(ctx.memory(|memory| memory.focused()), None);
        assert_eq!(previews.live_count(), 0);
        assert!(matches!(
            click(&ctx, &mut previews, &tasks, second, PointerButton::Primary).0,
            Some(Action::WindowOp(Op::Activate, 2, 42))
        ));
        assert!(matches!(
            click(
                &ctx,
                &mut previews,
                &tasks,
                close_first,
                PointerButton::Primary
            )
            .0,
            Some(Action::WindowOp(Op::Close, 1, 41))
        ));
        assert!(matches!(
            click(&ctx, &mut previews, &tasks, second, PointerButton::Secondary).0,
            Some(Action::TaskMenu(key, 210.0, Some((2, 42)))) if key == "editor"
        ));
    }

    #[test]
    fn a_player_shows_only_the_buttons_it_can_do() {
        let ctx = context();
        let tasks = [Task {
            package: Some("/usr/share/applications/editor.desktop".into()),
            ..task(1)
        }];
        let mut previews = Previews::new("editor".into(), 210.0);
        previews.players.set_players(vec![Player {
            desktop: "editor".into(),
            previous: true,
            toggle: true,
            playing: true,
            next: false,
            ..Default::default()
        }]);
        let (_, output) = frame(&ctx, &mut previews, &tasks, []);
        assert!(button_center(&output, "Previous").is_some());
        assert!(button_center(&output, "Pause").is_some());
        assert!(button_center(&output, "Next").is_none());
        previews.players.set_players(Vec::new());
        let (_, output) = frame(&ctx, &mut previews, &tasks, []);
        assert!(button_center(&output, "Pause").is_none());
    }

    #[test]
    fn paging_updates_action_targets_and_refresh_clamps_the_page() {
        let ctx = context();
        let tasks: Vec<_> = (1..=5).map(task).collect();
        let mut previews = Previews::new("editor".into(), 210.0);
        let (_, output) = frame(&ctx, &mut previews, &tasks, []);
        assert!(button_center(&output, "Editor document 1").is_some());
        assert!(button_center(&output, "Editor document 3").is_none());
        let next = button_center(&output, "Next windows").unwrap();
        let (action, output) = click(&ctx, &mut previews, &tasks, next, PointerButton::Primary);
        assert!(action.is_none());
        let third = button_center(&output, "Editor document 3").unwrap();
        assert!(matches!(
            click(&ctx, &mut previews, &tasks, third, PointerButton::Primary).0,
            Some(Action::WindowOp(Op::Activate, 3, 43))
        ));
        let (_, output) = frame(&ctx, &mut previews, &tasks[..1], []);
        assert_eq!(previews.page, 0);
        assert!(button_center(&output, "Editor document 1").is_some());
        assert!(matches!(
            frame(&ctx, &mut previews, &[], []).0,
            Some(Action::Dismiss)
        ));
    }
}
