//! The system's size for the text of all apps. On X11 it is already part of
//! the scale of the screen that our windows get.
use super::super::control;
use std::sync::{
    Once,
    atomic::{AtomicU32, Ordering},
};

/// The number's bits. Zero is not yet read.
static SYSTEM: AtomicU32 = AtomicU32::new(0);
const KEY: &str = "text-scaling-factor";

pub fn system() -> f32 {
    // Our own window manager does not put it into the scale.
    if crate::session::own() {
        return 1.;
    }
    static WATCH: Once = Once::new();
    WATCH.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("text size".into())
            .spawn(watch);
    });
    match SYSTEM.load(Ordering::Relaxed) {
        0 => 1.,
        bits => f32::from_bits(bits),
    }
}

fn watch() {
    let cinnamon = control::desktop() == control::Desktop::Cinnamon;
    let schema = if cinnamon {
        "org.cinnamon.desktop.interface"
    } else {
        "org.gnome.desktop.interface"
    };
    if !control::has_key(schema, KEY) {
        return;
    }
    control::watch(schema, Some(KEY), |line| {
        let value = if line.is_empty() {
            control::get(schema, KEY)
                .ok()
                .and_then(|value| read(&value))
        } else {
            read(line)
        };
        if let Some(value) = value {
            SYSTEM.store(value.to_bits(), Ordering::Relaxed);
            crate::native::wake();
        }
    });
}

/// Takes `1.25`, or `text-scaling-factor: 1.25` from the monitor.
fn read(line: &str) -> Option<f32> {
    let value: f32 = line.rsplit(' ').next()?.parse().ok()?;
    (0.5..=3.).contains(&value).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_value_is_read_from_both_tools() {
        assert_eq!(read("1.25"), Some(1.25));
        assert_eq!(read("text-scaling-factor: 1.5"), Some(1.5));
        assert_eq!(read("text-scaling-factor: nan"), None);
        assert_eq!(read(""), None);
    }
}
