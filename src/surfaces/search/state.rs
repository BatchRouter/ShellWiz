//! What the search shows besides what it finds, and the work it starts itself.
//! It belongs to the menu, so a question never outlives it.
use super::super::*;
use super::extra::{Do, Extra};
use super::programs::{self, Program};
use super::recent::{self, Recent};
use super::{command_line, content, native, pinned, quick};
use crate::learned::rules::{self, Rules};
use crate::model::folders::{self, Cell};
use eframe::egui::Context;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// What takes the place of the results.
#[derive(Clone, Default)]
pub(in crate::surfaces) enum Shows {
    #[default]
    Results,
    Actions(Entry),
    /// Of a result that is no app, file or folder.
    Other {
        name: String,
        action: Action,
    },
    /// Of an entry under Recent.
    Recent(Entry),
    /// Of a pinned one.
    Pin(Entry),
    /// Which folder it goes into.
    Choose(Entry),
    Trash(usize),
    End(Program),
    Still(Program),
    /// What can be done with the row that offers a faster file search.
    Faster(content::Offer),
}

/// A folder of pinned apps as it is drawn.
#[derive(Clone)]
pub(in crate::surfaces) struct FolderTile {
    /// As it was typed, for the field where it is edited.
    pub(in crate::surfaces) name: String,
    pub(in crate::surfaces) title: String,
    pub(in crate::surfaces) apps: Vec<Entry>,
}

/// How work of the search ended.
pub(in crate::surfaces) enum Outcome {
    Done,
    Failed(String),
    /// It was asked to end and did not.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Still(Program),
    /// The menu stays as it is.
    Stays,
}

/// A question to the system that is asked once, away from the screen.
pub(in crate::surfaces) struct Fetch<T> {
    receiver: Option<Receiver<T>>,
    value: Option<T>,
}

impl<T> Default for Fetch<T> {
    fn default() -> Self {
        Self {
            receiver: None,
            value: None,
        }
    }
}

impl<T: Send + 'static> Fetch<T> {
    fn get(&mut self, ctx: &Context, ask: impl FnOnce() -> T + Send + 'static) -> Option<&T> {
        if self.value.is_none() && self.receiver.is_none() {
            self.receiver = Some(away(ctx, ask));
        }
        if let Some(Ok(value)) = self.receiver.as_ref().map(Receiver::try_recv) {
            self.value = Some(value);
            self.receiver = None;
        }
        self.value.as_ref()
    }
}

fn away<T: Send + 'static>(
    ctx: &Context,
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (sender, receiver) = mpsc::channel();
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let _ = sender.send(work());
        ctx.request_repaint();
    });
    receiver
}

#[derive(Default)]
pub(in crate::surfaces) struct State {
    begun: bool,
    /// What the view and the sentence belong to.
    query: String,
    view: Shows,
    pub(super) file_menu: Option<super::contexts::FileMenu>,
    pub(super) said: Option<String>,
    doing: Option<Receiver<Outcome>>,
    trash: Fetch<Option<usize>>,
    programs: Fetch<Vec<Program>>,
    recent: Fetch<Vec<Recent>>,
    offer: Fetch<Option<content::Offer>>,
    /// The search inside files. It ends when it is dropped, with the menu.
    inside: Option<content::Run>,
}

impl State {
    /// Whether something takes the place of the results.
    pub fn asking(&self) -> bool {
        !matches!(self.view, Shows::Results)
    }

    /// From a question or the actions back to the results.
    pub fn back(&mut self) -> bool {
        !matches!(std::mem::take(&mut self.view), Shows::Results)
    }
}

