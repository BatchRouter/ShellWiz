//! Draws the desktop, either on the real screens or, to test it, into a window
//! of another desktop.

use std::{
    ffi::OsString,
    os::{fd::AsFd, unix::fs::PermissionsExt},
    process::Stdio,
    time::{Duration, Instant},
};

use smithay::{
    backend::{
        renderer::{
            damage::OutputDamageTracker,
            element::{
                AsRenderElements, Kind,
                memory::MemoryRenderBufferRenderElement,
                solid::SolidColorRenderElement,
                surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
                texture::TextureRenderElement,
                utils::RescaleRenderElement,
            },
            gles::{GlesRenderer, GlesTexture},
        },
        winit::{self, WinitEvent, WinitGraphicsBackend},
    },
    desktop::{layer_map_for_output, utils::send_frames_surface_tree},
    input::pointer::{CursorImageStatus, CursorImageSurfaceData},
    reexports::{
        calloop::{
            EventLoop, Interest, LoopHandle, Mode as PollMode, PostAction,
            generic::Generic,
            timer::{TimeoutAction, Timer},
        },
        wayland_server::Display,
        winit::{dpi::LogicalSize, window::Window as HostWindow},
    },
    utils::{IsAlive, Logical, Physical, Point, Scale, Size, Transform},
    wayland::{compositor::with_states, shell::wlr_layer::Layer, socket::ListeningSocketSource},
    xwayland::{X11Wm, XWayland, XWaylandEvent},
};

use crate::{
    arrange::Known,
    hardware::Hardware,
    layout::{self, Area},
    messages::Role,
    monitors::{Monitor, Target},
    motion::Shown,
    state::{State, client_state},
    windows::Managed,
};

smithay::backend::renderer::element::render_elements! {
    pub Part<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Picture=MemoryRenderBufferRenderElement<GlesRenderer>,
    Line=SolidColorRenderElement,
    Last=TextureRenderElement<GlesTexture>,
}

smithay::backend::renderer::element::render_elements! {
    pub Elements<=GlesRenderer>;
    Part=Part,
    Small=RescaleRenderElement<Part>,
}

/// What the pictures are drawn with.
pub enum Screen {
    Window(Box<WinitGraphicsBackend<GlesRenderer>>),
    Hardware(Box<Hardware>),
}

impl Screen {
    /// Nothing while there is no graphics card yet.
    pub fn try_renderer(&mut self) -> Option<&mut GlesRenderer> {
        Some(self.renderer())
    }

    pub fn renderer(&mut self) -> &mut GlesRenderer {
        match self {
            Self::Window(window) => window.renderer(),
            Self::Hardware(hardware) => &mut hardware.renderer,
        }
    }
}

struct Options {
    /// The size of the window to test in. Without it, the real screens are used.
    window: Option<(f64, f64)>,
    scale: Option<f64>,
    /// The shell is started once more with this argument at the very end.
    after: Option<OsString>,
    /// Started as soon as the window manager is ready.
    program: Vec<OsString>,
}

fn options(args: Vec<OsString>) -> Result<Options, String> {
    let mut options = Options {
        window: None,
        scale: None,
        after: None,
        program: Vec::new(),
    };
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            let value = args.next().and_then(|value| value.into_string().ok());
            value.ok_or_else(|| format!("{} needs a value", arg.display()))
        };
        match arg.to_str() {
            Some("--window") => {
                let size = value()?;
                let sides = size
                    .split_once('x')
                    .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                options.window = Some(sides.ok_or("--window needs a value like 1280x720")?);
            }
            Some("--scale") => {
                let scale = value()?
                    .parse()
                    .ok()
                    .filter(|scale| (0.5..=4.0).contains(scale));
                options.scale = Some(scale.ok_or("--scale needs a value from 0.5 to 4")?);
            }
            Some("--after") => options.after = Some(value()?.into()),
            Some("--") => {
                options.program = args.collect();
                break;
            }
            _ => return Err(format!("{} is not known", arg.display())),
        }
    }
    Ok(options)
}

