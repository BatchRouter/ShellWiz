#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
#[path = "../setup/catalog.rs"]
mod catalog;
#[cfg(windows)]
#[path = "../setup/download.rs"]
mod download;
#[cfg(windows)]
#[path = "../setup/listed.rs"]
mod listed;
#[cfg(windows)]
#[path = "../setup/local.rs"]
mod local;
#[cfg(windows)]
#[allow(dead_code, reason = "setup needs a part of it")]
#[path = "../registry.rs"]
mod registry;
#[cfg(windows)]
#[path = "../setup/remove.rs"]
mod remove;
#[cfg(windows)]
#[path = "../setup/running.rs"]
mod running;
#[cfg(windows)]
#[path = "../setup/ui.rs"]
mod ui;
#[cfg(windows)]
#[path = "../setup/update.rs"]
mod update;

#[cfg(windows)]
use std::env;

#[cfg(windows)]
fn verify_downloads() -> Result<(), String> {
    for tool in catalog::TOOLS.iter().filter(|tool| tool.repo.is_some()) {
        let release = catalog::discover(tool)?;
        shellwiz::log(&format!(
            "Setup verified release metadata for {} {} ({}).",
            tool.name, release.tag, release.asset_name
        ));
        if matches!(tool.id, "diskwiz" | "taskwiz") {
            local::with_fixture("download-check", |scratch| {
                download::verify_download(tool, &release, scratch)
            })?;
            shellwiz::log(&format!(
                "Setup download verification passed for {} {} ({}).",
                tool.name, release.tag, release.asset_name
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn run(mode: Option<&str>) -> Result<(), String> {
    match mode {
        Some("--verify-setup") => {
            local::verify()?;
            shellwiz::log(
                "Setup verification passed: staged install and update, Start menu shortcuts, core executable validation, collision protection, Tools preservation, rollback, and fixture cleanup.",
            );
            return Ok(());
        }
        Some("--verify-downloads") => return verify_downloads(),
        Some(shellwiz::renew::OPTION) => return update::run(),
        Some(remove::OPTION) => {
            return remove::run(env::args().nth(2).as_deref() == Some(remove::QUIET));
        }
        Some("--capture") | None => {}
        Some(_) => return Err("Unknown ShellWiz Setup option.".into()),
    }
    let source = env::current_exe()
        .map_err(|error| format!("Finding the setup package: {error}"))?
        .parent()
        .ok_or("Setup could not find the package folder.")?
        .to_path_buf();
    shellwiz::native::init_dpi();
    ui::run(source, mode == Some("--capture"))
}

#[cfg(not(windows))]
fn main() {
    eprintln!("ShellWiz Setup installs the Windows version only.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() {
    let mode = env::args_os().nth(1);
    let result = match mode.as_deref() {
        Some(mode) => mode
            .to_str()
            .ok_or_else(|| "Unknown ShellWiz Setup option.".to_owned())
            .and_then(|mode| run(Some(mode))),
        None => run(None),
    };
    if let Err(error) = result {
        shellwiz::log(&format!("Setup: {error}"));
        if mode.is_none() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
            let text: Vec<u16> = error.encode_utf16().chain([0]).collect();
            unsafe {
                MessageBoxW(
                    std::ptr::null_mut(),
                    text.as_ptr(),
                    windows_sys::core::w!("ShellWiz Setup"),
                    MB_OK | MB_ICONERROR,
                );
            }
        }
        std::process::exit(1);
    }
}
