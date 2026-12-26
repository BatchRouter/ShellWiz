//! Night light on Windows, through the gamma ramp of each display.
//!
//! Microsoft's page of `SetDeviceGammaRamp` says that it refuses ramps that
//! make the screen hard to read, sometimes by returning TRUE without doing
//! anything, that it has no defined behavior in HDR, and that the ramp is reset
//! on most display events. So every ramp is read back and written again, HDR
//! displays are left alone, and so is everything while the system's own night
//! light is on. The limit is not in Microsoft's page: without a registry value,
//! an entry may be at most 32768 away from a straight line, which the warmest
//! slider value stays inside of.
use crate::night::{self, Fade, Night, Table};
use std::{
    collections::HashMap,
    path::PathBuf,
    ptr::null,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Devices::Display::{
        DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO,
        DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
        DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QDC_ONLY_ACTIVE_PATHS,
        QueryDisplayConfig,
    },
    Foundation::ERROR_SUCCESS,
    Globalization::ucal_getDefaultTimeZone,
    Graphics::Gdi::{CreateDCW, DeleteDC},
    System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW},
    UI::ColorSystem::{GetDeviceGammaRamp, SetDeviceGammaRamp},
};

const SYSTEM_ON: &str = "The night light of the system is on, so this one stays off.";
const HDR: &str = "A display shows high dynamic range, so its colors stay as they are.";
const CANNOT: &str = "This display cannot change its colors.";
const ZONES: &str = include_str!("../../assets/zone.tab");

pub fn available() -> bool {
    true
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn text(wide: &[u16]) -> String {
    let end = wide
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(wide.len());
    String::from_utf16_lossy(&wide[..end])
}

pub fn place() -> Option<(f64, f64)> {
    let mut name = [0_u16; 128];
    let mut status = 0;
    // SAFETY: the room is as long as said.
    let length =
        unsafe { ucal_getDefaultTimeZone(name.as_mut_ptr(), name.len() as i32, &mut status) };
    if status > 0 || length <= 0 {
        return None;
    }
    let zone = text(&name);
    // Windows still uses some names from before.
    let zone = match zone.as_str() {
        "Asia/Calcutta" => "Asia/Kolkata",
        "Asia/Saigon" => "Asia/Ho_Chi_Minh",
        "Asia/Katmandu" => "Asia/Kathmandu",
        "Asia/Rangoon" => "Asia/Yangon",
        "Europe/Kiev" => "Europe/Kyiv",
        "America/Buenos_Aires" => "America/Argentina/Buenos_Aires",
        "America/Indianapolis" => "America/Indiana/Indianapolis",
        other => other,
    };
    crate::zone_table::find(ZONES, zone)
}

/// The system keeps this in a form that is not documented: byte 18 says
/// whether its night light is on. Anything else counts as off.
// Not yet tried on a Windows computer.
fn system_night_light() -> bool {
    let key = wide(concat!(
        r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\",
        r"default$windows.data.bluelightreduction.bluelightreductionstate\",
        "windows.data.bluelightreduction.bluelightreductionstate"
    ));
    let value = wide("Data");
    let mut data = [0_u8; 256];
    let mut size = data.len() as u32;
    // SAFETY: the room is as long as said.
    let answer = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_BINARY,
            std::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    answer == ERROR_SUCCESS && size > 18 && data[18] == 0x15
}

/// Whether each active display, by name such as `\\.\DISPLAY1`, shows HDR.
fn displays() -> Vec<(String, bool)> {
    let (mut paths, mut modes) = (0, 0);
    // SAFETY: both are one number.
    if unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) }
        != ERROR_SUCCESS
    {
        return Vec::new();
    }
    let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
    let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
    // SAFETY: the lists are as long as said.
    let answer = unsafe {
        QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path.as_mut_ptr(),
            &mut modes,
            mode.as_mut_ptr(),
            std::ptr::null_mut(),
        )
    };
    if answer != ERROR_SUCCESS {
        return Vec::new();
    }
    let found = path.iter().take(paths as usize).filter_map(|path| {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        source.header.size = size_of_val(&source) as u32;
        source.header.adapterId = path.sourceInfo.adapterId;
        source.header.id = path.sourceInfo.id;
        // SAFETY: the header names its own kind and size.
        if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 {
            return None;
        }
        let mut color = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
        color.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        color.header.size = size_of_val(&color) as u32;
        color.header.adapterId = path.targetInfo.adapterId;
        color.header.id = path.targetInfo.id;
        // SAFETY: as above.
        let known = unsafe { DisplayConfigGetDeviceInfo(&mut color.header) } == 0;
        // Bit 1 is "advanced color enabled".
        let hdr = known && unsafe { color.Anonymous.value } & 2 != 0;
        Some((text(&source.viewGdiDeviceName), hdr))
    });
    found.collect()
}

