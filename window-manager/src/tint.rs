//! Night light: the gamma table of every display. The graphics card applies it
//! on the way to the screen, so screenshots and recordings stay as they were.
//!
//! A kernel table set this way ends up in `GAMMA_LUT` on atomic drivers
//! (`drm_crtc_legacy_gamma_set` in the kernel), so one call serves both.

use std::{
    cell::RefCell,
    collections::HashMap,
    io,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use smithay::{
    backend::drm::DrmDeviceFd,
    reexports::{
        calloop::{
            RegistrationToken,
            timer::{TimeoutAction, Timer},
        },
        drm::control::{Device, crtc},
        wayland_protocols_wlr::gamma_control::v1::server::zwlr_gamma_control_v1::ZwlrGammaControlV1,
    },
};

use crate::{
    messages::News,
    monitors::Target,
    night::{self, Fade, Night, Table},
    state::State,
};

/// The steps of a fade.
const FRAME: Duration = Duration::from_millis(40);

/// Something that takes a gamma table.
pub trait Lut {
    fn write(&self, table: &Table) -> io::Result<()>;
}

/// What one display is told, and by whom.
pub struct Ramp<Tool> {
    /// The table the display had: that of its color profile.
    base: Table,
    /// A program that holds the display, and the table it gave. It wins.
    tool: Option<(Tool, Option<Table>)>,
    written: Option<Table>,
}

impl<Tool: PartialEq> Ramp<Tool> {
    pub fn new(base: Table) -> Self {
        Self {
            base,
            tool: None,
            written: None,
        }
    }

    /// For the table that was found on a display. Where it holds a tint of
    /// ours, day has to write too.
    pub fn found(read: Table) -> Self {
        let base = base_of(&read);
        Self {
            written: (base != read).then_some(read),
            ..Self::new(base)
        }
    }

    pub fn size(&self) -> usize {
        self.base[0].len()
    }

    /// Writes what belongs on the display. With `anyway` also when it was
    /// written before, because others may have changed it since.
    pub fn apply(&mut self, lut: &impl Lut, kelvin: u16, anyway: bool) -> io::Result<()> {
        let theirs = self.tool.as_ref().and_then(|(_, table)| table.clone());
        let wanted = theirs.unwrap_or_else(|| night::tint(&self.base, kelvin));
        if !anyway && self.written.as_ref() == Some(&wanted) {
            return Ok(());
        }
        // A display nobody has touched and that stays so is left alone.
        if !anyway && self.written.is_none() && wanted == self.base {
            return Ok(());
        }
        lut.write(&wanted)?;
        self.written = Some(wanted);
        Ok(())
    }

    /// Whether the program gets the display. Only one can hold it.
    pub fn take(&mut self, tool: Tool) -> bool {
        if self.tool.is_some() {
            return false;
        }
        self.tool = Some((tool, None));
        true
    }

    pub fn set(&mut self, tool: &Tool, table: Table) {
        if let Some((holder, own)) = &mut self.tool
            && holder == tool
        {
            *own = Some(table);
        }
    }

    /// Returns whether it held the display.
    pub fn release(&mut self, tool: &Tool) -> bool {
        let held = self.tool.as_ref().is_some_and(|(holder, _)| holder == tool);
        if held {
            self.tool = None;
        }
        held
    }

    pub fn holder(&self) -> Option<&Tool> {
        self.tool.as_ref().map(|(holder, _)| holder)
    }

    pub fn restore(&mut self, lut: &impl Lut) {
        if self.written.take().is_some() {
            // Fails while another session has the screen, which then has its own.
            let _ = lut.write(&self.base);
        }
    }
}

/// The profile under what was read. A window manager that was killed leaves its
/// tint on the card, and over a straight line, as a display starts with, that
/// can be told from a color profile.
fn base_of(read: &Table) -> Table {
    let steps = read[0].len() as u32;
    // The line of the kernel, and the one that fills the whole range.
    let lines: [fn(u32, u32) -> u32; 2] = [
        |step, steps| step * 65_536 / steps,
        |step, steps| step * 65_535 / (steps - 1),
    ];
    // Only the last step at first: whole tables for every temperature are slow.
    let top = |table: &Table| -> Table {
        std::array::from_fn(|channel| table[channel].last().copied().into_iter().collect())
    };
    let seen = top(read);
    for line in lines {
        let values = (0..steps).map(|step| line(step, steps) as u16);
        let values: Vec<u16> = values.collect();
        let straight: Table = std::array::from_fn(|_| values.clone());
        let end = top(&straight);
        let left =
            |kelvin| night::tint(&end, kelvin) == seen && night::tint(&straight, kelvin) == *read;
        if (1000..night::DAY).any(left) {
            return straight;
        }
    }
    read.clone()
}

/// The table of one screen output of the graphics card.
struct Crtc {
    card: DrmDeviceFd,
    crtc: crtc::Handle,
}

impl Crtc {
    fn read(&self) -> Option<Table> {
        let size = self.card.get_crtc(self.crtc).ok()?.gamma_length() as usize;
        if size < 2 {
            return None;
        }
        let [mut red, mut green, mut blue] = std::array::from_fn(|_| vec![0; size]);
        self.card
            .get_gamma(self.crtc, &mut red, &mut green, &mut blue)
            .ok()?;
        Some([red, green, blue])
    }
}

impl Lut for Crtc {
    fn write(&self, [red, green, blue]: &Table) -> io::Result<()> {
        self.card.set_gamma(self.crtc, red, green, blue)
    }
}

pub struct Gamma {
    lut: Crtc,
    pub ramp: Ramp<ZwlrGammaControlV1>,
    /// The screen was off, away or changed since the table was written.
    pub stale: bool,
    failed: bool,
}

impl Gamma {
    /// `None` when this display has no table.
    pub fn new(card: DrmDeviceFd, crtc: crtc::Handle) -> Option<Self> {
        let lut = Crtc { card, crtc };
        let ramp = Ramp::found(lut.read()?);
        Some(Self {
            lut,
            ramp,
            stale: true,
            failed: false,
        })
    }

    pub fn apply(&mut self, kelvin: u16) {
        // A table that is all day is not worth writing again.
        let anyway = std::mem::take(&mut self.stale) && self.ramp.written.is_some();
        match self.ramp.apply(&self.lut, kelvin, anyway) {
            Ok(()) => self.failed = false,
            Err(error) => {
                if !std::mem::replace(&mut self.failed, true) {
                    eprintln!("The colors of a display did not change: {error}");
                }
                self.stale = true;
            }
        }
    }
}

impl Drop for Gamma {
    fn drop(&mut self) {
        self.ramp.restore(&self.lut);
    }
}

#[derive(Default)]
pub struct Tint {
    night: Night,
    fade: Fade,
    /// What the schedule asked for last, and when it was asked.
    wanted: Option<(u16, Instant)>,
    preview_since: Option<Instant>,
    timer: Option<RegistrationToken>,
}

impl Tint {
    /// The temperature that the displays have now.
    pub fn kelvin(&self) -> u16 {
        self.fade.shown
    }

    fn hear(&mut self, night: Night) {
        self.preview_since = night.preview.map(|_| Instant::now());
        self.night = night;
        self.wanted = None;
    }

    /// The temperature to show at this moment.
    fn step(&mut self, clock: i64, now: Instant, animate: bool) -> u16 {
        if self
            .preview_since
            .is_some_and(|since| now.saturating_duration_since(since) >= night::PREVIEW)
        {
            self.night.preview = None;
            self.preview_since = None;
            self.wanted = None;
        }
        // Reading the time zone during every step of a fade would be waste.
        let recent = |(_, at): &(u16, Instant)| now.saturating_duration_since(*at) < FRAME * 25;
        let wanted = match self.wanted.filter(recent) {
            Some((wanted, _)) => wanted,
            None => {
                let wanted = night::temperature(&self.night, clock, &local_offset());
                self.wanted = Some((wanted, now));
                wanted
            }
        };
        // A hand on the slider sees its effect at once.
        self.fade
            .step(wanted, now, animate && self.night.preview.is_none())
    }

    fn pause(&self) -> Option<Duration> {
        if self.fade.moving() {
            return Some(FRAME);
        }
        night::look_again(&self.night, self.fade.shown)
    }
}

/// What the clock of this computer adds to UTC. Asked anew each time, so a
/// changed time zone is noticed.
fn local_offset() -> impl Fn(i64) -> i64 {
    let known: RefCell<HashMap<i64, i64>> = RefCell::default();
    move |utc| {
        let quarter = utc.div_euclid(900);
        *known
            .borrow_mut()
            .entry(quarter)
            .or_insert_with(|| crate::zone_files::offset(None, utc).unwrap_or(0))
    }
}

fn clock() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs() as i64)
}

