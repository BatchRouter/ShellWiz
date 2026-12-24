//! Display modes through RandR.
//! A kept mode lasts until the user signs out; the desktop owns the saved layout.
use std::cell::RefCell;

use x11rb::connection::Connection as _;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as _};
use x11rb::rust_connection::RustConnection;

#[cfg(test)]
use super::Resolution;
use super::{Mode, Resolution as Size};

/// Room for the active outputs of one computer, so a mode stays `Copy`.
const CRTCS: usize = 16;

/// The mode and where every display sits with it, kept to restore it exactly.
#[derive(Clone, Copy, Debug)]
pub(super) struct NativeMode {
    state: ModeState,
    id: randr::Mode,
    /// Unused places have CRTC 0, which no display has.
    layout: [Placement; CRTCS],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Placement {
    crtc: randr::Crtc,
    x: i16,
    y: i16,
    width: u16,
    height: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub device: String,
    output: randr::Output,
    /// The monitor's identity, so a swapped cable is noticed.
    edid: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Screen {
    pub device: String,
    pub primary: bool,
    name: String,
    target: Target,
    /// False when one signal drives several outputs.
    single: bool,
    crtc: randr::Crtc,
    position: (i16, i16),
    active: ModeState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ModeState {
    pub mode: Mode,
    rotation: u16,
}

impl ModeState {
    pub fn with_mode(self, mode: Mode) -> Self {
        Self { mode, ..self }
    }
}

impl Screen {
    pub fn target(&self) -> Option<Target> {
        self.single.then(|| self.target.clone())
    }

    pub fn active(&self) -> ModeState {
        self.active
    }

    pub fn label(&self) -> String {
        let mut label = self.device.clone();
        if self.primary {
            label.push_str(" · Primary");
        }
        if !self.name.is_empty() {
            label.push_str(" · ");
            label.push_str(&self.name);
        }
        label
    }

    pub fn same_outputs(&self, other: &Self) -> bool {
        self.device == other.device && self.primary == other.primary && self.target == other.target
    }
}

fn text(error: impl std::fmt::Display) -> String {
    format!("X11: {error}")
}

struct Server {
    connection: RustConnection,
    root: u32,
    screen: usize,
    edid: u32,
}

impl Server {
    fn connect() -> Result<Self, String> {
        if crate::control::wayland() {
            return Err("Changing display modes is not available on Wayland yet.".into());
        }
        let (connection, screen) = x11rb::connect(None).map_err(text)?;
        let root = connection.setup().roots[screen].root;
        // Version 1.3 introduced the cached resource list and the primary output.
        connection
            .randr_query_version(1, 3)
            .map_err(text)?
            .reply()
            .map_err(|_| "This display server cannot change display modes.")?;
        let edid = connection
            .intern_atom(false, b"EDID")
            .map_err(text)?
            .reply()
            .map_err(text)?
            .atom;
        Ok(Self {
            connection,
            root,
            screen,
            edid,
        })
    }
}

/// One connection per thread: the page and the preview each have their own.
fn with_server<T>(work: impl FnOnce(&Server) -> Result<T, String>) -> Result<T, String> {
    thread_local! {
        static SERVER: RefCell<Option<Server>> = const { RefCell::new(None) };
    }
    SERVER.with_borrow_mut(|server| {
        if server.is_none() {
            *server = Some(Server::connect()?);
        }
        work(server.as_ref().expect("connected above"))
    })
}

/// What RandR currently reports.
struct Layout {
    resources: randr::GetScreenResourcesCurrentReply,
    outputs: Vec<(randr::Output, randr::GetOutputInfoReply)>,
    crtcs: Vec<(randr::Crtc, randr::GetCrtcInfoReply)>,
    primary: randr::Output,
}

impl Layout {
    fn read(server: &Server) -> Result<Self, String> {
        let connection = &server.connection;
        let resources = connection
            .randr_get_screen_resources_current(server.root)
            .map_err(text)?
            .reply()
            .map_err(text)?;
        let stamp = resources.config_timestamp;
        let mut outputs = Vec::new();
        for &output in &resources.outputs {
            let info = connection
                .randr_get_output_info(output, stamp)
                .map_err(text)?
                .reply()
                .map_err(text)?;
            outputs.push((output, info));
        }
        let mut crtcs = Vec::new();
        for &crtc in &resources.crtcs {
            let info = connection
                .randr_get_crtc_info(crtc, stamp)
                .map_err(text)?
                .reply()
                .map_err(text)?;
            if info.mode != 0 {
                crtcs.push((crtc, info));
            }
        }
        let primary = connection
            .randr_get_output_primary(server.root)
            .map_err(text)?
            .reply()
            .map_err(text)?
            .output;
        Ok(Self {
            resources,
            outputs,
            crtcs,
            primary,
        })
    }

    fn output(&self, output: randr::Output) -> Option<&randr::GetOutputInfoReply> {
        self.outputs
            .iter()
            .find(|(id, _)| *id == output)
            .map(|(_, info)| info)
    }

    fn crtc(&self, crtc: randr::Crtc) -> Option<&randr::GetCrtcInfoReply> {
        self.crtcs
            .iter()
            .find(|(id, _)| *id == crtc)
            .map(|(_, info)| info)
    }

    fn mode(&self, id: randr::Mode) -> Option<&randr::ModeInfo> {
        self.resources.modes.iter().find(|mode| mode.id == id)
    }

    fn placements(&self) -> Vec<Placement> {
        self.crtcs
            .iter()
            .map(|(crtc, info)| Placement {
                crtc: *crtc,
                x: info.x,
                y: info.y,
                width: info.width,
                height: info.height,
            })
            .collect()
    }
}

/// Refresh rate in whole hertz.
fn hz(mode: &randr::ModeInfo) -> u32 {
    let mut lines = f64::from(mode.vtotal);
    if mode.mode_flags.contains(randr::ModeFlag::DOUBLE_SCAN) {
        lines *= 2.0;
    }
    if mode.mode_flags.contains(randr::ModeFlag::INTERLACE) {
        lines /= 2.0;
    }
    let total = f64::from(mode.htotal) * lines;
    if total == 0.0 {
        return 0;
    }
    (f64::from(mode.dot_clock) / total).round() as u32
}

fn sideways(rotation: u16) -> bool {
    rotation & u16::from(randr::Rotation::ROTATE90 | randr::Rotation::ROTATE270) != 0
}

/// The mode as it appears on the desktop, which a quarter turn swaps.
fn state_of(mode: &randr::ModeInfo, rotation: u16) -> ModeState {
    let (mut width, mut height) = (u32::from(mode.width), u32::from(mode.height));
    if sideways(rotation) {
        std::mem::swap(&mut width, &mut height);
    }
    ModeState {
        mode: Mode {
            resolution: Size { width, height },
            hz: hz(mode),
        },
        rotation,
    }
}

/// The monitor name from its EDID, or an empty string.
fn monitor_name(edid: &[u8]) -> String {
    // Four 18-byte descriptors follow the 54-byte base block.
    let Some(descriptors) = edid.get(54..126) else {
        return String::new();
    };
    let text = |tag: u8| {
        descriptors
            .as_chunks::<18>()
            .0
            .iter()
            .find(|block| block[..3] == [0, 0, 0] && block[3] == tag)
            .map(|block| {
                block[5..]
                    .iter()
                    .take_while(|&&byte| byte != b'\n' && byte != 0)
                    .filter(|byte| byte.is_ascii_graphic() || **byte == b' ')
                    .map(|&byte| char::from(byte))
                    .collect::<String>()
                    .trim()
                    .to_owned()
            })
    };
    text(0xFC).unwrap_or_default()
}

fn friendly_name(device: &str, edid: &[u8]) -> String {
    let built_in = ["eDP", "LVDS", "DSI"]
        .iter()
        .any(|prefix| device.starts_with(prefix));
    if built_in {
        "Built-in display".into()
    } else {
        monitor_name(edid)
    }
}

fn edid(server: &Server, output: randr::Output) -> Vec<u8> {
    server
        .connection
        .randr_get_output_property(output, server.edid, AtomEnum::ANY, 0, 64, false, false)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.data)
        .unwrap_or_default()
}

pub(super) fn snapshot() -> Result<Vec<Screen>, String> {
    with_server(|server| {
        let layout = Layout::read(server)?;
        let mut screens = Vec::new();
        for (crtc, info) in &layout.crtcs {
            let Some(&output) = info.outputs.first() else {
                continue;
            };
            let (Some(details), Some(mode)) = (layout.output(output), layout.mode(info.mode))
            else {
                continue;
            };
            let device = String::from_utf8_lossy(&details.name).into_owned();
            let edid = edid(server, output);
            screens.push(Screen {
                primary: info.outputs.contains(&layout.primary),
                name: friendly_name(&device, &edid),
                target: Target {
                    device: device.clone(),
                    output,
                    edid,
                },
                device,
                single: info.outputs.len() == 1,
                crtc: *crtc,
                position: (info.x, info.y),
                active: state_of(mode, info.rotation.into()),
            });
        }
        screens.sort_by(|a, b| a.device.cmp(&b.device));
        if !screens.iter().any(|screen| screen.primary)
            && let Some(first) = screens.first_mut()
        {
            first.primary = true;
        }
        Ok(screens)
    })
}

/// A scaled or panned output needs more than a mode change, so it is left alone.
fn plain(server: &Server, crtc: randr::Crtc) -> bool {
    let transform = server
        .connection
        .randr_get_crtc_transform(crtc)
        .ok()
        .and_then(|cookie| cookie.reply().ok());
    // Servers without transforms report an error, which is as plain as it gets.
    transform.is_none_or(|reply| {
        let matrix = reply.current_transform;
        const ONE: i32 = 1 << 16;
        [matrix.matrix11, matrix.matrix22, matrix.matrix33] == [ONE; 3]
            && [
                matrix.matrix12,
                matrix.matrix13,
                matrix.matrix21,
                matrix.matrix23,
                matrix.matrix31,
                matrix.matrix32,
            ] == [0; 6]
    })
}

/// The progressive modes of one output, in the server's order of preference.
fn modes<'a>(
    layout: &'a Layout,
    output: randr::Output,
    rotation: u16,
) -> impl Iterator<Item = (Mode, randr::Mode)> + 'a {
    layout
        .output(output)
        .into_iter()
        .flat_map(|info| &info.modes)
        .filter_map(move |&id| layout.mode(id))
        .filter(|mode| !mode.mode_flags.contains(randr::ModeFlag::INTERLACE))
        .map(move |mode| (state_of(mode, rotation).mode, mode.id))
        .filter(|(mode, _)| mode.hz > 1)
}

