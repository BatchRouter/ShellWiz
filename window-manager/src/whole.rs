//! A whole window as it is on the screen: what the app draws, with the header,
//! the line and the round corners that we add.

use smithay::{
    backend::renderer::{
        element::{
            AsRenderElements, Kind,
            memory::MemoryRenderBufferRenderElement,
            solid::SolidColorRenderElement,
            surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
            utils::RescaleRenderElement,
        },
        gles::GlesRenderer,
    },
    desktop::PopupManager,
    utils::{Logical, Physical, Point, Rectangle, Scale},
    wayland::seat::WaylandFocus,
};

use crate::{
    edge::Rounded,
    layout::{self, Area},
    motion::Shown,
    screen::{Elements, Part},
    windows::Managed,
};

type Pieces = Result<Vec<Part>, Box<dyn std::error::Error>>;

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
    if !managed.header() {
        let (window, scale) = (&managed.window, scale.into());
        return Ok(window.render_elements(renderer, corner, scale, solid));
    }
    let contents = Area::new(at, managed.area.size);
    let frame = layout::outer(contents);
    let edge = managed.frame.edge();
    // The menus of the app are over its frame.
    let mut parts = menus(renderer, managed, corner, scale, solid);
    let color = managed.frame.line();
    let lines = layout::lines(contents, edge.line, edge.radius);
    for (line, area) in managed.border.iter_mut().zip(lines) {
        line.update(area.size, color);
        let at = area.loc.to_physical_precise_round(scale);
        let kind = Kind::Unspecified;
        parts.push(SolidColorRenderElement::from_buffer(line, at, scale, solid, kind).into());
    }
    if edge.radius > 0 {
        let places = layout::lower_corners(contents, edge.radius);
        let side = edge.pixels(scale as f32) as f64;
        for (picture, place) in managed.frame.corners().iter().zip(places) {
            let corner = MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                place.loc.to_f64().to_physical(scale),
                picture,
                Some(solid),
                Some(Rectangle::from_size((side, side).into())),
                Some(place.size),
                Kind::Unspecified,
            )?;
            parts.push(corner.into());
        }
    }
    let header = MemoryRenderBufferRenderElement::from_buffer(
        renderer,
        frame.loc.to_f64().to_physical(scale),
        managed.frame.picture(),
        Some(solid),
        // Else it would be as much of it as fits at 100 %.
        Some(managed.frame.whole()),
        Some((frame.size.w, layout::HEADER).into()),
        Kind::Unspecified,
    )?;
    parts.push(header.into());
    let Some(surface) = managed.window.wl_surface() else {
        return Ok(parts);
    };
    let kind = Kind::Unspecified;
    let own: Vec<WaylandSurfaceRenderElement<GlesRenderer>> =
        render_elements_from_surface_tree(renderer, &surface, corner, scale, solid, kind);
    if edge.radius == 0 {
        parts.extend(own.into_iter().map(Part::from));
        return Ok(parts);
    }
    let window = Rectangle::new(
        frame.loc.to_physical_precise_round(scale),
        frame.size.to_physical_precise_round(scale),
    );
    let radius = edge.radius as f32 * scale as f32;
    for part in own {
        parts.push(Rounded::part(renderer, part, window, radius, scale));
    }
    Ok(parts)
}

/// The open menus of a window.
fn menus(
    renderer: &mut GlesRenderer,
    managed: &Managed,
    corner: Point<i32, Physical>,
    scale: f64,
    solid: f32,
) -> Vec<Part> {
    // A menu of an X11 app is a window of its own.
    let Some(toplevel) = managed.window.toplevel() else {
        return Vec::new();
    };
    let own = managed.window.geometry().loc;
    let mut parts = Vec::new();
    for (menu, at) in PopupManager::popups_for_surface(toplevel.wl_surface()) {
        let at = (own + at - menu.geometry().loc).to_physical_precise_round(scale);
        parts.extend(render_elements_from_surface_tree(
            renderer,
            menu.wl_surface(),
            corner + at,
            scale,
            solid,
            Kind::Unspecified,
        ));
    }
    parts
}

/// A window on the way to its place: drawn as it is, and then made to fit.
pub fn moving_window(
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
pub fn small_picture(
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
