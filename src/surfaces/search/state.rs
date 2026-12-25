//! What the search shows besides what it finds, and the work it starts itself.
//! It is kept until the menu closes.
use super::super::*;
use super::extra::{Do, Extra};
use super::programs::{self, Program};
use super::{command_line, native, quick};
use eframe::egui::Context;
use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError,
    mpsc::{self, Receiver, TryRecvError},
};

/// What takes the place of the results.
#[derive(Clone, Default)]
pub(in crate::surfaces) enum Shows {
    #[default]
    Results,
    Actions(Entry),
    Trash(usize),
    End(Program),
    Still(Program),
}

/// How work of the search ended.
pub(in crate::surfaces) enum Outcome {
    Done,
    Failed(String),
    /// It was asked to end and did not.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Still(Program),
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
struct State {
    pass: u64,
    /// What the view and the sentence belong to.
    query: String,
    scope: Scope,
    view: Shows,
    said: Option<String>,
    doing: Option<Receiver<Outcome>>,
    dark: Fetch<Option<bool>>,
    trash: Fetch<Option<usize>>,
    programs: Fetch<Vec<Program>>,
}

type Shared = Arc<Mutex<State>>;

fn shared(ctx: &Context) -> Shared {
    let id = Id::new("search state");
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Shared>(id).clone())
}

fn lock(state: &Shared) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is listed besides the usual results.
#[derive(Default)]
pub(in crate::surfaces) struct Found {
    pub answers: Vec<String>,
    /// Rows under their heading.
    pub extras: Vec<(&'static str, Vec<Extra>)>,
    /// Nothing else is listed.
    pub only: bool,
}

impl Surfaces {
    /// Before the search box is drawn. Some when the menu has done its work.
    pub(in crate::surfaces) fn begin_search(
        &mut self,
        ctx: &Context,
        data: &crate::View<'_>,
    ) -> Option<Action> {
        let state = shared(ctx);
        let mut state = lock(&state);
        let pass = ctx.cumulative_pass_nr();
        if state.pass == 0 || pass > state.pass + 1 {
            *state = State::default();
            crate::learned::refresh(data.appearance.learn_from_use, ctx);
        }
        state.pass = pass;
        // Escape empties the field from outside. While other rows are shown
        // that means: back to the results.
        if !matches!(state.view, Shows::Results) && self.query.is_empty() && !state.query.is_empty()
        {
            state.view = Shows::Results;
            self.query.clone_from(&state.query);
            self.scope = state.scope;
            self.selected = None;
        }
        match state.doing.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Ok(Outcome::Done) => return Some(Action::Dismiss),
            Ok(Outcome::Failed(said)) => state.said = Some(said),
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
        let state = shared(ctx);
        let mut state = lock(&state);
        if state.query != self.query {
            state.query.clone_from(&self.query);
            state.view = Shows::Results;
            state.said = None;
            state.doing = None;
        }
        state.scope = self.scope;
        let mut found = Found::default();
        if let Some(said) = &state.said {
            let row = Extra::note(Icon::Warning, said.clone(), "");
            found.extras.push(("Problem", vec![row]));
        }
        let view = match &state.view {
            Shows::Results => None,
            Shows::Actions(entry) => {
                let pinned = data.pins.iter().any(|pin| pin.path == entry.path);
                Some(("Actions", quick::actions(entry, pinned)))
            }
            Shows::Trash(count) => Some(("Please confirm", quick::ask_trash(*count))),
            Shows::End(program) => Some(("Please confirm", quick::ask_end(program))),
            Shows::Still(program) => Some(("Please confirm", quick::still_running(program))),
        };
        if let Some(view) = view {
            found.extras.push(view);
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
                if quick::wants_dark(&query)
                    && let Some(&Some(on)) = state.dark.get(ctx, native::dark)
                {
                    rows.push(quick::dark(on));
                }
                if quick::wants_trash(&query)
                    && let Some(&Some(count)) = state.trash.get(ctx, native::trash_count)
                {
                    rows.push(quick::trash(count));
                }
                if !rows.is_empty() {
                    found.extras.push(("Quick actions", rows));
                }
            }
        }
        found
    }

    /// Shows what can be done with a result.
    pub(in crate::surfaces) fn show_actions(&mut self, ctx: &Context, entry: Entry) {
        self.show_view(ctx, Shows::Actions(entry));
        // The first of them is the usual one.
        self.selected = Some(0);
    }

    fn show_view(&mut self, ctx: &Context, view: Shows) {
        lock(&shared(ctx)).view = view;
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
        if lock(&shared(ctx)).doing.is_some() {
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
            Do::Start { line, terminal } => Box::new(move || done(native::start(&line, terminal))),
            Do::Dark(on) => Box::new(move || done(native::set_dark(on))),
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
        let receiver = away(ctx, work);
        lock(&shared(ctx)).doing = Some(receiver);
        None
    }
}

fn done(result: Result<(), String>) -> Outcome {
    match result {
        Ok(()) => Outcome::Done,
        Err(said) => Outcome::Failed(said),
    }
}
