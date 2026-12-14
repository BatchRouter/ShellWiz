#![windows_subsystem = "windows"]

#[path = "../setup/catalog.rs"]
mod catalog;
#[path = "../setup/download.rs"]
mod download;
#[path = "../setup/local.rs"]
mod local;
#[path = "../setup/ui.rs"]
mod ui;

use std::env;

fn verify_downloads() -> Result<(), String> {
    let disk = catalog::TOOLS
        .iter()
        .find(|tool| tool.id == "diskwiz")
        .ok_or("DiskWiz is missing from Setup's catalog.")?;
    let task = catalog::TOOLS
        .iter()
        .find(|tool| tool.id == "taskwiz")
        .ok_or("TaskWiz is missing from Setup's catalog.")?;
    if task.repo.is_none() && catalog::discover(task).is_ok() {
        return Err("The unavailable TaskWiz entry unexpectedly resolved to a download.".into());
    }
    let release = catalog::discover(disk)?;
    for tool in catalog::TOOLS
        .iter()
        .filter(|t| t.repo.is_some() && t.id != disk.id)
    {
        let candidate = catalog::discover(tool)?;
        shellwiz::log(&format!(
            "Setup verified release metadata for {} {} ({}).",
            tool.name, candidate.tag, candidate.asset_name
        ));
    }
    local::with_fixture("download-check", |scratch| {
        download::verify_download(disk, &release, scratch)
    })?;
    shellwiz::log(&format!(
        "Setup download verification passed for {} {} ({}).",
        disk.name, release.tag, release.asset_name
    ));
    Ok(())
}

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
