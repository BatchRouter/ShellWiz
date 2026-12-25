//! Waits for players to say that something changed, and only then reads them.
use crate::panels::players::{self, Player};
use eframe::egui::{ColorImage, Context};
use std::sync::mpsc::{self, Receiver, Sender};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, connection::Builder, fdo::DBusProxy},
    message::Type,
};

/// What plays now. `cover` is `None` while it is the same as before.
pub struct Heard {
    pub player: Option<Player>,
    pub cover: Option<Option<ColorImage>>,
}

pub fn start(ctx: Context) -> Receiver<Heard> {
    let (send, heard) = mpsc::channel();
    std::thread::spawn(move || {
        if let Err(error) = listen(&send, &ctx) {
            crate::log(&format!("The player widget: {error}"));
        }
    });
    heard
}

/// The first player, which is one that plays if any does. Where it is in the
/// song is not shown, so a new position is no change.
fn first() -> Option<Player> {
    let mut player = players::now().into_iter().next()?;
    player.position = None;
    Some(player)
}

fn listen(send: &Sender<Heard>, ctx: &Context) -> zbus::Result<()> {
    let connection: Connection = Builder::session()?.build()?;
    let messages = MessageIterator::from(&connection);
    let bus = DBusProxy::new(&connection)?;
    let signals = || MatchRule::builder().msg_type(Type::Signal);
    let changed = signals()
        .interface("org.freedesktop.DBus.Properties")?
        .path("/org/mpris/MediaPlayer2")?;
    bus.add_match_rule(changed.build())?;
    let names = signals()
        .sender("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg0ns("org.mpris.MediaPlayer2")?;
    bus.add_match_rule(names.build())?;

    let mut last: Option<Option<Player>> = None;
    let mut tell = |player: Option<Player>| {
        if last.as_ref() == Some(&player) {
            return true;
        }
        let art = |player: &Option<Player>| player.as_ref().and_then(|p| p.art.clone());
        let cover = (last.as_ref().map(art) != Some(art(&player)))
            .then(|| art(&player).and_then(|art| players::cover(&art)));
        last = Some(player.clone());
        let sent = send.send(Heard { player, cover }).is_ok();
        ctx.request_repaint();
        sent
    };
    if !tell(first()) {
        return Ok(());
    }
    for message in messages {
        if message?.message_type() == Type::Signal && !tell(first()) {
            break;
        }
    }
    Ok(())
}
