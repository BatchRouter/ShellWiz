//! A video behind the icons: when it stands still, and how it is cut and
//! sized. Nothing here talks to the system.

/// Drawn at most this large, so that a large video does not cost more.
pub const MOST: [u32; 2] = [1280, 720];
/// And at most this many pictures a second.
pub const RATE: f32 = 24.0;
/// Without a graphics card every picture is painted by the processor.
pub const SLOW_RATE: f32 = 5.0;

/// Whether this name of a graphics card means that the processor draws.
pub fn software(renderer: &str) -> bool {
    let renderer = renderer.to_ascii_lowercase();
    ["llvmpipe", "softpipe", "swrast", "software"]
        .iter()
        .any(|name| renderer.contains(name))
}

/// Why it stands still.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The person turned animations off.
    Calm,
    /// The screen is locked or off.
    Dark,
    FullScreen,
    Covered,
    Battery,
    PowerSaving,
}

/// Why a video gives no pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// The file is not there, or is not a file.
    Gone,
    /// The program that plays is not installed.
    NoPlayer,
    /// The part that reads this kind of video is not installed.
    NoDecoder,
    /// Its first picture did not come in time, which says nothing about the file.
    Slow,
    Broken,
}

impl Trouble {
    pub fn sentence(self) -> &'static str {
        match self {
            Self::Gone => "The video is gone, so the picture from before is shown.",
            Self::NoPlayer => "Playing videos needs a part that is not installed.",
            Self::NoDecoder => "This kind of video needs a part that is not installed.",
            Self::Slow => "The video took too long to open, so the picture from before is shown.",
            Self::Broken => "The video cannot be played, so the picture from before is shown.",
        }
    }

    /// From how the program that plays ended. `timeout` ends it with 124.
    pub fn of(code: Option<i32>, errors: &str) -> Self {
        if code == Some(127) || errors.contains("no element") {
            Self::NoPlayer
        } else if errors.contains("missing a plug-in") || errors.contains("missing decoder") {
            Self::NoDecoder
        } else if code == Some(124) {
            Self::Slow
        } else {
            Self::Broken
        }
    }
}

/// What the desktop looks like right now.
#[derive(Clone, Copy, Default, Debug)]
pub struct Around {
    /// The person turned animations off in our settings.
    pub calm: bool,
    /// They are off in the settings of the desktop.
    pub system_calm: bool,
    pub locked: bool,
    pub screen_off: bool,
    pub full_screen: bool,
    pub covered: bool,
    pub on_battery: bool,
    /// The person's choice.
    pub stop_on_battery: bool,
    pub saving: bool,
}

/// `None` while it plays.
pub fn why(around: &Around) -> Option<Why> {
    [
        (around.calm || around.system_calm, Why::Calm),
        (around.locked || around.screen_off, Why::Dark),
        (around.full_screen, Why::FullScreen),
        (around.covered, Why::Covered),
        (around.on_battery && around.stop_on_battery, Why::Battery),
        (around.saving, Why::PowerSaving),
    ]
    .into_iter()
    .find_map(|(is, why)| is.then_some(why))
}

/// A window that is shown: left, top, right, bottom on the whole desktop.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub bounds: [i32; 4],
    pub maximized: bool,
    pub full_screen: bool,
}

pub fn full_screen(windows: &[Window]) -> bool {
    windows.iter().any(|window| window.full_screen)
}

/// Whether nothing of the desktop can be seen on any display. A thin strip
/// that is left, such as the taskbar's room, does not count.
pub fn covered(displays: &[[i32; 4]], windows: &[Window]) -> bool {
    !displays.is_empty()
        && displays.iter().all(|&display| {
            let parts: Vec<[i32; 4]> = windows
                .iter()
                .filter(|window| !window.maximized || holds(display, window.bounds))
                .filter_map(|window| meet(display, window.bounds))
                .collect();
            windows
                .iter()
                .any(|window| window.maximized && holds(display, window.bounds))
                || size(&parts) * 100 >= size(&[display]) * 92
        })
}

/// Whether the middle of the window is on the display.
fn holds(display: [i32; 4], window: [i32; 4]) -> bool {
    let (x, y) = ((window[0] + window[2]) / 2, (window[1] + window[3]) / 2);
    (display[0]..display[2]).contains(&x) && (display[1]..display[3]).contains(&y)
}

fn meet(a: [i32; 4], b: [i32; 4]) -> Option<[i32; 4]> {
    let part = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (part[0] < part[2] && part[1] < part[3]).then_some(part)
}

