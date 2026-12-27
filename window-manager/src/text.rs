//! Text that the desktop types into an app, such as an emoji: the part of the
//! text input protocol that this needs. The one of Smithay only talks to apps
//! while an input method runs.

use std::time::{Duration, Instant};

use smithay::{
    reexports::{
        wayland_protocols::wp::text_input::zv3::server::{
            zwp_text_input_manager_v3::{self, ZwpTextInputManagerV3},
            zwp_text_input_v3::{self, ContentHint, ContentPurpose, ZwpTextInputV3},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
            backend::{ClientId, ObjectId},
            protocol::wl_surface::WlSurface,
        },
    },
    utils::IsAlive,
    wayland::seat::WaylandFocus,
};

use crate::{state::State, windows::Managed};

/// How long the app gets to say that it takes text again.
const PATIENCE: Duration = Duration::from_secs(2);

/// Where one text field of an app takes text.
#[derive(Debug, PartialEq, Eq)]
struct Field<Id> {
    /// What was asked and not committed yet.
    wish: Option<bool>,
    /// The surface it last took text on. It stays while another one has the
    /// keyboard.
    on: Option<Id>,
    commits: u32,
    /// The field holds a password or something else that is not to be seen,
    /// and what was said about that without being committed.
    secret: bool,
    secret_wish: Option<bool>,
    /// Whether a short code that waits is right before the cursor. The text
    /// itself is not kept.
    code_wish: Option<bool>,
}

impl<Id> Default for Field<Id> {
    fn default() -> Self {
        Self {
            wish: None,
            on: None,
            commits: 0,
            secret: false,
            secret_wish: None,
            code_wish: None,
        }
    }
}

impl<Id: Clone + PartialEq> Field<Id> {
    /// `focused` is the surface of the app that has the keyboard, if any.
    fn commit(&mut self, focused: Option<&Id>) {
        self.commits = self.commits.wrapping_add(1);
        let wish = self.wish.take();
        let secret = self.secret_wish.take();
        // Turning it on forgets what was said about the field before.
        if wish == Some(true) {
            self.secret = false;
        }
        self.secret = secret.unwrap_or(self.secret);
        if let (Some(on), Some(focused)) = (wish, focused) {
            self.on = on.then(|| focused.clone());
        }
    }
}

struct Instance {
    object: ZwpTextInputV3,
    field: Field<ObjectId>,
}

struct Waiting {
    window: u64,
    text: String,
    until: Instant,
}

#[derive(Default)]
pub struct Text {
    instances: Vec<Instance>,
    focus: Option<WlSurface>,
    waiting: Option<Waiting>,
}

impl Text {
    pub fn offer(display: &DisplayHandle) -> Self {
        display.create_global::<State, ZwpTextInputManagerV3, ()>(1, ());
        Self::default()
    }

    /// Another surface got the keyboard.
    pub fn focus(&mut self, surface: Option<WlSurface>) {
        if self.focus == surface {
            return;
        }
        if let Some(old) = self.focus.take().filter(IsAlive::alive) {
            for instance in self.of_client(&old) {
                instance.object.leave(&old);
            }
        }
        if let Some(new) = &surface {
            for instance in self.of_client(new) {
                instance.object.enter(new);
            }
        }
        self.focus = surface;
    }

    fn of_client<'a>(&'a self, surface: &'a WlSurface) -> impl Iterator<Item = &'a Instance> {
        let id = surface.id();
        let all = self.instances.iter();
        all.filter(move |instance| instance.object.id().same_client_as(&id))
    }

    fn takes(&self, surface: &ObjectId) -> bool {
        let mut all = self.instances.iter();
        all.any(|instance| instance.field.on.as_ref() == Some(surface))
    }
}

impl Text {
    /// Whether what has the keyboard on this surface is secret. `None` when
    /// nothing there takes text.
    pub fn secret(&self, surface: &WlSurface) -> Option<bool> {
        let id = surface.id();
        let mut all = self.instances.iter();
        let found = all.find(|instance| instance.field.on.as_ref() == Some(&id));
        found.map(|instance| instance.field.secret)
    }

