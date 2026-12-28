//! One frame: what has arrived is taken in, then everything is drawn.
use super::*;
use crate::bar_edge::Dock;
#[cfg(target_os = "linux")]
use crate::model::BarPosition;

/// A floating taskbar is clipped at the OS level. Include each popup and
/// dialog separately so the empty space between them still passes clicks
/// through to the applications below.
fn floating_areas(ctx: &egui::Context) -> Vec<Rect> {
    let popups = egui::Popup::is_any_open(ctx);
    let areas = ctx.memory(|memory| {
        memory
            .layer_ids()
            .filter(|layer| {
                layer.order == egui::Order::Middle
                    || (popups && layer.order == egui::Order::Foreground)
            })
            .filter(|layer| memory.areas().is_visible(layer))
            .filter_map(|layer| Some((layer, memory.area_rect(layer.id)?)))
            .filter(|(_, rect)| rect.is_positive() && rect.is_finite())
            .collect::<Vec<_>>()
    });
    // egui remembers visible areas for one more frame. Release a closed
    // dialog's region as soon as it stops painting.
    ctx.graphics(|graphics| {
        areas
            .into_iter()
            .filter_map(|(layer, rect)| (!graphics.get(layer)?.is_empty()).then_some(rect))
            .collect()
    })
}

impl App {
    fn desktop_area(&mut self, ui: &mut Ui, area: Rect) -> Option<Action> {
        #[cfg(target_os = "linux")]
        if self.mode.background() {
            native::follow_desktop_look(ui.ctx());
            self.answer_call(ui.ctx());
        }
        let d = self.desktop.as_mut()?;
        d.prepare(
            ui.ctx(),
            self.model.theme,
            self.mode.background() && self.model.appearance.own_picture,
        );
        #[cfg(target_os = "linux")]
        if self.mode.background() && !d.ready() {
            return None;
        }
        let mut surface = area;
        if self.mode.background() {
            let v = native::virtual_screen();
            let pri = native::primary();
            let px = ui.ctx().pixels_per_point();
            let origin = area.min + vec2(-v.left as f32, -v.top as f32) / px;
            let corner = |x: i32, y: i32| origin + vec2(x as f32, y as f32) / px;
            surface = Rect::from_min_max(corner(pri.left, pri.top), corner(pri.right, pri.bottom));
            if !d.paint_picture(ui, area, (v.left, v.top)) {
                d.paint(ui, area);
                d.paint(ui, surface);
            }
            let dock = Dock::of(&self.model.appearance);
            let kept = dock.band(surface, dock.depth() * native::dpi() / px);
            surface = dock.room(surface, kept, 0.0);
        } else {
            d.paint(ui, area)
        }
        let mut layer = region(ui, surface, "wall");
        let showing = self.model.panel != Panel::Closed;
        if showing {
            layer.disable()
        }
        #[cfg(target_os = "linux")]
        if self.mode.background() {
            // Widgets are on top of the empty part, which takes clicks as well.
            let icons = d
                .icons
                .show(&mut layer, surface, &mut self.model, self.host.handle);
            let left = std::mem::take(&mut d.icons.left);
            let action = d.widgets(&mut layer, surface, &self.model).or(icons);
            if left {
                self.leave_desktop();
            }
            return action;
        }
        let result = d.ui(&mut layer, surface, &self.model, self.mode.background());
        if !showing { result } else { None }
    }
}

/// Puts the keyboard on the first control that is drawn after this, so that
/// Tab does not have to go along the rest of the taskbar first.
fn enter(ui: &mut Ui) {
    let id = egui::Id::new("panel start");
    ui.memory_mut(|memory| {
        memory.request_focus(id);
        memory.move_focus(egui::FocusDirection::Next);
    });
    let start = Rect::from_min_size(ui.max_rect().min, egui::Vec2::ZERO);
    ui.interact(start, id, egui::Sense::focusable_noninteractive());
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // The taskbar window is taller than the bar. Windows clips it to a
        // region and other systems blend the empty part with the desktop.
        if cfg!(not(windows)) && (self.mode.floating() || self.mode.background()) {
            [0.; 4]
        } else {
            egui::Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
        }
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        crate::access::menu_key(ctx, input);
    }
    /// Also runs while nothing of the window can be seen. Drawing stops then,
    /// and a resized window can hide the bar that way: its shape is still that
    /// of the old size. So the bar is put back from here.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(windows)]
        if let Some(styling) = &mut self.styling {
            self.model.window_style.refresh();
            styling.follow(ctx, &self.model.window_style.current);
        }
        let hidden = ctx.input(|input| input.viewport().visible()) == Some(false);
        if !hidden || !self.mode.floating() {
            return;
        }
        if !self.follow_displays() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.host
            .shape(Panel::Closed, Rect::NOTHING, ctx.pixels_per_point(), None);
        ctx.request_repaint_after(Duration::from_millis(100));
    }
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let name = if self.mode.background() {
            "Desktop"
        } else {
            "Taskbar"
        };
        self.frames.count(ui.ctx(), name);
        crate::access::window(ui.ctx(), name);
        crate::sizes::follow(ui.ctx(), &self.model.appearance);
        self.draw(ui);
        #[cfg(debug_assertions)]
        crate::text_check::look(ui.ctx(), name);
    }
}

