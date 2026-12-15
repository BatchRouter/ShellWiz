//! Shared services for ShellWiz and its installer.
pub mod catalog;
pub mod signin;
pub use filewiz::{files, ops_probe};
pub use keywiz;
mod logo_pixels;

pub mod native {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::UI::HiDpi::*;

    pub fn hwnd(frame: &impl HasWindowHandle) -> isize {
        match frame.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            _ => 0,
        }
    }

    pub fn init_dpi() {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    }
}

pub fn configure_ui(context: &eframe::egui::Context, isolated: bool) {
    if isolated {
        wiz_ui::configure_product_local(context, wiz_ui::Product::ShellWiz);
    } else {
        wiz_ui::configure_product(context, wiz_ui::Product::ShellWiz);
    }
}

pub fn log(message: &str) {
    use std::io::Write;
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let path = std::env::temp_dir().join("ShellWiz-prototype.log");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let mut time = SYSTEMTIME::default();
        unsafe { GetLocalTime(&mut time) };
        let line = format!(
            "{:02}:{:02}:{:02}  [{}] {}\n",
            time.wHour,
            time.wMinute,
            time.wSecond,
            std::process::id(),
            message
        );
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn save_screenshot(path: &str, image: &eframe::egui::ColorImage) -> std::io::Result<()> {
    std::fs::create_dir_all("evidence")?;
    let f = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(
        std::io::BufWriter::new(f),
        image.width() as u32,
        image.height() as u32,
    );
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().map_err(std::io::Error::other)?;
    let bytes = image
        .pixels
        .iter()
        .flat_map(|x| x.to_array())
        .collect::<Vec<_>>();
    w.write_image_data(&bytes).map_err(std::io::Error::other)?;
    w.finish().map_err(std::io::Error::other)
}

pub fn desktop_icon() -> eframe::egui::IconData {
    eframe::egui::IconData {
        rgba: logo_pixels::pixels(),
        width: 64,
        height: 64,
    }
}
