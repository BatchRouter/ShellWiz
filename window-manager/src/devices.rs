//! Keyboards, mice and touchpads, and how the person wants them.

use std::{sync::PoisonError, thread, time::Duration};

use smithay::{
    input::keyboard::{LedState, ModifiersState, XkbConfig, keysyms, xkb},
    reexports::{
        calloop::channel,
        input::{
            AccelProfile, ClickMethod, Device, DeviceCapability, DeviceConfigError,
            DeviceConfigResult, ScrollMethod, SendEventsMode,
        },
    },
};
use zbus::blocking::{Connection, Proxy};

use crate::{
    messages::{Keyboard, Pad, PadClick, PadOn, Pointing, Scroll, Typing},
    state::State,
};

/// A keymap has no room for more.
const MOST_LAYOUTS: usize = 4;

#[derive(Default)]
pub struct Devices {
    known: Vec<Device>,
    pub mouse: Pointing,
    pub pad: Pad,
    typing: Typing,
    /// What the computer uses until the person chooses something. The sign-in
    /// screen has only this.
    system: Typing,
    keymap: Option<Keymap>,
    /// Shortcuts for another layout, and whether they go back.
    switches: Vec<(Switch, bool)>,
}

/// A symbol, and whether Shift, Ctrl, Alt and Super are held.
pub type Switch = (u32, [bool; 4]);

impl Devices {
    /// How long a key is held before apps get it again.
    pub fn repeats_after(&self) -> Duration {
        let delay = self.typing.repeat.map(|(delay, _)| delay.into());
        Duration::from_millis(delay.filter(|delay| *delay > 0).unwrap_or(400))
    }

    /// Whether this key goes to another keyboard layout, and if so whether to
    /// the one before. With a single layout nothing happens, but no app gets
    /// the key either.
    pub fn switches(&self, symbol: u32, held: &ModifiersState) -> Option<bool> {
        let pressed = (symbol, held_with(held));
        let mut found = self.switches.iter();
        Some(found.find(|(switch, _)| *switch == pressed)?.1)
    }
}

/// Shift, Ctrl, Alt and Super, in the order of a `Switch`.
pub fn held_with(held: &ModifiersState) -> [bool; 4] {
    [held.shift, held.ctrl, held.alt, held.logo]
}

/// Reads `<Shift><Super>space`.
pub fn read_switch(text: &str) -> Option<Switch> {
    let (mut held, mut rest) = ([false; 4], text);
    while let Some((name, after)) = rest.strip_prefix('<').and_then(|rest| rest.split_once('>')) {
        let place = match name.to_ascii_lowercase().as_str() {
            "shift" => 0,
            "primary" | "control" | "ctrl" | "ctl" => 1,
            "alt" | "mod1" => 2,
            "super" | "mod4" => 3,
            _ => return None,
        };
        held[place] = true;
        rest = after;
    }
    // The settings have this name for the key above Tab.
    let name = if rest == "Above_Tab" { "grave" } else { rest };
    let symbol = xkb::keysym_from_name(name, xkb::KEYSYM_NO_FLAGS).raw();
    (symbol != keysyms::KEY_NoSymbol).then_some((symbol, held))
}

/// The names that XKB makes a keymap from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Keymap {
    model: String,
    layouts: String,
    variants: String,
    options: String,
}

impl Keymap {
    /// What the person has not chosen comes from the system.
    fn new(own: &Typing, system: &Typing) -> Self {
        let layouts = if own.layouts.is_empty() {
            &system.layouts
        } else {
            &own.layouts
        };
        let split = |layout: &String| match layout.split_once('+') {
            Some((layout, variant)) => (layout.to_owned(), variant.to_owned()),
            None => (layout.clone(), String::new()),
        };
        let (layouts, variants): (Vec<_>, Vec<_>) =
            layouts.iter().take(MOST_LAYOUTS).map(split).unzip();
        let either = |own: &String, system: &String| {
            let own = Some(own).filter(|own| !own.is_empty());
            own.unwrap_or(system).clone()
        };
        Self {
            model: either(&own.model, &system.model),
            layouts: layouts.join(","),
            variants: variants.join(","),
            options: either(&own.options.join(","), &system.options.join(",")),
        }
    }

    fn config(&self) -> XkbConfig<'_> {
        XkbConfig {
            rules: "",
            model: &self.model,
            layout: &self.layouts,
            variant: &self.variants,
            options: Some(self.options.clone()).filter(|options| !options.is_empty()),
        }
    }
}

/// What was chosen for the whole computer, also for the text screens.
fn of_system() -> zbus::Result<Typing> {
    let bus = Connection::system()?;
    let name = "org.freedesktop.locale1";
    let service = Proxy::new(&bus, name, "/org/freedesktop/locale1", name)?;
    let text = |name: &str| service.get_property::<String>(name);
    Ok(from_system(
        &text("X11Layout")?,
        &text("X11Variant")?,
        text("X11Model")?,
        &text("X11Options")?,
    ))
}