    /// Takes away so many bytes before the cursor in the field of this surface
    /// and writes the text there, which the app does in one step.
    pub fn replace(&self, surface: &WlSurface, back: usize, text: &str) {
        let id = surface.id();
        let mut all = self.instances.iter();
        if let Some(instance) = all.find(|instance| instance.field.on.as_ref() == Some(&id)) {
            let mut pieces = pieces(text);
            instance.object.delete_surrounding_text(back as u32, 0);
            instance
                .object
                .commit_string(pieces.next().map(str::to_owned));
            instance.object.done(instance.field.commits);
            for piece in pieces {
                instance.object.commit_string(Some(piece.to_owned()));
                instance.object.done(instance.field.commits);
            }
        }
    }
}

/// Whether the code is right before the cursor, with nothing selected.
fn after_code(text: &str, cursor: i32, anchor: i32, code: &str) -> bool {
    let before = usize::try_from(cursor).ok().and_then(|at| text.get(..at));
    cursor == anchor && before.is_some_and(|before| before.ends_with(code))
}

/// The text in parts that each fit in one message to an app.
fn pieces(mut text: &str) -> impl Iterator<Item = &str> {
    const MOST: usize = 4000;
    std::iter::from_fn(move || {
        let end = text.floor_char_boundary(MOST);
        let (piece, rest) = text.split_at(end);
        text = rest;
        (!piece.is_empty()).then_some(piece)
    })
}

impl State {
    pub fn takes_text(&self, managed: &Managed) -> bool {
        let surface = managed.window.wl_surface();
        surface.is_some_and(|surface| self.protocols.text.takes(&surface.id()))
    }

    /// The window gets the keyboard, and the text once its app takes it.
    pub fn type_into(&mut self, window: u64, text: String) {
        if self.locked.is_some() {
            return;
        }
        self.protocols.text.waiting = Some(Waiting {
            window,
            text,
            until: Instant::now() + PATIENCE,
        });
        let Some(index) = self.windows.iter().position(|managed| managed.id == window) else {
            return;
        };
        let had = self.windows[index].window.wl_surface();
        let had = had.is_some_and(|own| self.protocols.text.focus.as_ref() == Some(&*own));
        self.choose(index);
        // An app that just got the keyboard says again that it takes text, and
        // only then listens.
        if had {
            self.send_text();
        }
    }

    /// Sends what waits, when its window has the keyboard and takes text.
    fn send_text(&mut self) {
        let Some(waiting) = &self.protocols.text.waiting else {
            return;
        };
        if waiting.until < Instant::now() || self.locked.is_some() {
            self.protocols.text.waiting = None;
            return;
        }
        let window = self
            .windows
            .iter()
            .find(|managed| managed.id == waiting.window);
        let surface = window.and_then(|managed| managed.window.wl_surface());
        let text = &self.protocols.text;
        let Some(surface) = surface.filter(|surface| text.focus.as_ref() == Some(&**surface))
        else {
            return;
        };
        let surface = surface.id();
        let mut all = text.instances.iter();
        let Some(instance) = all.find(|instance| instance.field.on.as_ref() == Some(&surface))
        else {
            return;
        };
        instance.object.commit_string(Some(waiting.text.clone()));
        instance.object.done(instance.field.commits);
        self.protocols.text.waiting = None;
    }
}

impl GlobalDispatch<ZwpTextInputManagerV3, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        resource: New<ZwpTextInputManagerV3>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(resource, ());
    }
}

impl Dispatch<ZwpTextInputManagerV3, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &ZwpTextInputManagerV3,
        request: zwp_text_input_manager_v3::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let zwp_text_input_manager_v3::Request::GetTextInput { id, .. } = request {
            let object = init.init(id, ());
            let text = &mut state.protocols.text;
            if let Some(focus) = &text.focus
                && focus.id().same_client_as(&object.id())
            {
                object.enter(focus);
            }
            text.instances.push(Instance {
                object,
                field: Field::default(),
            });
        }
    }
}

