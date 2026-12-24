//! One taskbar per session, and commands sent to the running one.
use crate::{bindings, native};
use shellwiz::keywiz::Action;
use std::{
    fs::{File, TryLockError},
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    time::Duration,
};

const HELP: &str = "\
shellwiz                    Start the taskbar
shellwiz --session          Start it as the whole desktop, from the login screen
shellwiz --preview          Try ShellWiz in a window

With the taskbar running:
shellwiz --toggle           Open or close Start
shellwiz --settings [page]  Open settings, or one page such as network
shellwiz --notifications    Open notifications
shellwiz --show-desktop     Minimize all windows, or bring them back
shellwiz --snap <layout>    picker, left, right, maximize or restore
shellwiz --exit             Close the taskbar";

/// Held while this process owns the taskbar. The lock ends with the process,
/// so a crash never blocks the next start.
pub struct Instance {
    _lock: Option<File>,
    socket: Option<PathBuf>,
}

/// Each display server has its own taskbar, so nested sessions stay apart.
fn runtime_path() -> Option<PathBuf> {
    let display = std::env::var("WAYLAND_DISPLAY")
        .or_else(|_| std::env::var("DISPLAY"))
        .ok()?;
    let name: String = display
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    // This folder is private to the account.
    Some(
        shellwiz::native::absolute("XDG_RUNTIME_DIR")?
            .join("shellwiz")
            .join(name),
    )
}

impl Instance {
    pub fn claim(_keys: bool) -> Result<Option<Self>, String> {
        let Some(path) = runtime_path() else {
            crate::log("No private runtime folder. Commands such as --toggle will not work.");
            return Ok(Some(Self {
                _lock: None,
                socket: None,
            }));
        };
        let fail = |error: std::io::Error| format!("Preparing the taskbar's socket: {error}");
        std::fs::create_dir_all(path.parent().unwrap()).map_err(fail)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path.with_extension("lock"))
            .map_err(fail)?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(fail(error)),
        }
        // The lock is ours, so an existing socket was left by a crash.
        let socket = path.with_extension("sock");
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).map_err(fail)?;
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream);
            }
        });
        Ok(Some(Self {
            _lock: Some(lock),
            socket: Some(socket),
        }))
    }

    pub fn bar_running() -> bool {
        false
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        if let Some(socket) = &self.socket {
            let _ = std::fs::remove_file(socket);
        }
    }
}

fn answer(mut stream: UnixStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let mut command = [0; 64];
    let Ok(length) = stream.read(&mut command) else {
        return;
    };
    let command = std::str::from_utf8(&command[..length]).unwrap_or_default();
    let reply = match Command::parse(command) {
        Some(Command::Shortcut(action)) => {
            bindings::request(action);
            "ok"
        }
        Some(Command::Code(code)) => {
            native::request(code);
            "ok"
        }
        None => "unknown",
    };
    native::wake();
    let _ = stream.write_all(reply.as_bytes());
}

#[derive(Debug, PartialEq)]
enum Command {
    Shortcut(Action),
    /// The numbers that `App` handles in `toggle_requested`.
    Code(i32),
}

impl Command {
    fn parse(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        let command = match (words.next()?, words.next()) {
            ("--toggle", None) => Self::Shortcut(Action::Start),
            ("--settings", None) => Self::Shortcut(Action::Settings),
            ("--settings", Some(page)) => Self::Code(crate::desktop::page_code(page)? as i32),
            ("--notifications", None) => Self::Shortcut(Action::Notifications),
            ("--show-desktop", None) => Self::Shortcut(Action::ShowDesktop),
            ("--snap", Some("picker")) => Self::Shortcut(Action::SnapLayouts),
            ("--snap", Some("left")) => Self::Shortcut(Action::SnapLeft),
            ("--snap", Some("right")) => Self::Shortcut(Action::SnapRight),
            ("--snap", Some("maximize")) => Self::Shortcut(Action::Maximize),
            ("--snap", Some("restore")) => Self::Shortcut(Action::Restore),
            ("--exit", None) => Self::Code(crate::bars::EXIT as i32),
            _ => return None,
        };
        words.next().is_none().then_some(command)
    }
}

/// Passes a command such as `--toggle` to the running taskbar.
pub fn remote(arguments: &[String]) -> Result<(), String> {
    let line = arguments.join(" ");
    match line.as_str() {
        "--help" | "-h" => {
            println!("{HELP}");
            return Ok(());
        }
        "--version" => {
            println!("ShellWiz {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    if Command::parse(&line).is_none() {
        return Err(format!("Unknown command {line}\n\n{HELP}"));
    }
    let path = runtime_path().ok_or("XDG_RUNTIME_DIR and a display are needed.")?;
    let mut stream = UnixStream::connect(path.with_extension("sock"))
        .map_err(|_| "The taskbar is not running. Start it with shellwiz.")?;
    let limit = Some(Duration::from_secs(2));
    let mut reply = String::new();
    stream
        .set_read_timeout(limit)
        .and_then(|()| stream.write_all(line.as_bytes()))
        .and_then(|()| stream.read_to_string(&mut reply))
        .map_err(|error| format!("The taskbar did not answer: {error}"))?;
    if reply == "ok" {
        Ok(())
    } else {
        Err("The running taskbar has a different version. Restart it.".into())
    }
}

/// Sends a request to the primary taskbar from another ShellWiz process.
pub fn forward(code: usize) {
    let command: &[&str] = match code {
        2 => &["--settings"],
        crate::bars::EXIT => &["--exit"],
        crate::bars::SHOW_DESKTOP => &["--show-desktop"],
        _ => match crate::desktop::page_of_code(code) {
            Some(page) => &["--settings", page],
            None => return,
        },
    };
    let command: Vec<String> = command.iter().map(|word| (*word).into()).collect();
    // The answer can take a moment, so do not wait for it while drawing.
    std::thread::spawn(move || {
        if let Err(error) = remote(&command) {
            crate::log(&error);
        }
    });
}

pub fn multitasking() -> Result<(), String> {
    Err("This desktop has no separate multitasking settings.".into())
}

#[derive(Default)]
pub struct Desktop;

impl Desktop {
    pub fn handing_off(&self) -> bool {
        false
    }
    pub fn show_tray(&mut self) {}
    pub fn notices(&mut self) {}
    pub fn poll(
        &mut self,
        _host: &mut native::Host,
        _ctx: &eframe::egui::Context,
        _keys_only: bool,
        _closed: bool,
        _replacing: bool,
    ) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands_are_exact() {
        assert_eq!(
            Command::parse("--toggle"),
            Some(Command::Shortcut(Action::Start))
        );
        assert_eq!(
            Command::parse("--settings sound"),
            Some(Command::Code(
                crate::desktop::page_code("sound").unwrap() as i32
            ))
        );
        for bad in [
            "",
            "toggle",
            "--toggle now",
            "--settings ../x",
            "--snap",
            "--snap left right",
        ] {
            assert_eq!(Command::parse(bad), None, "{bad}");
        }
    }
}
