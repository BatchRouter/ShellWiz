use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use eframe::egui::ColorImage;
use windows::Win32::Foundation::SIZE;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
};
use windows::core::PCWSTR;
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DIBSECTION,
    DeleteDC, DeleteObject, GdiFlush, GetDIBits, GetObjectW, HBITMAP,
};
use windows_sys::Win32::Storage::Packaging::Appx::GetPackagesByPackageFamily;

const PREFIX: &str = "shell:AppsFolder\\";
const ICON_SIZE: i32 = 64;
const MAX_BITMAP_SIZE: i32 = 256;

/// Shared frame hosts sometimes expose neither a child executable nor an
/// HICON. Read the identity from the frame, never from a document title.
pub fn frame_path(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<PathBuf> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::PropertiesSystem::{
        IPropertyStore, SHGetPropertyStoreForWindow,
    };

    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .ok()?;
    let _apartment = Apartment;
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(HWND(hwnd)) }.ok()?;
    path_from_id(&app_user_model_id(&store)?)
}

pub fn app_user_model_id(
    store: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore,
) -> Option<String> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
    use windows::Win32::System::Com::StructuredStorage::{PropVariantClear, PropVariantToString};

    let mut value = unsafe { store.GetValue(&PKEY_AppUserModel_ID) }.ok()?;
    let mut text = [0u16; 257];
    let converted = unsafe { PropVariantToString(&value, &mut text) };
    let _ = unsafe { PropVariantClear(&mut value) };
    converted.ok()?;
    let end = text.iter().position(|&x| x == 0)?;
    let id = String::from_utf16(&text[..end]).ok()?;
    (!id.is_empty()).then_some(id)
}

pub fn path_from_id(id: &str) -> Option<PathBuf> {
    let path = PathBuf::from(format!("{PREFIX}{id}"));
    packaged_address(&path)?;
    Some(path)
}

/// Looks up the icon for a packaged app registered for the current Windows user.
/// Run on a background thread. The call balances its own STA initialization.
pub fn load(path: &Path) -> Option<ColorImage> {
    let (address, family) = packaged_address(path)?;
    if !installed_family(family) {
        return None;
    }

    if unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_err() {
        return None;
    }
    let _apartment = Apartment;
    let address: Vec<_> = address.encode_utf16().chain([0]).collect();
    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(address.as_ptr()), None) }.ok()?;
    let size = SIZE {
        cx: ICON_SIZE,
        cy: ICON_SIZE,
    };
    // Let high-resolution assets reach our downsampler before falling back to
    // the Shell's requested-size bitmap.
    [SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY]
        .into_iter()
        .find_map(|flags| {
            let bitmap = unsafe { factory.GetImage(size, flags) }.ok()?;
            OwnedBitmap(bitmap.0).image()
        })
}

fn packaged_address(path: &Path) -> Option<(&str, &str)> {
    let address = path.to_str()?;
    let id = address.strip_prefix(PREFIX)?;
    let (family, app) = id.split_once('!')?;
    let valid_part = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
    };
    (id.len() <= 256 && valid_part(family) && valid_part(app)).then_some((address, family))
}

fn installed_family(family: &str) -> bool {
    let family: Vec<_> = family.encode_utf16().chain([0]).collect();
    let mut count = 0;
    let mut length = 0;
    let status = unsafe {
        GetPackagesByPackageFamily(
            family.as_ptr(),
            &mut count,
            null_mut(),
            &mut length,
            null_mut(),
        )
    };
    matches!(status, ERROR_INSUFFICIENT_BUFFER | ERROR_SUCCESS) && count != 0
}

struct Apartment;

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct OwnedBitmap(HBITMAP);

impl Drop for OwnedBitmap {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DeleteObject(self.0) };
        }
    }
}

