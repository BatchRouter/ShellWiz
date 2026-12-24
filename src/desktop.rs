use crate::{
    Action, Panel, art,
    catalog::{Entry, Kind},
    model::{Model, SearchStyle, StartMark, View},
    native,
};
use eframe::egui::{
    self, Align2, Color32 as C, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use wiz_ui::{
    Icon, Product,
    fonts::{BRAND, HEADING, LABEL, REGULAR, font},
    icons,
};

fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}

pub struct Desktop {
    wallpaper: Option<(usize, egui::TextureHandle)>,
    pending: Option<std::sync::mpsc::Receiver<(usize, egui::ColorImage)>>,
    disks: Vec<native::Disk>,
    refreshed: std::time::Instant,
    capture: bool,
    #[cfg(target_os = "linux")]
    pub icons: crate::desktop_icons::Icons,
    /// `Some(None)` when this desktop has no picture of its own.
    #[cfg(target_os = "linux")]
    picture: Option<Option<crate::desktop_picture::Picture>>,
    #[cfg(target_os = "linux")]
    system: crate::widgets::System,
}
impl Desktop {
    pub fn new(capture: bool) -> Self {
        Self {
            wallpaper: None,
            pending: None,
            disks: if capture {
                vec![native::Disk {
                    name: "C:".into(),
                    path: "C:\\".into(),
                    free: 320 * 1024 * 1024 * 1024,
                    total: 512 * 1024 * 1024 * 1024,
                }]
            } else {
                native::disks()
            },
            refreshed: std::time::Instant::now(),
            capture,
            #[cfg(target_os = "linux")]
            icons: Default::default(),
            #[cfg(target_os = "linux")]
            picture: None,
            #[cfg(target_os = "linux")]
            system: Default::default(),
        }
    }
    pub fn loaded(&self) -> bool {
        self.wallpaper.is_some()
    }
    pub fn prepare(&mut self, ctx: &egui::Context, theme: usize, own_picture: bool) {
        if !self.capture && self.refreshed.elapsed().as_secs() > 30 {
            self.disks = native::disks();
            self.refreshed = std::time::Instant::now();
        }
        #[cfg(target_os = "linux")]
        if !own_picture {
            self.picture = None;
        } else if let Some(picture) = self
            .picture
            .get_or_insert_with(|| crate::desktop_picture::Picture::follow(ctx))
        {
            picture.prepare(ctx);
            // The large Wiz wallpaper is not needed now.
            self.wallpaper = None;
            return;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = own_picture;
        if let Some(rx) = &self.pending
            && let Ok((id, image)) = rx.try_recv()
        {
            self.wallpaper = Some((
                id,
                ctx.load_texture("scenery", image, egui::TextureOptions::LINEAR),
            ));
            self.pending = None;
        }
        if self.pending.is_none() && self.wallpaper.as_ref().map(|(id, _)| *id) != Some(theme) {
            let (tx, rx) = std::sync::mpsc::channel();
            self.pending = Some(rx);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send((theme, art::wallpaper(theme)));
                ctx.request_repaint();
            });
        }
    }
    #[cfg(target_os = "linux")]
    fn waiting(&self) -> bool {
        matches!(&self.picture, Some(Some(picture)) if picture.waiting())
    }
    /// Whether everything is ready to cover the desktop below.
    #[cfg(target_os = "linux")]
    pub fn ready(&self) -> bool {
        self.picture.is_some() && !self.waiting() || self.wallpaper.is_some()
    }
    /// Draws the person's own picture on every display. False when there is none.
    pub fn paint_picture(&mut self, ui: &Ui, area: Rect, origin: (i32, i32)) -> bool {
        #[cfg(target_os = "linux")]
        if let Some(Some(picture)) = &mut self.picture {
            picture.paint(ui.painter(), area, origin);
            return true;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (ui, area, origin);
        false
    }
    pub fn paint(&self, ui: &mut Ui, area: Rect) {
        if let Some((_, image)) = &self.wallpaper {
            ui.painter().image(
                image.id(),
                area,
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                C::WHITE,
            );
        } else {
            ui.painter().rect_filled(area, 0, colors().bg);
        }
    }
    pub fn ui(&self, ui: &mut Ui, bounds: Rect, model: &Model, background: bool) -> Option<Action> {
        let mut action = None;
        let p = ui.painter();
        let inset = (bounds.width() * 0.03).clamp(23., 54.);
        let left = bounds.left() + inset;
        let top = bounds.top() + inset;
        let right = bounds.right() - inset;
        if model.appearance.desktop_clock {
            let factor = (bounds.width() / 1410.).clamp(0.82, 1.35);
            p.text(
                pos2(right, top - 5.),
                Align2::RIGHT_TOP,
                &model.clock,
                font(ui.ctx(), 64. * factor, LABEL),
                colors().text,
            );
            p.text(
                pos2(right, top + 71. * factor),
                Align2::RIGHT_TOP,
                &model.long_date,
                font(ui.ctx(), 18. * factor, LABEL),
                colors().muted,
            );
        }
        let badge = Rect::from_min_size(pos2(left, top), vec2(151., 43.));
        let resp = ui
            .interact(badge, ui.id().with("settings"), Sense::click())
            .on_hover_text("Desktop settings");
        if resp.hovered() {
            p.rect_filled(badge.expand(6.), 9, C::from_white_alpha(14));
        }
        crate::sunset::paint(
            p,
            Rect::from_min_size(badge.min, Vec2::splat(40.)),
            "settings",
        );
        p.text(
            pos2(left + 50., badge.center().y - 1.),
            Align2::LEFT_CENTER,
            "Settings",
            font(ui.ctx(), 21., BRAND),
            colors().text,
        );
        if resp.clicked() {
            action = Some(Action::Settings)
        }
        let shortcut_top = top + 75.;
        let height = (bounds.height() - inset - 100.).clamp(210., 530.);
        for (i, (name, glyph)) in [
            ("Home", Icon::Folder),
            ("Documents", Icon::Document),
            ("Downloads", Icon::Extract),
            ("Pictures", Icon::Image),
        ]
        .iter()
        .filter(|_| model.appearance.desktop_shortcuts)
        .enumerate()
        {
            let Some(entry) = model.places.iter().find(|e| e.label == *name) else {
                continue;
            };
            let y = shortcut_top + i as f32 * (height / 4.).clamp(76., 98.);
            if y + 84. > bounds.bottom() - 48. {
                break;
            }
            let tile = Rect::from_min_size(pos2(left - 9., y), vec2(99., 84.));
            let hit = ui.interact(tile, ui.id().with(("place", name)), Sense::click());
            if hit.hovered() || hit.has_focus() {
                p.rect(
                    tile,
                    12,
                    C::from_white_alpha(20),
                    Stroke::new(1.0_f32, C::from_white_alpha(33)),
                    StrokeKind::Inside,
                );
            }
            let at =
                Rect::from_center_size(pos2(tile.center().x, tile.top() + 29.), Vec2::splat(43.));
            if !model.appearance.sunset_icons
                || !crate::sunset::paint(p, at, wiz_icons::identity::folder(name))
            {
                p.rect(
                    at,
                    11,
                    colors().panel,
                    Stroke::new(1.0_f32, colors().line),
                    StrokeKind::Inside,
                );
                icons::paint(p, at.shrink(8.), *glyph, colors().accent, art::ACCENTS[0]);
            }
            p.text(
                pos2(tile.center().x, tile.top() + 65.),
                Align2::CENTER_CENTER,
                *name,
                font(ui.ctx(), 13., LABEL),
                colors().text,
            );
            if hit.clicked() {
                action = Some(Action::Launch(entry.clone()))
            }
        }

        if model.appearance.storage
            && bounds.width() > 700.
            && bounds.height() > 460.
            && !self.disks.is_empty()
        {
            let height = self.storage_height();
            let card = Rect::from_min_size(
                pos2(right - 244., bounds.bottom() - inset - height),
                vec2(244., height),
            );
            action = self.storage(ui, card, model).or(action);
        }
        let button = Rect::from_min_size(
            pos2(left, bounds.bottom() - inset - 37.),
            vec2(if background { 256. } else { 194. }, 37.),
        );
        if background && cfg!(not(windows)) {
            // Signing out is in Start.
        } else if background {
            p.text(
                button.left_center(),
                Align2::LEFT_CENTER,
                "Ctrl + Alt + F11   ·   Return to Windows",
                font(ui.ctx(), 13., LABEL),
                colors().muted,
            );
        } else if cfg!(windows) && control(ui, button, "Separate desktop…", Icon::Forward, false)
        {
            action = Some(Action::Session);
        }
        action
    }

    fn storage_height(&self) -> f32 {
        45. + self.disks.len().min(2) as f32 * 46.
    }

    fn storage(&self, ui: &Ui, card: Rect, model: &Model) -> Option<Action> {
        let p = ui.painter();
        let mut action = None;
        let hit = ui
            .interact(card, ui.id().with("storage"), Sense::click())
            .on_hover_text("Open SpaceWiz");
        p.rect(
            card,
            16,
            colors().bg.gamma_multiply(0.9),
            Stroke::new(
                1.0_f32,
                C::from_white_alpha(if hit.hovered() { 80 } else { 29 }),
            ),
            StrokeKind::Inside,
        );
        let ink = colors().accent;
        let mark = Rect::from_min_size(card.min + vec2(15., 10.), Vec2::splat(23.));
        wiz_ui::mark::paint(p, mark, Product::SpaceWiz);
        p.text(
            pos2(mark.right() + 8., mark.center().y),
            Align2::LEFT_CENTER,
            "Storage",
            font(ui.ctx(), 14., HEADING),
            colors().text,
        );
        icons::paint(
            p,
            Rect::from_center_size(pos2(card.right() - 23., mark.center().y), Vec2::splat(16.)),
            Icon::ChevronRight,
            colors().muted,
            ink,
        );
        for (i, d) in self.disks.iter().take(2).enumerate() {
            let y = card.top() + 53. + i as f32 * 46.;
            let left = card.left() + 17.;
            let right = card.right() - 17.;
            p.text(
                pos2(left, y),
                Align2::LEFT_CENTER,
                d.name.clone(),
                font(ui.ctx(), 13., HEADING),
                colors().text,
            );
            p.text(
                pos2(right, y),
                Align2::RIGHT_CENTER,
                format!("{:.1} GB free", d.free as f64 / 1e9),
                font(ui.ctx(), 12., REGULAR),
                colors().muted,
            );
            let track = Rect::from_min_max(pos2(left, y + 13.), pos2(right, y + 17.));
            p.rect_filled(track, 2, colors().surface);
            let used = (1. - d.free as f64 / d.total as f64).clamp(0., 1.) as f32;
            let mut fill = track;
            fill.max.x = left + used * track.width();
            p.rect_filled(
                fill,
                2,
                if used > 0.95 {
                    C::from_rgb(255, 169, 116)
                } else {
                    ink
                },
            );
        }
        if hit.clicked() {
            action = Some(
                model
                    .apps
                    .iter()
                    .find(|e| e.label == "SpaceWiz")
                    .cloned()
                    .map(Action::Launch)
                    .unwrap_or_else(|| {
                        Action::Launch(Entry {
                            label: "System drive".into(),
                            path: self.disks[0].path.clone(),
                            kind: Kind::Folder,
                        })
                    }),
            );
        }
        action
    }

    /// The clock in the top right corner and cards below it.
    #[cfg(target_os = "linux")]
    pub fn widgets(&mut self, ui: &mut Ui, bounds: Rect, model: &Model) -> Option<Action> {
        use crate::widgets;
        let mut action = None;
        let mut taken = Vec::new();
        let look = model.appearance;
        let p = ui.painter().clone();
        let inset = (bounds.width() * 0.03).clamp(23., 54.);
        let right = bounds.right() - inset;
        let mut top = bounds.top() + inset;
        if look.desktop_clock {
            let factor = (bounds.width() / 1410.).clamp(0.82, 1.35);
            let time = widgets::on_picture(
                &p,
                pos2(right, top - 5.),
                Align2::RIGHT_TOP,
                &model.clock,
                font(ui.ctx(), 64. * factor, LABEL),
            );
            let date = widgets::on_picture(
                &p,
                pos2(right, top + 71. * factor),
                Align2::RIGHT_TOP,
                &model.long_date,
                font(ui.ctx(), 18. * factor, LABEL),
            );
            let clock = time.union(date);
            top = clock.bottom() + 20.;
            taken.push(clock);
        }
        let mut bottom = bounds.bottom() - inset;
        // From the bottom up, as long as there is room.
        let mut place = |height: f32| {
            let card = Rect::from_min_max(
                pos2(right - widgets::WIDTH, bottom - height),
                pos2(right, bottom),
            );
            let fits = card.top() >= top && bounds.width() > 700.;
            if fits {
                bottom = card.top() - 14.;
                taken.push(card);
            }
            fits.then_some(card)
        };
        if look.storage
            && !self.disks.is_empty()
            && let Some(card) = place(self.storage_height())
        {
            action = self.storage(ui, card, model);
        }
        if look.desktop_system
            && let Some(card) = place(widgets::SYSTEM_HEIGHT)
        {
            let manager = shellwiz::catalog::task_manager(&model.apps);
            let hit = ui.interact(card, ui.id().with("system"), Sense::click());
            self.system
                .show(&p, card, hit.hovered() && manager.is_some());
            if hit.clicked() {
                action = manager.cloned().map(Action::Launch).or(action);
            }
        }
        if look.desktop_calendar
            && let Some(card) = place(widgets::CALENDAR_HEIGHT)
        {
            widgets::calendar(&p, card);
        }
        self.icons.taken = taken;
        action
    }
}
pub(crate) fn control(ui: &Ui, rect: Rect, label: &str, icon: Icon, primary: bool) -> bool {
    let res = ui.interact(rect, ui.id().with(label), Sense::click());
    res.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let p = ui.painter();
    let ink = if primary { colors().ink } else { colors().text };
    let fill = match (primary, res.hovered() || res.has_focus()) {
        (true, true) => colors().accent.lerp_to_gamma(C::WHITE, 0.2),
        (true, false) => colors().accent,
        (false, true) => colors().hover,
        (false, false) => colors().surface,
    };
    p.rect(
        rect,
        9,
        fill,
        Stroke::new(
            1.0_f32,
            if res.has_focus() {
                colors().accent
            } else if primary {
                fill
            } else {
                colors().line
            },
        ),
        StrokeKind::Inside,
    );
    icons::paint(
        p,
        Rect::from_center_size(rect.left_center() + vec2(21., 0.), Vec2::splat(18.)),
        icon,
        ink,
        ink,
    );
    p.text(
        rect.left_center() + vec2(39., 0.),
        Align2::LEFT_CENTER,
        label,
        font(ui.ctx(), 13., LABEL),
        ink,
    );
    res.clicked()
}
struct Shortcut<'a> {
    label: &'a str,
    icon: Icon,
    accent: C,
    action: Option<Action>,
}

