//! The line to the shell. See `messages.rs` for what is said on it.

use std::{
    fs,
    io::{ErrorKind, Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::PathBuf,
    time::Instant,
};

use smithay::{
    input::keyboard::ModifiersState,
    reexports::calloop::{Interest, Mode as PollMode, PostAction, generic::Generic},
};

use crate::{
    clipboard::Listed,
    devices::{Switch, held_with, read_switch},
    handlers::Focus,
    layout::{self, Area},
    messages::{Ask, Bounds, Desk, Key, Keyboard, News, Role, Screen, Step, Window, Written},
    protocols::Locked,
    snap::Moving,
    state::State,
    windows::{Dress, Managed, Mode},
};

/// One message is never longer than this.
const LONGEST: usize = 64 * 1024;
/// A program that does not read for this long is let go.
const WAITING: usize = 1024 * 1024;

struct Partner {
    id: u64,
    stream: UnixStream,
    pid: u32,
    read: Vec<u8>,
    unsent: Vec<u8>,
    told: Option<Desk>,
    /// The version of the displays it knows.
    displays: u64,
    keys: Vec<Key>,
    written: Vec<(Switch, Written)>,
    /// What it knows about the keyboard.
    keyboard: Option<Keyboard>,
}

/// A shortcut that somebody wants to hear about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wanted {
    partner: u64,
    id: i32,
    pub repeats: bool,
}

#[derive(Default)]
pub struct Link {
    pub path: Option<PathBuf>,
    partners: Vec<Partner>,
    next: u64,
    pub listed: Listed,
}

impl Drop for Link {
    fn drop(&mut self) {
        if let Some(path) = &self.path {
            let _ = fs::remove_file(path);
        }
    }
}

impl Link {
    /// Whether this program still listens.
    pub fn has(&self, pid: u32) -> bool {
        self.partners.iter().any(|partner| partner.pid == pid)
    }

    fn list(&self) {
        let pids = self.partners.iter().map(|partner| partner.pid);
        self.listed.set(pids);
    }
}

pub fn bounds(area: Area) -> Bounds {
    [
        area.loc.x,
        area.loc.y,
        area.loc.x + area.size.w,
        area.loc.y + area.size.h,
    ]
}

/// `None` for an area without any room in it.
pub fn area([left, top, right, bottom]: Bounds) -> Option<Area> {
    let (width, height) = (right.checked_sub(left)?, bottom.checked_sub(top)?);
    (width > 0 && height > 0).then(|| Area::new((left, top).into(), (width, height).into()))
}

impl State {
    /// Opens the socket next to the one for apps. Only the user can reach it.
    pub fn open_link(&mut self) -> std::io::Result<()> {
        let folder = std::env::var_os("XDG_RUNTIME_DIR")
            .ok_or_else(|| std::io::Error::other("XDG_RUNTIME_DIR is not set"))?;
        let path = PathBuf::from(folder).join(format!("wiz-windows-{}", self.socket.display()));
        // The name belongs to this window manager, so a file there is an old one of ours.
        if let Err(error) = fs::remove_file(&path)
            && error.kind() != ErrorKind::NotFound
        {
            return Err(error);
        }
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        self.link.path = Some(path);
        let source = Generic::new(listener, Interest::READ, PollMode::Level);
        let added = self.handle.insert_source(source, |_, listener, state| {
            while let Ok((stream, _)) = listener.accept() {
                if let Err(error) = state.meet(stream) {
                    eprintln!("The shell could not connect: {error}");
                }
            }
            Ok(PostAction::Continue)
        });
        added.map(drop).map_err(std::io::Error::other)
    }

    fn meet(&mut self, stream: UnixStream) -> std::io::Result<()> {
        stream.set_nonblocking(true)?;
        let peer = smithay::reexports::rustix::net::sockopt::socket_peercred(&stream)?;
        self.link.next += 1;
        let id = self.link.next;
        let source = Generic::new(stream.try_clone()?, Interest::READ, PollMode::Level);
        let added = self.handle.insert_source(source, move |_, _, state| {
            Ok(if state.hear(id) {
                PostAction::Continue
            } else {
                PostAction::Remove
            })
        });
        added.map_err(std::io::Error::other)?;
        self.link.partners.push(Partner {
            id,
            stream,
            pid: peer.pid.as_raw_nonzero().get().unsigned_abs(),
            read: Vec::new(),
            unsent: Vec::new(),
            told: None,
            displays: 0,
            keys: Vec::new(),
            written: Vec::new(),
            keyboard: None,
        });
        self.link.list();
        Ok(())
    }

