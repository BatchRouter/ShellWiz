//! Our own window manager, reached over its socket.
use super::{Place, Window, WindowManager};
use crate::surfaces::switcher::Step;
use crate::{
    displays::Display,
    layouts::{self, Bounds},
    native::RECT,
    snap,
    window::Op,
};
use std::{
    collections::VecDeque,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{Condvar, Mutex, OnceLock, PoisonError},
    time::Duration,
};

#[path = "../../window-manager/src/messages.rs"]
pub mod messages;
use messages::{Arranged, News, Refused, SOCKET};
pub use messages::{Ask, Desk, Key, Role, Side, Spot};

/// Hears the ID of a shortcut, or nothing for the Super key.
pub static PRESSED: OnceLock<fn(Option<i32>)> = OnceLock::new();

const GONE: &str = "The window is no longer available.";
/// The first message comes at once. More than this means that none will come.
const FIRST: Duration = Duration::from_secs(3);

#[derive(Default)]
struct Latest {
    desk: Desk,
    /// The window that was dragged into a part of the screen last.
    snapped: Option<(isize, layouts::Command)>,
    /// The menu of a window that was asked for last.
    menu: Option<Menu>,
    /// The last picture that was asked for.
    picture: Option<Option<PathBuf>>,
    /// What is plugged in, and whether the layout is only tried.
    displays: Option<(Vec<messages::Display>, bool)>,
    /// The answer to the last layout.
    arranged: Option<Option<Refused>>,
    /// Whether the screen is locked, as it was said last.
    locked: Option<bool>,
    /// Some display cannot change its colors.
    untinted: bool,
    /// Goes up with every message.
    count: u64,
    ended: bool,
}

/// Where the menu of a window belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Menu {
    pub id: isize,
    pub at: [i32; 2],
    /// Only the layouts.
    pub layouts: bool,
}

pub struct Ours {
    write: Mutex<UnixStream>,
    news: Mutex<Latest>,
    changed: Condvar,
}

static STEPS: Mutex<VecDeque<Step>> = Mutex::new(VecDeque::new());

/// The next step on the way to another window, if there is one.
pub fn next_step() -> Option<Step> {
    STEPS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .pop_front()
}

/// The window manager that started this program, when it is ours.
pub fn get() -> Option<&'static Ours> {
    static CURRENT: OnceLock<Option<Ours>> = OnceLock::new();
    static READING: std::sync::Once = std::sync::Once::new();
    let ours = CURRENT.get_or_init(connect).as_ref()?;
    READING.call_once(|| {
        let reading = ours.write.lock().unwrap_or_else(PoisonError::into_inner);
        match reading.try_clone() {
            Ok(stream) => drop(std::thread::spawn(move || ours.read(stream))),
            Err(_) => ours.news().ended = true,
        }
        drop(reading);
        let _ = ours
            .changed
            .wait_timeout_while(ours.news(), FIRST, |news| news.count == 0 && !news.ended);
    });
    Some(ours)
}

fn connect() -> Option<Ours> {
    let path = std::env::var_os(SOCKET)?;
    match UnixStream::connect(path) {
        Ok(stream) => Some(Ours {
            write: Mutex::new(stream),
            news: Mutex::default(),
            changed: Condvar::new(),
        }),
        Err(error) => {
            crate::log(&format!("The window manager does not answer: {error}"));
            None
        }
    }
}

impl Ours {
    /// All windows as they are now.
    pub fn desk(&self) -> Desk {
        self.news().desk.clone()
    }