pub fn shortcuts(ui: &mut Ui, data: &View<'_>) -> Option<Action> {
    let surface = ui.max_rect();
    let painter = ui.painter();
    painter.rect(
        surface,
        12,
        colors().panel,
        Stroke::new(1.0_f32, colors().line),
        StrokeKind::Inside,
    );
    painter.text(
        surface.left_top() + vec2(17., 15.),
        Align2::LEFT_TOP,
        "Desktop shortcuts",
        font(ui.ctx(), 16., HEADING),
        colors().text,
    );
    if data.shared {
        painter.text(
            surface.left_top() + vec2(17., 36.),
            Align2::LEFT_TOP,
            format!("Using your {} desktop", shellwiz::OS),
            font(ui.ctx(), 12., REGULAR),
            colors().muted,
        );
    }
    let footer_top = surface.bottom() - 45.;
    painter.hline(
        surface.x_range().shrink(12.),
        footer_top,
        Stroke::new(1.0_f32, colors().line),
    );

    let catalog_entry = |name| {
        data.apps
            .iter()
            .find(|entry| entry.label.eq_ignore_ascii_case(name))
            .cloned()
            .map(Action::Launch)
    };
    let manager = shellwiz::catalog::task_manager(data.apps);
    let shortcuts = [
        Shortcut {
            label: "FileWiz",
            icon: Icon::Folder,
            accent: colors().accent,
            action: catalog_entry("FileWiz").or_else(home_folder),
        },
        Shortcut {
            label: "Snap layouts",
            icon: Icon::Map,
            accent: colors().accent,
            action: Some(Action::SnapLayouts),
        },
        Shortcut {
            label: "Settings",
            icon: Icon::Settings,
            accent: colors().accent,
            action: Some(Action::Settings),
        },
        Shortcut {
            label: "KeyWiz",
            icon: Icon::Code,
            accent: colors().accent,
            action: Some(Action::KeyWiz),
        },
        Shortcut {
            label: manager.map_or("Task Manager", |entry| &entry.label),
            icon: Icon::Application,
            accent: colors().accent,
            action: manager.cloned().map(Action::Launch),
        },
        Shortcut {
            label: "Windows tray",
            icon: Icon::More,
            accent: colors().accent,
            action: Some(Action::WindowsTray),
        },
        Shortcut {
            label: "Snap settings",
            icon: Icon::Settings,
            accent: colors().accent,
            action: Some(Action::Multitasking),
        },
    ];
    let shortcuts: Vec<_> = shortcuts
        .into_iter()
        .filter(|item| {
            (cfg!(windows) && data.shared)
                || !matches!(
                    item.action,
                    Some(Action::WindowsTray | Action::Multitasking)
                )
        })
        .collect();
    let body = Rect::from_min_max(
        surface.left_top() + vec2(11., if data.shared { 56. } else { 43. }),
        pos2(surface.right() - 11., footer_top - 3.),
    );
    if body.height() > 0. {
        let action = ui
            .scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(body));
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
                egui::ScrollArea::vertical()
                    .id_salt("shortcuts")
                    .max_height(body.height())
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let width = ui.available_width() - 7.;
                        let columns = if width >= 304. { 2 } else { 1 };
                        let gap = 6.;
                        let tile_width = (width - (columns - 1) as f32 * gap) / columns as f32;
                        let mut action = None;
                        for row in shortcuts.chunks(columns) {
                            let (slot, _) =
                                ui.allocate_exact_size(vec2(width, 37.), Sense::hover());
                            for (column, item) in row.iter().enumerate() {
                                let rect = Rect::from_min_size(
                                    slot.min + vec2(column as f32 * (tile_width + gap), 0.),
                                    vec2(tile_width, 32.),
                                );
                                if ui.is_rect_visible(rect) && shortcut_button(ui, rect, item, None)
                                {
                                    action = item.action.clone();
                                }
                            }
                        }
                        action
                    })
                    .inner
            })
            .inner;
        if action.is_some() {
            return action;
        }
    }

    let (label, icon, hint) = if own_session() {
        ("Sign out", Icon::Back, None)
    } else if data.session {
        ("Return to Windows", Icon::Back, Some("Ctrl+Alt+F11"))
    } else if data.shared {
        (
            "Exit taskbar",
            Icon::Close,
            cfg!(windows).then_some("Show Windows taskbar"),
        )
    } else {
        ("Exit taskbar", Icon::Close, None)
    };
    let exit = Shortcut {
        label,
        icon,
        accent: colors().muted,
        action: Some(Action::Exit),
    };
    let row = Rect::from_min_size(
        pos2(surface.left() + 11., footer_top + 6.),
        vec2(surface.width() - 22., 34.),
    );
    let hint = hint.filter(|_| surface.width() >= 270.);
    shortcut_button(ui, row, &exit, hint).then_some(Action::Exit)
}

