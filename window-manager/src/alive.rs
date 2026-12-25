//! Finds out whether an app still answers.

use std::time::Duration;

use smithay::{
    reexports::calloop::timer::{TimeoutAction, Timer},
    utils::SERIAL_COUNTER,
    wayland::shell::xdg::{PingError, ShellClient},
};

use crate::state::State;

/// An app that takes longer than this for an answer is shown as stuck.
const PATIENCE: Duration = Duration::from_secs(4);

impl State {
    /// Asks the app of this window for a sign of life. Old X11 apps are left
    /// alone, because many of them never learned to answer.
    pub fn ask_alive(&mut self, index: usize) {
        let Some(toplevel) = self.windows[index].window.toplevel() else {
            return;
        };
        let client = toplevel.client();
        match client.send_ping(SERIAL_COUNTER.next_serial()) {
            Ok(()) => self.unanswered.push(toplevel.client()),
            // It was asked before, and that answer is still awaited.
            Err(PingError::PingAlreadyPending(_) | PingError::DeadSurface) => return,
        }
        let timer = Timer::from_duration(PATIENCE);
        let added = self.handle.insert_source(timer, move |_, _, state| {
            if state.unanswered.contains(&client) {
                state.mark(&client, true);
            }
            TimeoutAction::Drop
        });
        if let Err(error) = added {
            eprintln!("Nobody waits for the answer of an app: {error}");
        }
    }

    pub fn answered(&mut self, client: &ShellClient) {
        self.unanswered
            .retain(|other| other != client && other.alive());
        self.mark(client, false);
    }

    fn mark(&mut self, client: &ShellClient, stuck: bool) {
        for managed in &mut self.windows {
            let own = managed.window.toplevel().map(|top| top.client());
            if own.as_ref() == Some(client) && managed.stuck != stuck {
                managed.stuck = stuck;
                self.dirty = true;
            }
        }
    }
}