impl Dispatch<ZwpTextInputV3, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        object: &ZwpTextInputV3,
        request: zwp_text_input_v3::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let text = &mut state.protocols.text;
        let focused = text.focus.as_ref().map(Resource::id);
        let focused = focused.filter(|focus| focus.same_client_as(&object.id()));
        let mut all = text.instances.iter_mut();
        let Some(instance) = all.find(|instance| instance.object == *object) else {
            return;
        };
        match request {
            zwp_text_input_v3::Request::Enable => instance.field.wish = Some(true),
            zwp_text_input_v3::Request::Disable => instance.field.wish = Some(false),
            zwp_text_input_v3::Request::SetContentType { hint, purpose } => {
                instance.field.secret_wish = Some(secret(hint, purpose));
            }
            zwp_text_input_v3::Request::SetSurroundingText {
                text,
                cursor,
                anchor,
            } => {
                let code = state.codes.waits_for();
                instance.field.code_wish = code.map(|code| after_code(&text, cursor, anchor, code));
            }
            zwp_text_input_v3::Request::Commit => {
                let before = instance.field.on.clone();
                let there = instance.field.code_wish.take();
                instance.field.commit(focused.as_ref());
                let writes = instance.field.on.is_some();
                state.dirty |= before != instance.field.on;
                if writes && state.fingers.just_touched() {
                    state.tell_shell(&crate::messages::News::TextTouched);
                }
                // Not while it has no keyboard: then it did not say anything new.
                if focused.is_some() {
                    state.send_text();
                    if let Some(there) = there {
                        state.code_there(there);
                    }
                }
            }
            _ => {}
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, object: &ZwpTextInputV3, (): &()) {
        let text = &mut state.protocols.text;
        text.instances.retain(|instance| instance.object != *object);
    }
}

fn secret(hint: WEnum<ContentHint>, purpose: WEnum<ContentPurpose>) -> bool {
    let hidden = ContentHint::HiddenText | ContentHint::SensitiveData;
    let hinted = hint.into_result().is_ok_and(|hint| hint.intersects(hidden));
    let meant = matches!(
        purpose.into_result(),
        Ok(ContentPurpose::Password | ContentPurpose::Pin | ContentPurpose::Terminal)
    );
    hinted || meant
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_keeps_its_place_while_another_app_has_the_keyboard() {
        let mut field = Field::<u8> {
            wish: Some(true),
            ..Field::default()
        };
        field.commit(Some(&1));
        assert_eq!(field.on, Some(1));
        // The app hears that it lost the keyboard and says so.
        field.wish = Some(false);
        field.commit(None);
        assert_eq!((field.on, field.commits), (Some(1), 2));
        // A button got the keyboard inside the app.
        field.wish = Some(false);
        field.commit(Some(&1));
        assert_eq!(field.on, None);
    }

    #[test]
    fn a_code_counts_only_right_before_the_cursor() {
        assert!(after_code("å ;hi", 6, 6, ";hi"));
        assert!(after_code("å ;hi there", 6, 6, ";hi"));
        // The last key is not there yet.
        assert!(!after_code("å ;h", 5, 5, ";hi"));
        // Something is selected, or the numbers make no sense.
        assert!(!after_code("å ;hi", 6, 3, ";hi"));
        assert!(!after_code("å ;hi", 1, 1, ";hi"));
        assert!(!after_code("å ;hi", 99, 99, ";hi"));
        assert!(!after_code("å ;hi", -1, -1, ";hi"));
    }

    #[test]
    fn a_long_text_goes_in_parts() {
        let text = "å".repeat(4100);
        let parts: Vec<&str> = pieces(&text).collect();
        assert_eq!(
            parts.iter().map(|part| part.len()).collect::<Vec<_>>(),
            [4000, 4000, 200]
        );
        assert_eq!(parts.concat(), text);
        assert_eq!(pieces("").count(), 0);
    }

    #[test]
    fn password_fields_and_terminals_are_secret() {
        let of = |hint, purpose| secret(WEnum::Value(hint), WEnum::Value(purpose));
        assert!(of(ContentHint::None, ContentPurpose::Password));
        assert!(of(ContentHint::SensitiveData, ContentPurpose::Normal));
        assert!(of(ContentHint::None, ContentPurpose::Terminal));
        assert!(!of(ContentHint::Spellcheck, ContentPurpose::Email));
        let mut field = Field::<u8> {
            wish: Some(true),
            secret_wish: Some(true),
            ..Field::default()
        };
        field.commit(Some(&1));
        assert!(field.secret);
        field.wish = Some(true);
        field.commit(Some(&1));
        assert!(!field.secret, "the next field says again what it is");
    }
}
