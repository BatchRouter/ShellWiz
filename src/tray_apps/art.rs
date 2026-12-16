//! Explorer's cached artwork can decorate names already discovered by UI Automation.

use std::{io::Cursor, path::Path, ptr::null_mut};

use eframe::egui::{Color32, ColorImage};
use windows_sys::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_ENUMERATE_SUB_KEYS, KEY_QUERY_VALUE, REG_ROUTINE_FLAGS,
    REG_SAM_FLAGS, RRF_NOEXPAND, RRF_RT_REG_BINARY, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows_sys::core::{PCWSTR, w};

const CACHE: PCWSTR = w!("Control Panel\\NotifyIconSettings");
const MAX_CACHE_ENTRIES: u32 = 4096;
const MAX_LIVE_ITEMS: usize = 256;
const MAX_TEXT_UNITS: usize = 2048;
const MAX_SNAPSHOT_BYTES: usize = 256 * 1024;
const MAX_IMAGE_EDGE: u32 = 256;
const STATUS_SEPARATORS: [&str; 6] = [" - ", " – ", " — ", ": ", " (", " ["];

#[derive(Clone, Default)]
pub(super) struct Artwork {
    pub image: Option<ColorImage>,
    pub sunset_id: Option<&'static str>,
}

pub(super) fn icons(names: &[String]) -> Vec<Artwork> {
    let mut icons = vec![Artwork::default(); names.len()];
    if names.is_empty() || names.len() > MAX_LIVE_ITEMS {
        return icons;
    }
    let Some(cache) = RegistryKey::open(
        HKEY_CURRENT_USER,
        CACHE,
        KEY_ENUMERATE_SUB_KEYS | KEY_QUERY_VALUE,
    ) else {
        return icons;
    };
    let Some(entries) = cache_entries(&cache) else {
        return icons;
    };

    let mut bytes = vec![0; MAX_SNAPSHOT_BYTES];
    let native = matches(names, &entries, Strength::Executable);
    let known = matches(names, &entries, Strength::TooltipExact);
    for ((icon, matched), exact) in icons.iter_mut().zip(native).zip(known) {
        icon.sunset_id = exact.and_then(|index| entries[index].sunset_id);
        if let Some(index) = matched {
            let key = entries[index].key.as_ptr();
            icon.image = cache
                .read_value(key, w!("IconSnapshot"), RRF_RT_REG_BINARY, &mut bytes)
                .and_then(decode_snapshot);
        }
    }
    icons
}

struct RegistryKey(HKEY);

impl RegistryKey {
    fn open(parent: HKEY, path: PCWSTR, access: REG_SAM_FLAGS) -> Option<Self> {
        let mut key = null_mut();
        let status = unsafe { RegOpenKeyExW(parent, path, 0, access, &mut key) };
        (status == ERROR_SUCCESS).then(|| Self(key))
    }

    fn read_value<'a>(
        &self,
        subkey: PCWSTR,
        value: PCWSTR,
        flags: REG_ROUTINE_FLAGS,
        bytes: &'a mut [u8],
    ) -> Option<&'a [u8]> {
        let mut len = bytes.len() as u32;
        let status = unsafe {
            RegGetValueW(
                self.0,
                subkey,
                value,
                flags,
                null_mut(),
                bytes.as_mut_ptr().cast(),
                &mut len,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        bytes.get(..len as usize)
    }

    fn text(&self, value: PCWSTR) -> Option<String> {
        let mut bytes = [0; MAX_TEXT_UNITS * 2];
        let bytes = self.read_value(
            std::ptr::null(),
            value,
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
            &mut bytes,
        )?;
        let (units, remainder) = bytes.as_chunks::<2>();
        if !remainder.is_empty() {
            return None;
        }
        let units: Vec<_> = units
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|unit| *unit != 0)
            .collect();
        String::from_utf16(&units).ok()
    }
}

