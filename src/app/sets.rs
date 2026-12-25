//! Saves and opens sets of windows, and sees to it that new windows open the
//! way somebody wants.
use super::*;
use crate::window_sets::{self, Change, Member, Rule, Set, Wish};

impl App {
    /// Desktops with other window managers have placed a new window already.
    pub(super) fn place_new_windows(&mut self) {
        if !self.model.tasks_known {
            return;
        }
        let open = self.model.tasks.iter().map(|task| (task.id, task.pid));
        let news = self.waiting.news(open.collect());
        if news.is_empty() {
            return;
        }
        let saved = window_sets::saved();
        for (id, pid) in news {
            let mut tasks = self.model.tasks.iter();
            let Some(task) = tasks.find(|task| (task.id, task.pid) == (id, pid)) else {
                continue;
            };
            let app = tasks::known_as(task).unwrap_or_default();
            if let Some(manner) = self.waiting.manner(&app, &saved)
                && let Err(error) = self.snap.settle(id, pid, &manner)
            {
                log(&format!("{} did not get its place: {error}", task.app));
            }
        }
    }

    pub(super) fn windows_wish(&mut self, ctx: &egui::Context, wish: Wish) {
        let done = match wish {
            Wish::Save(name) => self.save_windows(name),
            Wish::Open(name) => self.open_set(ctx, &name),
            Wish::Remove(name) => window_sets::apply(&Change::Remove(name)),
            Wish::Keep(id, pid) => self.keep_manner(id, pid),
            Wish::Forget(app) => window_sets::apply(&Change::Forget(app)),
        };
        snap::keep_rules(&window_sets::saved().rules);
        if let Err(error) = done {
            self.model.message(error);
            self.panel(Panel::Notifications);
        }
        ctx.request_repaint();
    }

    fn save_windows(&mut self, name: Option<String>) -> Result<(), String> {
        let order = self.snap.stack();
        let above = |task: &&tasks::Task| order.iter().position(|id| *id == task.id);
        let mut open: Vec<_> = self.model.tasks.iter().collect();
        open.sort_by_key(above);
        let member = |task: &&tasks::Task| {
            Some(Member {
                app: tasks::known_as(task)?,
                name: task.app.clone(),
                start: tasks::relaunch_entry(task).map(|entry| entry.path),
                manner: self.snap.manner_of(task.id, task.pid)?,
            })
        };
        let mut set = Set {
            name: String::new(),
            windows: open.iter().filter_map(member).collect(),
        };
        if set.windows.is_empty() {
            return Err("There are no open windows to save.".into());
        }
        let name = name.map(|name| name.trim().to_owned());
        let name = name.filter(|name| !name.is_empty());
        let named = name.is_some();
        set.name = name.unwrap_or_else(|| window_sets::saved().name_for(&set));
        let told = format!("The open windows are saved as “{}”.", set.name);
        window_sets::apply(&Change::Set(set))?;
        if !named && !self.settings.open {
            self.model.message(told);
        }
        Ok(())
    }

    fn open_set(&mut self, ctx: &egui::Context, name: &str) -> Result<(), String> {
        let saved = window_sets::saved();
        let set = saved.set(name).ok_or("This set is not there any more.")?;
        let open: Vec<_> = self
            .model
            .tasks
            .iter()
            .filter_map(|task| Some((tasks::known_as(task)?, task.id, task.pid)))
            .collect();
        let apps: Vec<_> = open.iter().map(|(app, ..)| app.clone()).collect();
        let plan = window_sets::plan(set, &apps);
        let spaces = set.windows.iter().filter_map(|own| own.manner.workspace);
        self.snap.have_workspaces(spaces.max().unwrap_or(0) + 1)?;
        let mut failed = Vec::new();
        for (member, window) in plan.open {
            let (member, (_, id, pid)) = (&set.windows[member], &open[window]);
            if let Err(error) = self.snap.settle(*id, *pid, &member.manner) {
                failed.push(format!("{}: {error}", member.name));
            }
        }
        let mut entries = Vec::new();
        for member in plan.missing {
            let member = &set.windows[member];
            let Some(entry) = member.entry() else {
                failed.push(format!("{} cannot be started from here.", member.name));
                continue;
            };
            if !snap::expect(&member.app, &member.manner) {
                self.waiting
                    .expect(member.app.clone(), member.manner.clone());
            }
            entries.push(entry);
        }
        if !entries.is_empty() {
            self.work(ctx, move || {
                let failed: Vec<_> = entries
                    .iter()
                    .filter_map(|entry| open_entry(entry).err())
                    .collect();
                if failed.is_empty() {
                    Ok(None)
                } else {
                    Err(failed.join("\n"))
                }
            });
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(failed.join("\n"))
        }
    }

    /// From the menu of its title bar.
    #[cfg(target_os = "linux")]
    pub(super) fn keep_window(&mut self, ctx: &egui::Context, id: isize, on: bool) {
        let mut tasks = self.model.tasks.iter();
        let app = tasks.find(|task| task.id == id).and_then(tasks::known_as);
        match app {
            Some(app) if !on => self.windows_wish(ctx, Wish::Forget(app)),
            _ => self.windows_wish(ctx, Wish::Keep(id, 0)),
        }
    }

    fn keep_manner(&mut self, id: isize, pid: u32) -> Result<(), String> {
        const GONE: &str = "The window is no longer available.";
        let mut tasks = self.model.tasks.iter();
        let task = tasks.find(|task| task.id == id && (pid == 0 || task.pid == pid));
        let task = task.ok_or(GONE)?;
        let mut manner = self.snap.manner_of(id, task.pid).ok_or(GONE)?;
        // Nobody wants an app that opens out of sight.
        manner.minimized = false;
        let rule = Rule {
            app: tasks::known_as(task).ok_or("This window has no app of its own.")?,
            name: task.app.clone(),
            manner,
        };
        window_sets::apply(&Change::Rule(rule))
    }
}
