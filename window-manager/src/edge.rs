//! The round corners of a window of another app, and the line along them.
//!
//! The header is our own picture, so its corners are cut in that. What the app
//! draws is cut on the graphics card, and the line goes over it.

use smithay::{
    backend::renderer::{
        element::{Element, Id, Kind, RenderElement, surface::WaylandSurfaceRenderElement},
        gles::{
            GlesError, GlesFrame, GlesRenderer, GlesTexProgram, Uniform, UniformName, UniformType,
        },
        utils::{CommitCounter, DamageSet, OpaqueRegions},
    },
    utils::{Buffer, Physical, Point, Rectangle, Scale, Size, Transform},
};

use crate::screen::Part;

/// The line of a window, with its corners.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edge {
    /// In points.
    pub radius: i32,
    /// In points.
    pub line: i32,
    pub color: [u8; 4],
}

impl Edge {
    /// Cuts one corner of a picture and draws the line along it. `at` tells how
    /// far a pixel is from the two sides that meet there.
    pub fn cut(&self, pixel: &mut [u8], at: (usize, usize), scale: f32) {
        let radius = self.radius as f32 * scale;
        let from = |side: usize| (radius - side as f32 - 0.5).max(0.0);
        let far = from(at.0).hypot(from(at.1));
        let within = (radius - far + 0.5).clamp(0.0, 1.0);
        let inner = radius - self.line as f32 * scale;
        let line = (far - inner + 0.5).clamp(0.0, 1.0);
        let [r, g, b, _] = self.color;
        // The order of the parts in the memory of the picture.
        for (part, color) in pixel.iter_mut().zip([b, g, r, 255]) {
            let mixed = f32::from(*part) * (1.0 - line) + f32::from(color) * line;
            *part = (mixed * within).round() as u8;
        }
    }

    /// How many pixels a round corner is wide and high.
    pub fn pixels(&self, scale: f32) -> usize {
        (self.radius as f32 * scale).ceil() as usize
    }

    /// The line alone, for a lower corner. The other one is its mirror image.
    pub fn corner(&self, side: usize, scale: f32, right: bool) -> Vec<u8> {
        let mut pixels = vec![0; side * side * 4];
        for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (index % side, index / side);
            let x = if right { side - 1 - x } else { x };
            self.cut(pixel, (x, side - 1 - y), scale);
        }
        pixels
    }
}

const SHADER: &str = include_str!("edge.frag");

/// What cuts the corners. `None` when the graphics card cannot, and then they
/// stay square.
#[derive(Clone)]
struct Program(Option<GlesTexProgram>);

fn program(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    if let Some(known) = renderer.egl_context().user_data().get::<Program>() {
        return known.0.clone();
    }
    let names = [
        UniformName::new("window", UniformType::_4f),
        UniformName::new("radius", UniformType::_1f),
    ];
    let made = renderer.compile_custom_texture_shader(SHADER, &names);
    let made = made
        .map_err(|error| eprintln!("The corners of windows stay square: {error}"))
        .ok();
    let data = renderer.egl_context().user_data();
    data.insert_if_missing(|| Program(made.clone()));
    made
}

/// A part of a window without what is outside of the round corners.
#[derive(Debug)]
pub struct Rounded {
    element: WaylandSurfaceRenderElement<GlesRenderer>,
    /// Where the element is as long as nothing makes it smaller.
    area: Rectangle<i32, Physical>,
    window: Rectangle<i32, Physical>,
    radius: f32,
    program: GlesTexProgram,
}

impl Rounded {
    /// The part as it is when there is nothing to cut.
    pub fn part(
        renderer: &mut GlesRenderer,
        element: WaylandSurfaceRenderElement<GlesRenderer>,
        window: Rectangle<i32, Physical>,
        radius: f32,
        scale: f64,
    ) -> Part {
        let area = element.geometry(scale.into());
        if !corners(window, radius).iter().any(|at| at.overlaps(area)) {
            return element.into();
        }
        let Some(program) = program(renderer) else {
            return element.into();
        };
        Self {
            element,
            area,
            window,
            radius,
            program,
        }
        .into()
    }
}

