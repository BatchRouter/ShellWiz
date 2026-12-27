//! Looks at what is around the desktop and stops the video or lets it go on.
use crate::{
    control, displays, motion, power,
    video::{self, Around, Window},
    wm::{self, ours, x11},
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};
use x11rb::protocol::dpms::{ConnectionExt as _, DPMSMode};

/// Soon enough after a window is closed, and rare enough to cost nothing.
const LOOK: Duration = Duration::from_millis(500);

/// What the desktop itself knows.
#[derive(Default)]
pub struct Asked {
    pub calm: AtomicBool,
    pub stop_on_battery: AtomicBool,
    pub over: AtomicBool,
}

pub fn start(asked: Arc<Asked>, play: impl Fn(bool) + Send + 'static) {
    thread::spawn(move || {
        // Its own connection, so that drawing never waits for these questions.
        let server = ours::get()
            .is_none()
            .then(|| x11::Server::connect().ok())
            .flatten();
        let mut around = Around::default();
        let mut screens = Vec::new();
        let mut before = None;
        for round in 0_u64.. {
            if asked.over.load(Ordering::Relaxed) {
                return;
            }
            if round % 10 == 0 {
                screens = displays::all()
                    .unwrap_or_default()
                    .iter()
                    .map(|display| {
                        let at = display.bounds;
                        [at.left, at.top, at.right, at.bottom]
                    })
                    .collect();
                around.on_battery = control::battery()
                    .is_some_and(|battery| battery.charge == control::Charge::OnBattery);
                around.saving = power::read_mode().is_ok_and(|mode| mode == "power-saver");
            }
            if round % 4 == 0 {
                around.locked = crate::clips::locked();
                if let Some(server) = &server {
                    around.screen_off = screen_off(server);
                }
            }
            let windows = match (ours::get(), &server) {
                (Some(ours), _) => {
                    let desk = ours.desk();
                    around.locked = desk.locked;
                    around.screen_off = desk.dark;
                    desk.windows
                        .iter()
                        .filter(|window| {
                            !window.minimized
                                && window.workspace.is_none_or(|own| own == desk.workspace)
                        })
                        .map(|window| Window {
                            bounds: window.area,
                            maximized: window.maximized,
                            full_screen: window.fullscreen,
                        })
                        .collect()
                }
                (None, Some(server)) => windows(server),
                (None, None) => Vec::new(),
            };
            around.full_screen = video::full_screen(&windows);
            around.covered = video::covered(&screens, &windows);
            around.calm = asked.calm.load(Ordering::Relaxed);
            // Asked here: a video that stands still draws nothing, so the desktop
            // would never notice that animations are on again.
            around.system_calm = !motion::allowed();
            around.stop_on_battery = asked.stop_on_battery.load(Ordering::Relaxed);
            let why = video::why(&around);
            if before != Some(why) {
                before = Some(why);
                match why {
                    Some(why) => crate::log(&format!("Video: stands still ({why:?}).")),
                    None => crate::log("Video: plays."),
                }
            }
            play(why.is_none());
            thread::sleep(LOOK);
        }
    });
}

/// Turned off to save power, without a lock screen.
fn screen_off(server: &x11::Server) -> bool {
    let asked = server.connection.dpms_info().ok();
    asked
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|info| info.state && info.power_level != DPMSMode::ON)
}

fn windows(server: &x11::Server) -> Vec<Window> {
    let atom = |name: &str| {
        let asked = server.connection.intern_atom(false, name.as_bytes()).ok()?;
        Some(asked.reply().ok()?.atom)
    };
    use x11rb::protocol::xproto::ConnectionExt as _;
    let (Some(full), Some(desktop), Some(current)) = (
        atom("_NET_WM_STATE_FULLSCREEN"),
        atom("_NET_WM_DESKTOP"),
        atom("_NET_CURRENT_DESKTOP"),
    ) else {
        return Vec::new();
    };
    let first = |window, name| server.numbers(window, name, 1).first().copied();
    let workspace = first(server.root, current);
    wm::WindowManager::windows(server)
        .into_iter()
        .filter(|window| !window.minimized)
        .filter_map(|window| {
            let id = window.id as u32;
            first(id, desktop)
                .is_none_or(|own| own == u32::MAX || Some(own) == workspace)
                .then_some(())?;
            let states = server.numbers(id, server.atoms._NET_WM_STATE, 32);
            Some(Window {
                bounds: server.geometry(window.id)?,
                maximized: window.maximized,
                full_screen: states.contains(&full),
            })
        })
        .collect()
}