    /// Reads what came in. Returns whether the line is still open.
    fn hear(&mut self, id: u64) -> bool {
        let Some(index) = self
            .link
            .partners
            .iter()
            .position(|partner| partner.id == id)
        else {
            return false;
        };
        let partner = &mut self.link.partners[index];
        let pid = partner.pid;
        let (asked, open) = partner.listen();
        if !open {
            self.link.partners.remove(index);
            self.link.list();
        }
        for ask in asked {
            self.answer(ask, pid);
        }
        open
    }

    /// The shortcut that this key is, and who wants to hear about it.
    pub fn shortcut(&self, symbol: u32, held: &ModifiersState) -> Option<Wanted> {
        let pressed = (symbol, held_with(held));
        let locked = self.locked.is_some();
        let mut partners = self.link.partners.iter().rev();
        partners.find_map(|partner| {
            let own = partner
                .keys
                .iter()
                .filter(|_| !locked)
                .find(|key| (key.symbol, [key.shift, key.ctrl, key.alt, key.logo]) == pressed);
            let written = || {
                let mut all = partner.written.iter();
                all.find(|(switch, key)| *switch == pressed && (key.locked || !locked))
            };
            let (id, repeats) = own
                .map(|key| (key.id, false))
                .or_else(|| written().map(|(_, key)| (key.id, key.repeats)))?;
            Some(Wanted {
                partner: partner.id,
                id,
                repeats,
            })
        })
    }

    /// Returns whether somebody was there to hear it.
    pub fn tell_pressed(&mut self, wanted: Wanted) -> bool {
        let mut partners = self.link.partners.iter_mut();
        let Some(partner) = partners.find(|other| other.id == wanted.partner) else {
            return false;
        };
        partner.add(&News::Pressed { id: wanted.id });
        partner.send();
        true
    }

    /// Tells the shell how the keyboard is, when it does not know yet.
    pub fn tell_keyboard(&mut self) {
        let now = self.keyboard();
        let partners = self.link.partners.iter_mut();
        for partner in partners.filter(|partner| !partner.keys.is_empty()) {
            if partner.keyboard.as_ref() != Some(&now) {
                partner.add(&News::Keyboard(now.clone()));
                partner.send();
                partner.keyboard = Some(now.clone());
            }
        }
    }

    /// Only the shell itself names shortcuts, so only it opens its menu.
    pub fn tell_super(&mut self) {
        self.tell_shell(&News::Super);
    }

    pub fn tell_step(&mut self, step: Step) {
        self.tell_shell(&News::Switch { step });
    }

    /// Opens the menu of a window, or only the layouts, at the pointer.
    pub fn tell_menu(&mut self, index: usize, layouts: bool) {
        let managed = &self.windows[index];
        if managed.role != Role::App {
            return;
        }
        let at = [self.pointer.x, self.pointer.y].map(|side| side.round() as i32);
        let id = managed.id;
        self.tell_shell(&News::Menu { id, at, layouts });
    }

    /// A person dropped a window into a part of the screen.
    pub fn tell_snapped(&mut self, index: usize, part: crate::layouts::Command) {
        let id = self.windows[index].id;
        self.tell_shell(&News::Snapped { id, part });
    }

    pub fn has_shell(&self) -> bool {
        self.link
            .partners
            .iter()
            .any(|partner| !partner.keys.is_empty())
    }

    pub fn tell_everyone(&mut self, news: &News) {
        for partner in &mut self.link.partners {
            partner.add(news);
            partner.send();
        }
    }

    fn tell_shell(&mut self, news: &News) {
        let partners = self.link.partners.iter_mut();
        for partner in partners.filter(|partner| !partner.keys.is_empty()) {
            partner.add(news);
            partner.send();
        }
    }