pub fn run(args: Vec<OsString>) -> Result<(), Box<dyn std::error::Error>> {
    let options = options(args)?;
    let mut events: EventLoop<'static, State> = EventLoop::try_new()?;
    let mut display: Display<State> = Display::new()?;
    let handle = events.handle();

    let screen = match options.window {
        Some(size) => Screen::Window(Box::new(open_window(&handle, size)?)),
        None => Screen::Hardware(Box::new(Hardware::open(&handle)?)),
    };
    let mut state = State::new(display.handle(), handle.clone(), screen)?;
    state.scale = options.scale.unwrap_or(1.0);
    state.displays.scale = options.scale;
    state.find_typing();
    if let Screen::Window(window) = &state.screen {
        let size = window.window_size();
        state.host_resized(size);
    } else {
        state.remember_displays();
        state.find_monitors();
    }

    let socket = ListeningSocketSource::new_auto()?;
    state.socket = socket.socket_name().to_owned();
    handle.insert_source(socket, |stream, _, state| {
        let own = client_state(&stream);
        if let Err(error) = state.display.insert_client(stream, own) {
            eprintln!("An app could not connect: {error}");
        }
    })?;
    // Only wakes the loop below, which then reads what the apps have sent.
    let apps = display.as_fd().try_clone_to_owned()?;
    handle.insert_source(
        Generic::new(apps, Interest::READ, PollMode::Level),
        |_, _, _| Ok(PostAction::Continue),
    )?;
    if let Err(error) = state.open_link() {
        eprintln!("The shell cannot connect: {error}");
    }
    println!("WAYLAND_DISPLAY={}", state.socket.display());
    if let Some(path) = &state.link.path {
        println!("{}={}", crate::messages::SOCKET, path.display());
    }
    start_x11(&mut state, options.program)?;

    while state.running {
        events.dispatch(state.wait(), &mut state)?;
        display.dispatch_clients(&mut state)?;
        state.tidy();
        state.update_headers();
        state.update_list();
        state.update_displays();
        state.update_link();
        state.update_peek();
        state.update_idle();
        let everywhere = std::mem::take(&mut state.dirty);
        let mut drawn = Vec::new();
        for index in 0..state.monitors.len() {
            let monitor = &mut state.monitors[index];
            monitor.dirty |= everywhere;
            if monitor.dirty && !monitor.waiting && monitor.next_picture <= Instant::now() {
                state.draw(index)?;
                drawn.push(index);
            }
        }
        state.send_pictures(&drawn);
        // A dark screen shows no app either.
        if state.keeper.dark || state.monitors.iter().all(|monitor| !monitor.dirty) {
            state.confirm_lock();
        }
        display.flush_clients()?;
    }
    if let Some(argument) = &options.after {
        state.after_all(argument);
    }
    match state.desktop.broken.take() {
        Some(why) => Err(why.into()),
        None => Ok(()),
    }
}

/// A window on another desktop to test in.
fn open_window(
    handle: &LoopHandle<'static, State>,
    size: (f64, f64),
) -> Result<WinitGraphicsBackend<GlesRenderer>, Box<dyn std::error::Error>> {
    let look = HostWindow::default_attributes()
        .with_title("Windows")
        .with_inner_size(LogicalSize::new(size.0, size.1));
    let (window, source) = winit::init_from_attributes::<GlesRenderer>(look)?;
    handle.insert_source(source, |event, _, state| state.host_event(event))?;
    // Drawing reads input into a list that wakes nobody. Going around the loop
    // empties it.
    handle.insert_source(Timer::immediate(), |_, _, _| {
        TimeoutAction::ToDuration(Duration::from_millis(10))
    })?;
    Ok(window)
}

/// The folder in which old apps look for their server. Most systems make it
/// while they start, but not all.
fn make_room_for_x11() {
    let folder = std::path::Path::new("/tmp/.X11-unix");
    if std::fs::create_dir(folder).is_ok() {
        // Everybody may add a socket, and nobody can remove one of others.
        let _ = std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o1777));
    }
}