/// The squares that the round corners are in.
fn corners(window: Rectangle<i32, Physical>, radius: f32) -> [Rectangle<i32, Physical>; 4] {
    let side = radius.ceil() as i32;
    let (left, top) = (window.loc.x, window.loc.y);
    let (right, bottom) = (left + window.size.w - side, top + window.size.h - side);
    [(left, top), (right, top), (left, bottom), (right, bottom)]
        .map(|at| Rectangle::new(at.into(), (side, side).into()))
}

/// The window in the pixels of the picture that is drawn, which can be turned
/// or upside down. The graphics card counts in those.
fn on_card(projection: &[f32; 9], window: Rectangle<f64, Physical>) -> [f32; 4] {
    let m = projection;
    let (wide, high) = (
        2.0 / (m[0].abs() + m[3].abs()),
        2.0 / (m[1].abs() + m[4].abs()),
    );
    let place = |at: Point<f64, Physical>| {
        let (x, y) = (at.x as f32, at.y as f32);
        [
            (m[0] * x + m[3] * y + m[6] + 1.0) / 2.0 * wide,
            (m[1] * x + m[4] * y + m[7] + 1.0) / 2.0 * high,
        ]
    };
    let (one, other) = (place(window.loc), place(window.loc + window.size));
    [
        one[0].min(other[0]),
        one[1].min(other[1]),
        one[0].max(other[0]),
        one[1].max(other[1]),
    ]
}

/// The window as large as it is now, when `area` of it is drawn at `now`.
fn follow(
    window: Rectangle<i32, Physical>,
    area: Rectangle<i32, Physical>,
    now: Rectangle<i32, Physical>,
) -> (Rectangle<f64, Physical>, f64) {
    let part = |now: i32, before: i32| f64::from(now) / f64::from(before.max(1));
    let factor = Scale::from((part(now.size.w, area.size.w), part(now.size.h, area.size.h)));
    let mut at = window.to_f64();
    at.loc -= area.loc.to_f64();
    at = at.upscale(factor);
    at.loc += now.loc.to_f64();
    (at, factor.x.min(factor.y))
}

impl Element for Rounded {
    fn id(&self) -> &Id {
        self.element.id()
    }

    fn current_commit(&self) -> CommitCounter {
        self.element.current_commit()
    }

    fn src(&self) -> Rectangle<f64, Buffer> {
        self.element.src()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.element.geometry(scale)
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.element.location(scale)
    }

    fn transform(&self) -> Transform {
        self.element.transform()
    }

    fn damage_since(
        &self,
        scale: Scale<f64>,
        commit: Option<CommitCounter>,
    ) -> DamageSet<i32, Physical> {
        self.element.damage_since(scale, commit)
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        // What is behind the corners shows, so it has to be drawn.
        let own = self.area.loc;
        let open = corners(self.window, self.radius).map(|mut corner| {
            corner.loc -= own;
            corner
        });
        let solid = self.element.opaque_regions(scale);
        Rectangle::subtract_rects_many(solid, open)
            .into_iter()
            .collect()
    }

    fn alpha(&self) -> f32 {
        self.element.alpha()
    }

    fn kind(&self) -> Kind {
        self.element.kind()
    }
}

impl RenderElement<GlesRenderer> for Rounded {
    fn draw(
        &self,
        frame: &mut GlesFrame<'_, '_>,
        src: Rectangle<f64, Buffer>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        opaque_regions: &[Rectangle<i32, Physical>],
    ) -> Result<(), GlesError> {
        let (window, factor) = follow(self.window, self.area, dst);
        let place = on_card(frame.projection(), window);
        let uniforms = vec![
            Uniform::new("window", place),
            Uniform::new("radius", self.radius * factor as f32),
        ];
        frame.override_default_tex_program(self.program.clone(), uniforms);
        let drawn = RenderElement::<GlesRenderer>::draw(
            &self.element,
            frame,
            src,
            dst,
            damage,
            opaque_regions,
        );
        frame.clear_tex_program_override();
        drawn
    }
}

