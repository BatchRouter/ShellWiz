//! What the lock screen may show: the song that plays, and which apps sent
//! something since the screen was locked.
//!
//! The lock screen is a program of its own that nobody may bring down, so it
//! asks nobody but us. It listens on a socket as long as the screen is locked,
//! and sends back the buttons that were pressed. Its side is `news.rs` in the
//! LoginWiz repository.
use crate::{
    model::{Appearance, LockNotes},
    notices::{self, Arrived},
    panels::players::{self, Command, Player},
    session, wm,
};
use std::{
    fmt::Write as _,
    fs::DirBuilder,
    io::{self, BufRead as _, BufReader, ErrorKind, Read as _, Write as _},
    os::unix::{
        fs::DirBuilderExt as _,
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    sync::{Mutex, MutexGuard, Once},
    thread,
    time::Duration,
};

/// How often it is looked at while the screen is locked.
const EVERY: Duration = Duration::from_secs(1);
/// What a player needs until it says what a button did.
const ANSWER: Duration = Duration::from_millis(150);
/// Letters of one text. The lock screen has no room for more.
const LETTERS: usize = 120;
const APPS: usize = 8;

#[derive(Clone, Copy)]
struct Choice {
    song: bool,
    notes: LockNotes,
}

fn choice() -> MutexGuard<'static, Choice> {
    static CHOICE: Mutex<Choice> = Mutex::new(Choice {
        song: false,
        notes: LockNotes::Nothing,
    });
    CHOICE.lock().unwrap_or_else(|error| error.into_inner())
}

/// Follows the choices of the person. Nobody listens before our own lock
/// screen is in use.
pub fn follow(look: &Appearance) {
    static START: Once = Once::new();
    *choice() = Choice {
        song: look.lock_song,
        notes: look.lock_notes,
    };
    if look.own_lock && session::own() && wm::ours::get().is_some() {
        START.call_once(|| {
            thread::spawn(|| {
                if let Err(error) = serve() {
                    crate::log(&format!("Nothing can be shown on the lock screen: {error}"));
                }
            });
        });
    }
}

fn serve() -> io::Result<()> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let folder = folder.filter(|folder| folder.is_absolute());
    let folder = folder.ok_or(ErrorKind::NotFound)?.join("loginwiz");
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    let place = folder.join("news");
    // One from an earlier start. The lock screen comes back to the new one.
    let _ = std::fs::remove_file(&place);
    let listener = UnixListener::bind(place)?;
    loop {
        match listener.accept() {
            // It ends together with the lock screen.
            Ok((stream, _)) => drop(talk(&stream)),
            Err(_) => thread::sleep(EVERY),
        }
    }
}

fn talk(stream: &UnixStream) -> io::Result<()> {
    stream.set_read_timeout(Some(EVERY))?;
    stream.set_write_timeout(Some(EVERY))?;
    let since = notices::order();
    let mut from = BufReader::new(stream);
    let mut line = Vec::new();
    let mut said = String::new();
    let mut shown = None;
    loop {
        let Choice { song, notes } = *choice();
        let song = song.then(players::now).unwrap_or_default();
        let song = pick(song, shown.as_deref());
        shown = song.as_ref().map(|player| player.id.clone());
        let arrived = match notes {
            LockNotes::Nothing => Vec::new(),
            LockNotes::Apps | LockNotes::Text => notices::since(since),
        };
        let now = state(song.as_ref(), &arrived, notes == LockNotes::Text);
        if now != said {
            (&mut { stream }).write_all(now.as_bytes())?;
            said = now;
        }
        match from.by_ref().take(64).read_until(b'\n', &mut line) {
            Ok(_) if line.last() == Some(&b'\n') => {
                if let (Some(id), Some(command)) = (&shown, command(&line)) {
                    // A player that does not answer changes nothing.
                    let _ = players::press(id, command);
                    thread::sleep(ANSWER);
                }
                line.clear();
            }
            // It has ended, or says something endless.
            Ok(_) => return Ok(()),
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(error) => return Err(error),
        }
    }
}

fn command(line: &[u8]) -> Option<Command> {
    match line {
        b"before\n" => Some(Command::Previous),
        b"toggle\n" => Some(Command::Toggle),
        b"after\n" => Some(Command::Next),
        _ => None,
    }
}

/// The player that plays, or the one that was stopped here. One that already
/// stood still says nothing, because nobody else has to know its title.
fn pick(players: Vec<Player>, shown: Option<&str>) -> Option<Player> {
    let mut players = players.into_iter();
    players.find(|player| player.playing || Some(player.id.as_str()) == shown)
}