pub(super) fn supported_modes(target: &Target, active: ModeState) -> Vec<Mode> {
    with_server(|server| {
        let layout = Layout::read(server)?;
        let crtc = layout.output(target.output).map(|info| info.crtc);
        if !crtc.is_some_and(|crtc| plain(server, crtc)) {
            return Ok(Vec::new());
        }
        let mut result = modes(&layout, target.output, active.rotation)
            .map(|(mode, _)| mode)
            .collect::<Vec<_>>();
        result.sort_unstable();
        result.dedup();
        Ok(result)
    })
    .unwrap_or_default()
}

/// Moves the displays that sat right of or below the resized one, so they
/// neither overlap it nor leave a gap.
fn rearrange(layout: &[Placement], crtc: randr::Crtc, width: u16, height: u16) -> Vec<Placement> {
    let Some(old) = layout.iter().find(|placement| placement.crtc == crtc) else {
        return layout.to_vec();
    };
    let right = i32::from(old.x) + i32::from(old.width);
    let bottom = i32::from(old.y) + i32::from(old.height);
    let moved = |at: i16, edge: i32, change: i32| {
        if i32::from(at) >= edge {
            (i32::from(at) + change).clamp(0, i32::from(i16::MAX)) as i16
        } else {
            at
        }
    };
    layout
        .iter()
        .map(|placement| {
            if placement.crtc == crtc {
                Placement {
                    width,
                    height,
                    ..*placement
                }
            } else {
                Placement {
                    x: moved(placement.x, right, i32::from(width) - i32::from(old.width)),
                    y: moved(
                        placement.y,
                        bottom,
                        i32::from(height) - i32::from(old.height),
                    ),
                    ..*placement
                }
            }
        })
        .collect()
}

