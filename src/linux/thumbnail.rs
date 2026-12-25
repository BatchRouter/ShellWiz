//! Live window thumbnails. Our own window manager draws them on the taskbar.
use crate::{
    native,
    wm::ours::{self, Ask, Spot},
};
use eframe::egui::{Rect, Ui};
use std::{cell::RefCell, collections::HashMap};

thread_local! {
    static SHOWN: RefCell<HashMap<&'static str, Vec<Spot>>> = RefCell::default();
}

pub struct Thumbnail {
    /// The name of our window that it is shown on.
    title: &'static str,
    source: u64,
}

impl Thumbnail {
    pub fn register(_destination: isize, source: isize) -> Option<Self> {
        Self::on(native::TASKBAR, source)
    }

    /// On our window with this name.
    pub fn on(title: &'static str, source: isize) -> Option<Self> {
        ours::get()?;
        let source = u64::try_from(source).ok()?;
        Some(Self { title, source })
    }

    pub fn show(&mut self, _ui: &Ui, area: Rect, _client_size: (i32, i32)) -> bool {
        let area = [
            area.left().ceil(),
            area.top().ceil(),
            area.right().floor(),
            area.bottom().floor(),
        ];
        let picture = Spot {
            id: self.source,
            area: area.map(|side| side as i32),
        };
        change(self.title, |shown| {
            match shown.iter_mut().find(|other| other.id == picture.id) {
                Some(other) => *other = picture,
                None => shown.push(picture),
            }
        })
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        change(self.title, |shown| {
            shown.retain(|other| other.id != self.source)
        });
    }
}

/// Changes the list and tells the window manager when it is a different one.
fn change(title: &'static str, how: impl FnOnce(&mut Vec<Spot>)) -> bool {
    SHOWN.with_borrow_mut(|all| {
        let shown = all.entry(title).or_default();
        let before = shown.clone();
        how(shown);
        let title = title.to_owned();
        let pictures = shown.clone();
        *shown == before
            || ours::get().is_some_and(|ours| ours.ask(&Ask::Pictures { title, pictures }).is_ok())
    })
}
