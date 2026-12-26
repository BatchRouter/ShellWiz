//! The person's own picture. Microsoft documents this for packaged apps and
//! says nothing about others, so no picture is an answer like any other.
use image::imageops::FilterType;
use windows::{
    Storage::Streams::DataReader,
    System::{User, UserPictureSize},
    Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
};

/// Twice the size it is shown in, for screens with a large scale.
const SIZE: u32 = 64;
const LARGEST: u64 = 10_000_000;

fn file() -> windows::core::Result<Option<Vec<u8>>> {
    let users = User::FindAllAsync()?.join()?;
    if users.Size()? == 0 {
        return Ok(None);
    }
    let stream = users
        .GetAt(0)?
        .GetPictureAsync(UserPictureSize::Size64x64)?
        .join()?
        .OpenReadAsync()?
        .join()?;
    let size = stream.Size()?;
    if size == 0 || size > LARGEST {
        return Ok(None);
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(Some(bytes))
}

pub fn read() -> Option<super::Picture> {
    // SAFETY: balanced below, and nothing of it is kept.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let bytes = file().unwrap_or_default();
    if started.is_ok() {
        // SAFETY: this thread began it above.
        unsafe { CoUninitialize() };
    }
    let picture = image::load_from_memory(&bytes?).ok()?;
    let picture = picture.resize_to_fill(SIZE, SIZE, FilterType::Triangle);
    Some((picture.into_rgba8().into_raw(), [SIZE as usize; 2]))
}