/// The smallest screen that holds every display.
fn extent(layout: &[Placement]) -> (u16, u16) {
    let edge = |at: i16, length: u16| (i32::from(at) + i32::from(length)).clamp(0, 0xFFFF) as u16;
    layout.iter().fold((0, 0), |(width, height), placement| {
        (
            width.max(edge(placement.x, placement.width)),
            height.max(edge(placement.y, placement.height)),
        )
    })
}

fn fixed(layout: &[Placement]) -> Result<[Placement; CRTCS], String> {
    let mut all = [Placement::default(); CRTCS];
    all.get_mut(..layout.len())
        .ok_or("Too many displays are active to change modes.")?
        .copy_from_slice(layout);
    Ok(all)
}

fn gone() -> String {
    "The selected display’s connection changed.".into()
}

/// The target's CRTC, after checking the same monitor is still on it.
fn find<'a>(
    server: &Server,
    layout: &'a Layout,
    target: &Target,
) -> Result<(randr::Crtc, &'a randr::GetCrtcInfoReply), String> {
    let output = layout.output(target.output).ok_or_else(gone)?;
    if output.name != target.device.as_bytes() || edid(server, target.output) != target.edid {
        return Err(gone());
    }
    layout
        .crtc(output.crtc)
        .map(|crtc| (output.crtc, crtc))
        .ok_or_else(gone)
}