impl State {
    /// Takes what the shell chose, and answers which displays cannot do it.
    pub fn set_night(&mut self, night: Night) -> News {
        self.tint.hear(night);
        self.tint_now();
        let unable = self.monitors.iter().filter(|monitor| {
            !matches!(&monitor.target, Target::Hardware(surface) if surface.gamma.is_some())
        });
        News::Tint {
            unable: unable.map(|monitor| monitor.output.name()).collect(),
        }
    }

    /// Writes the tables that are due and plans the next time.
    pub fn tint_now(&mut self) {
        let kelvin = self.tint.step(clock(), Instant::now(), crate::motion::on());
        for monitor in &mut self.monitors {
            if let Target::Hardware(surface) = &mut monitor.target
                && let Some(gamma) = &mut surface.gamma
            {
                gamma.apply(kelvin);
            }
        }
        if let Some(timer) = self.tint.timer.take() {
            self.handle.remove(timer);
        }
        let Some(pause) = self.tint.pause() else {
            return;
        };
        let added = self
            .handle
            .insert_source(Timer::from_duration(pause), |_, _, state| {
                // It is gone after this, so it must not be removed again.
                state.tint.timer = None;
                state.tint_now();
                TimeoutAction::Drop
            });
        match added {
            Ok(timer) => self.tint.timer = Some(timer),
            Err(error) => eprintln!("Night light does not follow the clock: {error}"),
        }
    }

