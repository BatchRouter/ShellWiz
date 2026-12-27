//! The players that are running, with their controls.
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use eframe::egui::{Context, TextureHandle, TextureOptions};

mod cover;
#[cfg_attr(target_os = "linux", path = "../linux/panels/players.rs")]
mod native;
mod view;

/// How often the players are asked while the panel is open.
const EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Player {
    /// How the system finds it again.
    pub id: String,
    /// The name of the app, for a player that names no title.
    pub app: String,
    /// Its desktop file, without the ending. Empty if it names none.
    pub desktop: String,
    pub title: String,
    pub artist: String,
    /// Where the cover is, as the player says it.
    pub art: Option<String>,
    pub playing: bool,
    /// Microseconds into the song.
    pub position: Option<i64>,
    pub length: Option<i64>,
    pub previous: bool,
    pub toggle: bool,
    pub next: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Previous,
    Toggle,
    Next,
}

/// The players as they are at this moment, for those without a panel.
#[cfg(target_os = "linux")]
pub(crate) fn now() -> Vec<Player> {
    let mut players = native::read();
    order(&mut players);
    players
}

/// The cover that a player names, from this computer only, large enough for the
/// desktop widget. It reads files, so not while drawing.
#[cfg(target_os = "linux")]
pub(crate) fn cover(address: &str) -> Option<eframe::egui::ColorImage> {
    cover::sized(address, 384)
}

/// Presses a button of a player, and waits for its answer.
#[cfg(target_os = "linux")]
pub(crate) use native::press;

/// The ones that play come first. Otherwise they keep the order of their ids,
/// so nothing jumps around.
fn order(players: &mut [Player]) {
    players.sort_by(|a, b| b.playing.cmp(&a.playing).then_with(|| a.id.cmp(&b.id)));
}

#[derive(Default)]
struct Shared {
    players: Vec<Player>,
    covers: HashMap<String, TextureHandle>,
    notice: Option<String>,
}

enum Request {
    Open(bool),
    Press(String, Command),
}

#[derive(Default)]
pub struct Players {
    shared: Arc<Mutex<Shared>>,
    requests: Option<Sender<Request>>,
    open: bool,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|error| error.into_inner())
}

impl Players {
    pub fn start(&mut self, ctx: &Context) {
        // Tests draw the panel without asking this computer anything.
        if cfg!(test) || self.requests.is_some() {
            return;
        }
        let (sender, requests) = mpsc::channel();
        let shared = self.shared.clone();
        let ctx = ctx.clone();
        thread::spawn(move || work(&shared, &requests, &ctx));
        self.requests = Some(sender);
    }

    pub fn set_open(&mut self, open: bool) {
        if !open {
            lock(&self.shared).notice = None;
        }
        if self.open != open {
            self.open = open;
            self.send(Request::Open(open));
        }
    }

    fn send(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }

    /// The player of the app with these desktop files, if it has one.
    pub(crate) fn of_app(&self, ids: &[&str]) -> Option<Player> {
        let ours = |player: &&Player| {
            ids.iter()
                .any(|id| id.strip_suffix(".desktop") == Some(player.desktop.as_str()))
        };
        let shared = lock(&self.shared);
        let mut named = shared.players.iter().filter(|p| !p.desktop.is_empty());
        named.find(ours).cloned()
    }

    #[cfg(test)]
    pub(crate) fn set_players(&self, players: Vec<Player>) {
        lock(&self.shared).players = players;
    }

    pub(crate) fn press(&self, id: &str, command: Command) {
        let mut shared = lock(&self.shared);
        shared.notice = None;
        if command == Command::Toggle
            && let Some(player) = shared.players.iter_mut().find(|player| player.id == id)
        {
            player.playing = !player.playing;
        }
        self.send(Request::Press(id.to_owned(), command));
    }
}

fn work(shared: &Mutex<Shared>, requests: &Receiver<Request>, ctx: &Context) {
    let mut open = false;
    // Where each cover was looked for, also when nothing came of it.
    let mut covers: HashMap<String, Option<TextureHandle>> = HashMap::new();
    loop {
        let request = if open {
            requests.recv_timeout(EVERY)
        } else {
            requests.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match request {
            Ok(Request::Open(now)) => open = now,
            Ok(Request::Press(id, command)) => {
                if native::press(&id, command).is_err() {
                    lock(shared).notice = Some("The player did not answer.".into());
                    ctx.request_repaint();
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if !open {
            continue;
        }
        let mut players = native::read();
        order(&mut players);
        let wanted: Vec<String> = players.iter().filter_map(|p| p.art.clone()).collect();
        covers.retain(|art, _| wanted.contains(art));
        for art in wanted {
            covers.entry(art).or_insert_with_key(|art| {
                let picture = cover::load(art)?;
                Some(ctx.load_texture(art, picture, TextureOptions::LINEAR))
            });
        }
        let loaded: HashMap<_, _> = covers
            .iter()
            .filter_map(|(art, texture)| Some((art.clone(), texture.clone()?)))
            .collect();
        let mut shared = lock(shared);
        let same = shared.players == players && shared.covers.len() == loaded.len();
        shared.players = players;
        shared.covers = loaded;
        drop(shared);
        if !same {
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(id: &str, playing: bool) -> Player {
        Player {
            id: id.into(),
            playing,
            ..Default::default()
        }
    }

    #[test]
    fn the_one_that_plays_is_on_top() {
        let mut players = [player("a", false), player("c", true), player("b", false)];
        order(&mut players);
        let ids: Vec<_> = players.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["c", "a", "b"]);
    }

    #[test]
    fn a_player_is_found_by_the_desktop_file_of_its_app() {
        let players = Players::default();
        let tune = Player {
            desktop: "org.tune".into(),
            ..player("a", true)
        };
        players.set_players(vec![player("b", false), tune]);
        let found = players.of_app(&["mail.desktop", "org.tune.desktop"]);
        assert_eq!(found.map(|player| player.id), Some("a".into()));
        assert_eq!(players.of_app(&["tune.desktop"]), None);
    }

    #[test]
    fn pause_shows_at_once() {
        let players = Players::default();
        lock(&players.shared).players = vec![player("a", true)];
        players.press("a", Command::Toggle);
        assert!(!lock(&players.shared).players[0].playing);
        players.press("a", Command::Next);
        assert!(!lock(&players.shared).players[0].playing);
    }
}
