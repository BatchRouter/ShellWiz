//! Show desktop minimizes the open windows and brings the same ones back.
use crate::{tasks::Task, window::Op, wm};

#[derive(Default)]
pub struct ShowDesktop {
    hidden: Vec<isize>,
    active: isize,
}

impl ShowDesktop {
    pub fn toggle(&mut self, tasks: &[Task], active: isize) -> Result<(), String> {
        let open: Vec<_> = tasks
            .iter()
            .filter(|task| !task.minimized)
            .map(|task| task.id)
            .collect();
        let (windows, op) = if open.is_empty() {
            let mut hidden = std::mem::take(&mut self.hidden);
            // The last window to return keeps the focus.
            hidden.sort_by_key(|&id| id == self.active);
            (hidden, Op::Activate)
        } else {
            self.active = active;
            self.hidden.clone_from(&open);
            (open, Op::Minimize)
        };
        let mut failed = false;
        for id in windows {
            // A window that closed in the meantime is not an error.
            let present = tasks.iter().any(|task| task.id == id);
            failed |= present && wm::get().apply(op, id).is_err();
        }
        if failed {
            Err("Some windows could not be changed.".into())
        } else {
            Ok(())
        }
    }

    pub fn poll(&mut self) -> Result<(), String> {
        Ok(())
    }

    pub fn is_pending(&self) -> bool {
        false
    }
}