impl Drop for RegistryKey {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

struct CacheEntry {
    key: Vec<u16>,
    tooltip: Option<Name>,
    executable: Option<String>,
    sunset_id: Option<&'static str>,
}

fn cache_entries(cache: &RegistryKey) -> Option<Vec<CacheEntry>> {
    let mut entries = Vec::new();
    let mut name = [0u16; 256];
    for index in 0..=MAX_CACHE_ENTRIES {
        let mut len = name.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                cache.0,
                index,
                name.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            return Some(entries);
        }
        // A partial enumeration cannot establish that a match is unique.
        if status != ERROR_SUCCESS || index == MAX_CACHE_ENTRIES {
            return None;
        }
        *name.get_mut(len as usize)? = 0;
        if let Some(key) = RegistryKey::open(cache.0, name.as_ptr(), KEY_QUERY_VALUE) {
            let tooltip = key
                .text(w!("InitialTooltip"))
                .and_then(|text| Name::new(&text));
            let target = key.text(w!("ExecutablePath"));
            let executable = target.as_deref().and_then(executable_stem);
            let sunset_id = key
                .text(w!("AppUserModelId"))
                .as_deref()
                .and_then(wiz_icons::identity::app)
                .or_else(|| {
                    target
                        .as_deref()
                        .filter(|_| executable.is_some())
                        .and_then(wiz_icons::identity::app)
                });
            if tooltip.is_some() || executable.is_some() {
                entries.push(CacheEntry {
                    key: name[..=len as usize].to_vec(),
                    tooltip,
                    executable,
                    sunset_id,
                });
            }
        }
    }
    None
}

struct Name {
    full: String,
    first_line: String,
}

impl Name {
    fn new(text: &str) -> Option<Self> {
        if text.len() > MAX_TEXT_UNITS * 4 {
            return None;
        }
        let first = text
            .split(['\n', '\r', '\u{2028}', '\u{2029}'])
            .map(str::trim)
            .find(|line| !line.is_empty())?;
        Some(Self {
            full: normalize(text),
            first_line: normalize(first),
        })
    }

    fn executable_alias(&self) -> Option<String> {
        let title_end = STATUS_SEPARATORS
            .iter()
            .copied()
            .filter_map(|separator| self.first_line.find(separator))
            .min()
            .unwrap_or(self.first_line.len());
        compact_executable_alias(&self.first_line[..title_end])
    }
}