type Ramp = [[u16; 256]; 3];

/// What Windows takes without a word.
// The limit belongs to the registry value `GdiIcmGammaRange`, which Microsoft
// does not document. Not yet tried on a Windows computer.
fn allowed(table: &Table) -> Ramp {
    std::array::from_fn(|channel| {
        std::array::from_fn(|step| {
            let line = (step as u32) << 8;
            let value = u32::from(table[channel].get(step).copied().unwrap_or(line as u16));
            value.clamp(line.saturating_sub(32768), (line + 32768).min(65535)) as u16
        })
    })
}

fn table(ramp: &Ramp) -> Table {
    std::array::from_fn(|channel| ramp[channel].to_vec())
}

struct Screen(*mut std::ffi::c_void);

impl Screen {
    fn open(name: &str) -> Option<Self> {
        let (driver, name) = (wide("DISPLAY"), wide(name));
        // SAFETY: both texts end with zero.
        let screen = unsafe { CreateDCW(driver.as_ptr(), name.as_ptr(), null(), null()) };
        (!screen.is_null()).then_some(Self(screen))
    }

    fn read(&self) -> Option<Ramp> {
        let mut ramp = [[0; 256]; 3];
        // SAFETY: the ramp has room for three times 256 values.
        let read = unsafe { GetDeviceGammaRamp(self.0, ramp.as_mut_ptr().cast()) };
        (read != 0).then_some(ramp)
    }

    /// Returns whether the display has it now.
    fn write(&self, ramp: &Ramp) -> bool {
        // SAFETY: as above.
        let set = unsafe { SetDeviceGammaRamp(self.0, ramp.as_ptr().cast()) };
        // Drivers keep fewer bits, so only the coarse part has to match.
        set != 0
            && self.read().is_some_and(|now| {
                let near = |(one, other): (&u16, &u16)| one.abs_diff(*other) <= 512;
                now.iter().flatten().zip(ramp.iter().flatten()).all(near)
            })
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: it was opened by us.
        unsafe { DeleteDC(self.0) };
    }
}

/// The ramp of the color profile, and what was written over it.
#[derive(Clone, Copy, PartialEq)]
struct Held {
    base: Ramp,
    written: Ramp,
}

/// Also read by `restore`, from another thread.
static HELD: Mutex<Option<HashMap<String, Held>>> = Mutex::new(None);
/// The program ends, so nothing may be tinted again. Set while `HELD` is locked.
static OVER: AtomicBool = AtomicBool::new(false);

fn held() -> MutexGuard<'static, Option<HashMap<String, Held>>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Kept on disk while a display is tinted, so that a program that was killed
/// does not take its own tint for the profile the next time.
fn file(name: &str) -> Option<PathBuf> {
    let name: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    Some(shellwiz::settings_dir()?.join(format!("night-{name}.ramp")))
}

fn store(name: &str, held: Option<&Held>) {
    let Some(path) = file(name) else { return };
    let Some(held) = held else {
        let _ = std::fs::remove_file(path);
        return;
    };
    let values = held.base.iter().chain(held.written.iter()).flatten();
    let bytes: Vec<u8> = values.flat_map(|value| value.to_le_bytes()).collect();
    if let Err(error) = crate::looks::save(&path, &bytes) {
        crate::log(&format!("The colors of a display were not kept: {error}"));
    }
}

fn stored(name: &str) -> Option<Held> {
    let bytes = std::fs::read(file(name)?).ok()?;
    if bytes.len() != 2 * size_of::<Ramp>() {
        return None;
    }
    let mut values = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair));
    let mut ramp = || std::array::from_fn(|_| std::array::from_fn(|_| values.next().unwrap_or(0)));
    Some(Held {
        base: ramp(),
        written: ramp(),
    })
}