/// The area of rectangles that may lie on each other.
fn size(parts: &[[i32; 4]]) -> i64 {
    let mut edges: Vec<i32> = parts.iter().flat_map(|part| [part[0], part[2]]).collect();
    edges.sort_unstable();
    edges.dedup();
    edges
        .windows(2)
        .map(|strip| {
            let mut spans: Vec<(i32, i32)> = parts
                .iter()
                .filter(|part| part[0] <= strip[0] && part[2] >= strip[1])
                .map(|part| (part[1], part[3]))
                .collect();
            spans.sort_unstable();
            let (mut length, mut end) = (0_i64, i32::MIN);
            for (top, bottom) in spans {
                length += i64::from((bottom - top.max(end)).max(0));
                end = end.max(bottom);
            }
            length * i64::from(strip[1] - strip[0])
        })
        .sum()
}

/// The part of the video that fills a place of this shape, from 0 to 1:
/// left, top, right, bottom. The middle is kept.
pub fn cut(video: [u32; 2], place: [f32; 2]) -> [f32; 4] {
    let shape = |width: f32, height: f32| width.max(1.0) / height.max(1.0);
    let ratio = shape(place[0], place[1]) / shape(video[0] as f32, video[1] as f32);
    let (width, height) = if ratio < 1.0 {
        (ratio, 1.0)
    } else {
        (1.0, 1.0 / ratio)
    };
    let (left, top) = ((1.0 - width) / 2.0, (1.0 - height) / 2.0);
    [left, top, left + width, top + height]
}

/// What the video says about itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Info {
    pub size: [u32; 2],
    /// 0 when it has no fixed pace.
    pub rate: f32,
}

impl Info {
    /// The size it is asked for in: its own shape, never larger than it is or
    /// than `MOST`, in even numbers.
    pub fn drawn(&self) -> [u32; 2] {
        let [width, height] = self.size.map(|side| side.max(1) as f32);
        let scale = (MOST[0] as f32 / width)
            .min(MOST[1] as f32 / height)
            .min(1.0);
        [width, height].map(|side| ((side * scale / 2.0).round() as u32 * 2).max(2))
    }

    /// Pictures a second, at most `most`.
    pub fn pace(&self, most: f32) -> f32 {
        if self.rate >= 1.0 {
            self.rate.min(most)
        } else {
            most
        }
    }
}