    fn news(&self) -> std::sync::MutexGuard<'_, Latest> {
        self.news.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn read(&self, stream: UnixStream) {
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str(&line) {
                Ok(News::Pressed { id }) => {
                    PRESSED.get().into_iter().for_each(|hear| hear(Some(id)))
                }
                Ok(News::Captured { file }) => {
                    self.news().picture = Some(file);
                    self.changed.notify_all();
                }
                Ok(News::Switch { step }) => {
                    let step = match step {
                        messages::Step::Next => Step::Next,
                        messages::Step::Previous => Step::Previous,
                        messages::Step::Up => Step::Up,
                        messages::Step::Down => Step::Down,
                        messages::Step::Same => Step::Same,
                        messages::Step::Close => Step::Close,
                        messages::Step::Cancel => Step::Cancel,
                        messages::Step::Done => Step::Done,
                        messages::Step::Overview => Step::Overview,
                    };
                    STEPS
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push_back(step);
                    crate::native::wake();
                }
                Ok(News::Menu { id, at, layouts }) => {
                    let id = id as isize;
                    self.news().menu = Some(Menu { id, at, layouts });
                    crate::native::wake();
                }
                Ok(News::Locked { on }) => {
                    self.news().locked = Some(on);
                    self.changed.notify_all();
                }
                Ok(News::Displays { all, trial }) => {
                    self.news().displays = Some((all, trial));
                    self.changed.notify_all();
                }
                Ok(News::Arranged { refused }) => {
                    self.news().arranged = Some(refused);
                    self.changed.notify_all();
                }
                Ok(News::Snapped { id, part }) => {
                    self.news().snapped = Some((id as isize, part));
                    crate::native::wake();
                }
                Ok(News::Tint { unable }) => {
                    let untinted = !unable.is_empty();
                    if std::mem::replace(&mut self.news().untinted, untinted) != untinted {
                        crate::native::wake();
                    }
                }
                Ok(News::Keyboard(now)) => {
                    crate::screen_keys::native::changed();
                    crate::session_keys::heard(now);
                }
                Ok(News::Keymap { keys }) => crate::screen_keys::native::heard(keys),
                Ok(News::Swiped { way }) => crate::swipes::swiped(way),
                Ok(News::TextTouched) => crate::screen_keys::native::text_touched(),
                Ok(News::Edge { from, low }) => crate::swipes::drawn_in(from, low),
                Ok(News::Corner { corner }) => {
                    crate::corners::entered(corner, crate::notices::filled());
                }
                Ok(News::Super) => PRESSED.get().into_iter().for_each(|hear| hear(None)),
                Ok(News::Desk(desk)) => {
                    crate::native::covered::heard(&desk);
                    let mut news = self.news();
                    news.desk = desk;
                    news.count += 1;
                    self.changed.notify_all();
                }
                Err(error) => crate::log(&format!("Unknown news from the windows: {error}")),
            }
        }
        self.news().ended = true;
        self.changed.notify_all();
    }

    pub fn ask(&self, ask: &Ask) -> Result<(), String> {
        let mut line = serde_json::to_vec(ask).map_err(|error| error.to_string())?;
        line.push(b'\n');
        let mut stream = self.write.lock().unwrap_or_else(PoisonError::into_inner);
        stream
            .write_all(&line)
            .map_err(|error| format!("The window manager does not answer: {error}"))
    }

    /// Waits for the next message, at most this long. Returns false once the
    /// window manager is gone.
    pub fn wait(&self, longest: Duration) -> bool {
        let news = self.news();
        let old = news.count;
        let (news, _) = self
            .changed
            .wait_timeout_while(news, longest, |news| news.count == old && !news.ended)
            .unwrap_or_else(PoisonError::into_inner);
        !news.ended
    }

    /// Locks the screen. When this returns well, no app can be seen any more.
    pub fn lock(&self) -> Result<(), String> {
        const LONGEST: Duration = Duration::from_secs(8);
        self.news().locked = None;
        self.ask(&Ask::Lock)?;
        let (news, _) = self
            .changed
            .wait_timeout_while(self.news(), LONGEST, |news| {
                news.locked.is_none() && !news.ended
            })
            .unwrap_or_else(PoisonError::into_inner);
        match news.locked {
            Some(true) => Ok(()),
            _ => Err("The lock screen did not start.".into()),
        }
    }

    /// Everything that is plugged in, and whether the layout is only tried.
    pub fn plugged(&self) -> Option<(Vec<messages::Display>, bool)> {
        self.news().displays.clone()
    }

    /// Tries a layout. Without `keep_displays` the old one comes back soon.
    pub fn arrange(&self, on: Vec<Arranged>) -> Result<(), String> {
        const LONGEST: Duration = Duration::from_secs(10);
        self.news().arranged = None;
        self.ask(&Ask::Displays { on })?;
        let (news, _) = self
            .changed
            .wait_timeout_while(self.news(), LONGEST, |news| {
                news.arranged.is_none() && !news.ended
            })
            .unwrap_or_else(PoisonError::into_inner);
        let reason = match news.arranged {
            Some(None) => return Ok(()),
            Some(Some(Refused::Apart)) => "The displays are not adjacent.",
            Some(Some(Refused::Overlap)) => "The displays overlap.",
            Some(Some(Refused::Scale)) => "Scale is not valid.",
            Some(Some(Refused::Changed)) => "The displays changed.",
            Some(Some(Refused::Card)) => "The graphics card did not take it.",
            None => "The window manager does not answer.",
        };
        Err(reason.into())
    }

    /// A picture of a part of the desktop: its size and four bytes per pixel.
    pub fn picture(&self, area: Bounds, cursor: bool) -> Result<([usize; 2], Vec<u8>), String> {
        const FAILED: &str = "The window manager gave no picture.";
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        self.news().picture = None;
        self.ask(&Ask::Capture { area, cursor })?;
        let (mut news, _) = self
            .changed
            .wait_timeout_while(self.news(), FIRST, |news| {
                news.picture.is_none() && !news.ended
            })
            .unwrap_or_else(PoisonError::into_inner);
        let file = news.picture.take().flatten().ok_or(FAILED)?;
        drop(news);
        let bytes = std::fs::read(&file).map_err(|error| error.to_string());
        let _ = std::fs::remove_file(&file);
        let mut bytes = bytes?;
        let side = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        let (width, height) = side(0).zip(side(4)).ok_or(FAILED)?;
        let size = [width as usize, height as usize];
        bytes.drain(..8);
        if bytes.len() != size[0] * size[1] * 4 {
            return Err(FAILED.into());
        }
        Ok((size, bytes))
    }

    fn window(&self, id: isize) -> Result<messages::Window, String> {
        let news = self.news();
        let found = news
            .desk
            .windows
            .iter()
            .find(|window| window.id as isize == id);
        found.cloned().ok_or_else(|| GONE.into())
    }

    pub fn untinted(&self) -> bool {
        self.news().untinted
    }

    pub fn next_snapped(&self) -> Option<(isize, layouts::Command)> {
        self.news().snapped.take()
    }

    pub fn next_menu(&self) -> Option<Menu> {
        self.news().menu.take()
    }

    /// What the menu of a window shows. `None` once the window is closed.
    pub fn menu_state(&self, id: isize) -> Option<crate::surfaces::window_menu::State> {
        let window = self.window(id).ok()?;
        let (_, workspaces) = self.workspaces();
        let app = known_as(&window);
        let own = window.pid == std::process::id() || window.dialog || app.is_empty();
        let kept = || crate::window_sets::saved().rule(&app).is_some();
        Some(crate::surfaces::window_menu::State {
            kept: (!own).then(kept),
            maximized: window.maximized,
            on_top: window.on_top,
            solid: window.solid,
            workspace: window.workspace,
            workspaces,
        })
    }

    pub fn area_of(&self, id: isize) -> Option<Bounds> {
        let area = self.window(id).ok()?.area;
        let news = self.news();
        let screens: Vec<Bounds> = news.desk.screens.iter().map(|screen| screen.free).collect();
        super::nearest(&screens, area)
    }

    pub fn keep_on_top(&self, id: isize, on: bool) -> Result<(), String> {
        let id = self.window(id)?.id;
        self.ask(&Ask::OnTop { id, on })
    }

    pub fn make_solid(&self, id: isize, percent: u8) -> Result<(), String> {
        let id = self.window(id)?.id;
        self.ask(&Ask::SeeThrough { id, percent })
    }

    /// The process of a window, or 0.
    pub fn pid(&self, id: isize) -> u32 {
        self.window(id).map_or(0, |window| window.pid)
    }
}

