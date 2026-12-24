//! One taskbar per session, and requests to the running one.

/// Held while this process owns the taskbar.
pub struct Instance(());

impl Drop for Instance {
    fn drop(&mut self) {}
}

impl Instance {
    pub fn claim(_keys: bool) -> Result<Option<Self>, String> {
        Ok(Some(Self(())))
    }

    pub fn bar_running() -> bool {
        false
    }
}

/// Passes a command such as `--toggle` to the running taskbar.
pub fn remote(command: &str) -> Result<(), String> {
    Err(format!(
        "Unknown option {command}. Start ShellWiz without options, or with --preview."
    ))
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
        _host: &mut crate::native::Host,
        _ctx: &eframe::egui::Context,
        _keys_only: bool,
        _closed: bool,
        _replacing: bool,
    ) -> Result<(), String> {
        Ok(())
    }
}
