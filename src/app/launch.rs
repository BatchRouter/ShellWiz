//! Opening apps and folders without holding up the screen.
use super::*;
pub(crate) fn file_browser_command() -> std::io::Result<Command> {
    let exe = env::current_exe()?;
    let standalone = exe.with_file_name(if cfg!(windows) {
        "FileWiz.exe"
    } else {
        "filewiz"
    });
    if standalone.is_file() {
        return Ok(Command::new(standalone));
    }
    // ShellWiz on its own still includes the file browser.
    let mut command = Command::new(exe);
    command.arg("--files");
    Ok(command)
}

pub(crate) fn launch_files(path: &std::path::Path) -> LaunchResult {
    let failed = |error: &dyn std::fmt::Display| format!("Couldn’t open FileWiz: {error}");
    let mut command = file_browser_command().map_err(|error| failed(&error))?;
    command.arg(path);
    #[cfg(windows)]
    return command.spawn().map(Some).map_err(|error| failed(&error));
    #[cfg(not(windows))]
    catalog::detach(command)
        .map(|()| None)
        .map_err(|error| failed(&error))
}

pub(crate) fn open_entry(entry: &catalog::Entry) -> LaunchResult {
    let files = entry.kind == catalog::Kind::App
        && entry
            .path
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("explorer.exe"));
    if entry.kind == catalog::Kind::Folder || files {
        let path = if files {
            env::home_dir().ok_or("Home folder unavailable.")?
        } else {
            entry.path.clone()
        };
        launch_files(&path)
    } else {
        catalog::launch(entry).map(|_| None)
    }
}

impl App {
    /// Launch handlers can take an arbitrary amount of time. Keep the shell
    /// responsive and report failures on its own UI thread.
    pub(super) fn work(
        &mut self,
        ctx: &egui::Context,
        work: impl FnOnce() -> LaunchResult + Send + 'static,
    ) {
        let tx = self.launch_tx.clone();
        let serial = self.action_serial;
        let wake = ctx.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("launch".into())
            .spawn(move || {
                let _ = tx.send((serial, work()));
                wake.request_repaint();
            })
        {
            self.model
                .message(format!("Couldn’t start a launch worker: {e}"));
            if !self.mode.background() {
                self.panel(Panel::Start);
            }
        }
    }
}