fn from_system(layouts: &str, variants: &str, model: String, options: &str) -> Typing {
    let variants = variants.split(',').chain(std::iter::repeat(""));
    let layouts = layouts.split(',').filter(|layout| !layout.is_empty());
    let both = |(layout, variant): (&str, &str)| match variant {
        "" => layout.to_owned(),
        variant => format!("{layout}+{variant}"),
    };
    let options = options.split(',').filter(|option| !option.is_empty());
    Typing {
        layouts: layouts.zip(variants).map(both).collect(),
        model,
        options: options.map(str::to_owned).collect(),
        ..Typing::default()
    }
}

/// Repeats in a second. 0 stands for never.
fn rate(between: u32) -> i32 {
    let rate = 1000_u32.checked_div(between);
    rate.map_or(0, |rate| rate.max(1) as i32)
}

impl State {
    pub fn device_comes(&mut self, device: &Device) {
        self.devices.known.push(device.clone());
        set_up(device.clone(), &self.devices.mouse, &self.devices.pad);
        if let Some(keyboard) = self.seat.get_keyboard() {
            device.clone().led_update(keyboard.led_state().into());
        }
    }

    pub fn device_leaves(&mut self, device: &Device) {
        self.devices.known.retain(|known| known != device);
    }

    /// The lights for Caps Lock and Num Lock.
    pub fn show_locks(&mut self, lights: LedState) {
        for device in &mut self.devices.known {
            device.led_update(lights.into());
        }
        self.tell_keyboard();
    }

    pub fn keyboard(&mut self) -> Keyboard {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return Keyboard::default();
        };
        let held = keyboard.modifier_state();
        let layout = keyboard.with_xkb_state(self, |state| {
            let keys = state.xkb().lock().unwrap_or_else(PoisonError::into_inner);
            keys.layout_name(keys.active_layout()).to_owned()
        });
        Keyboard {
            layout,
            caps: held.caps_lock,
            num: held.num_lock,
        }
    }

    pub fn use_pointing(&mut self, change: impl FnOnce(&mut Devices)) {
        change(&mut self.devices);
        let Devices {
            known, mouse, pad, ..
        } = &self.devices;
        for device in known {
            set_up(device.clone(), mouse, pad);
        }
    }

    /// Asks the system for its keyboard, which can take a moment.
    pub fn find_typing(&mut self) {
        // Whoever starts this program may have chosen one for it.
        if std::env::var_os("XKB_DEFAULT_LAYOUT").is_some() {
            return;
        }
        let (said, hears) = channel::channel();
        let added = self.handle.insert_source(hears, |event, _, state| {
            if let channel::Event::Msg(system) = event {
                state.devices.system = system;
                state.use_keymap();
            }
        });
        if let Err(error) = added {
            return eprintln!("The keyboard of the system is not known: {error}");
        }
        thread::spawn(move || match of_system() {
            Ok(system) => drop(said.send(system)),
            Err(error) => eprintln!("The keyboard of the system is not known: {error}"),
        });
    }

    pub fn use_typing(&mut self, typing: Typing) {
        if let Some(keyboard) = self.seat.get_keyboard() {
            let (delay, between) = typing.repeat.unwrap_or_default();
            keyboard.change_repeat_info(rate(between), delay.min(10_000) as i32);
        }
        let read = |all: &[String], back| {
            let known = all.iter().filter_map(|text| read_switch(text));
            known.map(|switch| (switch, back)).collect::<Vec<_>>()
        };
        self.devices.switches = [read(&typing.next, false), read(&typing.back, true)].concat();
        self.devices.typing = typing;
        self.use_keymap();
    }

    fn use_keymap(&mut self) {
        let keymap = Keymap::new(&self.devices.typing, &self.devices.system);
        // A new keymap goes back to the first layout, so only when it is one.
        if self.devices.keymap.as_ref() == Some(&keymap) {
            return;
        }
        if let Some(keyboard) = self.seat.get_keyboard() {
            match keyboard.set_xkb_config(self, keymap.config()) {
                Ok(()) => {
                    self.devices.keymap = Some(keymap);
                    self.tell_keyboard();
                }
                Err(error) => {
                    eprintln!("This keyboard does not work, so the last one stays: {error}")
                }
            }
        }
    }
}

