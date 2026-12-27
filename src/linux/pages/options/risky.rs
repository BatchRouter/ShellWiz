//! The choices that can leave someone unable to point or click, so they come
//! back unless they are kept.
use super::tables::{MOUSE, TOUCHPAD};
use crate::{
    control,
    pages::keep::{self, Undo},
};

/// Whether going from `old` to `new` has to be confirmed.
fn risky(schema: &str, key: &str, old: &str, new: &str) -> bool {
    match (schema, key) {
        (TOUCHPAD, "send-events") => old != new && new == "disabled",
        (MOUSE, "left-handed") => old != new,
        _ => false,
    }
}

/// Makes a change, and asks about it afterwards when it is a risky one.
pub fn change(
    schema: &str,
    key: &str,
    make: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let watched = matches!(
        (schema, key),
        (TOUCHPAD, "send-events") | (MOUSE, "left-handed")
    );
    let old = watched.then(|| control::get(schema, key).ok()).flatten();
    make()?;
    if let Some(old) = old
        && let Ok(new) = control::get(schema, key)
        && risky(schema, key, &old, &new)
    {
        let (schema, key) = (schema.to_owned(), key.to_owned());
        keep::start(Undo::new(
            if key == "left-handed" {
                "main button"
            } else {
                "touchpad"
            },
            "The old mouse or touchpad setting could not be put back.",
            move || control::set(&schema, &key, &old),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_losing_the_touchpad_or_swapping_the_buttons_asks() {
        assert!(risky(TOUCHPAD, "send-events", "enabled", "disabled"));
        assert!(!risky(TOUCHPAD, "send-events", "disabled", "enabled"));
        assert!(!risky(TOUCHPAD, "send-events", "disabled", "disabled"));
        assert!(risky(MOUSE, "left-handed", "false", "true"));
        assert!(risky(MOUSE, "left-handed", "true", "false"));
        assert!(!risky(MOUSE, "natural-scroll", "false", "true"));
        assert!(!risky(TOUCHPAD, "speed", "0", "1"));
    }
}