/// See `Window::known_as`.
fn known_as(window: &messages::Window) -> String {
    let window = Window {
        app_id: window.app.clone(),
        instance: window.instance.clone(),
        ..Window::default()
    };
    window.known_as().to_owned()
}

impl WindowManager for Ours {
    fn windows(&self) -> Vec<Window> {
        let news = self.news();
        let windows = news.desk.windows.iter().map(|window| Window {
            id: window.id as isize,
            pid: window.pid,
            title: window.title.clone(),
            app_id: window.app.clone(),
            instance: window.instance.clone(),
            icon: None,
            minimized: window.minimized,
            maximized: window.maximized,
            workspace: window.workspace,
            dialog: window.dialog,
        });
        windows.collect()
    }

    fn active(&self) -> isize {
        self.news().desk.active.unwrap_or(0) as isize
    }

    fn apply(&self, op: Op, id: isize) -> Result<(), String> {
        let state = self.window(id)?;
        let id = state.id;
        match op {
            Op::Activate => self.ask(&Ask::Activate { id }),
            Op::Minimize => self.ask(&Ask::Minimize { id }),
            Op::Maximize => {
                self.ask(&Ask::Maximize { id, on: true })?;
                self.ask(&Ask::Activate { id })
            }
            // Like Windows, a minimized window returns to its earlier state first.
            Op::Restore if state.minimized => self.ask(&Ask::Activate { id }),
            Op::Restore => self.ask(&Ask::Restore { id }),
            Op::Close => self.ask(&Ask::Close { id }),
            Op::End => Err("Ending an app needs confirmation.".into()),
        }
    }