/// Starts the server for old apps, and `program` once it is known whether it runs.
fn start_x11(
    state: &mut State,
    mut program: Vec<OsString>,
) -> Result<(), Box<dyn std::error::Error>> {
    make_room_for_x11();
    let nothing: [(&str, &str); 0] = [];
    let started = XWayland::spawn(
        &state.display,
        None,
        nothing,
        true,
        Stdio::null(),
        Stdio::null(),
        |_| (),
    );
    let (server, client) = match started {
        Ok(started) => started,
        Err(error) => {
            eprintln!("Old X11 apps will not run: {error}");
            state.start_shell(program, None);
            return Ok(());
        }
    };
    state
        .handle
        .clone()
        .insert_source(server, move |event, _, state| {
            let number = match event {
                XWaylandEvent::Ready {
                    x11_socket,
                    display_number,
                } => match X11Wm::start_wm(state.handle.clone(), x11_socket, client.clone()) {
                    Ok(xwm) => {
                        state.xwm = Some(xwm);
                        println!("DISPLAY=:{display_number}");
                        Some(display_number)
                    }
                    Err(error) => {
                        eprintln!("Old X11 apps will not run: {error}");
                        None
                    }
                },
                XWaylandEvent::Error => {
                    eprintln!("Old X11 apps will not run: their server stopped");
                    None
                }
            };
            state.start_shell(std::mem::take(&mut program), number);
        })?;
    Ok(())
}

pub fn show_cursor(state: &mut State) {
    state.dirty = true;
    let Screen::Window(window) = &state.screen else {
        return;
    };
    let window = window.window();
    match &state.cursor {
        CursorImageStatus::Named(icon) => {
            window.set_cursor(*icon);
            window.set_cursor_visible(true);
        }
        CursorImageStatus::Hidden | CursorImageStatus::Surface(_) => {
            window.set_cursor_visible(false)
        }
    }
}

const BLACK: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// What lies behind all windows until the desktop is there.
pub fn background() -> [f32; 4] {
    let color = wiz_ui::theme::current(wiz_ui::Product::ShellWiz).bg;
    color.to_array().map(|part| f32::from(part) / 255.0)
}

impl State {
    /// The window around the test is its only display.
    fn host_resized(&mut self, size: Size<i32, Physical>) {
        self.plugged(vec![Known {
            name: "window-1".into(),
            shapes: vec![[size.w, size.h, 60_000]],
            ..Known::default()
        }]);
    }

    fn host_event(&mut self, event: WinitEvent) {
        match event {
            WinitEvent::Resized { size, .. } => {
                self.host_resized(size);
            }
            WinitEvent::Input(event) => self.input(event),
            WinitEvent::CloseRequested => self.running = false,
            WinitEvent::Redraw => self.dirty = true,
            WinitEvent::Focus(_) => {}
        }
    }

    /// How long nothing has to be done, unless something happens.
    fn wait(&self) -> Option<Duration> {
        let headers = self
            .windows
            .iter()
            .filter(|managed| managed.visible() && managed.header());
        let headers = headers.filter_map(|managed| managed.frame.due());
        let pictures = self
            .monitors
            .iter()
            .filter(|monitor| (self.dirty || monitor.dirty) && !monitor.waiting);
        let next = headers
            .chain(pictures.map(|monitor| monitor.next_picture))
            .chain(self.displays.due())
            .min();
        next.map(|next| next.saturating_duration_since(Instant::now()))
    }

    fn draw(&mut self, index: usize) -> Result<(), Box<dyn std::error::Error>> {
        // In a test window, the desktop around it draws the named pointers.
        let real = matches!(self.screen, Screen::Hardware(_));
        let dark = self.keeper.dark;
        let elements = if dark {
            Vec::new()
        } else {
            self.elements(index, real, true)?
        };
        let background = if dark { BLACK } else { background() };
        let now = Instant::now();
        self.closing.retain(|closing| closing.moves(now));
        let moving = !self.closing.is_empty()
            || self.peek.is_some_and(|peek| peek.fades(now))
            || self.windows.iter().any(|managed| managed.goes_on(now));
        let Self {
            screen, monitors, ..
        } = self;
        let monitor = &mut monitors[index];
        monitor.dirty = moving && !dark;
        monitor.next_picture = Instant::now() + monitor.beat();
        let scale = monitor.scale();
        match (screen, &mut monitor.target) {
            (Screen::Window(window), Target::Window(last)) => {
                draw_window(window, last, scale, &elements, background)?;
            }
            (Screen::Hardware(_), Target::Hardware(surface)) if dark => {
                monitor.waiting = false;
                surface.turn_off();
            }
            (Screen::Hardware(hardware), Target::Hardware(surface)) => {
                match hardware.draw(surface, &elements, background) {
                    Ok(sent) => monitor.waiting = sent,
                    // It happens while another session has the screen. The next try is soon.
                    Err(error) => {
                        eprintln!("A picture was not shown: {error}");
                        monitor.dirty = true;
                        monitor.next_picture = Instant::now() + Duration::from_millis(100);
                    }
                }
            }
            _ => {}
        }
        if !dark {
            self.tell_drawn(index);
        }
        Ok(())
    }