fn shortcut_button(ui: &Ui, rect: Rect, item: &Shortcut<'_>, hint: Option<&str>) -> bool {
    let available = item.action.is_some();
    let response = ui.interact(
        rect,
        ui.id().with(item.label),
        if available {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, available, item.label));
    let painter = ui.painter();
    let emphasized = available && (response.hovered() || response.has_focus());
    painter.rect(
        rect,
        7,
        if emphasized {
            colors().hover
        } else {
            colors().panel
        },
        Stroke::new(
            1.0_f32,
            if response.has_focus() {
                colors().accent
            } else {
                colors().line
            },
        ),
        StrokeKind::Inside,
    );
    let tint = if available {
        item.accent
    } else {
        colors().line
    };
    icons::paint(
        painter,
        Rect::from_center_size(rect.left_center() + vec2(16.5, 0.), Vec2::splat(18.)),
        item.icon,
        tint,
        tint,
    );
    painter.with_clip_rect(rect.shrink(5.)).text(
        rect.left_center() + vec2(32., 0.),
        Align2::LEFT_CENTER,
        item.label,
        font(ui.ctx(), 12.5, LABEL),
        if available {
            colors().text
        } else {
            colors().muted
        },
    );
    if let Some(hint) = hint {
        painter.text(
            rect.right_center() - vec2(10., 0.),
            Align2::RIGHT_CENTER,
            hint,
            font(ui.ctx(), 11., REGULAR),
            colors().muted,
        );
    }
    if !available {
        response.on_hover_text("Unavailable in the app catalog");
        false
    } else {
        response.clicked()
    }
}