/// The parts of a header that nothing shines through.
pub fn solid(size: Size<i32, Buffer>, radius: i32) -> Vec<Rectangle<i32, Buffer>> {
    if radius == 0 {
        return vec![Rectangle::from_size(size)];
    }
    let middle = (size.w - 2 * radius).max(0);
    let low = (size.h - radius).max(0);
    vec![
        Rectangle::new((radius, 0).into(), (middle, radius).into()),
        Rectangle::new((0, radius).into(), (size.w, low).into()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDGE: Edge = Edge {
        radius: 8,
        line: 1,
        color: [10, 20, 30, 255],
    };

    fn area(x: i32, y: i32, w: i32, h: i32) -> Rectangle<i32, Physical> {
        Rectangle::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn the_corner_of_a_picture_is_cut_and_has_a_line() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let side = (8.0 * scale) as usize;
            let cut = |at| {
                let mut pixel = [200, 200, 200, 255];
                EDGE.cut(&mut pixel, at, scale);
                pixel
            };
            assert_eq!(cut((0, 0)), [0; 4], "outside");
            assert_eq!(cut((side - 1, side - 1)), [200, 200, 200, 255], "inside");
            // Where the line of the sides goes on.
            assert!(cut((0, side - 1))[3] > 230 && cut((0, side - 1))[0] < 60);
        }
    }

    #[test]
    fn the_lower_corners_mirror_each_other() {
        let (left, right) = (EDGE.corner(12, 1.5, false), EDGE.corner(12, 1.5, true));
        for y in 0..12 {
            for x in 0..12 {
                let at = |x: usize| (y * 12 + x) * 4;
                assert_eq!(left[at(x)..at(x) + 4], right[at(11 - x)..at(11 - x) + 4]);
            }
        }
        let alpha = |x: usize, y: usize| left[(y * 12 + x) * 4 + 3];
        assert_eq!(alpha(0, 11), 0, "outside");
        assert_eq!(alpha(11, 0), 0, "the app shows inside of the line");
        assert!(alpha(0, 0) > 230 && alpha(11, 11) > 230);
    }

    #[test]
    fn a_smaller_window_has_smaller_corners_at_the_same_ends() {
        let window = area(100, 100, 400, 300);
        let contents = area(101, 152, 398, 247);
        let (same, factor) = follow(window, contents, contents);
        assert_eq!((same, factor), (window.to_f64(), 1.0));
        let (half, factor) = follow(window, contents, area(0, 0, 199, 123));
        assert_eq!(half.size.w, 200.0);
        assert_eq!(half.loc.x, -0.5);
        assert!((0.49..=0.5).contains(&factor));
    }

    #[test]
    fn the_window_is_found_on_a_screen_that_is_turned() {
        let window = area(10, 20, 100, 50).to_f64();
        // Pixels to the range from -1 to 1, on a screen of 400 by 200.
        let upright = [
            2.0 / 400.0,
            0.0,
            0.0,
            0.0,
            2.0 / 200.0,
            0.0,
            -1.0,
            -1.0,
            1.0,
        ];
        let close = |found: [f32; 4], wanted: [f32; 4]| {
            let near = |(a, b): (f32, f32)| (a - b).abs() < 0.01;
            assert!(found.into_iter().zip(wanted).all(near), "{found:?}");
        };
        close(on_card(&upright, window), [10.0, 20.0, 110.0, 70.0]);
        let mut flipped = upright;
        (flipped[4], flipped[7]) = (-2.0 / 200.0, 1.0);
        close(on_card(&flipped, window), [10.0, 130.0, 110.0, 180.0]);
        // A quarter turn, where the picture is 200 wide and 400 high.
        let turned = [
            0.0,
            2.0 / 400.0,
            0.0,
            2.0 / 200.0,
            0.0,
            0.0,
            -1.0,
            -1.0,
            1.0,
        ];
        close(on_card(&turned, window), [20.0, 10.0, 70.0, 110.0]);
    }

    #[test]
    fn only_the_corners_of_a_header_are_open() {
        let size = Size::from((700, 52));
        assert_eq!(solid(size, 0), [Rectangle::from_size(size)]);
        let covers = |x: i32, y: i32| {
            let at = Point::<i32, Buffer>::from((x, y));
            solid(size, 8).iter().any(|part| part.contains(at))
        };
        assert!(!covers(0, 0) && !covers(699, 0) && !covers(7, 7));
        assert!(covers(8, 0) && covers(0, 8) && covers(699, 51));
    }
}