    /// Lets the apps on this screen go on with their next picture.
    fn tell_drawn(&self, index: usize) {
        let time = self.start.elapsed();
        let Monitor { output, area, .. } = &self.monitors[index];
        // Apps go on moving in their small pictures too.
        let pictured: Vec<u64> = self
            .windows
            .iter()
            .filter(|managed| managed.visible() && managed.area.overlaps(*area))
            .flat_map(|managed| managed.pictures.iter().map(|(id, _)| *id))
            .collect();
        let here = |managed: &&Managed| {
            managed.visible() && managed.area.overlaps(*area) || pictured.contains(&managed.id)
        };
        for managed in self.windows.iter().filter(here) {
            managed
                .window
                .send_frame(output, time, None, |_, _| Some(output.clone()));
        }
        for layer in layer_map_for_output(output).layers() {
            layer.send_frame(output, time, None, |_, _| Some(output.clone()));
        }
        let others = self.loose.iter().filter_map(|loose| loose.wl_surface());
        let cursor = match &self.cursor {
            CursorImageStatus::Surface(surface) => Some(surface.clone()),
            _ => None,
        };
        for surface in others.chain(cursor) {
            send_frames_surface_tree(&surface, output, time, None, |_, _| Some(output.clone()));
        }
    }

    /// Everything on this screen, the uppermost first. The pointer can be one
    /// of ours, with a name, or be drawn by the app below it.
    pub fn elements(
        &mut self,
        index: usize,
        named_pointer: bool,
        own_pointer: bool,
    ) -> Result<Vec<Elements>, Box<dyn std::error::Error>> {
        let full = self.full_window(index).is_some();
        let now = Instant::now();
        let order = self.peeked_order(index, self.drawn_order(index, now));
        let peek = self.peek;
        let Self {
            screen,
            windows,
            loose,
            monitors,
            cursor,
            pointer,
            pointers,
            hint,
            fingers,
            drag,
            locked,
            closing,
            ..
        } = self;
        let Monitor {
            output, area: here, ..
        } = &monitors[index];
        let scale = monitors[index].scale();
        let renderer = screen.renderer();
        let mut all: Vec<Elements> = Vec::new();
        if let (CursorImageStatus::Surface(surface), true) = (&*cursor, own_pointer) {
            let hot = with_states(surface, |states| {
                let data = states.data_map.get::<CursorImageSurfaceData>();
                data.and_then(|data| data.lock().ok().map(|data| data.hotspot))
                    .unwrap_or_default()
            });
            let at = (*pointer - here.loc.to_f64() - hot.to_f64()).to_physical_precise_round(scale);
            let kind = Kind::Cursor;
            all.extend(parts(render_elements_from_surface_tree(
                renderer, surface, at, scale, 1.0, kind,
            )));
        }
        if let (CursorImageStatus::Named(icon), true) = (&*cursor, named_pointer) {
            let shown = pointers.get(*icon, scale);
            let at = (*pointer - here.loc.to_f64() - shown.hot.to_f64()).to_physical(scale);
            let picture = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                at,
                &shown.picture,
                None,
                None,
                None,
                Kind::Cursor,
            )?;
            all.push(Elements::Part(picture.into()));
        }
        if let Some(locked) = locked {
            // Nothing else gets out, also not into a picture of the screen.
            let surface = locked.surfaces.iter().find(|(own, _)| own == output);
            if let Some((_, surface)) = surface.filter(|(_, surface)| surface.alive()) {
                let kind = Kind::Unspecified;
                all.extend(parts(render_elements_from_surface_tree(
                    renderer,
                    surface.wl_surface(),
                    (0, 0),
                    scale,
                    1.0,
                    kind,
                )));
            }
            return Ok(all);
        }
        let layers = layer_map_for_output(output);
        let on_layer = |layer, renderer: &mut GlesRenderer, all: &mut Vec<_>| {
            for surface in layers.layers_on(layer).rev() {
                if let Some(area) = layers.layer_geometry(surface) {
                    let at = area.loc.to_physical_precise_round(scale);
                    all.extend(parts(surface.render_elements(
                        renderer,
                        at,
                        scale.into(),
                        1.0,
                    )));
                }
            }
        };
        if let Some(handle) = fingers.handle(index) {
            let at = (handle.area.loc - here.loc).to_physical_precise_round(scale);
            all.push(line(SolidColorRenderElement::from_buffer(
                &handle.color,
                at,
                scale,
                1.0,
                Kind::Unspecified,
            )));
        }
        on_layer(Layer::Overlay, renderer, &mut all);
        if !full {
            on_layer(Layer::Top, renderer, &mut all);
        }
        for surface in loose.iter().rev() {
            let at = (surface.geometry().loc - here.loc).to_physical_precise_round(scale);
            all.extend(parts(surface.render_elements(
                renderer,
                at,
                scale.into(),
                1.0,
            )));
        }
        let hint = hint.as_ref().filter(|hint| hint.monitor == index);
        let below = hint.and(drag.as_ref()).map(|drag| &drag.window);
        let mut closing = Some(closing.iter().rev());
        for place in order {
            // Closed windows are under the bars and over the other windows.
            if matches!(windows[place].role, Role::App | Role::Desktop) {
                let last = closing.take().into_iter().flatten();
                all.extend(last.filter_map(|one| one.element(renderer, here.loc, scale, now)));
            }
            for (id, area) in windows[place].pictures.clone() {
                let room = Area::new(windows[place].area.loc - here.loc + area.loc, area.size);
                let shown = windows
                    .iter_mut()
                    .find(|other| other.id == id && other.window.alive());
                if let Some(shown) = shown {
                    all.extend(small_picture(renderer, shown, room, scale)?);
                }
            }
            let managed = &mut windows[place];
            let (mut shown, moving) = managed.shown(now);
            let peeked = peek.is_some_and(|peek| peek.shows(managed.id));
            let faint = peek
                .filter(|_| managed.role == Role::App)
                .map_or(1.0, |peek| peek.faint(managed.id, now));
            if moving && !peeked {
                shown.solid *= faint;
                all.extend(moving_window(renderer, managed, shown, here.loc, scale)?);
            } else {
                if !moving {
                    managed.motion = None;
                }
                let (at, solid) = (managed.area.loc - here.loc, managed.solid * faint);
                all.extend(parts(whole_window(renderer, managed, at, scale, solid)?));
            }
            if let Some(hint) = hint.filter(|_| below == Some(&managed.window)) {
                let at = (hint.area.loc - here.loc).to_physical_precise_round(scale);
                let kind = Kind::Unspecified;
                all.push(line(SolidColorRenderElement::from_buffer(
                    &hint.color,
                    at,
                    scale,
                    1.0,
                    kind,
                )));
            }
        }
        let last = closing.take().into_iter().flatten();
        all.extend(last.filter_map(|one| one.element(renderer, here.loc, scale, now)));
        if full {
            on_layer(Layer::Top, renderer, &mut all);
        }
        on_layer(Layer::Bottom, renderer, &mut all);
        on_layer(Layer::Background, renderer, &mut all);
        Ok(all)
    }
}

