//! What a key can do without opening anything: sound, light, music and the
//! window in use.
//!
//! One thread does all of it, one after another. It also works while the screen
//! is locked, when the taskbar itself stands still.
use crate::{
    app::glance::{self, Glance},
    control,
    layouts::{Bounds, Command as Part},
    native,
    pages::monitors::{Light, brightness, set_brightness},
    panels::players::{self, Command as Press},
    sound::{self, Control},
    window::Op,
    wm::{self, Place, WindowManager},
};
use std::{
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU8, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    /// Percent louder, or quieter when it is below zero.
    Volume(i8),
    Mute,
    Microphone,
    /// Percent brighter, or darker when it is below zero.
    Light(Light, i8),
    /// The light of the keyboard on or off.
    KeyboardLight,
    Music(Press),
    /// Stops the music and never starts it.
    Pause,
    Window(OnWindow),
    Workspace(Go),
    /// A screenshot or the color picker.
    Shot(crate::shots::Take),
}

/// What happens to the window in use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnWindow {
    Op(Op),
    /// Maximizes it, or gives it its size back.
    Size,
    Part(Part),
    OnTop,
    Everywhere,
    Center,
    /// To the display on that side.
    Display(Side),
    /// Takes it along to another workspace.
    Carry(Go),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    Next,
    Back,
    To(usize),
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

impl Deed {
    /// Whether it goes on for as long as the key is held.
    pub fn repeats(self) -> bool {
        matches!(self, Self::Volume(_) | Self::Light(..))
    }

    /// Whether it may also be done by somebody who cannot open the screen.
    pub fn harmless(self) -> bool {
        !matches!(self, Self::Window(_) | Self::Workspace(_) | Self::Shot(_))
    }

    /// Two steps in a row are one larger step.
    fn and(self, next: Self) -> Option<Self> {
        match (self, next) {
            (Self::Volume(a), Self::Volume(b)) => Some(Self::Volume(a.saturating_add(b))),
            (Self::Light(light, a), Self::Light(same, b)) if light == same => {
                Some(Self::Light(light, a.saturating_add(b)))
            }
            _ => None,
        }
    }
}

/// Does this soon, on its own thread.
pub fn ask(deed: Deed) {
    static DOING: OnceLock<Option<Mutex<Sender<Deed>>>> = OnceLock::new();
    let doing = DOING.get_or_init(|| {
        let (said, hears) = mpsc::channel();
        let thread = thread::Builder::new().name("shellwiz-keys".into());
        let started = thread.spawn(move || work(&hears));
        started.ok().map(|_| Mutex::new(said))
    });
    if let Some(said) = doing {
        let said = said.lock().unwrap_or_else(|error| error.into_inner());
        let _ = said.send(deed);
    }
}

fn work(hears: &Receiver<Deed>) {
    let mut waiting = None;
    while let Some(mut deed) = waiting.take().or_else(|| hears.recv().ok()) {
        // A held key is quicker than the sound server.
        for next in hears.try_iter() {
            match deed.and(next) {
                Some(both) => deed = both,
                None => {
                    waiting = Some(next);
                    break;
                }
            }
        }
        if let Err(error) = carry_out(deed) {
            crate::log(&error);
        }
    }
}

fn carry_out(deed: Deed) -> Result<(), String> {
    match deed {
        Deed::Volume(step) => volume(step),
        Deed::Mute => mute(),
        Deed::Microphone => microphone(),
        Deed::Light(light, step) => shine(light, step),
        Deed::KeyboardLight => keyboard_light(),
        Deed::Music(press) => music(press),
        Deed::Pause => match players::now().into_iter().find(|player| player.playing) {
            Some(player) => press_on(&player.id, Press::Toggle),
            None => Ok(()),
        },
        Deed::Shot(take) => crate::shots::start(take),
        Deed::Window(what) => {
            let windows = wm::get();
            match windows.active() {
                0 => Ok(()),
                id if native::shared_bar(id) => Ok(()),
                id => on_window(windows, id, what),
            }
        }
        Deed::Workspace(go) => {
            let windows = wm::get();
            match go.from(windows.workspaces()) {
                Some(number) => windows.show_workspace(number),
                None => Ok(()),
            }
        }
    }
}

fn volume(step: i8) -> Result<(), String> {
    let state = sound::read().map_err(|_| "The sound server does not answer.")?;
    let sink = state.default_sink().ok_or("There are no speakers.")?;
    let now = sink.volume.percent();
    let next = moved(now, step, sound::limit().max(now));
    // Whoever makes it louder wants to hear something.
    let muted = sink.volume.muted && step < 0;
    glance::show(Glance::volume(next, muted));
    let unmute = (sink.volume.muted && !muted).then_some(false);
    let to = Control::Output(&sink.name);
    if !sound::change(to, &sink.volume, Some(next), unmute) {
        return Err("The volume did not change.".to_owned());
    }
    crate::sounds::play(crate::sounds::Event::Volume);
    Ok(())
}