impl OwnedBitmap {
    fn image(&self) -> Option<ColorImage> {
        let mut info = DIBSECTION::default();
        let bytes = unsafe {
            GetObjectW(
                self.0,
                size_of::<DIBSECTION>() as i32,
                (&mut info as *mut DIBSECTION).cast(),
            )
        } as usize;
        if bytes < size_of::<BITMAP>() {
            return None;
        }
        let width = info.dsBm.bmWidth;
        let height = info.dsBm.bmHeight.checked_abs()?;
        if !(1..=MAX_BITMAP_SIZE).contains(&width) || !(1..=MAX_BITMAP_SIZE).contains(&height) {
            return None;
        }
        let row_bytes = width as usize * 4;
        let pixel_bytes = row_bytes * height as usize;
        let pixels = if bytes == size_of::<DIBSECTION>()
            && info.dsBm.bmBitsPixel == 32
            && info.dsBmih.biCompression == BI_RGB
            && info.dsBm.bmWidthBytes as usize == row_bytes
            && !info.dsBm.bmBits.is_null()
        {
            // Read a native BGRA DIB directly so GDI conversion cannot discard its alpha.
            unsafe { GdiFlush() };
            let source =
                unsafe { std::slice::from_raw_parts(info.dsBm.bmBits.cast::<u8>(), pixel_bytes) };
            if info.dsBmih.biHeight < 0 {
                source.to_vec()
            } else {
                source
                    .chunks_exact(row_bytes)
                    .rev()
                    .flatten()
                    .copied()
                    .collect()
            }
        } else {
            self.read_dib(width, height, pixel_bytes)?
        };
        texture(
            pixels,
            [width as usize, height as usize],
            info.dsBm.bmBitsPixel == 32,
        )
    }

    fn read_dib(&self, width: i32, height: i32, pixel_bytes: usize) -> Option<Vec<u8>> {
        let dc = unsafe { CreateCompatibleDC(null_mut()) };
        if dc.is_null() {
            return None;
        }
        let mut format = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; pixel_bytes];
        let copied = unsafe {
            GetDIBits(
                dc,
                self.0,
                0,
                height as u32,
                pixels.as_mut_ptr().cast(),
                &mut format,
                DIB_RGB_COLORS,
            )
        };
        unsafe { DeleteDC(dc) };
        (copied == height).then_some(pixels)
    }
}

fn texture(mut bgra: Vec<u8>, size: [usize; 2], has_alpha: bool) -> Option<ColorImage> {
    if !has_alpha {
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel[3] = 255;
        }
    }
    if bgra
        .as_chunks::<4>()
        .0
        .iter()
        .all(|pixel| *pixel == [0, 0, 0, 255])
    {
        return None;
    }

    // Shell bitmaps typically use premultiplied BGRA. Detect straight alpha
    // when a visible channel exceeds alpha and normalize it before upload.
    let straight = bgra.as_chunks::<4>().0.iter().any(|pixel| {
        let alpha = pixel[3];
        alpha != 0 && pixel[..3].iter().any(|channel| *channel > alpha)
    });
    for pixel in bgra.as_chunks_mut::<4>().0 {
        let alpha = pixel[3];
        pixel.swap(0, 2);
        for channel in &mut pixel[..3] {
            *channel = if straight {
                ((u16::from(*channel) * u16::from(alpha) + 127) / 255) as u8
            } else {
                (*channel).min(alpha)
            };
        }
    }
    crate::tasks::icon_texture(bgra, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_app_id_in_apps_folder_is_accepted() {
        assert_eq!(
            packaged_address(Path::new(r"shell:AppsFolder\Package.Name_123!App"))
                .map(|(_, family)| family),
            Some("Package.Name_123")
        );
        for input in [
            "https://example.invalid/Package!App",
            r"shell:AppsFolder\!App",
            r"shell:AppsFolder\Package!",
            r"shell:AppsFolder\Package!App!Extra",
            r"shell:AppsFolder\Package!App\..",
        ] {
            assert!(packaged_address(Path::new(input)).is_none());
        }
    }

    #[test]
    fn alpha_is_preserved_and_blank_tiles_are_discarded() {
        assert!(texture(vec![0, 0, 0, 0], [1, 1], true).is_none());
        assert!(texture(vec![0, 0, 0, 0], [1, 1], false).is_none());
        let image = texture(vec![0, 0, 96, 128, 9, 8, 7, 0], [2, 1], true).unwrap();
        assert_eq!(image.pixels[0].to_array(), [96, 0, 0, 128]);
        assert_eq!(image.pixels[1].to_array(), [0, 0, 0, 0]);
        let straight = texture(vec![0, 0, 240, 128], [1, 1], true).unwrap();
        assert_eq!(straight.pixels[0].to_array(), [120, 0, 0, 128]);
    }
}
