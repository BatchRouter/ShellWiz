//! Tray icons of older apps. Such an app gives us a small window to keep, and
//! we show a picture of it. The window itself has no visible part and takes no
//! clicks, except for the moment in which a click is passed on.
use super::{Item, Key, MAX_ITEMS, Picture, shared, short};
use std::{
    sync::{Mutex, MutexGuard, OnceLock},
    time::Duration,
};
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    errors::ReplyOrIdError,
    protocol::{
        Event,
        composite::{ConnectionExt as _, Redirect},
        damage::{ConnectionExt as _, ReportLevel},
        shape::{ConnectionExt as _, SK, SO},
        xproto::{
            Atom, AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ButtonPressEvent,
            ChangeWindowAttributesAux, ClientMessageEvent, ClipOrdering, ColormapAlloc,
            ConfigureWindowAux, ConnectionExt as _, CreateWindowAux, EventMask, ImageFormat,
            KeyButMask, PropMode, Rectangle, SetMode, StackMode, VisualClass, Window, WindowClass,
        },
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

/// The service in the keys of these icons.
const SERVICE: &str = "x11";
/// How large the apps are asked to draw. Most then use their 24 or 32 picture.
const SIDE: u16 = 32;
/// Nothing on a display reaches this far.
const AWAY: i32 = -4000;
/// The request of the tray protocol that brings an icon.
const DOCK: u32 = 0;
/// What an app hears once we have its window.
const EMBEDDED: u32 = 0;
const MAPPED: u32 = 1;
type Error = ReplyOrIdError;

x11rb::atom_manager! {
    Names: NamesCookie {
        MANAGER,
        UTF8_STRING,
        _NET_SYSTEM_TRAY_OPCODE,
        _NET_SYSTEM_TRAY_ORIENTATION,
        _NET_SYSTEM_TRAY_VISUAL,
        _NET_WM_NAME,
        _NET_WM_WINDOW_OPACITY,
        _XEMBED,
        _XEMBED_INFO,
    }
}

struct Docked {
    item: Item,
    window: Window,
    /// Our window around the one of the app.
    holder: Window,
    hidden: bool,
}

struct Host {
    connection: RustConnection,
    root: Window,
    /// The selection that says who shows the tray.
    tray: Atom,
    /// Our window that owns it.
    owner: Window,
    names: Names,
}

static DOCKED: Mutex<Vec<Docked>> = Mutex::new(Vec::new());
static HOST: OnceLock<Host> = OnceLock::new();

fn docked() -> MutexGuard<'static, Vec<Docked>> {
    DOCKED.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn start() {
    let _ = std::thread::Builder::new()
        .name("old-tray".into())
        .spawn(|| {
            let Ok(host) = Host::open() else {
                return;
            };
            let _ = HOST.get_or_init(|| host).run();
            // The X server is gone, and the icons with it.
            docked().clear();
        });
}

pub fn read() -> Vec<Item> {
    let docked = docked();
    let shown = docked.iter().filter(|icon| !icon.hidden);
    shown.map(|icon| icon.item.clone()).collect()
}

fn key(window: Window) -> Key {
    Key {
        service: SERVICE.into(),
        path: format!("/{window:x}"),
    }
}

pub fn has(key: &Key) -> bool {
    key.service == SERVICE
}

/// Passes a click on, or a right click. The app draws its own menu.
pub fn act(key: &Key, context: bool) -> Result<(), String> {
    let found = docked()
        .iter()
        .find(|icon| &icon.item.key == key)
        .map(|icon| (icon.window, icon.holder));
    let ((window, holder), host) = found.zip(HOST.get()).ok_or(super::ITEM_GONE)?;
    host.click(window, holder, if context { 3 } else { 1 })
        .map_err(|_| "This tray app did not respond to the click.".into())
}

impl Host {
    fn open() -> Result<Self, Error> {
        let (connection, screen) =
            x11rb::connect(None).map_err(|_| x11rb::errors::ConnectionError::UnknownError)?;
        let names = Names::new(&connection)?.reply()?;
        let tray = format!("_NET_SYSTEM_TRAY_S{screen}");
        let tray = connection.intern_atom(false, tray.as_bytes())?.reply()?;
        // Each has to be asked before it answers.
        connection.composite_query_version(0, 4)?.reply()?;
        connection.damage_query_version(1, 1)?.reply()?;
        connection.xtest_get_version(2, 2)?.reply()?;
        let root = connection.setup().roots[screen].root;
        let owner = connection.generate_id()?;
        connection.create_window(
            0,
            owner,
            root,
            AWAY as i16,
            AWAY as i16,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().override_redirect(1),
        )?;
        Ok(Self {
            tray: tray.atom,
            root,
            owner,
            names,
            connection,
        })
    }

    fn run(&self) -> Result<(), Error> {
        self.take()?;
        loop {
            let first = self.connection.wait_for_event()?;
            // An app draws an icon in several steps.
            std::thread::sleep(Duration::from_millis(30));
            let mut drawn = Vec::new();
            let mut next = Some(first);
            while let Some(event) = next {
                // One icon that is already gone must not end the others.
                let _ = self.event(event, &mut drawn);
                next = self.connection.poll_for_event()?;
            }
            drawn.sort_unstable();
            drawn.dedup();
            for window in drawn {
                let _ = self.look(window);
            }
        }
    }

    /// Becomes the tray when there is none. One that is there keeps its icons,
    /// and we are told when it leaves.
    fn take(&self) -> Result<(), Error> {
        let connection = &self.connection;
        let other = connection.get_selection_owner(self.tray)?.reply()?.owner;
        if other != x11rb::NONE {
            let gone = ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY);
            connection
                .change_window_attributes(other, &gone)?
                .ignore_error();
            // It may have left between the two.
            if connection.get_selection_owner(self.tray)?.reply()?.owner == other {
                return Ok(());
            }
        }
        // Icons with a see-through background need to know that we can show it.
        let screen = &connection.setup().roots;
        let screen = screen.iter().find(|screen| screen.root == self.root);
        let clear = screen
            .into_iter()
            .flat_map(|screen| &screen.allowed_depths)
            .filter(|depth| depth.depth == 32)
            .flat_map(|depth| &depth.visuals)
            .find(|visual| visual.class == VisualClass::TRUE_COLOR);
        let put = |name, kind: AtomEnum, value| {
            connection.change_property32(PropMode::REPLACE, self.owner, name, kind, &[value])
        };
        put(
            self.names._NET_SYSTEM_TRAY_ORIENTATION,
            AtomEnum::CARDINAL,
            0,
        )?;
        if let Some(visual) = clear {
            put(
                self.names._NET_SYSTEM_TRAY_VISUAL,
                AtomEnum::VISUALID,
                visual.visual_id,
            )?;
        }
        connection.set_selection_owner(self.owner, self.tray, CURRENT_TIME)?;
        if connection.get_selection_owner(self.tray)?.reply()?.owner != self.owner {
            return Ok(());
        }
        // Apps that already run wait for this to bring their icons.
        let news = [CURRENT_TIME, self.tray, self.owner, 0, 0];
        let news = ClientMessageEvent::new(32, self.root, self.names.MANAGER, news);
        connection.send_event(false, self.root, EventMask::STRUCTURE_NOTIFY, news)?;
        connection.flush()?;
        Ok(())
    }

    fn event(&self, event: Event, drawn: &mut Vec<Window>) -> Result<(), Error> {
        let names = &self.names;
        match event {
            Event::ClientMessage(message)
                if message.type_ == names._NET_SYSTEM_TRAY_OPCODE && message.format == 32 =>
            {
                let data = message.data.as_data32();
                if data[1] == DOCK && self.dock(data[2]).is_err() {
                    self.forget(data[2]);
                }
            }
            Event::DamageNotify(damage) => {
                self.connection
                    .damage_subtract(damage.damage, x11rb::NONE, x11rb::NONE)?;
                drawn.push(damage.drawable);
            }
            Event::PropertyNotify(change) if change.atom == names._XEMBED_INFO => {
                if self.wants_to_show(change.window)? {
                    self.connection.map_window(change.window)?;
                } else {
                    self.connection.unmap_window(change.window)?;
                }
                self.connection.flush()?;
            }
            Event::PropertyNotify(change)
                if change.atom == names._NET_WM_NAME
                    || change.atom == u32::from(AtomEnum::WM_NAME) =>
            {
                drawn.push(change.window);
            }
            Event::MapNotify(change) => {
                self.hide(change.window, false);
                drawn.push(change.window);
            }
            Event::UnmapNotify(change) => self.hide(change.window, true),
            Event::ReparentNotify(change) => {
                let ours = docked()
                    .iter()
                    .any(|icon| icon.window == change.window && icon.holder == change.parent);
                if !ours {
                    self.forget(change.window);
                }
            }
            Event::DestroyNotify(change) => {
                self.forget(change.window);
                // The tray before us, perhaps.
                if self
                    .connection
                    .get_selection_owner(self.tray)?
                    .reply()?
                    .owner
                    == x11rb::NONE
                {
                    self.take()?;
                }
            }
            // Another tray took over, and its icons go there.
            Event::SelectionClear(change) if change.selection == self.tray => {
                let gone: Vec<_> = docked().iter().map(|icon| icon.window).collect();
                for window in gone {
                    self.forget(window);
                }
                self.take()?;
            }
            _ => {}
        }
        Ok(())
    }

    fn hide(&self, window: Window, hidden: bool) {
        let mut docked = docked();
        if let Some(icon) = docked.iter_mut().find(|icon| icon.window == window)
            && icon.hidden != hidden
        {
            icon.hidden = hidden;
            drop(docked);
            shared().changed();
        }
    }

    fn forget(&self, window: Window) {
        let mut docked = docked();
        let Some(at) = docked.iter().position(|icon| icon.window == window) else {
            return;
        };
        let icon = docked.remove(at);
        drop(docked);
        // A window that is still inside goes back to where it came from, so
        // that our own can go without it.
        let _ = self.connection.unmap_window(window);
        let _ = self.connection.reparent_window(window, self.root, 0, 0);
        let _ = self.connection.destroy_window(icon.holder);
        let _ = self.connection.flush();
        shared().changed();
    }

    /// Whether an app wants its icon to be seen. Most say nothing about it.
    fn wants_to_show(&self, window: Window) -> Result<bool, Error> {
        let info = self.names._XEMBED_INFO;
        let info = self
            .connection
            .get_property(false, window, info, info, 0, 2)?
            .reply()?;
        let flags = info.value32().and_then(|mut values| values.nth(1));
        Ok(flags.is_none_or(|flags| flags & MAPPED != 0))
    }

    /// Takes the window of an app in.
    fn dock(&self, window: Window) -> Result<(), Error> {
        if docked().iter().any(|icon| icon.window == window) || docked().len() >= MAX_ITEMS {
            return Ok(());
        }
        let connection = &self.connection;
        let visual = connection.get_window_attributes(window)?.reply()?.visual;
        let depth = connection.get_geometry(window)?.reply()?.depth;
        let colors = connection.generate_id()?;
        connection.create_colormap(ColormapAlloc::NONE, colors, self.root, visual)?;
        let holder = connection.generate_id()?;
        connection
            .create_window(
                depth,
                holder,
                self.root,
                AWAY as i16,
                AWAY as i16,
                SIDE,
                SIDE,
                0,
                WindowClass::INPUT_OUTPUT,
                visual,
                &CreateWindowAux::new()
                    .override_redirect(1)
                    .background_pixel(0)
                    .border_pixel(0)
                    .colormap(colors),
            )?
            .check()?;
        connection.free_colormap(colors)?;
        // Some window managers draw all of a window that has no shape left.
        let clear = self.names._NET_WM_WINDOW_OPACITY;
        let number = AtomEnum::CARDINAL;
        connection.change_property32(PropMode::REPLACE, holder, clear, number, &[0])?;
        self.solid(holder, false)?;
        // Nobody but us sees what is drawn in there.
        connection.composite_redirect_subwindows(holder, Redirect::MANUAL)?;
        docked().push(Docked {
            item: Item {
                name: String::new(),
                key: key(window),
                enabled: true,
                id: String::new(),
                picture: Picture::default(),
            },
            window,
            holder,
            hidden: true,
        });
        let told = EventMask::STRUCTURE_NOTIFY | EventMask::PROPERTY_CHANGE;
        connection
            .change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(told))?;
        // Should we end, the app keeps its window.
        connection.change_save_set(SetMode::INSERT, window)?;
        connection.reparent_window(window, holder, 0, 0)?;
        let side = u32::from(SIDE);
        connection.configure_window(
            window,
            &ConfigureWindowAux::new()
                .width(side)
                .height(side)
                .border_width(0),
        )?;
        let damage = connection.generate_id()?;
        connection.damage_create(damage, window, ReportLevel::NON_EMPTY)?;
        let news = [CURRENT_TIME, EMBEDDED, 0, holder, 0];
        let news = ClientMessageEvent::new(32, window, self.names._XEMBED, news);
        connection.send_event(false, window, EventMask::NO_EVENT, news)?;
        connection.map_window(holder)?;
        if self.wants_to_show(window)? {
            connection.map_window(window)?.check()?;
        }
        connection.flush()?;
        Ok(())
    }

    /// Reads the name and the picture again.
    fn look(&self, window: Window) -> Result<(), Error> {
        let connection = &self.connection;
        let text = |name: Atom, kind: Atom| -> Result<String, Error> {
            let found = connection
                .get_property(false, window, name, kind, 0, 256)?
                .reply()?;
            Ok(short(&String::from_utf8_lossy(&found.value)))
        };
        let mut name = text(self.names._NET_WM_NAME, self.names.UTF8_STRING)?;
        if name.is_empty() {
            name = text(AtomEnum::WM_NAME.into(), AtomEnum::STRING.into())?;
        }
        // The name and the kind of the app, each with a zero at its end.
        let class = text(AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into())?;
        let class = class.split('\0').rfind(|part| !part.is_empty());
        let picture = self.picture(window).ok().flatten();
        let mut docked = docked();
        let Some(icon) = docked.iter_mut().find(|icon| icon.window == window) else {
            return Ok(());
        };
        icon.item.id = class.unwrap_or(&name).to_owned();
        icon.item.name = super::label(&name, "", &icon.item.id);
        // While an app draws anew, the last picture stays.
        if let Some(picture) = picture {
            icon.item.picture.pixmaps = vec![picture];
        }
        drop(docked);
        shared().changed();
        Ok(())
    }

    fn picture(&self, window: Window) -> Result<Option<(i32, i32, Vec<u8>)>, Error> {
        let connection = &self.connection;
        let size = connection.get_geometry(window)?.reply()?;
        // A window that is not on the screen can only be read from its picture.
        let pixmap = connection.generate_id()?;
        connection.composite_name_window_pixmap(window, pixmap)?;
        let (width, height) = (size.width.min(256), size.height.min(256));
        let image =
            connection.get_image(ImageFormat::Z_PIXMAP, pixmap, 0, 0, width, height, u32::MAX)?;
        let image = image.reply();
        connection.free_pixmap(pixmap)?;
        let image = image?;
        // Every X server in use has the colors in this order.
        Ok(cut(
            &image.data,
            usize::from(width),
            usize::from(height),
            image.depth,
        ))
    }

    /// Whether the holder is there for the screen and the pointer.
    fn solid(&self, holder: Window, on: bool) -> Result<(), Error> {
        let all = Rectangle {
            x: 0,
            y: 0,
            width: SIDE,
            height: SIDE,
        };
        let part = if on { &[all][..] } else { &[] };
        let order = ClipOrdering::UNSORTED;
        for kind in [SK::BOUNDING, SK::INPUT] {
            self.connection
                .shape_rectangles(SO::SET, kind, order, holder, 0, 0, part)?;
        }
        Ok(())
    }

    /// The menu of an app opens where its icon is, so the icon goes below the
    /// pointer first.
    fn click(&self, window: Window, holder: Window, button: u8) -> Result<(), Error> {
        let connection = &self.connection;
        let (x, y) = super::pointer();
        let half = SIDE as i16 / 2;
        let place = ConfigureWindowAux::new()
            .x(x - i32::from(half))
            .y(y - i32::from(half))
            .stack_mode(StackMode::ABOVE);
        connection.configure_window(holder, &place)?;
        let listens = connection.get_window_attributes(window)?.reply()?;
        if listens.all_event_masks.contains(EventMask::BUTTON_PRESS) {
            let mut event = ButtonPressEvent {
                response_type: BUTTON_PRESS_EVENT,
                detail: button,
                sequence: 0,
                time: CURRENT_TIME,
                root: self.root,
                event: window,
                child: x11rb::NONE,
                root_x: x as i16,
                root_y: y as i16,
                event_x: half,
                event_y: half,
                state: KeyButMask::default(),
                same_screen: true,
            };
            connection.send_event(false, window, EventMask::BUTTON_PRESS, event)?;
            event.response_type = BUTTON_RELEASE_EVENT;
            event.state = KeyButMask::from(0x80_u16 << button);
            connection.send_event(false, window, EventMask::BUTTON_RELEASE, event)?;
        } else {
            // Apps with newer libraries only hear a real button.
            self.solid(holder, true)?;
            connection.warp_pointer(x11rb::NONE, holder, 0, 0, 0, 0, half, half)?;
            for kind in [BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT] {
                connection.xtest_fake_input(kind, button, CURRENT_TIME, x11rb::NONE, 0, 0, 0)?;
            }
            connection.sync()?;
            self.solid(holder, false)?;
        }
        connection.flush()?;
        Ok(())
    }
}