    /// Writes every table again, after the screens were away.
    pub fn retint(&mut self) {
        for monitor in &mut self.monitors {
            if let Target::Hardware(surface) = &mut monitor.target
                && let Some(gamma) = &mut surface.gamma
            {
                gamma.stale = true;
            }
        }
        self.tint.wanted = None;
        self.tint_now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A display that remembers what was written to it.
    #[derive(Default)]
    struct StandIn(RefCell<Vec<Table>>);

    impl Lut for StandIn {
        fn write(&self, table: &Table) -> io::Result<()> {
            self.0.borrow_mut().push(table.clone());
            Ok(())
        }
    }

    impl StandIn {
        fn written(&self) -> usize {
            self.0.borrow().len()
        }

        fn last(&self) -> Table {
            self.0.borrow().last().cloned().unwrap()
        }
    }

    fn profile() -> Table {
        std::array::from_fn(|_| (0..4).map(|step| step * 20_000).collect())
    }

    #[test]
    fn a_display_gets_the_tint_and_its_own_table_back() {
        let (display, mut ramp) = (StandIn::default(), Ramp::<u8>::new(profile()));
        ramp.apply(&display, night::DAY, false).unwrap();
        assert_eq!(display.written(), 0, "day changes nothing");
        ramp.apply(&display, 3000, false).unwrap();
        ramp.apply(&display, 3000, false).unwrap();
        assert_eq!(display.written(), 1);
        assert_eq!(display.last(), night::tint(&profile(), 3000));
        // After sleep or another session it is written again.
        ramp.apply(&display, 3000, true).unwrap();
        assert_eq!(display.written(), 2);
        ramp.restore(&display);
        assert_eq!(display.last(), profile());
        ramp.restore(&display);
        assert_eq!(display.written(), 3, "only once");
    }

    #[test]
    fn a_tint_that_was_left_behind_is_not_taken_for_the_profile() {
        let line: Table = std::array::from_fn(|_| (0..256).map(|step| step << 8).collect());
        let display = StandIn::default();
        let mut ramp = Ramp::<u8>::found(night::tint(&line, 3000));
        ramp.apply(&display, night::DAY, false).unwrap();
        assert_eq!(display.last(), line);
        // A table that is no straight line is a profile, and stays.
        let mut curve = line;
        curve[1][100] += 40;
        let mut ramp = Ramp::<u8>::found(curve);
        ramp.apply(&display, night::DAY, false).unwrap();
        assert_eq!(display.written(), 1);
    }

    #[test]
    fn a_program_that_holds_a_display_wins_until_it_lets_go() {
        let (display, mut ramp) = (StandIn::default(), Ramp::<u8>::new(profile()));
        ramp.apply(&display, 3000, false).unwrap();
        assert!(ramp.take(1));
        assert!(!ramp.take(2), "one at a time");
        // Ours stays until it has something to say.
        ramp.apply(&display, 3000, false).unwrap();
        assert_eq!(display.written(), 1);
        let theirs: Table = std::array::from_fn(|_| vec![7; 4]);
        ramp.set(&2, profile());
        ramp.set(&1, theirs.clone());
        ramp.apply(&display, 3000, false).unwrap();
        assert_eq!(display.last(), theirs);
        ramp.apply(&display, 4000, false).unwrap();
        assert_eq!(display.written(), 2);
        assert!(!ramp.release(&2));
        assert!(ramp.release(&1));
        ramp.apply(&display, 4000, false).unwrap();
        assert_eq!(display.last(), night::tint(&profile(), 4000));
    }

    #[test]
    fn a_press_fades_on_the_displays_and_a_preview_ends_by_itself() {
        let start = Instant::now();
        let mut tint = Tint::default();
        tint.hear(Night {
            on: true,
            preview: Some(3000),
            ..Night::default()
        });
        assert_eq!(tint.step(0, start, true), 3000);
        assert_eq!(tint.pause(), Some(night::PREVIEW));
        // Nobody renewed it, and it is day.
        tint.night.on = false;
        let later = start + night::PREVIEW + Duration::from_secs(1);
        assert_eq!(tint.step(0, later, true), 3000, "on the way back");
        assert_eq!(tint.pause(), Some(FRAME));
        assert_eq!(tint.step(0, later + Duration::from_secs(1), true), 6500);
        assert_eq!(tint.pause(), None, "nothing moves and nothing wakes");
    }
}