fn moved(now: u8, step: i8, most: u8) -> u8 {
    now.saturating_add_signed(step).min(most)
}

fn mute() -> Result<(), String> {
    let state = sound::read().map_err(|_| "The sound server does not answer.")?;
    let sink = state.default_sink().ok_or("There are no speakers.")?;
    let muted = !sink.volume.muted;
    glance::show(Glance::volume(sink.volume.percent(), muted));
    let to = Control::Output(&sink.name);
    let done = sound::change(to, &sink.volume, None, Some(muted));
    done.then_some(())
        .ok_or_else(|| "The sound did not change.".to_owned())
}

fn microphone() -> Result<(), String> {
    const NAME: &str = "@DEFAULT_SOURCE@";
    let pactl = |arguments: &[&str]| control::run("pactl", arguments, Duration::from_secs(3));
    pactl(&["set-source-mute", NAME, "toggle"])?;
    let muted = pactl(&["get-source-mute", NAME])?.contains("yes");
    glance::show(Glance::microphone(muted));
    Ok(())
}

fn shine(light: Light, step: i8) -> Result<(), String> {
    // Most desktop computers have no light that can be set.
    let Some(now) = brightness(light) else {
        return Ok(());
    };
    let least = match light {
        Light::Screen => 1,
        Light::Keyboard => 0,
    };
    let next = moved(now, step, 100).max(least);
    glance::show(Glance::light(light, next));
    set_brightness(light, next)
}

fn keyboard_light() -> Result<(), String> {
    static LAST: AtomicU8 = AtomicU8::new(100);
    let Some(now) = brightness(Light::Keyboard) else {
        return Ok(());
    };
    let next = if now == 0 {
        LAST.load(Ordering::Relaxed)
    } else {
        LAST.store(now, Ordering::Relaxed);
        0
    };
    glance::show(Glance::light(Light::Keyboard, next));
    set_brightness(Light::Keyboard, next)
}

/// The one that plays comes first, and the one that was stopped last is the
/// best guess after that.
fn music(press: Press) -> Result<(), String> {
    static LAST: Mutex<String> = Mutex::new(String::new());
    let mut last = LAST.lock().unwrap_or_else(|error| error.into_inner());
    let players = players::now();
    let known = || players.iter().find(|player| player.id == *last);
    let Some(player) = players
        .iter()
        .find(|player| player.playing)
        .or_else(known)
        .or(players.first())
    else {
        return Ok(());
    };
    press_on(&player.id, press)?;
    last.clone_from(&player.id);
    Ok(())
}

fn press_on(player: &str, press: Press) -> Result<(), String> {
    players::press(player, press).map_err(|()| "The player does not answer.".to_owned())
}

impl Go {
    /// `None` when that is where it is already, or when there is no such place.
    fn from(self, (now, count): (usize, usize)) -> Option<usize> {
        let to = match self {
            Self::Next => now + 1,
            Self::Back => now.checked_sub(1)?,
            Self::To(number) => number,
            Self::Last => count.saturating_sub(1),
        };
        (to != now && to < count).then_some(to)
    }
}

fn on_window(windows: &dyn WindowManager, id: isize, what: OnWindow) -> Result<(), String> {
    match what {
        OnWindow::Op(op) => windows.apply(op, id),
        OnWindow::Size => {
            let large = windows.place_of(id).is_some_and(|place| place.maximized);
            windows.apply(if large { Op::Restore } else { Op::Maximize }, id)
        }
        OnWindow::Part(part) => windows.snap(id, part),
        OnWindow::OnTop => {
            let ours = wm::ours::get().ok_or("Only our own windows can stay on top.")?;
            let on = ours.menu_state(id).is_some_and(|state| state.on_top);
            ours.keep_on_top(id, !on)
        }
        OnWindow::Everywhere => {
            let (now, _) = windows.workspaces();
            let mut all = windows.windows().into_iter();
            let window = all.find(|window| window.id == id);
            let everywhere = window.is_some_and(|window| window.workspace.is_none());
            windows.move_to(id, everywhere.then_some(now))
        }
        OnWindow::Center => {
            let (Some(free), Some(place)) = (windows.free_around(id), windows.place_of(id)) else {
                return Ok(());
            };
            let area = centered(free, place.area);
            windows.put(id, Place { area, ..place })
        }
        OnWindow::Display(side) => {
            let Some(place) = windows.place_of(id) else {
                return Ok(());
            };
            let displays = windows.displays()?.into_iter().map(|display| {
                let all = display.bounds;
                [all.left, all.top, all.right, all.bottom]
            });
            let Some(area) = beside(&displays.collect::<Vec<_>>(), place.area, side) else {
                return Ok(());
            };
            // It is maximized again over there.
            windows.put(
                id,
                Place {
                    area,
                    maximized: false,
                },
            )?;
            if place.maximized {
                windows.apply(Op::Maximize, id)?;
            }
            Ok(())
        }
        OnWindow::Carry(go) => match go.from(windows.workspaces()) {
            Some(number) => {
                windows.move_to(id, Some(number))?;
                windows.show_workspace(number)
            }
            None => Ok(()),
        },
    }
}

