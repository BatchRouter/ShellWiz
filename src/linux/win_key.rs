//! The Super key is bound by the window manager, which asks ShellWiz to open
//! Start. No key listener is needed here.
pub struct Listener;

impl Listener {
    pub fn start(_window: isize) -> Result<Self, String> {
        Err("The window manager handles the Super key.".into())
    }
    pub fn exited(&mut self) -> bool {
        false
    }
}