/// Gives a mouse or a touchpad everything that it can do of what was chosen.
fn set_up(mut device: Device, mouse: &Pointing, pad: &Pad) {
    if !device.has_capability(DeviceCapability::Pointer) {
        return;
    }
    let is_pad = device.config_tap_finger_count() > 0;
    let common = if is_pad { &pad.pointing } else { mouse };
    let profile = match common.even {
        Some(true) => Some(AccelProfile::Flat),
        Some(false) => Some(AccelProfile::Adaptive),
        None => device.config_accel_default_profile(),
    };
    let mut results: Vec<DeviceConfigResult> = vec![
        device.config_accel_set_speed(common.speed.clamp(-1.0, 1.0)),
        device.config_left_handed_set(common.left_handed),
        device.config_scroll_set_natural_scroll_enabled(common.natural),
        device.config_middle_emulation_set_enabled(common.middle),
    ];
    results.extend(profile.map(|profile| device.config_accel_set_profile(profile)));
    if is_pad {
        let on = match pad.on {
            PadOn::Always => SendEventsMode::ENABLED,
            PadOn::WithoutMouse => SendEventsMode::DISABLED_ON_EXTERNAL_MOUSE,
            PadOn::Never => SendEventsMode::DISABLED,
        };
        let scroll = match pad.scroll {
            Scroll::TwoFingers => ScrollMethod::TwoFinger,
            Scroll::Edge => ScrollMethod::Edge,
            Scroll::Off => ScrollMethod::NoScroll,
        };
        let click = match pad.click {
            Some(PadClick::Corner) => Some(ClickMethod::ButtonAreas),
            Some(PadClick::TwoFingers) => Some(ClickMethod::Clickfinger),
            None => device.config_click_default_method(),
        };
        results.extend([
            device.config_send_events_set_mode(on),
            device.config_tap_set_enabled(pad.tap),
            device.config_tap_set_drag_enabled(pad.drag),
            device.config_dwt_set_enabled(pad.rest),
            device.config_scroll_set_method(scroll),
        ]);
        results.extend(click.map(|click| device.config_click_set_method(click)));
    }
    // A mouse without a wheel cannot turn it around. That is not a mistake.
    let wrong = |result: &DeviceConfigResult| matches!(result, Err(DeviceConfigError::Invalid));
    if results.iter().any(wrong) {
        eprintln!("{} did not take every setting", device.name());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typing(layouts: &[&str], options: &[&str]) -> Typing {
        let owned = |all: &[&str]| all.iter().map(|&one| one.to_owned()).collect();
        Typing {
            layouts: owned(layouts),
            options: owned(options),
            ..Typing::default()
        }
    }

    #[test]
    fn the_person_goes_before_the_system() {
        let system = from_system("se,us", "nodeadkeys", "pc105".into(), "ctrl:nocaps,");
        assert_eq!(system.layouts, ["se+nodeadkeys", "us"]);
        let keymap = Keymap::new(&Typing::default(), &system);
        assert_eq!(
            (keymap.layouts.as_str(), keymap.variants.as_str()),
            ("se,us", "nodeadkeys,")
        );
        assert_eq!(
            (keymap.model.as_str(), keymap.options.as_str()),
            ("pc105", "ctrl:nocaps")
        );
        let own = typing(&["de", "us+intl", "fr", "no", "dk"], &["compose:ralt"]);
        let keymap = Keymap::new(&own, &system);
        assert_eq!(keymap.layouts, "de,us,fr,no");
        assert_eq!(keymap.variants, ",intl,,");
        assert_eq!(keymap.options, "compose:ralt");
        assert_eq!(keymap.model, "pc105");
        // Nobody knows anything.
        assert_eq!(from_system("", "", String::new(), ""), Typing::default());
    }

    #[test]
    fn a_held_key_repeats_as_often_as_asked() {
        assert_eq!([rate(30), rate(0), rate(5000), rate(1)], [33, 0, 1, 1000]);
    }

    #[test]
    fn a_shortcut_needs_every_key() {
        let held = ModifiersState {
            logo: true,
            ..ModifiersState::default()
        };
        let devices = Devices {
            switches: vec![(read_switch("<Super>space").unwrap(), false)],
            ..Devices::default()
        };
        assert_eq!(devices.switches(0x20, &held), Some(false));
        assert_eq!(devices.switches(0x20, &ModifiersState::default()), None);
        let more = ModifiersState {
            shift: true,
            ..held
        };
        assert_eq!(devices.switches(0x20, &more), None);
    }

    #[test]
    fn shortcuts_are_read_as_the_settings_write_them() {
        assert_eq!(
            read_switch("<Shift><Super>space"),
            Some((0x20, [true, false, false, true]))
        );
        assert_eq!(
            read_switch("<Primary><Alt>k"),
            Some((0x6b, [false, true, true, false]))
        );
        assert_eq!(read_switch("XF86Keyboard"), Some((0x1008_ffb3, [false; 4])));
        for wrong in ["", "<Super>", "<Hyper>a", "nokey"] {
            assert_eq!(read_switch(wrong), None, "{wrong}");
        }
    }
}
