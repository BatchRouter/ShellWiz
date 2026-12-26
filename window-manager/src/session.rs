//! The session: what is told to the rest of the system when the desktop
//! starts, and the shell, which is started again if it breaks.

use std::{
    ffi::{OsStr, OsString},
    os::unix::process::ExitStatusExt,
    process::{Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

use smithay::reexports::calloop::{
    channel::{self, Sender},
    timer::{TimeoutAction, Timer},
};

use crate::state::State;

/// So many times in a row the shell may break.
const TRIES: usize = 5;
const IN_A_ROW: Duration = Duration::from_secs(60);
/// Apps have so long to save and close when the person signs out.
const PATIENCE: Duration = Duration::from_secs(20);
/// What the shell does at the very end may take so long.
const LAST: Duration = Duration::from_secs(3);

/// What services need to know to open windows on this desktop.
const TOLD: [&str; 10] = [
    "WAYLAND_DISPLAY",
    "DISPLAY",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_TYPE",
    "XCURSOR_SIZE",
    crate::messages::SOCKET,
    // The colors of the apps, where the shell has set them. The four are taken
    // back at the end, see `Options::after`.
    "GTK_THEME",
    "QT_QPA_PLATFORMTHEME",
    "KDE_SESSION_VERSION",
    "XDG_CONFIG_DIRS",
];

/// The program that shows taskbar, Start and desktop.
#[derive(Default)]
pub struct Shell {
    command: Vec<OsString>,
    display: Option<u32>,
    starts: Vec<Instant>,
    ended: Option<Sender<ExitStatus>>,
    /// Why the session ends, when it was not the wish of the person. Then
    /// whoever started it can show something else.
    pub broken: Option<String>,
}

/// Whether the shell gets another try, given when it was started before.
fn again(starts: &mut Vec<Instant>, now: Instant) -> bool {
    starts.retain(|start| now.saturating_duration_since(*start) < IN_A_ROW);
    starts.len() < TRIES
}

impl State {
    /// Starts the shell and looks after it. Without it there is nothing to
    /// click on, so the session ends when it ends as it should.
    pub fn start_shell(&mut self, command: Vec<OsString>, display: Option<u32>) {
        let (ended, ends) = channel::channel();
        let added = self.handle.insert_source(ends, |event, _, state| {
            if let channel::Event::Msg(status) = event {
                state.shell_ended(status);
            }
        });
        if let Err(error) = added {
            eprintln!("The shell would not be started again: {error}");
        }
        self.desktop = Shell {
            command,
            display,
            starts: Vec::new(),
            ended: Some(ended),
            broken: None,
        };
        self.tell_services(display);
        self.run_shell();
    }

    fn run_shell(&mut self) {
        self.desktop.starts.push(Instant::now());
        let Some((name, arguments)) = self.desktop.command.split_first() else {
            return;
        };
        let mut command = self.program(name, self.desktop.display);
        match (command.args(arguments).spawn(), self.desktop.ended.clone()) {
            (Ok(mut child), Some(ended)) => {
                thread::spawn(move || {
                    if let Ok(status) = child.wait() {
                        let _ = ended.send(status);
                    }
                });
            }
            (Err(error), _) => {
                self.give_up(format!("{} does not start: {error}", name.display()));
            }
            _ => {}
        }
    }

    fn shell_ended(&mut self, status: ExitStatus) {
        if status.success() || self.leaving.is_some() {
            self.leave();
            return;
        }
        eprintln!("The shell broke ({status}, signal {:?})", status.signal());
        if again(&mut self.desktop.starts, Instant::now()) {
            self.run_shell();
        } else {
            self.give_up(format!("The shell broke {TRIES} times in a row"));
        }
    }

    fn give_up(&mut self, why: String) {
        self.desktop.broken = Some(why);
        self.running = false;
    }

    /// Asks all apps to close, and ends once they are gone. An app that asks
    /// back, for example about an unsaved text, keeps the session open.
    pub fn leave(&mut self) {
        for managed in &self.windows {
            if managed.role == crate::messages::Role::App {
                managed.close();
            }
        }
        if self.leaving.replace(Instant::now()).is_none() {
            let soon = Duration::from_millis(200);
            let added =
                self.handle
                    .insert_source(Timer::from_duration(soon), move |_, _, state| {
                        if state.gone() {
                            state.running = false;
                        }
                        if state
                            .leaving
                            .is_some_and(|since| since.elapsed() > PATIENCE)
                        {
                            // Somebody still has to answer. The desktop stays.
                            state.leaving = None;
                        }
                        match state.leaving {
                            Some(_) if state.running => TimeoutAction::ToDuration(soon),
                            _ => TimeoutAction::Drop,
                        }
                    });
            if added.is_err() {
                self.running = false;
            }
        }
    }

    fn gone(&self) -> bool {
        let app = |managed: &crate::windows::Managed| managed.role == crate::messages::Role::App;
        !self.windows.iter().any(app)
    }

    /// A program with everything it needs to open windows here.
    pub fn program(&self, name: &OsStr, display: Option<u32>) -> Command {
        let mut command = Command::new(name);
        command
            .stdin(Stdio::null())
            .env("WAYLAND_DISPLAY", &self.socket)
            .env("XDG_SESSION_TYPE", "wayland")
            .env_remove("DISPLAY");
        if let Some(display) = display {
            command.env("DISPLAY", format!(":{display}"));
        }
        if let Some(path) = &self.link.path {
            command.env(crate::messages::SOCKET, path);
        }
        command
    }

    /// Lets the shell tidy up after everything has closed, for a short time.
    pub fn after_all(&self, argument: &OsStr) {
        let Some(name) = self.desktop.command.first() else {
            return;
        };
        let mut command = self.program(name, None);
        let Ok(mut child) = command.arg(argument).spawn() else {
            return;
        };
        let until = Instant::now() + LAST;
        while matches!(child.try_wait(), Ok(None)) {
            if Instant::now() > until {
                let _ = child.kill();
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    /// Services started by D-Bus or systemd do not get the variables from us.
    fn tell_services(&self, display: Option<u32>) {
        let mut command = self.program(OsStr::new("dbus-update-activation-environment"), display);
        command.arg("--systemd").args(TOLD).stdout(Stdio::null());
        thread::spawn(move || {
            if let Err(error) = command.status() {
                eprintln!("Services do not know about this desktop: {error}");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_that_keeps_breaking_is_given_up() {
        let start = Instant::now();
        let mut starts = Vec::new();
        for second in 0..TRIES as u64 {
            let now = start + Duration::from_secs(second);
            assert!(again(&mut starts, now));
            starts.push(now);
        }
        assert!(!again(&mut starts, start + Duration::from_secs(10)));
        // Later it gets new tries.
        assert!(again(&mut starts, start + Duration::from_secs(100)));
    }
}