    /// Tells everyone what is open, when it is something new.
    pub fn update_link(&mut self) {
        if self.link.partners.is_empty() {
            return;
        }
        let version = self.displays.version;
        for partner in &mut self.link.partners {
            if partner.displays != version {
                partner.displays = version;
                partner.add(&self.displays.news());
            }
        }
        let desk = self.desk();
        let before = self.link.partners.len();
        self.link.partners.retain_mut(|partner| partner.tell(&desk));
        if self.link.partners.len() != before {
            self.link.list();
        }
    }

    fn desk(&self) -> Desk {
        let all = self.windows.iter().enumerate();
        let apps = all.filter(|(_, managed)| managed.placed && managed.role == Role::App);
        let apps = apps.map(|(index, managed)| Window {
            dialog: self.above_of(index).is_some(),
            ..managed.about()
        });
        let active = self
            .windows
            .iter()
            .find(|managed| self.is_active(&managed.window));
        let screens = self
            .monitors
            .iter()
            .enumerate()
            .map(|(index, monitor)| Screen {
                name: monitor.output.name(),
                area: bounds(monitor.area),
                free: bounds(self.free(Some(index))),
                scale: monitor.scale(),
                primary: index == 0,
            });
        Desk {
            windows: apps.collect(),
            active: active
                .filter(|managed| managed.role == Role::App)
                .map(|managed| managed.id),
            screens: screens.collect(),
            workspace: self.workspace,
            workspaces: self.workspaces,
            locked: self.locked.as_ref().is_some_and(Locked::hidden),
        }
    }