/// Reads what the player program says about the first picture.
pub fn info(said: &str) -> Option<Info> {
    let line = said
        .lines()
        .find(|line| line.contains("GstFakeSink") && line.contains("sink: caps = video/"))?;
    let value = |name: &str| {
        let (_, after) = line.split_once(&format!(" {name}=("))?;
        let (_, after) = after.split_once(')')?;
        after.split(',').next().map(str::trim)
    };
    let fraction = |name: &str| {
        let (top, bottom) = value(name)?.split_once('/')?;
        let (top, bottom) = (top.parse::<f32>().ok()?, bottom.parse::<f32>().ok()?);
        (bottom > 0.0).then_some(top / bottom)
    };
    let side = |name: &str| value(name)?.parse::<u32>().ok().filter(|side| *side > 0);
    let stretch = fraction("pixel-aspect-ratio")
        .filter(|stretch| *stretch > 0.0)
        .unwrap_or(1.0);
    let width = (side("width")? as f32 * stretch).round() as u32;
    Some(Info {
        size: [width.clamp(1, 16_384), side("height")?.min(16_384)],
        rate: fraction("framerate").unwrap_or(0.0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: [i32; 4] = [0, 0, 1000, 800];
    const BESIDE: [i32; 4] = [1000, 0, 2000, 800];

    fn window(bounds: [i32; 4]) -> Window {
        Window {
            bounds,
            maximized: false,
            full_screen: false,
        }
    }

    #[test]
    fn drawing_without_a_graphics_card_is_noticed() {
        assert!(software("llvmpipe (LLVM 20.1.2, 256 bits)"));
        assert!(software("Software Rasterizer"));
        assert!(!software("Mesa Intel(R) HD Graphics 620 (KBL GT2)"));
    }

    type Change = fn(&mut Around);

    #[test]
    fn a_slow_start_is_not_called_a_broken_video() {
        assert_eq!(Trouble::of(Some(124), ""), Trouble::Slow);
        let missing = "ERROR: Your GStreamer installation is missing a plug-in.";
        assert_eq!(Trouble::of(Some(1), missing), Trouble::NoDecoder);
        assert_eq!(Trouble::of(Some(127), ""), Trouble::NoPlayer);
        let element = "WARNING: erroneous pipeline: no element \"videoflip\"";
        assert_eq!(Trouble::of(Some(1), element), Trouble::NoPlayer);
        let unknown = "Could not determine type";
        assert_eq!(Trouble::of(Some(1), unknown), Trouble::Broken);
        let all = [
            Trouble::Gone,
            Trouble::NoPlayer,
            Trouble::NoDecoder,
            Trouble::Slow,
            Trouble::Broken,
        ];
        let said: std::collections::BTreeSet<_> = all.map(Trouble::sentence).into();
        assert_eq!(said.len(), all.len());
    }

    #[test]
    fn every_reason_stops_it_and_it_goes_on_without_them() {
        let free = Around {
            stop_on_battery: true,
            ..Around::default()
        };
        assert_eq!(why(&free), None);
        let cases: [(Change, Why); 8] = [
            (|a| a.calm = true, Why::Calm),
            (|a| a.system_calm = true, Why::Calm),
            (|a| a.locked = true, Why::Dark),
            (|a| a.screen_off = true, Why::Dark),
            (|a| a.full_screen = true, Why::FullScreen),
            (|a| a.covered = true, Why::Covered),
            (|a| a.on_battery = true, Why::Battery),
            (|a| a.saving = true, Why::PowerSaving),
        ];
        for (change, expected) in cases {
            let mut around = free;
            change(&mut around);
            assert_eq!(why(&around), Some(expected));
        }
        let kept = Around {
            on_battery: true,
            stop_on_battery: false,
            ..Around::default()
        };
        assert_eq!(why(&kept), None);
    }

    #[test]
    fn windows_cover_a_display_alone_or_together() {
        let one = [SCREEN];
        assert!(!covered(&one, &[]));
        assert!(!covered(&[], &[window(SCREEN)]));
        assert!(!covered(&one, &[window([0, 0, 600, 800])]));
        let halves = [window([0, 0, 500, 800]), window([500, 0, 1000, 760])];
        assert!(covered(&one, &halves));
        let same = [window([0, 0, 600, 800]), window([0, 0, 600, 800])];
        assert!(!covered(&one, &same));
        let large = Window {
            maximized: true,
            ..window([0, 0, 1000, 700])
        };
        assert!(covered(&one, &[large]));
        // The other display is still to be seen.
        assert!(!covered(&[SCREEN, BESIDE], &[large]));
        let other = Window {
            maximized: true,
            ..window([1000, 0, 2000, 700])
        };
        assert!(covered(&[SCREEN, BESIDE], &[large, other]));
    }

    #[test]
    fn one_window_in_full_screen_is_enough() {
        let full = Window {
            full_screen: true,
            ..window(SCREEN)
        };
        assert!(!full_screen(&[window(SCREEN)]));
        assert!(full_screen(&[window(SCREEN), full]));
    }

    #[test]
    fn it_fills_every_shape_of_display() {
        let video = [1920, 1080];
        assert_eq!(cut(video, [1280.0, 720.0]), [0.0, 0.0, 1.0, 1.0]);
        // A taller display loses the sides.
        let [left, top, right, bottom] = cut(video, [1080.0, 1080.0]);
        assert_eq!((top, bottom), (0.0, 1.0));
        assert!((right - left - 0.5625).abs() < 1e-4 && (left + right - 1.0).abs() < 1e-4);
        // A wider one loses top and bottom.
        let [left, top, right, bottom] = cut(video, [3840.0, 1080.0]);
        assert_eq!((left, right), (0.0, 1.0));
        assert!((bottom - top - 0.5).abs() < 1e-4);
        assert_eq!(cut([0, 0], [0.0, 0.0]), [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn a_large_or_fast_video_is_made_smaller_and_slower() {
        let of = |width, height, rate| Info {
            size: [width, height],
            rate,
        };
        assert_eq!(of(3840, 2160, 60.0).drawn(), [1280, 720]);
        assert_eq!(of(640, 360, 15.0).drawn(), [640, 360]);
        assert_eq!(of(1080, 1920, 30.0).drawn(), [406, 720]);
        assert_eq!(of(1, 1, 30.0).drawn(), [2, 2]);
        assert_eq!(of(2, 2, 60.0).pace(RATE), RATE);
        assert_eq!(of(2, 2, 15.0).pace(RATE), 15.0);
        assert_eq!(of(2, 2, 0.0).pace(SLOW_RATE), SLOW_RATE);
    }

    #[test]
    fn the_first_picture_tells_size_and_pace() {
        let line = "/GstPipeline:pipeline0/GstFakeSink:fakesink0.GstPad:sink: caps = video/x-raw, \
            format=(string)I420, width=(int)720, height=(int)576, \
            pixel-aspect-ratio=(fraction)16/15, framerate=(fraction)30000/1001";
        let found = info(line).unwrap();
        assert_eq!(found.size, [768, 576]);
        assert!((found.rate - 29.97).abs() < 0.01);
        assert_eq!(info("nothing"), None);
        assert_eq!(info(&line.replace("width=(int)720", "width=(int)0")), None);
    }
}