/// The visible part of a picture in the order that tray icons have on the bus,
/// or nothing when all of it is see-through.
fn cut(data: &[u8], width: usize, height: usize, depth: u8) -> Option<(i32, i32, Vec<u8>)> {
    let pixel = |x: usize, y: usize| -> Option<[u8; 4]> {
        let at = (y * width + x) * 4;
        let [blue, green, red, alpha] = *data.get(at..at + 4)?.first_chunk()?;
        if depth != 32 {
            return Some([255, red, green, blue]);
        }
        // The colors come already multiplied by how much can be seen.
        let full = |color: u8| {
            let color = u16::from(color) * 255 / u16::from(alpha).max(1);
            color.min(255) as u8
        };
        Some([alpha, full(red), full(green), full(blue)])
    };
    let seen = |x, y| pixel(x, y).is_some_and(|[alpha, ..]| alpha > 8);
    let columns: Vec<_> = (0..width)
        .filter(|&x| (0..height).any(|y| seen(x, y)))
        .collect();
    let rows: Vec<_> = (0..height)
        .filter(|&y| (0..width).any(|x| seen(x, y)))
        .collect();
    let (left, right) = (*columns.first()?, *columns.last()?);
    let (top, bottom) = (*rows.first()?, *rows.last()?);
    // A flat icon stays flat: it is put in the middle of a square.
    let side = (right - left).max(bottom - top) + 1;
    let (across, down) = (
        (side - (right - left + 1)) / 2,
        (side - (bottom - top + 1)) / 2,
    );
    let mut picture = Vec::with_capacity(side * side * 4);
    for y in 0..side {
        for x in 0..side {
            let inside = (across..across + right - left + 1).contains(&x)
                && (down..down + bottom - top + 1).contains(&y);
            let color = inside.then(|| pixel(left + x - across, top + y - down));
            picture.extend(color.flatten().unwrap_or_default());
        }
    }
    Some((side as i32, side as i32, picture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_visible_part_is_kept() {
        // Three by three, with one half see-through red point and a full blue one.
        let mut data = vec![0; 36];
        data[4..8].copy_from_slice(&[0, 0, 100, 128]);
        data[16..20].copy_from_slice(&[200, 0, 0, 255]);
        let (width, height, picture) = cut(&data, 3, 3, 32).unwrap();
        assert_eq!((width, height, picture.len()), (2, 2, 16));
        assert_eq!(picture[..4], [128, 199, 0, 0]);
        assert_eq!(picture[8..12], [255, 0, 0, 200]);
        assert!(cut(&[0; 36], 3, 3, 32).is_none());
        // Without a see-through background, all of it is the icon.
        let (width, _, picture) = cut(&[0; 36], 3, 3, 24).unwrap();
        assert_eq!((width, picture[0]), (3, 255));
        // Less data than the size promises is no reason to stop.
        assert!(cut(&[], 3, 3, 24).is_none());
    }

    #[test]
    fn a_window_and_a_bus_name_are_never_mixed_up() {
        assert!(has(&key(0x2a)));
        assert!(!has(&super::super::test_key()));
    }
}