/// One line without tabs, which stand between the parts.
fn plain(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    let letters = words.join(" ");
    letters
        .chars()
        .filter(|letter| !letter.is_control())
        .take(LETTERS)
        .collect()
}

fn state(song: Option<&Player>, arrived: &[Arrived], with_text: bool) -> String {
    let mut state = String::new();
    if let Some(player) = song {
        let can = [
            (player.playing, 'p'),
            (player.previous, 'b'),
            (player.toggle, 't'),
            (player.next, 'a'),
        ];
        let can: String = can
            .iter()
            .filter(|(yes, _)| *yes)
            .map(|(_, can)| can)
            .collect();
        let title = match plain(&player.title) {
            title if title.is_empty() => plain(&player.app),
            title => title,
        };
        // Writing to a text cannot fail.
        let _ = writeln!(state, "song\t{can}\t{title}\t{}", plain(&player.artist));
    }
    let mut apps: Vec<(&str, u32, String)> = Vec::new();
    for note in arrived {
        if let Some(app) = apps.iter_mut().find(|(app, ..)| *app == note.app) {
            app.1 += 1;
            continue;
        }
        let text = match (with_text, plain(&note.title), plain(&note.body)) {
            (false, ..) => String::new(),
            (true, title, body) if title.is_empty() || body.is_empty() => title + &body,
            (true, title, body) => format!("{title}: {body}"),
        };
        apps.push((&note.app, 1, text));
    }
    for (app, count, text) in apps.iter().take(APPS) {
        let app = match plain(app) {
            app if app.is_empty() => "Notification".to_owned(),
            app => app,
        };
        let _ = writeln!(state, "note\t{count}\t{app}\t{}", plain(text));
    }
    state + "end\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player(id: &str, playing: bool) -> Player {
        Player {
            id: id.into(),
            app: "Tune".into(),
            title: "Anthem".into(),
            playing,
            toggle: true,
            ..Player::default()
        }
    }

    fn note(app: &str, title: &str, body: &str) -> Arrived {
        Arrived {
            app: app.into(),
            title: title.into(),
            body: body.into(),
        }
    }

    #[test]
    fn a_player_that_stood_still_says_nothing() {
        let two = |a, b| vec![player("a", a), player("b", b)];
        let id = |found: Option<Player>| found.map(|player| player.id);
        assert_eq!(id(pick(two(false, false), None)), None);
        assert_eq!(id(pick(two(false, true), None)), Some("b".into()));
        // Stopped with the button here, it stays to go on again.
        assert_eq!(id(pick(two(false, false), Some("b"))), Some("b".into()));
        assert_eq!(id(pick(two(false, false), Some("gone"))), None);
    }

    #[test]
    fn the_text_of_a_message_stays_away_unless_it_is_wanted() {
        let arrived = [
            note("Mail", "Ada", "Lunch\nat\ttwelve?"),
            note("Backup", "Done", ""),
            note("Mail", "Bob", "Hello"),
        ];
        let without = state(None, &arrived, false);
        assert_eq!(without, "note\t2\tMail\t\nnote\t1\tBackup\t\nend\n");
        let with = state(None, &arrived, true);
        assert_eq!(
            with,
            "note\t2\tMail\tAda: Lunch at twelve?\nnote\t1\tBackup\tDone\nend\n"
        );
        assert_eq!(state(None, &[], true), "end\n");
    }

    #[test]
    fn a_song_says_what_can_be_pressed() {
        let song = Player {
            artist: "The\tLoop".into(),
            next: true,
            ..player("a", true)
        };
        let said = state(Some(&song), &[], false);
        assert_eq!(said, "song\tpta\tAnthem\tThe Loop\nend\n");
        let unnamed = Player {
            title: "\n".into(),
            toggle: false,
            ..player("a", false)
        };
        assert_eq!(state(Some(&unnamed), &[], false), "song\t\tTune\t\nend\n");
    }

    #[test]
    fn a_state_stays_small() {
        let long = "word\t".repeat(5000);
        let arrived: Vec<_> = (0..40)
            .map(|at| note(&format!("App {at}"), &long, &long))
            .collect();
        let said = state(Some(&player("a", true)), &arrived, true);
        assert_eq!(said.lines().count(), 1 + APPS + 1);
        assert!(said.lines().all(|line| line.matches('\t').count() <= 3));
        assert!(said.len() < 4096);
    }

    #[test]
    fn only_known_words_are_buttons() {
        assert_eq!(command(b"toggle\n"), Some(Command::Toggle));
        for other in [&b"toggle"[..], b"quit\n", b"\n", b"\xff\n"] {
            assert_eq!(command(other), None);
        }
    }
}
