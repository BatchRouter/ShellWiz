//! Small meters on the taskbar for the processor, memory, graphics and network.
use super::*;
use crate::bar_edge::Dock;
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex, MutexGuard, OnceLock,
    mpsc::{self, RecvTimeoutError, Sender},
};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
#[path = "../linux/meters.rs"]
mod native;

const EVERY: Duration = Duration::from_secs(1);
/// The line shows this many seconds.
const KEPT: usize = 30;
const WIDTH: f32 = 34.0;
const COUNT: usize = 4;
/// Below this many bytes a second, a quiet network would fill the line.
const QUIET: f32 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Meter {
    Processor,
    Memory,
    Graphics,
    Network,
}

const ALL: [Meter; COUNT] = [
    Meter::Processor,
    Meter::Memory,
    Meter::Graphics,
    Meter::Network,
];

impl Meter {
    fn bit(self) -> u8 {
        1 << self as u8
    }

    fn short(self) -> &'static str {
        ["CPU", "MEM", "GPU", "NET"][self as usize]
    }
}

/// What was read at one moment. Only what is wanted is there.
#[derive(Clone, Copy, Default)]
pub(super) struct Reading {
    /// Busy and all time of the processor since the computer started.
    processor: Option<(u64, u64)>,
    /// Used and all bytes.
    memory: Option<(u64, u64)>,
    /// Percent.
    graphics: Option<u64>,
    /// Bytes received and sent since the computer started.
    network: Option<(u64, u64)>,
}

#[derive(Clone, Default)]
struct Line {
    values: VecDeque<f32>,
    text: String,
}

impl Line {
    fn add(&mut self, value: f32, text: String) {
        self.values.push_back(value);
        if self.values.len() > KEPT {
            self.values.pop_front();
        }
        self.text = text;
    }
}

type Lines = [Line; COUNT];

/// Turns what was read into the next point of each line.
fn add(lines: &mut Lines, before: Reading, now: Reading, seconds: f64) {
    let percent = |part: f32| format!("{:.0} %", part * 100.0);
    if let (Some(old), Some(new)) = (before.processor, now.processor) {
        let total = new.1.saturating_sub(old.1).max(1);
        let part = (new.0.saturating_sub(old.0) as f32 / total as f32).min(1.0);
        lines[0].add(part, format!("Processor {}", percent(part)));
    }
    if let Some((used, total)) = now.memory.filter(|&(_, total)| total > 0) {
        let part = (used as f32 / total as f32).min(1.0);
        let gigabytes = |bytes: u64| bytes as f64 / f64::from(1 << 30);
        let text = format!(
            "Memory {:.1} of {:.1} GB ({})",
            gigabytes(used),
            gigabytes(total),
            percent(part)
        );
        lines[1].add(part, text);
    }
    if let Some(busy) = now.graphics {
        let part = busy.min(100) as f32 / 100.0;
        lines[2].add(part, format!("Graphics {}", percent(part)));
    }
    if let (Some(old), Some(new)) = (before.network, now.network)
        && seconds > 0.0
    {
        let rate = |now: u64, before: u64| now.saturating_sub(before) as f64 / seconds;
        let (down, up) = (rate(new.0, old.0), rate(new.1, old.1));
        let speed = |bytes: f64| {
            if bytes >= 1e6 {
                format!("{:.1} MB/s", bytes / 1e6)
            } else {
                format!("{:.0} kB/s", bytes / 1e3)
            }
        };
        let text = format!("Network {} in, {} out", speed(down), speed(up));
        lines[3].add((down + up) as f32, text);
    }
}

fn read(wanted: u8) -> Reading {
    #[cfg(target_os = "linux")]
    return native::read(wanted);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = wanted;
        Reading::default()
    }
}

