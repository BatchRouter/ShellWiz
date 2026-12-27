//! `wlr-gamma-control-unstable-v1`: tools for night light and calibration that
//! people know from other desktops. While one holds a display, it wins.

use std::{fs::File, os::fd::OwnedFd, os::unix::fs::FileExt};

use smithay::{
    output::Output,
    reexports::{
        wayland_protocols_wlr::gamma_control::v1::server::{
            zwlr_gamma_control_manager_v1::{
                self as manager, ZwlrGammaControlManagerV1 as Manager,
            },
            zwlr_gamma_control_v1::{self as control, ZwlrGammaControlV1 as Control},
        },
        wayland_server::{
            Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
            backend::ClientId, protocol::wl_output::WlOutput,
        },
    },
};

use crate::{monitors::Target, night::Table, state::State, tint::Gamma};

pub fn offer(display: &DisplayHandle) {
    display.create_global::<State, Manager, ()>(1, ());
}

/// Reads red, green and blue, each with `size` steps. A pipe cannot be read
/// this way, so nobody can make us wait.
fn read(file: OwnedFd, size: usize) -> Option<Table> {
    let mut bytes = vec![0; size * 6];
    File::from(file).read_exact_at(&mut bytes, 0).ok()?;
    let mut values = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_ne_bytes(*pair));
    Some(std::array::from_fn(|_| {
        values.by_ref().take(size).collect()
    }))
}

impl State {
    fn gamma_of(&mut self, output: &Output) -> Option<&mut Gamma> {
        let mut monitors = self.monitors.iter_mut();
        match &mut monitors.find(|monitor| monitor.output == *output)?.target {
            Target::Hardware(surface) => surface.gamma.as_mut(),
            Target::Window(_) => None,
        }
    }

    fn held_by(&mut self, control: &Control) -> Option<&mut Gamma> {
        self.monitors.iter_mut().find_map(|monitor| {
            let Target::Hardware(surface) = &mut monitor.target else {
                return None;
            };
            let gamma = surface.gamma.as_mut()?;
            (gamma.ramp.holder() == Some(control)).then_some(gamma)
        })
    }
}

impl GlobalDispatch<Manager, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        manager: New<Manager>,
        _: &(),
        init: &mut DataInit<'_, Self>,
    ) {
        init.init(manager, ());
    }
}

impl Dispatch<Manager, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        _: &Manager,
        request: manager::Request,
        _: &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let manager::Request::GetGammaControl { id, output } = request {
            let control = init.init(id, ());
            state.give(control, &output);
        }
    }
}

impl State {
    fn give(&mut self, control: Control, output: &WlOutput) {
        let gamma = Output::from_resource(output).and_then(|output| self.gamma_of(&output));
        let size = gamma.and_then(|gamma| {
            let taken = gamma.ramp.take(control.clone());
            taken.then(|| gamma.ramp.size() as u32)
        });
        match size {
            Some(size) => control.gamma_size(size),
            None => control.failed(),
        }
    }
}

impl Dispatch<Control, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        control: &Control,
        request: control::Request,
        _: &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        let control::Request::SetGamma { fd } = request else {
            return;
        };
        let kelvin = state.tint.kelvin();
        // The display may be gone, and then nothing happens.
        let Some(gamma) = state.held_by(control) else {
            return;
        };
        match read(fd, gamma.ramp.size()) {
            Some(table) => {
                gamma.ramp.set(control, table);
                gamma.apply(kelvin);
            }
            None => control.post_error(control::Error::InvalidGamma, "The table is too short."),
        }
    }

    fn destroyed(state: &mut Self, _: ClientId, control: &Control, _: &()) {
        let kelvin = state.tint.kelvin();
        if let Some(gamma) = state.held_by(control) {
            gamma.ramp.release(control);
            gamma.apply(kelvin);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_table_is_read_in_three_parts_and_a_short_one_refused() {
        let folder = std::env::temp_dir();
        let path = folder.join(format!("wiz-gamma-{}", std::process::id()));
        let values: Vec<u8> = (1..=6_u16).flat_map(u16::to_ne_bytes).collect();
        File::create(&path).unwrap().write_all(&values).unwrap();
        let open = || OwnedFd::from(File::open(&path).unwrap());
        assert_eq!(read(open(), 2), Some([vec![1, 2], vec![3, 4], vec![5, 6]]));
        assert_eq!(read(open(), 3), None);
        std::fs::remove_file(path).unwrap();
    }
}