impl App {
    /// Keeps the bars on the right screens. False ends this one.
    fn follow_displays(&mut self) -> bool {
        #[cfg(target_os = "linux")]
        if let Some(bars) = &mut self.bars {
            bars.desktop = self.model.appearance.own_desktop
                && self.mode == Mode::Current
                && !self.verify
                && desktop::can_replace();
        }
        self.bars
            .as_mut()
            .is_none_or(|bars| bars.poll(&mut self.host))
    }

    /// Super+B: the keyboard goes to the taskbar, and Escape gives it back.
    pub(super) fn enter_taskbar(&mut self, ctx: &egui::Context) {
        self.panel(Panel::Closed);
        let origin = tasks::foreground();
        if origin != 0 && origin != self.host.handle {
            self.return_focus = Some((origin, native::owner(origin)));
        }
        self.opener = None;
        self.host.conceal(false);
        self.host.raise_without_focus();
        native::focus(self.host.handle);
        self.ui.take_keys();
        ctx.request_repaint();
    }

    /// Escape on the taskbar itself. egui has let go of the control already.
    fn leave_taskbar(&mut self, ctx: &egui::Context) {
        let escape = ctx.input_mut(|input| {
            input.focused && input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
        });
        if escape
            && let Some((origin, pid)) = self.return_focus.take()
            && native::alive(origin, pid)
        {
            self.opener = None;
            native::focus(origin);
        }
    }