fn normalize(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn compact_executable_alias(name: &str) -> Option<String> {
    let alias: String = name
        .chars()
        .filter(|&ch| !matches!(ch, ' ' | '_' | '-'))
        .collect();
    (alias.chars().count() >= 3).then_some(alias)
}

fn executable_stem(text: &str) -> Option<String> {
    let path = Path::new(text.trim().trim_matches('"'));
    if !path.extension()?.to_str()?.eq_ignore_ascii_case("exe") {
        return None;
    }
    compact_executable_alias(&normalize(path.file_stem()?.to_str()?))
}

fn has_status(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix).is_some_and(|suffix| {
        prefix.chars().count() >= 3
            && STATUS_SEPARATORS
                .iter()
                .copied()
                .any(|separator| suffix.starts_with(separator))
    })
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Strength {
    Executable,
    TooltipPrefix,
    TooltipFirstLine,
    TooltipExact,
}

impl CacheEntry {
    fn strength(&self, name: &Name, executable_alias: Option<&str>) -> Option<Strength> {
        if let Some(tooltip) = &self.tooltip {
            if tooltip.full == name.full {
                return Some(Strength::TooltipExact);
            }
            if tooltip.first_line == name.first_line {
                return Some(Strength::TooltipFirstLine);
            }
            if has_status(&name.first_line, &tooltip.first_line)
                || has_status(&tooltip.first_line, &name.first_line)
            {
                return Some(Strength::TooltipPrefix);
            }
        }
        self.executable
            .as_deref()
            .filter(|stem| Some(*stem) == executable_alias)
            .map(|_| Strength::Executable)
    }
}

#[derive(Clone, Copy)]
struct BestMatch {
    strength: Strength,
    index: Option<usize>,
}

fn record_match(best: &mut Option<BestMatch>, strength: Strength, index: usize) {
    match best {
        Some(best) if best.strength > strength => {}
        Some(best) if best.strength == strength => best.index = None,
        _ => {
            *best = Some(BestMatch {
                strength,
                index: Some(index),
            })
        }
    }
}

fn matches(names: &[String], entries: &[CacheEntry], minimum: Strength) -> Vec<Option<usize>> {
    let mut claims = vec![None; entries.len()];
    let mut selected = Vec::with_capacity(names.len());
    for (row, name) in names.iter().enumerate() {
        let mut best = None;
        if let Some(name) = Name::new(name) {
            let alias = name.executable_alias();
            for (index, entry) in entries.iter().enumerate() {
                if let Some(strength) = entry.strength(&name, alias.as_deref())
                    && strength >= minimum
                {
                    record_match(&mut best, strength, index);
                }
            }
        }
        let index = best.and_then(|best| {
            let index = best.index?;
            record_match(&mut claims[index], best.strength, row);
            Some(index)
        });
        selected.push(index);
    }

    // A cached entry may have several plausible live names. Keep a unique strongest claim.
    for (row, index) in selected.iter_mut().enumerate() {
        if index.is_some_and(|index| claims[index].and_then(|claim| claim.index) != Some(row)) {
            *index = None;
        }
    }
    selected
}

fn decode_snapshot(bytes: &[u8]) -> Option<ColorImage> {
    if bytes.len() > MAX_SNAPSHOT_BYTES {
        return None;
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_EDGE);
    limits.max_image_height = Some(MAX_IMAGE_EDGE);
    limits.max_alloc = Some(2 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?.into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let mut rgba = image.into_raw();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let [r, g, b, a] = *pixel;
        *pixel = Color32::from_rgba_unmultiplied(r, g, b, a).to_array();
    }
    crate::tasks::icon_texture(rgba, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(tooltip: &str, executable: &str) -> CacheEntry {
        CacheEntry {
            key: Vec::new(),
            tooltip: Name::new(tooltip),
            executable: executable_stem(executable),
            sunset_id: wiz_icons::identity::app(executable),
        }
    }

    fn names<const N: usize>(names: [&str; N]) -> [String; N] {
        names.map(String::from)
    }

    fn native_matches(names: &[String], entries: &[CacheEntry]) -> Vec<Option<usize>> {
        matches(names, entries, Strength::Executable)
    }

    #[test]
    fn themed_identity_requires_a_unique_exact_tooltip_and_known_target() {
        let entries = [
            entry("Editor", "notepad.exe"),
            entry("Notepad", "unrelated.exe"),
        ];
        let selected = matches(
            &names(["Editor", "Editor - Status", "Notepad"]),
            &entries,
            Strength::TooltipExact,
        );
        let ids = selected
            .into_iter()
            .map(|index| index.and_then(|i| entries[i].sunset_id));
        assert!(ids.eq([Some("notepad"), None, None]));
    }

    #[test]
    fn cache_matches_live_labels_in_order() {
        let entries = [
            entry("Old application", ""),
            entry("Backup", ""),
            entry("Status Monitor\nStarting", ""),
            entry("", r#""C:\Tools\Chat_Desk.EXE""#),
            entry("Notebook", ""),
        ];
        assert_eq!(
            native_matches(
                &names([
                    " chat desk (signed in) ",
                    "Backup - Up to date",
                    "NOTEBOOK",
                    "unknown application",
                    "\nSTATUS  MONITOR\r\nAll clear",
                    "",
                ]),
                &entries,
            ),
            [Some(3), Some(1), Some(4), None, Some(2), None],
        );
    }

    #[test]
    fn exact_tooltip_beats_weak_aliases() {
        let entries = [
            entry("Drive", ""),
            entry("Drive (Ready)", ""),
            entry("", "drive.exe"),
        ];
        assert_eq!(
            native_matches(&names(["Drive (Ready)"]), &entries),
            [Some(1)]
        );
        assert_eq!(
            native_matches(&names(["Drive", "Drive - Busy"]), &entries),
            [Some(0), None]
        );
        assert_eq!(
            native_matches(&names(["DriveManager", "Drive Manager"]), &entries),
            [None, None]
        );
    }

    #[test]
    fn ambiguous_entries_and_live_claims_fall_back() {
        let entries = [entry("Cloud", "first.exe"), entry(" cloud ", "second.exe")];
        assert_eq!(native_matches(&names(["Cloud"]), &entries), [None]);
        assert_eq!(
            native_matches(&names(["Cloud - Syncing", "Cloud - Ready"]), &entries[..1]),
            [None, None]
        );
        assert_eq!(native_matches(&names(["Cloud (ready)"]), &entries), [None]);
    }

    fn snapshot(width: u32, pixel: [u8; 4]) -> Vec<u8> {
        use image::ImageEncoder as _;
        let mut bytes = Vec::new();
        let pixels = pixel.repeat(width as usize);
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&pixels, width, 1, image::ExtendedColorType::Rgba8)
            .unwrap();
        bytes
    }

    #[test]
    fn snapshots_preserve_alpha_and_reject_invalid_images() {
        let png = snapshot(1, [9, 100, 240, 128]);
        let icon = decode_snapshot(&png).unwrap();
        assert_eq!(icon.size, [1, 1]);
        assert_eq!(
            icon.pixels,
            [Color32::from_rgba_unmultiplied(9, 100, 240, 128)]
        );
        assert!(decode_snapshot(b"not a PNG").is_none());
        assert!(decode_snapshot(&snapshot(1, [255, 255, 255, 0])).is_none());
        assert!(decode_snapshot(&snapshot(MAX_IMAGE_EDGE + 1, [0, 0, 0, 255])).is_none());
        assert!(decode_snapshot(&vec![0; MAX_SNAPSHOT_BYTES + 1]).is_none());
    }
}