fn centered(free: Bounds, area: Bounds) -> Bounds {
    let by = |at: usize| (free[at] + free[at + 2] - area[at] - area[at + 2]) / 2;
    shifted(area, by(0), by(1))
}

fn shifted([left, top, right, bottom]: Bounds, x: i32, y: i32) -> Bounds {
    [left + x, top + y, right + x, bottom + y]
}

/// The same place on the next display on that side, and never beyond its edge.
fn beside(displays: &[Bounds], area: Bounds, side: Side) -> Option<Bounds> {
    let middle = |of: Bounds| ((of[0] + of[2]) / 2, (of[1] + of[3]) / 2);
    let at = middle(area);
    let far = |of: &Bounds| {
        let (x, y) = middle(*of);
        (x - at.0).pow(2) + (y - at.1).pow(2)
    };
    let inside = |of: &&Bounds| (of[0]..of[2]).contains(&at.0) && (of[1]..of[3]).contains(&at.1);
    let nearest = || displays.iter().min_by_key(|of| far(of));
    let from = *displays.iter().find(inside).or_else(nearest)?;
    let on_side = |of: &&Bounds| match side {
        Side::Left => of[2] <= from[0],
        Side::Right => of[0] >= from[2],
        Side::Above => of[3] <= from[1],
        Side::Below => of[1] >= from[3],
    };
    let to = *displays.iter().filter(on_side).min_by_key(|of| far(of))?;
    let within = |start: usize| {
        let (low, high) = (to[start], to[start + 2]);
        let size = area[start + 2] - area[start];
        let same = area[start] - from[start] + low;
        same.min(high - size).max(low) - area[start]
    };
    Some(shifted(area, within(0), within(1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_of_a_held_key_add_up() {
        let louder = Deed::Volume(5);
        assert_eq!(louder.and(louder), Some(Deed::Volume(10)));
        assert_eq!(louder.and(Deed::Volume(-5)), Some(Deed::Volume(0)));
        assert_eq!(louder.and(Deed::Mute), None);
        let screen = Deed::Light(Light::Screen, 5);
        assert_eq!(screen.and(Deed::Light(Light::Keyboard, 5)), None);
        assert_eq!(moved(98, 5, 100), 100);
        assert_eq!(moved(3, -5, 100), 0);
        assert_eq!(moved(140, 5, 150), 145);
    }

    #[test]
    fn a_locked_screen_keeps_the_windows_alone() {
        assert!(Deed::Volume(5).harmless() && Deed::Pause.harmless());
        assert!(!Deed::Window(OnWindow::Size).harmless());
        assert!(!Deed::Workspace(Go::Next).harmless());
        assert!(!Deed::Shot(crate::shots::Take::Screen).harmless());
    }

    #[test]
    fn workspaces_end_at_both_sides() {
        assert_eq!(Go::Next.from((0, 3)), Some(1));
        assert_eq!(Go::Next.from((2, 3)), None);
        assert_eq!(Go::Back.from((0, 3)), None);
        assert_eq!(Go::Last.from((0, 3)), Some(2));
        assert_eq!(Go::To(7).from((0, 3)), None);
        assert_eq!(Go::To(0).from((0, 3)), None);
    }

    #[test]
    fn a_window_keeps_its_place_on_the_next_display() {
        let displays = [[0, 0, 1920, 1080], [1920, 0, 3200, 800]];
        let window = [100, 50, 900, 650];
        let there = beside(&displays, window, Side::Right);
        assert_eq!(there, Some([2020, 50, 2820, 650]));
        assert_eq!(beside(&displays, there.unwrap(), Side::Left), Some(window));
        assert_eq!(beside(&displays, window, Side::Above), None);
        // One that does not fit starts at the corner.
        let large = [900, 400, 1900, 1070];
        let there = beside(&displays, large, Side::Right);
        assert_eq!(there, Some([2200, 130, 3200, 800]));
        assert_eq!(centered([0, 0, 100, 100], [0, 0, 20, 40]), [40, 30, 60, 70]);
    }
}