    fn answer(&mut self, ask: Ask, pid: u32) {
        let of = |state: &Self, id| state.windows.iter().position(|managed| managed.id == id);
        match ask {
            Ask::Activate { id } => {
                // A window that is peeked at is in its place already, so it
                // must not come out of its button.
                let peeked = self.peek.is_some_and(|peek| peek.shows(id));
                self.end_peek();
                if let Some(index) = of(self, id) {
                    self.choose(index);
                }
                if let Some(index) = of(self, id).filter(|_| peeked) {
                    self.windows[index].motion = None;
                }
            }
            Ask::Peek { id } => self.peek_at(id, pid),
            Ask::Minimize { id } => {
                if let Some(index) = of(self, id) {
                    self.minimize(index);
                }
            }
            Ask::Maximize { id, on } => {
                if let Some(index) = of(self, id) {
                    self.show_as(index, if on { Mode::Maximized } else { Mode::Normal });
                }
            }
            Ask::Close { id } => {
                if let Some(index) = of(self, id) {
                    self.windows[index].close();
                }
            }
            Ask::Place { id, area: wanted } => {
                if let (Some(index), Some(wanted)) = (of(self, id), area(wanted)) {
                    self.snap(index, wanted);
                }
            }
            Ask::Restore { id } => {
                if let Some(index) = of(self, id) {
                    self.restore(index);
                }
            }
            Ask::OnTop { id, on } => {
                if let Some(index) = of(self, id) {
                    self.windows[index].on_top = on;
                }
            }
            Ask::SeeThrough { id, percent } => {
                if let Some(index) = of(self, id) {
                    self.windows[index].see_through(percent);
                }
            }
            Ask::MoveTo { id, workspace } => {
                if let Some(index) = of(self, id) {
                    self.windows[index].workspace =
                        workspace.map(|number| number.min(self.workspaces - 1));
                    self.show_workspace(self.workspace);
                }
            }
            Ask::Workspace { number } => self.show_workspace(number),
            Ask::Workspaces { count } => {
                self.workspaces = count.clamp(1, 32);
                self.show_workspace(self.workspace);
            }
            Ask::ShowDesktop { on } => self.show_desktop(on),
            Ask::SignOut => self.leave(),
            Ask::Lock => self.lock_screen(),
            Ask::Idle { dark, lock } => self.set_idle(dark, lock),
            Ask::Locking { on, sleep } => self.set_locking(on, sleep),
            Ask::Dress {
                title,
                role,
                area: place,
                reserve,
                edge,
            } => {
                let place = place.and_then(area);
                self.dress(
                    pid,
                    title,
                    Dress {
                        role,
                        area: place,
                        reserve: reserve.max(0),
                        edge,
                    },
                );
            }
            Ask::Shape { title, parts } => {
                if let Some(index) = self.part_of(pid, &title) {
                    self.windows[index].parts = Some(parts.into_iter().filter_map(area).collect());
                }
            }
            Ask::Moving { snap, stick } => {
                let stick = stick.clamp(0, 100);
                self.moving = Moving { snap, stick };
            }
            Ask::Opening { at } => self.chosen.opening = at,
            Ask::Habits(habits) => self.chosen.habits = habits,
            Ask::Manners { apps } => self.manners.apps = apps,
            Ask::Expect { app, manner } => {
                self.manners.expect(app, manner, Instant::now());
            }
            Ask::Settle { id, manner } => {
                if let Some(index) = of(self, id) {
                    self.settle(index, &manner);
                }
            }
            Ask::Keys { keys } => {
                let partner = self
                    .link
                    .partners
                    .iter_mut()
                    .rfind(|partner| partner.pid == pid);
                if let Some(partner) = partner {
                    partner.keys = keys;
                }
                self.tell_keyboard();
            }
            Ask::Written { keys } => {
                let mut partners = self.link.partners.iter_mut();
                if let Some(partner) = partners.rfind(|partner| partner.pid == pid) {
                    let known = keys.into_iter();
                    let known = known.filter_map(|key| Some((read_switch(&key.keys)?, key)));
                    partner.written = known.collect();
                }
            }
            Ask::Capture {
                area: wanted,
                cursor,
            } => {
                let picture = area(wanted).ok_or_else(|| "there is nothing in this area".into());
                let picture = picture.and_then(|area| self.picture_file(area, cursor));
                if let Err(error) = &picture {
                    eprintln!("A picture of the screen failed: {error}");
                }
                let partner = self
                    .link
                    .partners
                    .iter_mut()
                    .rfind(|partner| partner.pid == pid);
                if let Some(partner) = partner {
                    partner.add(&News::Captured { file: picture.ok() });
                    partner.send();
                }
            }
            Ask::Animate { on } => crate::motion::turn(on),
            Ask::Typing(typing) => self.use_typing(typing),
            Ask::Mouse(mouse) => self.use_pointing(|devices| devices.mouse = mouse),
            Ask::Touchpad(pad) => self.use_pointing(|devices| devices.pad = pad),
            Ask::Displays { on } => {
                let refused = self.try_displays(&on).err();
                let mut partners = self.link.partners.iter_mut();
                if let Some(partner) = partners.rfind(|partner| partner.pid == pid) {
                    partner.add(&News::Arranged { refused });
                    partner.send();
                }
            }
            Ask::KeepDisplays { on } => self.keep_displays(on),
            Ask::Buttons { title, buttons } => {
                let Some(index) = self.part_of(pid, &title) else {
                    return;
                };
                let corner = self.windows[index].area.loc;
                for button in buttons {
                    let place =
                        area(button.area).map(|area| Area::new(corner + area.loc, area.size));
                    if let Some(index) = of(self, button.id) {
                        self.windows[index].button = place;
                    }
                }
            }
            Ask::Pictures { title, pictures } => {
                if let Some(index) = self.part_of(pid, &title) {
                    let pictures = pictures.into_iter();
                    self.windows[index].pictures = pictures
                        .filter_map(|picture| Some((picture.id, area(picture.area)?)))
                        .collect();
                }
            }
            Ask::Keyboard { title, on } => {
                let Some(index) = self.part_of(pid, &title) else {
                    return;
                };
                let window = self.windows[index].window.clone();
                if on {
                    self.set_focus(Some(Focus::Window(window)));
                } else if self.is_active(&window) {
                    self.focus_next();
                }
            }
        }
        self.dirty = true;
    }
}