pub fn options(ui: &mut Ui, m: &mut Model) -> Option<Action> {
    #[cfg(not(windows))]
    if m.panel == Panel::Snap {
        return crate::snap_picker::show(ui);
    }
    // The screenshot harness renders just the client area on its private desktop.
    if m.panel == Panel::Settings {
        return settings(ui, m, &mut Default::default());
    }
    let rect = ui.max_rect();
    let p = ui.painter().clone();
    let ctx = ui.ctx().clone();
    p.rect(
        rect,
        12,
        colors().panel,
        Stroke::new(1.0_f32, colors().line),
        StrokeKind::Inside,
    );
    let x = rect.left() + 24.;
    let right = rect.right() - 24.;
    let top = rect.top() + 23.;
    let pos = |n: f32| pos2(x, top + n);
    let title = |n: f32, t: &str| {
        p.text(
            pos(n),
            Align2::LEFT_TOP,
            t,
            font(&ctx, 15., HEADING),
            colors().text,
        )
    };
    let small = |n: f32, t: &str| {
        p.text(
            pos(n),
            Align2::LEFT_TOP,
            t,
            font(&ctx, 13., REGULAR),
            colors().muted,
        )
    };
    let button = Rect::from_min_size(pos2(right - 32., top - 2.), Vec2::splat(32.));
    let close = ui.interact(button, ui.id().with("close"), Sense::click());
    close.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Close settings")
    });
    if close.hovered() || close.has_focus() {
        p.rect_filled(button, 7, colors().hover);
    }
    icons::paint(
        &p,
        button.shrink(7.),
        Icon::Close,
        colors().muted,
        colors().muted,
    );
    if close.clicked() {
        return Some(Action::Dismiss);
    }
    if m.panel == Panel::Confirm {
        p.text(
            pos(0.),
            Align2::LEFT_TOP,
            "Open a separate desktop?",
            font(&ctx, 23., BRAND),
            colors().text,
        );
        small(48., "Your Windows desktop and its apps stay open.");
        small(70., "Some apps may reopen on your Windows desktop.");
        small(
            109.,
            "Close apps on the separate desktop before returning, or reopen it to resume.",
        );
        if m.shared {
            small(
                131.,
                "Start, FileWiz and KeyWiz are already available here.",
            );
        }
        title(176., "Return with Ctrl + Alt + F11");
        small(
            203.,
            "Or click the chevron by the clock and choose Return to Windows.",
        );
        let yes = Rect::from_min_size(pos(251.), vec2(207., 39.));
        if control(ui, yes, "Open separate desktop", Icon::Forward, true) {
            return Some(Action::Session);
        }
        if control(
            ui,
            Rect::from_min_size(yes.min + vec2(220., 0.), vec2(115., 39.)),
            if m.shared { "Stay here" } else { "Cancel" },
            Icon::Back,
            false,
        ) {
            return Some(Action::Dismiss);
        }
        return None;
    }
    None
}

/// Whether the desktop here can be covered by ours.
#[cfg(target_os = "linux")]
pub fn can_replace() -> bool {
    use crate::control;
    static CAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(test)
        || *CAN
            .get_or_init(|| control::desktop() == control::Desktop::Cinnamon && !control::wayland())
}