    /// In units, not in pixels: the window manager takes care of sharpness.
    fn displays(&self) -> Result<Vec<Display>, String> {
        let news = self.news();
        let screens = news.desk.screens.iter().map(|screen| {
            let [left, top, right, bottom] = screen.area;
            Display {
                device: screen.name.clone(),
                bounds: RECT {
                    left,
                    top,
                    right,
                    bottom,
                },
                primary: screen.primary,
                tray: 0,
                dpi: 96,
            }
        });
        Ok(screens.collect())
    }

    fn work_area(&self) -> Bounds {
        let news = self.news();
        let primary = news.desk.screens.iter().find(|screen| screen.primary);
        primary.map_or([0, 0, 1280, 720], |screen| screen.free)
    }

    fn snap(&self, id: isize, command: snap::Command) -> Result<(), String> {
        let state = self.window(id)?;
        let id = state.id;
        match command {
            snap::Command::Maximize => return self.ask(&Ask::Maximize { id, on: true }),
            snap::Command::Restore => return self.ask(&Ask::Restore { id }),
            _ => {}
        }
        let screen = self
            .area_of(id as isize)
            .ok_or("No display found for the app window.")?;
        let area = layouts::zone(command, screen).ok_or("Choose a snap layout.")?;
        self.ask(&Ask::Place { id, area })
    }

    fn free_around(&self, id: isize) -> Option<Bounds> {
        self.area_of(id)
    }

    fn place_of(&self, id: isize) -> Option<Place> {
        let window = self.window(id).ok()?;
        Some(Place {
            area: window.area,
            maximized: window.maximized,
        })
    }

    fn put(&self, id: isize, place: Place) -> Result<(), String> {
        let (id, area) = (self.window(id)?.id, place.area);
        if place.maximized {
            return self.ask(&Ask::Maximize { id, on: true });
        }
        self.ask(&Ask::Place { id, area })
    }

    fn stack(&self) -> Vec<isize> {
        let news = self.news();
        news.desk
            .windows
            .iter()
            .map(|window| window.id as isize)
            .collect()
    }

    fn workspaces(&self) -> (usize, usize) {
        let news = self.news();
        (news.desk.workspace, news.desk.workspaces.max(1))
    }

    fn show_workspace(&self, number: usize) -> Result<(), String> {
        self.ask(&Ask::Workspace { number })
    }

    fn set_workspaces(&self, count: usize) -> Result<(), String> {
        self.ask(&Ask::Workspaces { count })?;
        crate::input_settings::keep_workspaces(count);
        Ok(())
    }

    fn move_to(&self, id: isize, workspace: Option<usize>) -> Result<(), String> {
        let id = self.window(id)?.id;
        self.ask(&Ask::MoveTo { id, workspace })
    }
}