pub(super) fn supported_mode(
    target: &Target,
    active: ModeState,
    requested: Mode,
) -> Result<NativeMode, String> {
    with_server(|server| {
        let layout = Layout::read(server)?;
        let (crtc, _) = find(server, &layout, target)?;
        let id = modes(&layout, target.output, active.rotation)
            .find_map(|(mode, id)| (mode == requested).then_some(id))
            .ok_or("The display no longer lists this resolution and refresh rate.")?;
        Ok(NativeMode {
            state: active.with_mode(requested),
            id,
            layout: fixed(&rearrange(
                &layout.placements(),
                crtc,
                u16::try_from(requested.resolution.width).map_err(text)?,
                u16::try_from(requested.resolution.height).map_err(text)?,
            ))?,
        })
    })
}

pub(super) fn current_mode(target: &Target) -> Result<NativeMode, String> {
    with_server(|server| {
        let layout = Layout::read(server)?;
        let (_, info) = find(server, &layout, target)?;
        let mode = layout.mode(info.mode).ok_or_else(gone)?;
        Ok(NativeMode {
            state: state_of(mode, info.rotation.into()),
            id: info.mode,
            layout: fixed(&layout.placements())?,
        })
    })
}

/// X11 keeps no saved mode of its own.
pub(super) fn saved_mode(target: &Target) -> Result<ModeState, String> {
    with_server(|server| {
        let layout = Layout::read(server)?;
        let (_, info) = find(server, &layout, target)?;
        // The monitor's preferred mode stands in: it changes only with the monitor.
        let preferred = layout
            .output(target.output)
            .and_then(|output| output.modes.first())
            .and_then(|&id| layout.mode(id))
            .ok_or_else(gone)?;
        Ok(state_of(preferred, info.rotation.into()))
    })
}

pub(super) fn state(mode: &NativeMode) -> ModeState {
    mode.state
}

#[cfg(test)]
pub(super) fn fixture(width: u32) -> NativeMode {
    NativeMode {
        state: ModeState {
            mode: Mode {
                resolution: Resolution {
                    width,
                    height: 1080,
                },
                hz: 60,
            },
            rotation: 1,
        },
        id: 0,
        layout: [Placement::default(); CRTCS],
    }
}

pub(super) enum Change {
    Test,
    Preview,
    Keep,
    Restore,
}

pub(super) fn set_mode(target: &Target, mode: NativeMode, change: Change) -> Result<(), String> {
    with_server(|server| {
        let connection = &server.connection;
        let (width, height) = extent(&mode.layout);
        let range = connection
            .randr_get_screen_size_range(server.root)
            .map_err(text)?
            .reply()
            .map_err(text)?;
        if width > range.max_width || height > range.max_height {
            return Err("The displays do not fit on the desktop with this mode.".into());
        }
        // RandR has no dry run; the checks above are the test.
        if matches!(change, Change::Test) {
            return find(server, &Layout::read(server)?, target).map(drop);
        }
        // Hold the server so no one sees a half-changed layout.
        connection.grab_server().map_err(text)?;
        let result = apply(
            server,
            target,
            &mode,
            width.max(range.min_width),
            height.max(range.min_height),
        );
        connection.ungrab_server().map_err(text)?;
        connection.flush().map_err(text)?;
        result
    })
}