#[cfg(target_os = "linux")]
fn desktop_choices(ui: &mut Ui, m: &mut Model) {
    use wiz_ui::settings::settings_card;
    let look = &mut m.appearance;
    if !own_session() && can_replace() {
        settings_card(ui, "Icons and widgets", None, |ui| {
            switch_row(ui, "Show them on the desktop", &mut look.own_desktop);
            if !look.own_desktop {
                ui.weak("The desktop that came with this system is in use.");
            }
        });
        if !look.own_desktop {
            return;
        }
    } else if !own_session() {
        return;
    }
    settings_card(ui, "Behind the icons", None, |ui| {
        ui.horizontal_wrapped(|ui| {
            wiz_ui::radio_value(ui, &mut look.own_picture, true, "Your picture");
            for (index, label) in art::THEMES.into_iter().enumerate() {
                let mut chosen = (!look.own_picture).then_some(m.theme);
                if wiz_ui::radio_value(ui, &mut chosen, Some(index), label).changed() {
                    look.own_picture = false;
                    m.theme = index;
                }
            }
        });
    });
    settings_card(ui, "Icons", None, |ui| {
        switch_row(ui, "Files, drives and Trash", &mut look.desktop_files);
        switch_row(ui, "Folder shortcuts", &mut look.desktop_shortcuts);
    });
    settings_card(ui, "Widgets", None, |ui| {
        switch_row(ui, "Clock", &mut look.desktop_clock);
        switch_row(ui, "System load", &mut look.desktop_system);
        switch_row(ui, "Storage space", &mut look.storage);
        switch_row(ui, "Calendar", &mut look.desktop_calendar);
    });
}

