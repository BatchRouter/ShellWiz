//! These switches cannot be asked on this system yet, so there are no tiles.
use super::{Kind, Read, State};
use std::collections::HashMap;

pub fn read() -> HashMap<Kind, Read> {
    let night = crate::night_light::view();
    let night = night.map(|view| Read::switch(Kind::NightLight, view.night.on));
    night
        .map(|read| (Kind::NightLight, read))
        .into_iter()
        .collect()
}

pub fn set(kind: Kind, next: State) -> Result<(), String> {
    let view = crate::night_light::view().filter(|_| kind == Kind::NightLight);
    let Some(view) = view else {
        return Err("This system does not offer that switch here.".into());
    };
    let mut night = view.night;
    (night.on, night.skip_until) = (next.on, 0);
    crate::night_light::set(night);
    Ok(())
}