impl Partner {
    /// What was asked since the last time, and whether the line is still open.
    fn listen(&mut self) -> (Vec<Ask>, bool) {
        let mut asked = Vec::new();
        let mut buffer = [0; 4096];
        let open = loop {
            match self.stream.read(&mut buffer) {
                Ok(0) => break false,
                Ok(count) => self.read.extend_from_slice(&buffer[..count]),
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(error) => break error.kind() == ErrorKind::WouldBlock,
            }
            while let Some(end) = self.read.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.read.drain(..=end).collect();
                match serde_json::from_slice(&line) {
                    Ok(ask) => asked.push(ask),
                    Err(error) => eprintln!("The shell asked for something unknown: {error}"),
                }
            }
            if self.read.len() > LONGEST {
                break false;
            }
        };
        (asked, open)
    }

    /// Returns whether the partner still listens.
    fn tell(&mut self, desk: &Desk) -> bool {
        if self.told.as_ref() != Some(desk) {
            self.told = Some(desk.clone());
            self.add(&News::Desk(desk.clone()));
        }
        self.send()
    }

    fn add(&mut self, news: &News) {
        if let Ok(text) = serde_json::to_vec(news) {
            self.unsent.extend(text);
            self.unsent.push(b'\n');
        }
    }

    /// Writes as much as the partner takes now.
    fn send(&mut self) -> bool {
        while !self.unsent.is_empty() {
            match self.stream.write(&self.unsent) {
                Ok(0) => return false,
                Ok(count) => drop(self.unsent.drain(..count)),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(_) => return false,
            }
        }
        self.unsent.len() <= WAITING
    }
}

impl Managed {
    fn about(&self) -> Window {
        let (title, app) = self.names();
        Window {
            id: self.id,
            pid: self.pid,
            title,
            app,
            instance: self
                .window
                .x11_surface()
                .map(|surface| surface.instance())
                .unwrap_or_default(),
            area: bounds(if self.header() {
                layout::outer(self.area)
            } else {
                self.area
            }),
            minimized: self.minimized,
            maximized: self.mode == Mode::Maximized,
            fullscreen: self.mode == Mode::Fullscreen,
            on_top: self.on_top,
            solid: (self.solid * 100.0).round() as u8,
            workspace: self.workspace,
            stuck: self.stuck,
            dialog: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> (Partner, UnixStream) {
        let (stream, other) = UnixStream::pair().unwrap();
        stream.set_nonblocking(true).unwrap();
        let partner = Partner {
            id: 1,
            stream,
            pid: 1,
            read: Vec::new(),
            unsent: Vec::new(),
            told: None,
            displays: 0,
            keys: Vec::new(),
            written: Vec::new(),
            keyboard: None,
        };
        (partner, other)
    }

    #[test]
    fn questions_may_come_in_pieces() {
        let (mut partner, mut shell) = pair();
        shell
            .write_all(b"{\"do\":\"close\",\"id\":3}\nnonsense\n{\"do\":\"clo")
            .unwrap();
        assert_eq!(partner.listen(), (vec![Ask::Close { id: 3 }], true));
        shell.write_all(b"se\",\"id\":4}\n").unwrap();
        assert_eq!(partner.listen(), (vec![Ask::Close { id: 4 }], true));
        drop(shell);
        assert_eq!(partner.listen(), (vec![], false));
    }

    #[test]
    fn an_endless_line_ends_the_talk() {
        let (mut partner, mut shell) = pair();
        let writer = std::thread::spawn(move || {
            let _ = shell.write_all(&vec![b'x'; LONGEST * 2]);
        });
        let mut open = true;
        for _ in 0..1000 {
            open = partner.listen().1;
            if !open {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(!open);
        drop(partner);
        writer.join().unwrap();
    }

    #[test]
    fn news_come_once() {
        let (mut partner, shell) = pair();
        let mut lines =
            std::io::BufRead::lines(std::io::BufReader::new(shell.try_clone().unwrap()));
        let desk = Desk {
            workspaces: 2,
            ..Desk::default()
        };
        assert!(partner.tell(&desk) && partner.tell(&desk));
        let other = Desk {
            workspace: 1,
            ..desk.clone()
        };
        assert!(partner.tell(&other));
        for wanted in [desk, other] {
            let line = lines.next().unwrap().unwrap();
            assert_eq!(
                serde_json::from_str::<News>(&line).unwrap(),
                News::Desk(wanted)
            );
        }
        drop((shell, lines));
        assert!(!partner.tell(&Desk::default()));
    }

    #[test]
    fn areas_without_room_are_refused() {
        assert_eq!(area([10, 20, 110, 70]).map(bounds), Some([10, 20, 110, 70]));
        for wrong in [[0, 0, 0, 5], [5, 5, 1, 9], [i32::MIN, 0, i32::MAX, 5]] {
            assert_eq!(area(wrong), None);
        }
    }
}