pub fn settings(ui: &mut Ui, m: &mut Model, views: &mut crate::settings::Views) -> Option<Action> {
    let ctx = ui.ctx().clone();
    let rect = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(rect, 0, colors().panel);
    let x = rect.left() + 20.;
    let right = rect.right() - 20.;
    let top = rect.top() + 19.;
    let pos = |n: f32| pos2(x, top + n);
    let hint = m
        .status
        .as_ref()
        .map_or("Ctrl+F   Search settings", |(message, _)| message);
    wiz_ui::Header::new(Product::ShellWiz)
        .window()
        .title(crate::settings::TITLE)
        .show_inside(ui, |bar| {
            bar.trailing(|ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(hint)
                            .font(font(&ctx, 12., REGULAR))
                            .color(colors().muted),
                    )
                    .truncate(),
                )
            });
        });
    let before = m.appearance;
    let old_wallpaper = m.theme;
    let old_indexed = m.indexed;
    let row_y = rect.bottom() - 52.;
    let footer = Rect::from_min_size(pos2(x, row_y), vec2(right - x, 36.));
    let body = Rect::from_min_max(pos(45.), pos2(right, row_y - 16.));
    let mut page = crate::region(ui, body, "settings-pages");
    if body.height() < 400. {
        page.spacing_mut().item_spacing.y = 3.0;
    }
    let mut state = std::mem::take(&mut m.settings);
    let mut action = None;
    let mut go = None;
    let mut active = "";
    let height = body.height();
    wiz_ui::settings::grouped_settings_view(&mut page, &mut state, GROUPS, |ui, id| {
        #[cfg(not(target_os = "linux"))]
        use crate::system_controls::Section;
        use wiz_ui::settings::settings_card;
        active = GROUPS
            .iter()
            .flat_map(|(_, pages)| *pages)
            .find(|page| page.id == id)
            .map_or("", |page| page.id);
        match id {
            "home" => go = crate::machine::home(ui),
            "network" => {
                #[cfg(target_os = "linux")]
                {
                    views.pages.connections.switches(ui);
                    if views.pages.connections.take_radios_changed() {
                        views.radios_changed();
                    }
                }
                views.show(ui, id);
                #[cfg(target_os = "linux")]
                {
                    if let Some(ssid) = views.wanted_company() {
                        views.pages.connections.join_company(ui, ssid);
                    }
                    views.pages.connections.show(ui);
                }
            }
            "sound" => {
                #[cfg(target_os = "linux")]
                let height = {
                    let top = ui.next_widget_position().y;
                    views.pages.sound_devices.show(ui);
                    height - (ui.next_widget_position().y - top)
                };
                let area = Rect::from_min_size(
                    ui.next_widget_position(),
                    vec2(ui.available_width(), (height - 44.).max(200.)),
                );
                views.show(&mut crate::region(ui, area, id), id);
                ui.advance_cursor_after_rect(area);
                #[cfg(target_os = "linux")]
                views.pages.options.show(ui, active);
            }
            #[cfg(target_os = "linux")]
            "mouse" | "access" => views.pages.options.show(ui, active),
            #[cfg(not(target_os = "linux"))]
            "mouse" => views.system.show(ui, Section::Mouse),
            "keyboard" => {
                #[cfg(target_os = "linux")]
                {
                    views.pages.layouts.show(ui);
                    views.pages.options.show(ui, active);
                }
                #[cfg(not(target_os = "linux"))]
                views.system.show(ui, Section::Keyboard);
            }
            #[cfg(not(target_os = "linux"))]
            "access" => views.system.show(ui, Section::Accessibility),
            #[cfg(not(target_os = "linux"))]
            "power" => views.system.show(ui, Section::Power),
            "display" => {
                #[cfg(target_os = "linux")]
                views.pages.monitors.show(ui);
                // The older page is for desktops without the display service.
                #[cfg(target_os = "linux")]
                let older = !views.pages.monitors.available();
                #[cfg(not(target_os = "linux"))]
                let older = true;
                if older {
                    views.machine.show(ui, id);
                }
                #[cfg(target_os = "linux")]
                views.pages.options.show(ui, active);
            }
            "storage" | "about" | "windows" => views.machine.show(ui, id),
            "themes" => {
                themes(ui, m);
                #[cfg(target_os = "linux")]
                {
                    views.pages.look.show(ui);
                    views.pages.options.show(ui, active);
                }
            }
            "shell" => {
                if crate::replacement::settings(ui, m) {
                    action = Some(Action::Session);
                }
                #[cfg(target_os = "linux")]
                views.pages.options.show(ui, active);
            }
            "taskbar" => {
                settings_card(ui, "Start button", None, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (mark, label) in [
                            (StartMark::Tiles, "Tiles"),
                            (StartMark::Spark, "Spark"),
                            (StartMark::Wiz, "Wiz"),
                        ] {
                            let selected = m.appearance.start_mark == mark;
                            let (area, res) =
                                ui.allocate_exact_size(vec2(90., 32.), Sense::click());
                            res.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::RadioButton,
                                    true,
                                    selected,
                                    label,
                                )
                            });
                            choice_frame(ui, area, &res, selected);
                            art::start_mark(
                                ui.painter(),
                                Rect::from_center_size(
                                    area.left_center() + vec2(18., 0.),
                                    Vec2::splat(18.),
                                ),
                                mark,
                            );
                            ui.painter().text(
                                area.left_center() + vec2(34., 0.),
                                Align2::LEFT_CENTER,
                                label,
                                font(ui.ctx(), 13., LABEL),
                                colors().text,
                            );
                            if res.clicked() {
                                m.appearance.start_mark = mark;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Alignment");
                        wiz_ui::radio_value(ui, &mut m.appearance.left, true, "Left");
                        wiz_ui::radio_value(ui, &mut m.appearance.left, false, "Center");
                    });
                });
                settings_card(ui, "Taskbar search", None, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (style, name) in [
                            (SearchStyle::Box, "Box"),
                            (SearchStyle::Icon, "Icon"),
                            (SearchStyle::Hidden, "Hidden"),
                        ] {
                            wiz_ui::radio_value(ui, &mut m.appearance.search, style, name);
                        }
                    });
                    switch_row(ui, "Show pinned apps", &mut m.appearance.show_pins);
                });
            }
            "icons" => {
                settings_card(
                    ui,
                    "Icon style",
                    Some("Applies to the taskbar, Start, search, tray apps and separate desktop."),
                    |ui| {
                        wiz_ui::radio_value(ui, &mut m.appearance.sunset_icons, true, "Wiz Sunset");
                        ui.horizontal_wrapped(|ui| {
                            for id in [
                                "explorer",
                                "photos",
                                "calculator",
                                "terminal",
                                "paint",
                                "settings",
                                "folder-downloads",
                                "file-pdf",
                            ] {
                                let (area, _) =
                                    ui.allocate_exact_size(Vec2::splat(28.), Sense::hover());
                                crate::sunset::paint(ui.painter(), area, id);
                            }
                        });
                        wiz_ui::radio_value(
                            ui,
                            &mut m.appearance.sunset_icons,
                            false,
                            if cfg!(windows) {
                                "Windows defaults"
                            } else {
                                "System defaults"
                            },
                        );
                    },
                );
                ui.label("Wiz Sunset keeps the original artwork for other apps and adds a tinted background.");
            }
            "clock" => {
                settings_card(
                    ui,
                    "Time format",
                    Some("Choose how the taskbar and desktop display the time."),
                    |ui| {
                        #[cfg(target_os = "linux")]
                        let before = m.appearance.clock_12h;
                        switch_row(ui, "Show date", &mut m.appearance.show_date);
                        ui.horizontal_wrapped(|ui| {
                            wiz_ui::radio_value(ui, &mut m.appearance.clock_12h, true, "12 hours");
                            wiz_ui::radio_value(ui, &mut m.appearance.clock_12h, false, "24 hours");
                        });
                        #[cfg(target_os = "linux")]
                        if before != m.appearance.clock_12h {
                            views.pages.date_time.use_12_hours(m.appearance.clock_12h);
                        }
                    },
                );
                #[cfg(target_os = "linux")]
                {
                    views.pages.date_time.show(ui);
                    views.pages.options.show(ui, active);
                }
            }
            "desktop" => {
                #[cfg(target_os = "linux")]
                views.pages.background.show(ui);
                #[cfg(target_os = "linux")]
                desktop_choices(ui, m);
                #[cfg(not(target_os = "linux"))]
                {
                    settings_card(
                        ui,
                        "Wallpaper",
                        Some("Changes the wallpaper on the separate desktop."),
                        |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (index, label) in art::THEMES.into_iter().enumerate() {
                                    wiz_ui::radio_value(ui, &mut m.theme, index, label);
                                }
                            });
                        },
                    );
                    settings_card(ui, "Desktop widgets", None, |ui| {
                        switch_row(ui, "Clock", &mut m.appearance.desktop_clock);
                        switch_row(ui, "Folder shortcuts", &mut m.appearance.desktop_shortcuts);
                        switch_row(ui, "Storage space", &mut m.appearance.storage);
                    });
                }
            }
            "shortcuts" => {
                #[cfg(target_os = "linux")]
                views.pages.shortcuts.show(ui);
                #[cfg(not(target_os = "linux"))]
                settings_card(
                    ui,
                    "Keyboard shortcuts",
                    Some("Change shortcuts and check for conflicts in KeyWiz."),
                    |ui| {
                        if ui.button("Open KeyWiz").clicked() {
                            action = Some(Action::KeyWiz);
                        }
                    },
                );
                settings_card(ui, "SearchWiz", None, |ui| {
                    if m.file_search {
                        switch_row(ui, "SearchWiz file results", &mut m.indexed);
                        ui.weak("Search the local filename index in Start.");
                    } else {
                        ui.weak("Install SearchWiz to include file results in Start.");
                    }
                });
                if cfg!(windows) && m.shared {
                    settings_card(
                        ui,
                        "Window snapping",
                        Some("Asks for layouts without suggestions for the next window."),
                        |ui| {
                            if ui.button("Windows snap settings").clicked() {
                                action = Some(Action::Multitasking);
                            }
                        },
                    );
                }
            }
            #[cfg(target_os = "linux")]
            _ => views.pages.show(ui, active),
            #[cfg(not(target_os = "linux"))]
            _ => {}
        }
    });
    views.retain(active);
    m.settings = if let Some(id) = go {
        wiz_ui::settings::SettingsState::on_page(id)
    } else {
        state
    };
    let button_width = ((footer.width() - 16.) / 3.).min(184.);
    let reset_rect = Rect::from_min_size(footer.min, vec2(button_width, 36.));
    let reset_pins = reset_rect.translate(vec2(button_width + 8., 0.));
    let leave = Rect::from_min_size(
        pos2(footer.right() - button_width, row_y),
        vec2(button_width, 36.),
    );
    if control(ui, reset_rect, "Reset appearance", Icon::Refresh, false) {
        m.appearance = crate::model::Appearance {
            replace_taskbar: m.appearance.replace_taskbar,
            ..Default::default()
        };
        m.theme = 0;
        m.choose_colors(&ctx, Some(Product::CoreWiz));
        if m.theme_error.is_none() {
            m.message("Appearance restored.");
        }
    }
    if before != m.appearance || old_wallpaper != m.theme || old_indexed != m.indexed {
        m.save();
    }
    if control(ui, reset_pins, "Restore pins", Icon::Refresh, false) {
        m.reset_pins();
        m.message("Default pins restored.");
    }
    let (label, icon, leave_action) = if own_session() {
        ("Sign out", Icon::Back, Action::Exit)
    } else if m.session {
        ("Return to Windows", Icon::Back, Action::Exit)
    } else if m.shared || cfg!(not(windows)) {
        ("Exit taskbar", Icon::Close, Action::Exit)
    } else {
        ("Separate desktop…", Icon::Forward, Action::Session)
    };
    if control(ui, leave, label, icon, m.session) {
        return Some(leave_action);
    }
    action
}

