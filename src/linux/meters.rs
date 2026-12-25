//! The numbers of the meters on the taskbar, from the kernel.
use super::{Meter, Reading};
use crate::widgets;
use std::{fs, path::PathBuf, sync::OnceLock};

/// The file that says how busy the graphics are, where there is one.
pub(super) fn graphics() -> Option<&'static PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            fs::read_dir("/sys/class/drm")
                .ok()?
                .filter_map(|card| Some(card.ok()?.path().join("device/gpu_busy_percent")))
                .filter(|file| file.is_file())
                .min()
        })
        .as_ref()
}

/// Reads only what is asked for.
pub(super) fn read(wanted: u8) -> Reading {
    let on = |meter: Meter| wanted & meter.bit() != 0;
    let counts = (on(Meter::Processor) || on(Meter::Network)).then(widgets::counters);
    Reading {
        processor: counts
            .as_ref()
            .filter(|now| on(Meter::Processor) && now.total > 0)
            .map(|now| (now.busy, now.total)),
        memory: on(Meter::Memory).then(widgets::memory),
        graphics: on(Meter::Graphics)
            .then(|| fs::read_to_string(graphics()?).ok()?.trim().parse().ok())
            .flatten(),
        network: counts
            .filter(|_| on(Meter::Network))
            .map(|now| (now.received, now.sent)),
    }
}
