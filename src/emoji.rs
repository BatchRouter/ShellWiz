//! The panel for emoji and symbols. A chosen sign goes into the app that was
//! in use. Windows and macOS have panels of their own for this.

#[path = "emoji/atlas.rs"]
mod atlas;
#[path = "emoji/list.rs"]
mod list;
#[path = "linux/emoji.rs"]
mod native;
#[path = "emoji/panel.rs"]
mod panel;
#[path = "emoji/symbols.rs"]
mod symbols;
#[path = "emoji/used.rs"]
mod used;

pub(crate) use native::keys as typing;
pub use native::{busy, type_over};
pub use panel::{back, clear_used, opened, show as panel};