use wiz_ui::settings::SettingsPage;

/// Messages between our processes that open a settings page.
#[cfg(target_os = "linux")]
const PAGE_CODES: usize = 1000;

#[cfg(target_os = "linux")]
fn page_ids() -> impl Iterator<Item = &'static str> {
    GROUPS
        .iter()
        .flat_map(|(_, pages)| *pages)
        .map(|page| page.id)
}

#[cfg(target_os = "linux")]
pub fn page_code(id: &str) -> Option<usize> {
    let index = page_ids().position(|page| page == id)?;
    Some(PAGE_CODES + index)
}

#[cfg(target_os = "linux")]
pub fn page_of_code(code: usize) -> Option<&'static str> {
    page_ids().nth(code.checked_sub(PAGE_CODES)?)
}

const GROUPS: &[(&str, &[SettingsPage<'static>])] = &[
    (
        "",
        &[SettingsPage {
            id: "home",
            title: "Home",
            keywords: &["overview general"],
        }],
    ),
    (
        "Connections",
        &[
            SettingsPage {
                id: "network",
                title: "Network",
                keywords: &[
                    "wifi wi-fi wireless ethernet internet connection ip address adapter signal lan connect",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "bluetooth",
                title: "Bluetooth",
                keywords: &[
                    "wireless headphones headset mouse keyboard phone pair connect device battery",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "vpn",
                title: "VPN & proxy",
                keywords: &[
                    "virtual private network wireguard openvpn tunnel proxy server privacy",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "firewall",
                title: "Firewall",
                keywords: &["security protection incoming ports rules allow block"],
            },
        ],
    ),
    (
        "Devices",
        &[
            SettingsPage {
                id: "display",
                title: "Display",
                keywords: &[
                    "screen monitors resolution refresh scaling layout night light warm brightness rotate mirror projector",
                ],
            },
            SettingsPage {
                id: "sound",
                title: "Sound",
                keywords: &[
                    "audio mixer volume microphone input applications devices speakers output headphones mute",
                ],
            },
            SettingsPage {
                id: "mouse",
                title: if cfg!(windows) {
                    "Mouse"
                } else {
                    "Mouse & touchpad"
                },
                keywords: &[
                    "pointer speed cursor wheel scroll buttons primary left right touchpad tap click",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "gestures",
                title: "Gestures",
                keywords: &["touchpad touchscreen fingers swipe pinch tap"],
            },
            SettingsPage {
                id: "keyboard",
                title: "Keyboard",
                keywords: &[
                    "typing layout language input key repeat delay speed caret cursor blink",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "printers",
                title: "Printers",
                keywords: &["print scanner queue paper default"],
            },
        ],
    ),
    (
        "Appearance",
        &[
            SettingsPage {
                id: "themes",
                title: "Themes",
                keywords: &[
                    "colors colours palette appearance accent animations movement motion effects smooth apps default blue sky mint teal moss amber coral rose gold",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "fonts",
                title: "Fonts",
                keywords: &["text size scaling letters smoothing hinting monospace"],
            },
            SettingsPage {
                id: "desktop",
                title: "Desktop",
                keywords: &[
                    "wallpaper background picture photo tide dusk glacier clock widget storage folders shortcuts",
                ],
            },
            SettingsPage {
                id: "taskbar",
                title: "Taskbar",
                keywords: &[
                    "start alignment left center tiles spark icon wiz pinned apps search box hidden",
                ],
            },
            SettingsPage {
                id: "icons",
                title: "Icons",
                keywords: &[
                    "taskbar appearance sunset native defaults files folders start applications icons",
                ],
            },
        ],
    ),
    (
        "Apps",
        &[
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "apps",
                title: "Apps",
                keywords: &[
                    "default browser mail video music photos startup autostart sign-in installed programs uninstall remove",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "notifications",
                title: "Notifications",
                keywords: &["do not disturb pop-ups banners alerts messages sounds"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "multitasking",
                title: "Windows & workspaces",
                keywords: &[
                    "title bar buttons snap tiling focus alt tab switcher corners hot effects animations placement",
                ],
            },
            SettingsPage {
                id: "shortcuts",
                title: "Shortcuts",
                keywords: &[
                    "keyboard hotkey shortcut keywiz searchwiz file results index window snap layout suggestions",
                ],
            },
        ],
    ),
    (
        "Personal",
        &[
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "accounts",
                title: "Accounts",
                keywords: &["user name picture password administrator sign-in login family add"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "lock",
                title: "Lock screen",
                keywords: &["screen saver password privacy timeout away"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "greeter",
                title: "Sign-in screen",
                keywords: &["login greeter background user list automatic"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "privacy",
                title: "Privacy",
                keywords: &["recent files history forget internet check"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "language",
                title: "Language & region",
                keywords: &["locale formats country currency units translation"],
            },
            SettingsPage {
                id: "clock",
                title: "Date & time",
                keywords: &[
                    "clock taskbar time zone timezone city format 12 24 hours date automatic internet ntp",
                ],
            },
            SettingsPage {
                id: "access",
                title: "Accessibility",
                keywords: &[
                    "visual effects vision animation font smoothing text cursor motion notification duration caret",
                ],
            },
        ],
    ),
    (
        "System",
        &[
            SettingsPage {
                id: "power",
                title: "Power & sleep",
                keywords: &[
                    "screen off battery timeout energy idle plugged in monitor plan lid button hibernate shut down dim",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "updates",
                title: "Updates",
                keywords: &["upgrade security software firmware drivers nvidia version"],
            },
            SettingsPage {
                id: "storage",
                title: "Storage",
                keywords: &["disk space drives filesystem free capacity files"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "backup",
                title: "Backup",
                keywords: &["restore snapshot timeshift recovery copy"],
            },
            SettingsPage {
                id: "shell",
                title: if cfg!(windows) {
                    "Windows shell"
                } else {
                    "Desktop shell"
                },
                keywords: &[
                    "replacement explorer overlay taskbar startup sign-in login policy recovery restore",
                ],
            },
            SettingsPage {
                id: "windows",
                title: if cfg!(windows) {
                    "Windows settings"
                } else {
                    "More tools"
                },
                #[cfg(not(windows))]
                keywords: &[
                    "app store software sources drivers disks usage snapshot color profile tablet thunderbolt online accounts",
                ],
                #[cfg(windows)]
                keywords: &[
                    "advanced bluetooth devices printers audio microphone sound input apps default startup notifications privacy security update account time language region vpn proxy wifi hotspot backup",
                ],
            },
            SettingsPage {
                id: "about",
                title: "About this PC",
                keywords: &[
                    "system processor cpu memory ram version build hardware specifications",
                ],
            },
        ],
    ),
];

/// Whether ShellWiz is the whole Linux desktop, so leaving it signs out.
pub fn own_session() -> bool {
    #[cfg(target_os = "linux")]
    return crate::session::own();
    #[cfg(not(target_os = "linux"))]
    false
}

/// Opens the file browser where no app entry for it exists.
pub fn home_folder() -> Option<Action> {
    cfg!(not(windows)).then(std::env::home_dir)?.map(|path| {
        Action::Launch(shellwiz::catalog::Entry {
            label: "FileWiz".into(),
            path,
            kind: shellwiz::catalog::Kind::Folder,
        })
    })
}

const THEMES: [(Product, &str); 8] = [
    (Product::CoreWiz, "Sky"),
    (Product::ZipWiz, "Teal"),
    (Product::SpaceWiz, "Mint"),
    (Product::BenchWiz, "Moss"),
    (Product::StartWiz, "Gold"),
    (Product::CopyWiz, "Amber"),
    (Product::GrepWiz, "Coral"),
    (Product::WatchWiz, "Rose"),
];

pub(crate) fn switch_row(ui: &mut Ui, label: &str, value: &mut bool) {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), wiz_ui::CONTROL_HEIGHT),
        Sense::hover(),
    );
    wiz_ui::switch_at(ui, rect, value, label);
}

fn choice_frame(ui: &Ui, rect: Rect, response: &egui::Response, selected: bool) {
    let p = colors();
    let fill = if selected {
        p.active
    } else if response.hovered() {
        p.hover
    } else {
        p.panel
    };
    let stroke = if selected || response.has_focus() {
        p.accent
    } else {
        p.line
    };
    ui.painter().rect(
        rect,
        8,
        fill,
        Stroke::new(
            if response.has_focus() {
                2.0_f32
            } else {
                1.0_f32
            },
            stroke,
        ),
        StrokeKind::Inside,
    );
}

fn themes(ui: &mut Ui, m: &mut Model) {
    use wiz_ui::settings::settings_card;
    let selected = wiz_ui::theme::selected(ui.ctx());
    if let Some(error) = &m.theme_error {
        ui.colored_label(ui.visuals().error_fg_color, error);
    }
    settings_card(ui, "Movement", None, |ui| {
        let mut moving = wiz_ui::theme::animations(ui.ctx());
        let before = moving;
        switch_row(ui, "Smooth animations", &mut moving);
        if moving != before {
            m.choose_animations(ui.ctx(), moving);
        }
        if moving && !crate::motion::allowed() {
            ui.label(
                egui::RichText::new(
                    "Off for the whole system right now. You can change that under Accessibility.",
                )
                .color(colors().muted),
            );
        }
    });
    settings_card(ui, "Colors", None, |ui| {
        let mut own = selected.is_none();
        switch_row(ui, "Use each app’s original colors", &mut own);
        if own != selected.is_none() {
            m.choose_colors(ui.ctx(), (!own).then_some(Product::CoreWiz));
        }
        let column_width = ((ui.available_width() - 3. * wiz_ui::metrics::GAP) / 4.).floor();
        for row in THEMES.chunks(4) {
            ui.horizontal(|ui| {
                for &(product, name) in row {
                    let active = Some(product) == selected;
                    let (rect, res) =
                        ui.allocate_exact_size(vec2(column_width, 76.), Sense::click());
                    res.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::RadioButton,
                            true,
                            active,
                            name,
                        )
                    });
                    choice_frame(ui, rect, &res, active);
                    let pal = product.palette();
                    let p = ui.painter();
                    let tile = Rect::from_min_max(
                        rect.min + vec2(6., 6.),
                        rect.right_bottom() - vec2(6., 29.),
                    );
                    p.rect_filled(tile, 5, pal.bg);
                    let pane = tile.shrink(5.);
                    let nav =
                        Rect::from_min_size(pane.min, vec2(pane.width() * 0.26, pane.height()));
                    p.rect_filled(nav, 3, pal.surface);
                    p.rect_filled(
                        Rect::from_min_size(nav.min + vec2(3., 4.), vec2(nav.width() - 6., 4.)),
                        2,
                        pal.accent,
                    );
                    let start = nav.right() + 5.;
                    let width = pane.right() - start;
                    for (dy, len, color) in [
                        (2., 0.74, pal.muted),
                        (10., 0.94, pal.line),
                        (20., 0.53, pal.accent),
                    ] {
                        p.rect_filled(
                            Rect::from_min_size(
                                pos2(start, pane.top() + dy),
                                vec2(width * len, if dy == 20. { 7. } else { 4. }),
                            ),
                            2,
                            color,
                        );
                    }
                    let dot = pos2(rect.left() + 12., rect.bottom() - 15.);
                    p.circle_filled(dot, 5., pal.accent);
                    p.text(
                        dot + vec2(10., 0.),
                        Align2::LEFT_CENTER,
                        name,
                        font(ui.ctx(), 12., LABEL),
                        pal.text,
                    );
                    if active {
                        let corner = tile.right_top() + vec2(-7., 7.);
                        p.circle_filled(corner, 7., pal.accent);
                        p.line_segment(
                            [corner + vec2(-3., 0.), corner + vec2(-1., 2.)],
                            Stroke::new(1.6_f32, pal.ink),
                        );
                        p.line_segment(
                            [corner + vec2(-1., 2.), corner + vec2(3., -2.)],
                            Stroke::new(1.6_f32, pal.ink),
                        );
                    }
                    if res.clicked() {
                        m.choose_colors(ui.ctx(), Some(product));
                    }
                    res.on_hover_text(format!("{name} · {}", product.name()));
                }
            });
        }
    });
    ui.label(
        egui::RichText::new(if selected.is_none() {
            "Each app uses its own colors. Pick a theme to share it between them."
        } else {
            "The desktop and compatible apps update as soon as you choose a theme."
        })
        .color(colors().muted),
    );
}