/// Whether the graphics say how busy they are. Unknown for a moment at first.
pub(crate) fn has_graphics() -> Option<bool> {
    static FOUND: OnceLock<bool> = OnceLock::new();
    static ASKED: std::sync::Once = std::sync::Once::new();
    ASKED.call_once(|| {
        std::thread::spawn(|| {
            #[cfg(target_os = "linux")]
            let found = native::graphics().is_some();
            #[cfg(not(target_os = "linux"))]
            let found = false;
            let _ = FOUND.set(found);
        });
    });
    FOUND.get().copied()
}

/// The meters that are turned on. Only Linux has them.
fn wanted(look: &Appearance) -> u8 {
    if !cfg!(target_os = "linux") {
        return 0;
    }
    let chosen = [
        look.meter_processor,
        look.meter_memory,
        look.meter_graphics,
        look.meter_network,
    ];
    ALL.into_iter()
        .zip(chosen)
        .filter(|&(_, on)| on)
        .fold(0, |mask, (meter, _)| mask | meter.bit())
}

fn lock(lines: &Mutex<Lines>) -> MutexGuard<'_, Lines> {
    lines.lock().unwrap_or_else(|error| error.into_inner())
}

#[derive(Default)]
pub(crate) struct Meters {
    lines: Arc<Mutex<Lines>>,
    /// The thread that reads. It ends when this goes.
    reader: Option<Sender<u8>>,
    wanted: u8,
}

impl Meters {
    /// Reads what is turned on, and nothing when all are off.
    fn follow(&mut self, wanted: u8) {
        if wanted == self.wanted {
            return;
        }
        self.wanted = wanted;
        // A line that was off would go on with old points.
        for meter in ALL {
            if wanted & meter.bit() == 0 {
                lock(&self.lines)[meter as usize] = Line::default();
            }
        }
        if wanted == 0 {
            self.reader = None;
        } else if let Some(reader) = &self.reader {
            let _ = reader.send(wanted);
        } else if !cfg!(test) {
            let (sender, changes) = mpsc::channel();
            let lines = self.lines.clone();
            // No frame is asked for from here: the bar is drawn several times
            // a second as it is, and one more frame costs more than reading.
            let reader = std::thread::Builder::new().name("meters".into());
            let _ = reader.spawn(move || {
                let mut wanted = wanted;
                let (mut before, mut then) = (read(wanted), Instant::now());
                loop {
                    match changes.recv_timeout(EVERY.saturating_sub(then.elapsed())) {
                        Ok(now) => wanted = now,
                        Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {
                            let now = read(wanted);
                            let seconds = then.elapsed().as_secs_f64();
                            add(&mut lock(&lines), before, now, seconds);
                            (before, then) = (now, Instant::now());
                        }
                    }
                }
            });
            self.reader = Some(sender);
        }
    }

    fn shown(&self) -> impl Iterator<Item = Meter> {
        let wanted = self.wanted;
        ALL.into_iter().filter(move |meter| {
            wanted & meter.bit() != 0 && (*meter != Meter::Graphics || has_graphics() == Some(true))
        })
    }

    /// Takes in the options, and returns the room that the meters take.
    pub(super) fn begin(&mut self, ctx: &egui::Context, look: &Appearance) -> f32 {
        self.follow(wanted(look));
        if self.wanted != 0 {
            ctx.request_repaint_after(EVERY);
        }
        self.shown().count() as f32 * WIDTH
    }

    /// Draws the meters so that they end at `end` along the bar, with their
    /// middle at `middle` across it. True if one was clicked.
    pub(super) fn show(&self, ui: &Ui, dock: Dock, end: f32, middle: f32) -> bool {
        let shown: Vec<Meter> = self.shown().collect();
        let start = end - shown.len() as f32 * WIDTH;
        let mut clicked = false;
        for (index, meter) in shown.into_iter().enumerate() {
            let along = start + index as f32 * WIDTH;
            let rect = if dock.vertical() {
                at(middle - 18.0, along, 36.0, WIDTH)
            } else {
                at(along, middle - 18.0, WIDTH, 36.0)
            };
            let line = lock(&self.lines)[meter as usize].clone();
            let name = if line.text.is_empty() {
                meter.short()
            } else {
                line.text.as_str()
            };
            let response = control(ui, rect, ("meter", meter.short()), name);
            let painter = ui.painter();
            quiet_background(painter, rect, &response);
            focus_ring(painter, rect, &response);
            paint(painter, rect.shrink2(vec2(3.0, 3.0)), meter, &line);
            clicked |= response.clicked();
            dock.tip(response, name);
        }
        clicked
    }
}