type Pieces = Result<Vec<Part>, Box<dyn std::error::Error>>;

fn parts(all: Vec<Part>) -> impl Iterator<Item = Elements> {
    all.into_iter().map(Elements::Part)
}

fn line(element: SolidColorRenderElement) -> Elements {
    Elements::Part(Part::Line(element))
}

/// A window with its header and lines, the uppermost first. `at` is the
/// corner of its contents.
pub fn whole_window(
    renderer: &mut GlesRenderer,
    managed: &mut Managed,
    at: Point<i32, Logical>,
    scale: f64,
    solid: f32,
) -> Pieces {
    let corner: Point<i32, Physical> =
        (at - managed.window.geometry().loc).to_physical_precise_round(scale);
    let mut parts: Vec<Part> =
        managed
            .window
            .render_elements(renderer, corner, scale.into(), solid);
    if !managed.header() {
        return Ok(parts);
    }
    let contents = Area::new(at, managed.area.size);
    let frame = layout::outer(contents);
    let header = MemoryRenderBufferRenderElement::from_buffer(
        renderer,
        frame.loc.to_f64().to_physical(scale),
        managed.frame.picture(),
        Some(solid),
        None,
        Some((frame.size.w, layout::HEADER).into()),
        Kind::Unspecified,
    )?;
    parts.push(header.into());
    let color = managed.frame.line();
    for (line, area) in managed.border.iter_mut().zip(layout::lines(contents)) {
        line.update(area.size, color);
        let at = area.loc.to_physical_precise_round(scale);
        let kind = Kind::Unspecified;
        parts.push(SolidColorRenderElement::from_buffer(line, at, scale, solid, kind).into());
    }
    Ok(parts)
}

