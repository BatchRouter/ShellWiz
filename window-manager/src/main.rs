//! The window manager of the Wiz desktop on Linux.
//!
//! It draws the header of our own apps on every window that leaves its bar to
//! the system, for new apps and for old X11 ones.

#[cfg(target_os = "linux")]
mod alive;
#[cfg(target_os = "linux")]
mod arrange;
#[cfg(target_os = "linux")]
mod capture;
#[cfg(target_os = "linux")]
mod clipboard;
mod closing;
#[cfg(target_os = "linux")]
mod codes;
#[cfg(target_os = "linux")]
mod corners;
#[cfg(target_os = "linux")]
mod desk;
#[cfg(target_os = "linux")]
mod devices;
/// What `zone_files` takes from beside it.
#[cfg(target_os = "linux")]
#[path = "../../src/zones/number.rs"]
mod digits;
mod displays;
#[cfg(target_os = "linux")]
mod edge;
#[cfg(target_os = "linux")]
mod frame;
#[cfg(target_os = "linux")]
mod gamma_control;
#[cfg(target_os = "linux")]
mod gestures;
mod habits;
mod handlers;
#[cfg(target_os = "linux")]
mod hardware;
#[cfg(target_os = "linux")]
mod icons;
#[cfg(target_os = "linux")]
mod input;
#[cfg(target_os = "linux")]
mod keeper;
#[cfg(target_os = "linux")]
mod keys;
#[cfg(target_os = "linux")]
mod label;
#[cfg(target_os = "linux")]
mod layout;
#[path = "../../src/layouts.rs"]
#[allow(dead_code)] // The shell uses the rest.
mod layouts;
#[cfg(target_os = "linux")]
mod link;
#[cfg(target_os = "linux")]
mod list;
#[cfg(target_os = "linux")]
mod login;
#[cfg(target_os = "linux")]
mod manners;
mod messages;
#[cfg(target_os = "linux")]
mod monitors;
#[cfg(target_os = "linux")]
mod motion;
#[path = "../../src/night.rs"]
#[allow(dead_code)] // The shell uses the rest.
mod night;
mod peek;
#[cfg(target_os = "linux")]
mod places;
#[cfg(target_os = "linux")]
mod pointers;
#[cfg(target_os = "linux")]
mod protocols;
#[cfg(target_os = "linux")]
mod screen;
#[cfg(target_os = "linux")]
mod session;
#[cfg(target_os = "linux")]
mod snap;
#[cfg(target_os = "linux")]
#[path = "../../src/spring.rs"]
mod spring;
#[cfg(target_os = "linux")]
mod state;
#[cfg(target_os = "linux")]
mod swipe;
#[cfg(target_os = "linux")]
mod text;
#[cfg(target_os = "linux")]
mod tint;
#[cfg(target_os = "linux")]
mod together;
#[cfg(target_os = "linux")]
mod touch;
#[cfg(target_os = "linux")]
#[path = "../../src/corners/watch.rs"]
mod watch;
#[cfg(target_os = "linux")]
mod whole;
#[cfg(target_os = "linux")]
mod windows;
#[cfg(target_os = "linux")]
mod x11;
/// The time zone of the computer, for night light between two times.
#[cfg(target_os = "linux")]
#[path = "../../src/zones/files.rs"]
#[allow(dead_code)] // The shell uses the rest.
mod zone_files;
#[cfg(target_os = "linux")]
use digits::number;

#[cfg(target_os = "linux")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    screen::run(std::env::args_os().skip(1).collect())
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("Windows and macOS manage their windows themselves.");
}