fn paint(painter: &Painter, rect: Rect, meter: Meter, line: &Line) {
    text(
        painter,
        pos2(rect.center().x, rect.top() + 4.0),
        Align2::CENTER_CENTER,
        meter.short(),
        8.5,
        fonts::LABEL,
        colors().muted,
    );
    let chart = Rect::from_min_max(pos2(rect.left(), rect.top() + 10.0), rect.right_bottom());
    painter.hline(
        chart.x_range(),
        chart.bottom(),
        Stroke::new(1.0_f32, colors().line),
    );
    let points = points(chart, meter, &line.values);
    if points.len() > 1 {
        painter.add(egui::Shape::line(
            points,
            Stroke::new(1.3_f32, colors().accent),
        ));
    }
}

/// The newest point is at the right end.
fn points(chart: Rect, meter: Meter, values: &VecDeque<f32>) -> Vec<Pos2> {
    let top = match meter {
        Meter::Network => values.iter().copied().fold(QUIET, f32::max),
        _ => 1.0,
    };
    let step = chart.width() / (KEPT - 1) as f32;
    let first = chart.right() - values.len().saturating_sub(1) as f32 * step;
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let part = (value / top).clamp(0.0, 1.0);
            pos2(
                first + index as f32 * step,
                chart.bottom() - part * chart.height(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reading(busy: u64, total: u64, received: u64) -> Reading {
        Reading {
            processor: Some((busy, total)),
            memory: Some((3 << 30, 12 << 30)),
            graphics: Some(140),
            network: Some((received, 0)),
        }
    }

    #[test]
    fn readings_become_shares_speeds_and_exact_numbers() {
        let mut lines = Lines::default();
        add(
            &mut lines,
            reading(0, 0, 1000),
            reading(25, 100, 105_000),
            2.0,
        );
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "Processor 25 %",
                "Memory 3.0 of 12.0 GB (25 %)",
                "Graphics 100 %",
                "Network 52 kB/s in, 0 kB/s out",
            ]
        );
        assert_eq!(lines[3].values, [52_000.0]);
    }

    #[test]
    fn only_thirty_seconds_are_kept_and_what_was_not_read_adds_nothing() {
        let mut lines = Lines::default();
        for _ in 0..KEPT + 5 {
            add(&mut lines, reading(0, 0, 0), reading(1, 2, 0), 1.0);
        }
        assert!(lines.iter().all(|line| line.values.len() == KEPT));
        let mut lines = Lines::default();
        add(&mut lines, Reading::default(), Reading::default(), 1.0);
        assert!(lines.iter().all(|line| line.values.is_empty()));
    }

    #[test]
    fn all_off_reads_nothing() {
        let ctx = egui::Context::default();
        let mut meters = Meters::default();
        assert_eq!(wanted(&Appearance::default()), 0);
        assert_eq!(meters.begin(&ctx, &Appearance::default()), 0.0);
        assert!(meters.reader.is_none());
        let off = read(0);
        assert!(off.processor.is_none() && off.memory.is_none() && off.network.is_none());
    }

    #[test]
    fn the_line_ends_at_the_right_and_a_quiet_network_stays_low() {
        let chart = at(0.0, 0.0, 29.0, 20.0);
        let found = points(chart, Meter::Network, &VecDeque::from([0.0, 1000.0]));
        assert_eq!(found, [pos2(28.0, 20.0), pos2(29.0, 18.0)]);
    }
}