/// A window on the way to its place: drawn as it is, and then made to fit.
fn moving_window(
    renderer: &mut GlesRenderer,
    managed: &mut Managed,
    shown: Shown,
    screen: Point<i32, Logical>,
    scale: f64,
) -> Result<Vec<Elements>, Box<dyn std::error::Error>> {
    let outer = managed.outer();
    let corner = shown.area.loc - screen.to_f64();
    let corner: Point<i32, Logical> = corner.to_i32_round();
    let at = corner + (managed.area.loc - outer.loc);
    let parts = whole_window(renderer, managed, at, scale, shown.solid)?;
    let origin = corner.to_physical_precise_round(scale);
    let factor = Scale::from((
        shown.area.size.w / f64::from(outer.size.w.max(1)),
        shown.area.size.h / f64::from(outer.size.h.max(1)),
    ));
    let small = |part| Elements::Small(RescaleRenderElement::from_element(part, origin, factor));
    Ok(parts.into_iter().map(small).collect())
}

/// A window in small, in the middle of `room`.
fn small_picture(
    renderer: &mut GlesRenderer,
    managed: &mut Managed,
    room: Area,
    scale: f64,
) -> Result<Vec<Elements>, Box<dyn std::error::Error>> {
    let whole = managed.outer().size;
    let (place, factor) = layout::fit(whole, room);
    // Drawn with the corner of its frame at the place, and then made smaller from there.
    let contents = place + (managed.area.loc - managed.outer().loc);
    let parts = whole_window(renderer, managed, contents, scale, 1.0)?;
    let origin = place.to_physical_precise_round(scale);
    let small = |part| Elements::Small(RescaleRenderElement::from_element(part, origin, factor));
    Ok(parts.into_iter().map(small).collect())
}

fn draw_window(
    window: &mut WinitGraphicsBackend<GlesRenderer>,
    last: &mut Option<(Size<i32, Physical>, f64, OutputDamageTracker)>,
    scale: f64,
    elements: &[Elements],
    background: [f32; 4],
) -> Result<(), Box<dyn std::error::Error>> {
    let size = window.window_size();
    // The picture is upside down for the graphics card.
    let fresh = || {
        (
            size,
            scale,
            OutputDamageTracker::new(size, scale, Transform::Flipped180),
        )
    };
    let same = |old: &(Size<i32, Physical>, f64, _)| (old.0, old.1) == (size, scale);
    if !last.as_ref().is_some_and(same) {
        *last = Some(fresh());
    }
    let (.., tracker) = last.get_or_insert_with(fresh);
    let age = window.buffer_age().unwrap_or(0);
    let changed = {
        let (renderer, mut target) = window.bind()?;
        let result = tracker.render_output(renderer, &mut target, age, elements, background)?;
        result.damage.cloned()
    };
    if let Some(changed) = changed {
        window.submit(Some(&changed))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Result<Options, String> {
        options(args.iter().map(OsString::from).collect())
    }

    #[test]
    fn options_are_read() {
        let options = read(&[
            "--window", "800x600", "--scale", "1.5", "--after", "--done", "--", "foot", "--scale",
        ])
        .ok()
        .unwrap();
        assert_eq!(
            (options.window, options.scale),
            (Some((800.0, 600.0)), Some(1.5))
        );
        assert_eq!(options.program, ["foot", "--scale"]);
        assert_eq!(options.after.as_deref(), Some("--done".as_ref()));
        for wrong in [
            &["--window"][..],
            &["--window", "8"],
            &["--scale", "9"],
            &["foot"],
        ] {
            assert!(read(wrong).is_err(), "{wrong:?}");
        }
    }
}