/// What is listed besides the usual results.
#[derive(Default)]
pub(in crate::surfaces) struct Found {
    pub answers: Vec<String>,
    /// Rows under their heading.
    pub extras: Vec<(&'static str, Vec<Extra>)>,
    /// Nothing else is listed.
    pub only: bool,
    pub recent: Vec<Recent>,
    /// The grid of pinned apps, when it has folders.
    pub cells: Option<Vec<Cell>>,
    pub folders: Vec<FolderTile>,
    /// The folder that is shown in place of everything.
    pub open: Option<FolderTile>,
    pub rules: std::sync::Arc<Rules>,
}

impl Surfaces {
    /// Before the search box is drawn. Some when the menu has done its work.
    pub(in crate::surfaces) fn begin_search(
        &mut self,
        ctx: &Context,
        data: &crate::View<'_>,
    ) -> Option<Action> {
        let state = &mut self.work;
        if !std::mem::replace(&mut state.begun, true) {
            content::seen();
            crate::learned::refresh(data.appearance.learn_from_use, ctx);
            if !data.appearance.show_recent {
                std::thread::spawn(recent::forget);
            }
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let before = rules::shown();
                if rules::read() != before {
                    ctx.request_repaint();
                }
            });
        }
        match state.doing.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Ok(Outcome::Done) => return Some(Action::Dismiss),
            Ok(Outcome::Failed(said)) => state.said = Some(said),
            Ok(Outcome::Stays) => {}
            Ok(Outcome::Still(program)) => {
                state.view = Shows::Still(program);
                self.selected = None;
            }
            Err(TryRecvError::Disconnected) => {}
        }
        state.doing = None;
        None
    }

    /// The rows of the search itself for what is typed now.
    pub(in crate::surfaces) fn found(&mut self, ctx: &Context, data: &crate::View<'_>) -> Found {
        let query = self.query.trim().to_owned();
        let state = &mut self.work;
        if !query.is_empty() {
            self.folder = None;
        }
        if state.query != self.query {
            state.query.clone_from(&self.query);
            state.file_menu = None;
            state.view = Shows::Results;
            state.said = None;
            state.doing = None;
        }
        let ask = content::asked(&query).filter(|_| native::content_tool());
        if ask.is_none() {
            state.inside = None;
        }
        let mut found = Found {
            rules: rules::shown(),
            ..Found::default()
        };
        if let Some(said) = &state.said {
            let row = Extra::note(Icon::Warning, said.clone(), "");
            found.extras.push(("Problem", vec![row]));
        }
        let view = match &state.view {
            Shows::Results => None,
            Shows::Actions(entry) => {
                let pinned = data.pins.iter().any(|pin| pin.path == entry.path);
                Some(("Actions", quick::actions(entry, pinned, &found.rules)))
            }
            Shows::Other { name, action } => {
                Some(("Actions", quick::other(name, action, &found.rules)))
            }
            Shows::Recent(entry) => Some(("Actions", quick::recent_actions(entry))),
            Shows::Pin(entry) => {
                let rows = pinned::actions(entry, data.pins, &folders::shown(ctx));
                Some(("Actions", rows))
            }
            Shows::Choose(entry) => {
                let rows = pinned::choose(entry, data.pins, &folders::shown(ctx));
                Some(("Put in a folder", rows))
            }
            Shows::Trash(count) => Some(("Please confirm", quick::ask_trash(*count))),
            Shows::End(program) => Some(("Please confirm", quick::ask_end(program))),
            Shows::Still(program) => Some(("Please confirm", quick::still_running(program))),
            Shows::Faster(offer) => Some(("Actions", content::faster_actions(offer))),
        };
        if let Some(view) = view {
            found.extras.push(view);
            found.only = true;
        } else if let Some(ask) = ask {
            if state.inside.as_ref().is_none_or(|run| run.query != query) {
                let left_out = found.rules.left_out.clone();
                state.inside = Some(content::Run::start(ctx, query, ask.clone(), left_out));
            }
            let rows = state.inside.as_ref().map(|run| run.rows(&ask));
            found
                .extras
                .push((content::INSIDE, rows.unwrap_or_default()));
            found.only = true;
        } else if let Some(line) = query.strip_prefix('>') {
            found
                .extras
                .push(("Run a command", command_line::rows(line)));
            found.only = true;
        } else if let Some(word) = programs::asked(&query).filter(|_| self.scope == Scope::All) {
            let windows = native::Windows::from(data.tasks);
            let programs = state.programs.get(ctx, move || native::programs(windows));
            let rows = programs::rows(programs.map(Vec::as_slice), &word);
            found.extras.push(("Programs", rows));
            found.only = true;
        } else {
            if query.is_empty() && !self.all_apps {
                pinned::grid(&mut found, data.pins, &folders::shown(ctx), &self.folder);
                if found.open.is_some() {
                    return found;
                }
            }
            if query.is_empty()
                && !self.all_apps
                && size::of(data.appearance) != StartSize::Compact
                && data.appearance.show_recent
                && !data.apps.is_empty()
            {
                let apps = data.apps.to_vec();
                let recent = state.recent.get(ctx, move || recent::read(apps));
                found.recent = recent.cloned().unwrap_or_default();
                let rules = found.rules.clone();
                found.recent.retain(|recent| {
                    recent.entry.kind == Kind::App || !rules.hides(&recent.entry.path)
                });
            }
            if self.scope == Scope::All {
                found.answers = crate::zones::answers(&query, data.appearance.clock_12h);
                if found.answers.is_empty() {
                    found.answers.extend(crate::calculator::answer(&query));
                } else {
                    // The time goes on while the answer is there.
                    ctx.request_repaint_after(std::time::Duration::from_secs(1));
                }
            }
            if self.scope.includes(Scope::Settings) {
                let mut rows = Vec::new();
                if let Some(light) = quick::wants_look(&query) {
                    rows.push(quick::look(light, wiz_ui::theme::look(ctx).light));
                }
                if quick::wants_trash(&query)
                    && let Some(&Some(count)) = state.trash.get(ctx, native::trash_count)
                {
                    rows.push(quick::trash(count));
                }
                #[cfg(target_os = "linux")]
                if let Some(minutes) = crate::timers::state::asked(&query)
                    && crate::timers::serving()
                {
                    rows.push(quick::timer(minutes));
                }
                rows.extend(quick::sets(&query, &crate::window_sets::saved()));
                if !rows.is_empty() {
                    found.extras.push(("Quick actions", rows));
                }
            }
            if query.chars().count() >= 2 && self.scope.includes(Scope::Files) {
                let wanted = query.chars().count() >= 3 && !found.rules.no_offer;
                if wanted && data.file_search {
                    let offer = content::may_offer()
                        .then(|| state.offer.get(ctx, native::index_offer))
                        .flatten();
                    if let Some(row) = content::faster_row(offer.and_then(Option::as_ref)) {
                        found.extras.push((content::FASTER, vec![row]));
                    }
                }
                if native::content_tool() {
                    let row = content::offer_inside(&query);
                    found.extras.push((content::INSIDE, vec![row]));
                }
            }
        }
        found
    }

    /// Shows what can be done with something.
    pub(in crate::surfaces) fn show_actions(&mut self, ctx: &Context, view: Shows) {
        self.show_view(ctx, view);
        // The first of them is the usual one.
        self.selected = Some(0);
    }

    fn show_view(&mut self, ctx: &Context, view: Shows) {
        self.work.view = view;
        self.selected = None;
        self.reset_scroll = true;
        self.focus_search = true;
        ctx.request_repaint();
    }

    /// Does what a row of the search itself stands for.
    pub(in crate::surfaces) fn perform(
        &mut self,
        ctx: &Context,
        data: &crate::View<'_>,
        does: Do,
    ) -> Option<Action> {
        // One thing at a time, so that nothing starts twice.
        if self.work.doing.is_some() {
            return None;
        }
        let work: Box<dyn FnOnce() -> Outcome + Send> = match does {
            Do::Nothing => return None,
            Do::Back => {
                self.show_view(ctx, Shows::Results);
                return None;
            }
            Do::Show(view) => {
                self.show_view(ctx, view);
                return None;
            }
            Do::Open(entry) => {
                let action = Action::Launch(entry);
                crate::learned::record(data.appearance.learn_from_use, &self.query, &action);
                return Some(action);
            }
            Do::Action(action) => {
                self.show_view(ctx, Shows::Results);
                return Some(action);
            }
            Do::Inside(words) => {
                self.query = format!("in: {words}");
                self.show_view(ctx, Shows::Results);
                return None;
            }
            Do::Index(offer) => {
                content::index(ctx, offer);
                self.show_view(ctx, Shows::Results);
                ctx.request_repaint();
                return None;
            }
            Do::Forget(path) => {
                if let Some(shown) = &mut self.work.recent.value {
                    shown.retain(|recent| recent.entry.path != path);
                }
                self.show_view(ctx, Shows::Results);
                Box::new(move || match recent::remove(path) {
                    Ok(()) => Outcome::Stays,
                    Err(said) => Outcome::Failed(said),
                })
            }
            Do::Folder(edit) => {
                folders::ask(ctx, edit);
                self.show_view(ctx, Shows::Results);
                return None;
            }
            Do::NotNow => return self.perform(ctx, data, Do::Rule(rules::Change::NoOffer)),
            Do::Rule(change) => {
                // The same results again, as the rule has them now.
                self.show_view(ctx, Shows::Results);
                let (sender, receiver) = mpsc::channel();
                let ctx = ctx.clone();
                rules::apply(change, move |saved| {
                    let _ = sender.send(saved.map_or_else(Outcome::Failed, |()| Outcome::Stays));
                    ctx.request_repaint();
                });
                self.work.doing = Some(receiver);
                return None;
            }
            #[cfg(target_os = "linux")]
            Do::Timer(minutes) => {
                crate::timers::start_timer(minutes);
                return Some(Action::Dismiss);
            }
            Do::Start { line, terminal } => Box::new(move || done(native::start(&line, terminal))),
            Do::EmptyTrash => Box::new(|| done(native::empty_trash())),
            #[cfg(target_os = "linux")]
            Do::End { program, force } => Box::new(move || native::end(program, force)),
            // Windows of other systems are asked from here, where they are known.
            #[cfg(not(target_os = "linux"))]
            Do::End { program, force } => match native::end(&program, force) {
                Ok(Some(action)) => {
                    self.show_view(ctx, Shows::Still(program));
                    return Some(action);
                }
                Ok(None) => return Some(Action::Dismiss),
                Err(said) => Box::new(move || Outcome::Failed(said)),
            },
        };
        self.work.doing = Some(away(ctx, work));
        None
    }
}

fn done(result: Result<(), String>) -> Outcome {
    match result {
        Ok(()) => Outcome::Done,
        Err(said) => Outcome::Failed(said),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn closing_the_panel_stops_the_search_inside_files() {
        let mut surfaces = Surfaces::default();
        // One letter starts nothing, so only the stop is looked at.
        let ask = content::asked("in: x").expect("asked");
        let run = content::Run::start(&Context::default(), "in: x".into(), ask, Vec::new());
        let stopped = run.stopped();
        surfaces.work.inside = Some(run);
        assert!(!stopped.load(Ordering::Acquire));
        // What the app does when the panel closes.
        surfaces.reset();
        assert!(stopped.load(Ordering::Acquire));
    }
}