fn apply(
    server: &Server,
    target: &Target,
    mode: &NativeMode,
    width: u16,
    height: u16,
) -> Result<(), String> {
    let connection = &server.connection;
    let layout = Layout::read(server)?;
    let (target_crtc, _) = find(server, &layout, target)?;
    let stamp = layout.resources.config_timestamp;
    let size = connection
        .get_geometry(server.root)
        .map_err(text)?
        .reply()
        .map_err(text)?;
    let screen = &connection.setup().roots[server.screen];
    // Keep the dots per inch the desktop started with.
    let millimeters = |pixels: u16, mm: u16, all: u16| {
        (u32::from(pixels) * u32::from(mm) / u32::from(all.max(1))).max(1)
    };
    let wanted = |crtc| mode.layout.iter().find(|placement| placement.crtc == crtc);
    let changed = |(crtc, info): &&(randr::Crtc, randr::GetCrtcInfoReply)| {
        wanted(*crtc).is_some_and(|place| {
            (place.x, place.y) != (info.x, info.y) || (*crtc == target_crtc && info.mode != mode.id)
        })
    };
    let moving = layout.crtcs.iter().filter(changed).collect::<Vec<_>>();
    let resize = (width, height) != (size.width, size.height);
    let set = |crtc, x, y, id, rotation, outputs: &[randr::Output]| {
        connection
            .randr_set_crtc_config(
                crtc,
                x11rb::CURRENT_TIME,
                stamp,
                x,
                y,
                id,
                rotation,
                outputs,
            )
            .map_err(text)?
            .reply()
            .map_err(text)
            .and_then(|reply| {
                if reply.status == randr::SetConfig::SUCCESS {
                    Ok(())
                } else {
                    Err("The display server rejected this display mode.".to_owned())
                }
            })
    };
    // The screen cannot shrink around a display, so switch off the ones that move.
    for (crtc, info) in &moving {
        set(*crtc, 0, 0, 0, info.rotation, &[])?;
    }
    let turn_on = |to_wanted: bool| -> Result<(), String> {
        for (crtc, info) in &moving {
            let (x, y, id) = match wanted(*crtc) {
                Some(place) if to_wanted => {
                    let id = if *crtc == target_crtc {
                        mode.id
                    } else {
                        info.mode
                    };
                    (place.x, place.y, id)
                }
                _ => (info.x, info.y, info.mode),
            };
            set(*crtc, x, y, id, info.rotation, &info.outputs)?;
        }
        Ok(())
    };
    let resize_screen = |width: u16, height: u16| -> Result<(), String> {
        connection
            .randr_set_screen_size(
                server.root,
                width,
                height,
                millimeters(width, screen.width_in_millimeters, screen.width_in_pixels),
                millimeters(
                    height,
                    screen.height_in_millimeters,
                    screen.height_in_pixels,
                ),
            )
            .map_err(text)?
            .check()
            .map_err(|_| "The display server rejected the new desktop size.".to_owned())
    };
    let result = if resize {
        resize_screen(width, height).and_then(|()| turn_on(true))
    } else {
        turn_on(true)
    };
    if result.is_err() {
        // Put back what was on before reporting the failure.
        if resize {
            let _ = resize_screen(size.width, size.height);
        }
        let _ = turn_on(false);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(crtc: u32, x: i16, y: i16, width: u16, height: u16) -> Placement {
        Placement {
            crtc,
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn neighbors_stay_adjacent_and_others_stay_put() {
        let layout = [
            placement(1, 0, 0, 1920, 1080),
            placement(2, 1920, 0, 1280, 1024),
            placement(3, 0, 1080, 1920, 1080),
        ];
        let smaller = rearrange(&layout, 1, 1280, 720);
        assert_eq!(smaller[0], placement(1, 0, 0, 1280, 720));
        assert_eq!(smaller[1], placement(2, 1280, 0, 1280, 1024));
        assert_eq!(smaller[2], placement(3, 0, 720, 1920, 1080));
        assert_eq!(extent(&smaller), (2560, 1800));
        assert_eq!(rearrange(&layout, 9, 800, 600), layout);
    }

    #[test]
    fn refresh_rate_follows_the_timing() {
        let mode = randr::ModeInfo {
            id: 1,
            width: 1920,
            height: 1080,
            dot_clock: 148_500_000,
            hsync_start: 0,
            hsync_end: 0,
            htotal: 2200,
            hskew: 0,
            vsync_start: 0,
            vsync_end: 0,
            vtotal: 1125,
            name_len: 0,
            mode_flags: randr::ModeFlag::default(),
        };
        assert_eq!(hz(&mode), 60);
        let turned = state_of(&mode, randr::Rotation::ROTATE90.into());
        assert_eq!(turned.mode.resolution.width, 1080);
    }

    #[test]
    fn external_monitors_are_named_from_their_edid() {
        let mut edid = vec![0_u8; 128];
        edid[72..90].copy_from_slice(b"\0\0\0\xfc\0Test Panel\n  ");
        assert_eq!(friendly_name("HDMI-1", &edid), "Test Panel");
        assert_eq!(friendly_name("eDP-1", &edid), "Built-in display");
        assert_eq!(friendly_name("DP-2", &[]), "");
    }
}