    /// Draws the open panel.
    pub(super) fn pane(&mut self, pane: &mut Ui) -> Option<Action> {
        if std::mem::take(&mut self.enter_panel) {
            enter(pane);
        }
        match self.model.panel {
            Panel::Closed => None,
            Panel::Start => {
                let action = self.ui.menu(pane, &self.model.view());
                self.model.query(self.ui.file_query());
                action
            }
            Panel::Previews => {
                let destination = if self.capture { 0 } else { self.host.handle };
                self.previews
                    .as_mut()
                    .map_or(Some(Action::Dismiss), |gallery| {
                        gallery.show(pane, &self.model.view(), destination)
                    })
            }
            Panel::TaskMenu => self
                .app_menu
                .as_mut()
                .map_or(Some(Action::Dismiss), |menu| {
                    menu.show(pane, &self.model.view())
                }),
            Panel::Windows => self
                .window_picker
                .as_mut()
                .map_or(Some(Action::Dismiss), |picker| {
                    picker.show(pane, &self.model.view())
                }),
            Panel::TrayApps => self.tray_apps.show_beside(
                pane,
                self.model.shared,
                self.capture,
                self.model.appearance.sunset_icons,
                &mut self.ui.shelf,
            ),
            Panel::Shortcuts => {
                let mut view = self.model.view();
                // Render the shared bar's complete shortcuts in the capture harness.
                if self.capture {
                    view.shared = true;
                }
                desktop::shortcuts(pane, &view)
            }
            Panel::Notifications => {
                self.model.notifications.show(pane);
                None
            }
            Panel::Quick => self.tray.quick(pane),
            Panel::Network | Panel::Mixer => {
                self.settings.flyout(pane, self.model.panel, self.capture)
            }
            #[cfg(target_os = "linux")]
            Panel::Signs => crate::tray::signs::panel(pane),
            Panel::Calendar => {
                self.tray.calendar(pane, &self.model.appearance);
                None
            }
            Panel::Clipboard => crate::clips::panel(pane, &mut self.model),
            #[cfg(target_os = "linux")]
            Panel::Emoji => crate::emoji::panel(pane, self.return_focus, self.host.handle),
            _ => desktop::options(pane, &mut self.model),
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let r = ui.max_rect();
        if self.win_key.as_mut().is_some_and(win_key::Listener::exited) {
            self.win_key = None;
            self.model
                .message("Windows is handling Start. Use the Wiz Start shortcut.");
        }
        if !self.follow_displays() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.host
            .check(self.mode.floating(), self.mode.background());
        if self.mode.floating() {
            let middle = self.model.appearance.launcher == model::Launcher::Middle;
            // A full screen Start needs the whole height as well.
            let full = self.model.appearance.start_size == model::StartSize::Full;
            // Pop-ups belong in the lower corner of the screen, which the
            // window of a bar at the top or on the left does not reach.
            #[cfg(target_os = "linux")]
            let full = {
                let edge = Dock::of(&self.model.appearance).edge;
                let far = matches!(edge, BarPosition::Top | BarPosition::Left);
                full || notices::tall_stack() || (self.popped_up && far)
            };
            // More than one player or a message can need more than usual.
            let tall = self.model.panel == Panel::Quick && self.tray.quick_height() > MENU_H;
            let room = if middle || full || tall {
                f32::INFINITY
            } else {
                PANEL_ROOM
            };
            self.host.make_room(room);
        }
        let real = !(self.verify || self.capture);
        motion::follow(&ctx, !real);
        if real && !keeper::safe() && matches!(self.mode, Mode::Current | Mode::Shell) {
            self.looks.run(&ctx, &self.model.appearance);
        }
        if self.mode.floating() {
            let on = self.model.appearance.see_through && real && !keeper::safe();
            // Only then is the picture on the desktop the one that we know.
            #[cfg(target_os = "linux")]
            let on = on && self.model.appearance.own_desktop && desktop::can_replace();
            let (corner, scale) = self.host.stands(ctx.pixels_per_point());
            crate::depth::follow(&ctx, on, corner, scale);
        }
        #[cfg(target_os = "linux")]
        {
            session::use_own_lock(self.model.appearance.own_lock);
            if self.mode == Mode::Current && session::own() {
                input_settings::use_windows(&self.model.appearance);
            }
            lock_news::follow(&self.model.appearance);
        }
        let prepare_sample = self.capture && !self.model.loaded;
        self.model.poll(&ctx, self.host.handle);
        if prepare_sample && self.model.loaded {
            // Show both Wiz product marks and Windows art on the six visible fixture pins.
            let sample = [
                "SearchWiz",
                "Notepad",
                "Calculator",
                "FileWiz",
                "Task Manager",
                "Windows Terminal",
            ];
            self.model.pins.sort_by_key(|entry| {
                sample
                    .iter()
                    .position(|label| *label == entry.label)
                    .unwrap_or(sample.len())
            });
        }
        if let Err(message) = self.show_desktop.poll() {
            self.model.message(message);
        }
        if self.show_desktop.is_pending() {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        if let Some(bindings) = &mut self.bindings {
            if let Some(e) = bindings.poll() {
                self.model.message(e);
            }
            if self.model.hotkey != bindings.start {
                self.model.hotkey.clone_from(&bindings.start);
            }
            if self.mode == Mode::Keys
                && (current::Instance::bar_running() || !bindings.background_enabled())
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        if (self.bindings.is_some() || self.mode == Mode::Secondary)
            && let Some(e) = self.snap.update(&ctx, self.host.session)
        {
            self.model.message(e);
        }
        if self.bindings.is_some()
            && let Some(key) = bindings::pending()
        {
            self.shortcut(key, &ctx);
            if self.model.panel != Panel::Closed {
                self.frames.opened_by(bindings::came());
            }
        }
        while let Ok((serial, result)) = self.launch_rx.try_recv() {
            match result {
                Ok(Some(child)) if self.verify => self.check.launched(child),
                Err(message) => {
                    self.model.message(message);
                    // A slow launch can fail after the user has switched apps.
                    // Keep the notice without pulling them back into Start.
                    if serial == self.action_serial
                        && !self.mode.background()
                        && self.model.panel == Panel::Closed
                        && tasks::foreground() == self.host.handle
                    {
                        self.panel(Panel::Start);
                    }
                }
                _ => {}
            }
        }
        if self.capture {
            self.model.tasks.clear();
            if matches!(
                self.model.panel,
                Panel::Windows | Panel::Previews | Panel::TaskMenu
            ) {
                for (i, title) in ["Projects", "Downloads", "Vacation photos"]
                    .into_iter()
                    .enumerate()
                {
                    self.model.tasks.push(tasks::Task {
                        id: (i + 1) as isize,
                        pid: 0,
                        title: title.into(),
                        app: "FileWiz".into(),
                        package: None,
                        sunset_id: None,
                        icon: None,
                        minimized: i == 1,
                    });
                }
                self.model.active = 1;
            }
        }
        #[cfg(any(target_os = "linux", windows))]
        if matches!(self.mode, Mode::Current | Mode::Shell)
            && !self.verify
            && !self.capture
            && let Some(action) = crate::corners::follow(&ctx, &self.model.appearance)
        {
            self.action(action, &ctx);
        }
        #[cfg(target_os = "linux")]
        if self.mode == Mode::Current {
            if let Some(action) = crate::swipes::follow(&self.model.appearance) {
                self.action(action, &ctx);
            }
            self.switch_windows(&ctx);
            self.show_window_menu(&ctx);
            self.show_glance(&ctx);
            self.show_screen_keys(&ctx);
        }
        #[cfg(target_os = "linux")]
        let placed = wm::ours::get().is_some();
        #[cfg(not(target_os = "linux"))]
        let placed = false;
        // Only one of the programs does it, or they would all move a window.
        if !placed && matches!(self.mode, Mode::Current | Mode::Shell | Mode::Bar) {
            self.place_new_windows();
        }
        if self.mode == Mode::Current && native::win_start_requested() {
            self.action(Action::Toggle, &ctx);
        }
        match native::toggle_requested() {
            code if matches!(self.mode, Mode::Current | Mode::Shell)
                && code == bars::EXIT as i32 =>
            {
                self.action(Action::Exit, &ctx)
            }
            code if matches!(self.mode, Mode::Current | Mode::Shell)
                && code == bars::SHOW_DESKTOP as i32 =>
            {
                self.action(Action::MinimizeAll, &ctx)
            }
            31 if self.mode == Mode::Shell => self.action(Action::Notifications, &ctx),
            32 if self.mode == Mode::Shell => self.action(Action::SnapLayouts, &ctx),
            33 if self.mode == Mode::Shell => self.snap_window(snap::Command::Left),
            34 if self.mode == Mode::Shell => self.snap_window(snap::Command::Right),
            35 if self.mode == Mode::Shell => self.snap_window(snap::Command::Maximize),
            36 if self.mode == Mode::Shell => self.snap_window(snap::Command::Restore),
            1 => self.action(Action::Toggle, &ctx),
            2 => self.open_settings(&ctx, None),
            9 => self.open_settings(&ctx, Some("network")),
            10 => self.open_settings(&ctx, Some("sound")),
            3 if self.mode == Mode::Shell => {
                if let Some(home) = self.model.places.first().cloned() {
                    self.action(Action::Launch(home), &ctx)
                }
            }
            4 if self.mode == Mode::Shell => self.action(Action::MinimizeAll, &ctx),
            6 if self.mode == Mode::Shell => self.open_settings(&ctx, None),
            #[cfg(target_os = "linux")]
            code if crate::pages::of_code(code as usize).is_some() => {
                self.open_settings(&ctx, crate::pages::of_code(code as usize));
            }
            #[cfg(target_os = "linux")]
            code if crate::commands::of_code(code as usize).is_some() => {
                if let Some(command) = crate::commands::of_code(code as usize) {
                    self.action(command.action.clone(), &ctx);
                }
            }
            t @ 0x100..=0x17f if self.mode.background() => {
                self.model.theme = self.model.appearance.apply_wallpaper_message(t as usize);
            }
            _ => {}
        }
        if self.model.shared
            && !self.capture
            && let Err(e) = self.current.poll(
                &mut self.host,
                &ctx,
                self.mode == Mode::Keys,
                self.model.panel == Panel::Closed,
                self.replacement.active(),
            )
        {
            self.model.message(e);
            self.panel(Panel::Start);
        }
        if !self.mode.background()
            && self.model.panel != Panel::Confirm
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma))
        {
            self.open_settings(&ctx, None);
        }
        // Preview is an ordinary window. Shell and taskbar modes keep their native layout.
        if self.mode == Mode::Preview {
            let response = wiz_ui::Header::new(wiz_ui::Product::ShellWiz).show_inside(ui, |bar| {
                bar.leading(|ui| ui.label("Desktop preview"));
                bar.trailing(|ui| {
                    ui.add(wiz_ui::Button::icon(
                        wiz_ui::icons::Icon::Settings,
                        "Settings (Ctrl+,)",
                    ))
                })
            });
            if response.clicked() {
                self.open_settings(&ctx, None);
            }
        }
        let (bar, popup) = self.panel_layout(r);
        let dock = Dock::of(&self.model.appearance);
        let bounds = self.bar_bounds(r);
        let popup = panels::panel_motion::whole_pixels(popup, ctx.pixels_per_point());
        if let Some(name) = panels::panel_name(self.model.panel) {
            crate::access::window(&ctx, name);
            crate::access::say(&ctx, "panel", name);
        }
        let showing = self.model.panel != Panel::Closed;
        if !showing {
            // Where Escape brings the keyboard back to.
            self.opener = ctx.memory(|memory| memory.focused());
        }
        if !showing && !self.mode.background() && self.return_focus.is_some() {
            self.leave_taskbar(&ctx);
        }
        if showing && !self.capture && !self.verify {
            // While a tray icon is in the hand, Escape gives that up.
            // A file menu can reach past Start. Let egui handle Escape and
            // clicks on its commands before dismissing the containing panel.
            let menu = self.model.panel == Panel::Start && egui::Popup::is_any_open(&ctx);
            let escape = !menu
                && !self.ui.shelf.moving()
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                && !(self.model.panel == Panel::Start && self.ui.back_from_search());
            #[cfg(target_os = "linux")]
            let escape = escape && !(self.model.panel == Panel::Emoji && crate::emoji::back());
            let outside = ctx.input(|i| {
                !menu
                    && i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !popup.contains(p) && !bar.contains(p))
            });
            let focused = ctx.input(|i| i.focused);
            if focused {
                self.unfocused_start = None;
            }
            let lost = self.model.panel != Panel::Previews
                && !focused
                && self.opened.elapsed() > Duration::from_millis(320)
                && self.unfocused_start.is_none_or(|origin| {
                    tasks::foreground() != origin || self.opened.elapsed() > Duration::from_secs(8)
                });
            #[cfg(target_os = "linux")]
            let lost = lost && !crate::emoji::busy();
            if let Some(opener) = self.opener.filter(|_| escape) {
                // The keyboard was on the taskbar, so it stays there.
                let before = self.return_focus.take();
                self.panel(Panel::Closed);
                self.return_focus = before;
                ctx.memory_mut(|memory| memory.request_focus(opener));
            } else if escape || outside || lost {
                self.opener = None;
                self.panel(Panel::Closed)
            }
        }
        let mut action = None;
        if self.mode.floating() {
            if self.host.session {
                let active = tasks::foreground();
                let app = self
                    .model
                    .tasks
                    .iter()
                    .any(|task| task.id == active && !task.minimized)
                    .then_some(active);
                self.host
                    .yield_to_app(self.model.panel, app, ctx.pixels_per_point());
            }
        } else {
            let area = if self.mode.background() {
                r
            } else {
                dock.room(bounds, bar, 0.0)
            };
            action = self.desktop_area(ui, area);
        }
        // Where the panel takes clicks, and where else it can be seen.
        let mut moving = (popup, None);
        if !self.mode.background() {
            let mut strip = region(ui, dock.band(bounds, dock.depth()), "taskbar");
            #[cfg(target_os = "linux")]
            crate::surfaces::drop_files::seen(&ctx, || self.host.pointer(ctx.pixels_per_point()));
            self.tray
                .set_live_volume_wheel(self.mode.overlay() && !self.verify && !self.capture);
            action = self
                .ui
                .bar(
                    &mut strip,
                    &self.model.view(),
                    &mut self.tray,
                    self.window_picker.as_mut(),
                )
                .or(action);
            let drawn = self.draw_panel(ui, bar, popup);
            action = drawn.action.or(action);
            moving = (drawn.shaped, drawn.also);
        }
        #[cfg(target_os = "linux")]
        let banner = (!self.mode.background())
            .then(|| notices::banners(&ctx, dock.room(r, bar, 0.0)))
            .flatten();
        #[cfg(target_os = "linux")]
        {
            if self.popped_up != banner.is_some() {
                self.popped_up = banner.is_some();
                ctx.request_repaint();
            }
        }
        #[cfg(target_os = "linux")]
        let action = action.or_else(|| notices::take_more_asked().then_some(Action::Notifications));
        // File commands can outlive Start and its popup.
        contextwiz::dialogs(&ctx);
        if self.mode.floating() {
            let extra = floating_areas(&ctx)
                .into_iter()
                .chain(native::tooltip_bounds(&ctx));
            #[cfg(target_os = "linux")]
            let extra = extra.chain(banner);
            self.host
                .shape(self.model.panel, moving.0, ctx.pixels_per_point(), extra);
            self.show_around_panel(&ctx, moving.1);
            self.replacement.sync(
                &self.host,
                self.model.appearance.replace_taskbar,
                self.current.handing_off(),
            );
            self.model.shell_mode = self.replacement.status;
        }
        if let Some(a) = action {
            let by_key = ctx.input(|input| {
                input.key_pressed(egui::Key::Enter) || input.key_pressed(egui::Key::Space)
            });
            self.action(a, &ctx);
            // Start has its search field, which takes the keyboard itself.
            let opened = !showing && !matches!(self.model.panel, Panel::Closed | Panel::Start);
            self.enter_panel = by_key && opened;
        } else if self.mode.floating() || self.mode == Mode::Preview {
            self.preview_hover(&ctx, bar, popup);
        }
        // Started for the settings alone, the window behind them is shown later
        // and would lie over them.
        #[cfg(windows)]
        if has("--settings") && (1..3).contains(&self.started.elapsed().as_secs()) {
            self.settings.raise();
        }
        if self.settings.open
            && let Some(a) = self.settings.window(&ctx, &mut self.model)
        {
            self.action(a, &ctx);
        }
        if self.mode.session() || cfg!(target_os = "linux") {
            self.handle_background(&ctx)
        }
        #[cfg(windows)]
        if self.verify && self.mode == Mode::Current {
            self.probe_attach(&ctx, bar, popup);
        }
        if (self.verify && self.mode == Mode::Shell) || self.capture {
            self.probe(&ctx, bar, popup)
        }
        #[cfg(windows)]
        if self.mode == Mode::Shell && self.ready && has("--timed") {
            self.demo(&ctx)
        }
        let settled = cfg!(target_os = "linux") && self.started.elapsed().as_secs() > 15;
        ctx.request_repaint_after(Duration::from_millis(if self.mode.background() {
            // Widgets are slow, and changes in the settings wake the desktop.
            if settled { 2000 } else { 700 }
        } else if self.capture || self.verify {
            70
        } else if self.model.panel != Panel::Closed {
            100
        } else if settled && !self.settings.open {
            // Windows, keys, signs and saved settings all wake the taskbar.
            // This only keeps the clock and the displays right.
            1000
        } else {
            210
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_dialogs_leave_the_space_between_them_free() {
        let ctx = egui::Context::default();
        for frame in 0..2 {
            let _ = ctx.run_ui(Default::default(), |ui| {
                for (title, left) in [("First", 12.), ("Second", 650.)] {
                    egui::Window::new(title)
                        .fixed_pos(egui::pos2(left, 12.))
                        .fixed_size(egui::vec2(180., 110.))
                        .show(ui.ctx(), |ui| {
                            ui.label(title);
                        });
                }
                let anchor = ui.button("Search result");
                egui::Popup::menu(&anchor)
                    .open_memory(Some(true.into()))
                    .at_position(egui::pos2(350., 250.))
                    .show(|ui| {
                        ui.label("File actions");
                    });
                if frame == 0 {
                    return;
                }
                let areas = floating_areas(ui.ctx());
                assert!(areas.iter().any(|r| r.contains(egui::pos2(365., 260.))));
                assert!(areas.iter().any(|r| r.contains(egui::pos2(45., 45.))));
                assert!(areas.iter().any(|r| r.contains(egui::pos2(695., 45.))));
                assert!(!areas.iter().any(|r| r.contains(egui::pos2(450., 45.))));
            });
        }
        let _ = ctx.run_ui(Default::default(), |ui| {
            assert!(floating_areas(ui.ctx()).is_empty());
        });
    }

    #[test]
    fn a_panel_opened_with_a_key_takes_the_keyboard_at_its_first_control() {
        let ctx = egui::Context::default();
        let mut first = None;
        for opening in [true, false] {
            let _ = ctx.run_ui(Default::default(), |ui| {
                ui.button("Bar").surrender_focus();
                if opening {
                    enter(ui);
                }
                let button = ui.button("Panel");
                first = Some(button.id);
                let _ = ui.button("Next");
            });
        }
        assert_eq!(ctx.memory(|memory| memory.focused()), first);
    }
}