/// The ramp to tint. What is there now, unless that is what we wrote.
fn base_of(now: Ramp, held: Option<Held>) -> Ramp {
    match held {
        Some(held) if held.written == now => held.base,
        _ => now,
    }
}

pub fn restore() {
    let mut all = held();
    OVER.store(true, Ordering::Release);
    for (name, held) in all.take().unwrap_or_default() {
        if let Some(screen) = Screen::open(&name)
            && screen.write(&held.base)
        {
            store(&name, None);
        }
    }
}

pub fn unable() -> Option<&'static str> {
    None
}

#[derive(Default)]
pub struct Displays {
    fade: Fade,
    unable: Option<&'static str>,
}

impl Displays {
    pub fn unable(&self) -> Option<&'static str> {
        self.unable
    }

    pub fn apply(&mut self, night: &Night, now: i64, animate: bool) -> Option<Duration> {
        let system = system_night_light();
        let wanted = if system {
            night::DAY
        } else {
            night::temperature(night, now, &|utc| {
                crate::zones::offset_of(None, utc).unwrap_or(0)
            })
        };
        let kelvin = self.fade.step(
            wanted,
            Instant::now(),
            animate && night.preview.is_none() && !system,
        );
        let asked = night.on || night.preview.is_some();
        self.unable = (system && asked).then_some(SYSTEM_ON);
        let mut all = held();
        if OVER.load(Ordering::Acquire) {
            return None;
        }
        let all = all.get_or_insert_default();
        for (name, hdr) in displays() {
            if hdr && asked {
                self.unable = self.unable.or(Some(HDR));
            }
            let Some(screen) = Screen::open(&name) else {
                continue;
            };
            let kept = all.get(&name).copied().or_else(|| stored(&name));
            // A display that was never tinted is left alone by day, and an HDR
            // one always is.
            if kept.is_none() && (kelvin >= night::DAY || hdr) {
                continue;
            }
            let Some(current) = screen.read() else {
                self.unable = self.unable.or(asked.then_some(CANNOT));
                continue;
            };
            let base = base_of(current, kept);
            if kelvin >= night::DAY || hdr || system {
                if current != base {
                    screen.write(&base);
                }
                all.remove(&name);
                store(&name, None);
                continue;
            }
            let written = allowed(&night::tint(&table(&base), kelvin));
            let next = Held { base, written };
            if current != written {
                // Kept before the display has it, in case we are stopped.
                store(&name, Some(&next));
                if !screen.write(&written) {
                    self.unable = self.unable.or(Some(CANNOT));
                    screen.write(&base);
                    store(&name, None);
                    continue;
                }
                // The driver rounds, so what it says is what was written.
                let written = screen.read().unwrap_or(written);
                let next = Held { base, written };
                store(&name, Some(&next));
                all.insert(name, next);
            } else {
                // Ours from before a restart, which has to be given back too.
                all.insert(name, next);
            }
        }
        if self.fade.moving() {
            return Some(Duration::from_millis(40));
        }
        night::look_again(night, self.fade.shown).or((!all.is_empty()).then_some(night::PREVIEW))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line() -> Ramp {
        std::array::from_fn(|_| std::array::from_fn(|step| (step as u16) << 8))
    }

    #[test]
    fn what_we_wrote_is_not_taken_for_the_profile() {
        let mut ours = line();
        ours[2][255] = 100;
        let held = Held {
            base: line(),
            written: ours,
        };
        assert!(base_of(ours, Some(held)) == line());
        // Somebody else wrote, so that is the profile now.
        let mut other = line();
        other[0][1] = 7;
        assert!(base_of(other, Some(held)) == other);
    }

    #[test]
    fn the_warmest_tint_stays_within_what_the_system_takes() {
        let warm = night::tint(&table(&line()), crate::night_light::WARMEST);
        assert!(table(&allowed(&warm)) == warm);
        let black = table(&[[0; 256]; 3]);
        assert_eq!(allowed(&black)[0][255], 65280 - 32768);
    }
}
