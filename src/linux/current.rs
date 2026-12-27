//! One taskbar per session, and commands sent to the running one.
use crate::{commands, native};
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
shellwiz --try              Try it as your desktop for 15 minutes

With the taskbar running:
shellwiz --toggle           Open or close Start
shellwiz --settings [page]  Open settings, or one page such as network
shellwiz --do <name>        Do one of the actions below
shellwiz --exit             Close the taskbar

Actions:";

/// Held while this process owns the taskbar. The lock ends with the process,
/// so a crash never blocks the next start.
pub struct Instance {
    _lock: Option<File>,
    socket: Option<PathBuf>,
}

/// Each display server has its own taskbar, so nested sessions stay apart.
pub fn runtime_path() -> Option<PathBuf> {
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

/// Whether a taskbar runs on this display.
pub fn running() -> bool {
    runtime_path().is_some_and(|path| UnixStream::connect(path.with_extension("sock")).is_ok())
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
    let reply = match parse(command) {
        Some(code) => {
            native::request(code);
            "ok"
        }
        None => "unknown",
    };
    native::wake();
    let _ = stream.write_all(reply.as_bytes());
}

/// The number that `App` handles in `toggle_requested`.
fn parse(line: &str) -> Option<i32> {
    let mut words = line.split_whitespace();
    let code = match (words.next()?, words.next()) {
        ("--do", Some(name)) => commands::code(name)?,
        ("--toggle", None) => commands::code("start")?,
        ("--settings", None) => commands::code("settings")?,
        ("--settings", Some(page)) => crate::pages::code(page)?,
        ("--exit", None) => crate::bars::EXIT,
        // Older names, which people may use in their own shortcuts.
        ("--notifications", None) => commands::code("notifications")?,
        ("--show-desktop", None) => commands::code("show-desktop")?,
        ("--snap", Some("picker")) => commands::code("snap")?,
        ("--snap", Some("left")) => commands::code("snap-left")?,
        ("--snap", Some("right")) => commands::code("snap-right")?,
        ("--snap", Some("maximize")) => commands::code("maximize")?,
        ("--snap", Some("restore")) => commands::code("restore")?,
        _ => return None,
    };
    words.next().is_none().then_some(code as i32)
}

fn help() -> String {
    let mut text = HELP.to_owned();
    for command in commands::ALL {
        text += &format!("\n  {:<16}{}", command.id, command.title);
    }
    text
}

/// Passes a command such as `--toggle` to the running taskbar.
pub fn remote(arguments: &[String]) -> Result<(), String> {
    let line = arguments.join(" ");
    match line.as_str() {
        "--help" | "-h" => {
            println!("{}", help());
            return Ok(());
        }
        "--version" => {
            println!("ShellWiz {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    if parse(&line).is_none() {
        return Err(format!("Unknown command {line}\n\n{}", help()));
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
        _ => match crate::pages::of_code(code) {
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
        let named = |name| commands::code(name).map(|code| code as i32);
        assert!(named("start").is_some());
        assert_eq!(parse("--toggle"), named("start"));
        assert_eq!(parse("--do mute"), named("mute"));
        assert_eq!(parse("--snap left"), named("snap-left"));
        let sound = crate::pages::code("sound").unwrap() as i32;
        assert_eq!(parse("--settings sound"), Some(sound));
        for bad in [
            "",
            "toggle",
            "--toggle now",
            "--settings ../x",
            "--snap",
            "--snap left right",
            "--do",
            "--do everything",
            "--do mute now",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }
}
