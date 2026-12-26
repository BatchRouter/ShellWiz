//! Who may see and set the clipboard without having the keyboard: the shell,
//! which keeps the history, and nobody else.

use std::sync::{Arc, Mutex, PoisonError};

use smithay::{
    reexports::wayland_server::{Client, DisplayHandle},
    wayland::selection::{
        ext_data_control::{DataControlHandler, DataControlState},
        primary_selection::PrimarySelectionState,
    },
};

use crate::state::{ClientState, State};

/// The programs that are on the private link now. The list of what a program may
/// see is made where the state cannot be reached, so they are kept here.
#[derive(Clone, Default)]
pub struct Listed(Arc<Mutex<Vec<u32>>>);

impl Listed {
    pub fn set(&self, pids: impl Iterator<Item = u32>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = pids.collect();
    }

    /// 0 stands for a program that could not be told apart.
    pub fn has(&self, pid: u32) -> bool {
        let listed = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        pid != 0 && listed.contains(&pid)
    }
}

pub fn offer(
    display: &DisplayHandle,
    primary: &PrimarySelectionState,
    listed: Listed,
) -> DataControlState {
    DataControlState::new::<State, _>(display, Some(primary), move |client: &Client| {
        // Programs from X11 come without this and stay out.
        client
            .get_data::<ClientState>()
            .is_some_and(|state| listed.has(state.pid))
    })
}

impl DataControlHandler for State {
    fn data_control_state(&self) -> &DataControlState {
        &self.data_control
    }
}

smithay::delegate_ext_data_control!(State);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_who_is_on_the_link_is_let_in() {
        let listed = Listed::default();
        assert!(!listed.has(7));
        listed.set([7, 0].into_iter());
        assert!(listed.has(7));
        assert!(!listed.has(8));
        assert!(!listed.has(0));
        listed.set(std::iter::empty());
        assert!(!listed.has(7));
    }
}
