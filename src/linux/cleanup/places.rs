//! The folders of the person that are looked at, all inside their own one.
use crate::civil;
use std::path::{Path, PathBuf};

/// Paths are from `home`. None when a folder lies outside of it.
#[derive(Clone, Debug)]
pub struct Places {
    pub home: PathBuf,
    pub cache: Option<PathBuf>,
    pub config: Option<PathBuf>,
    pub data: PathBuf,
    pub state: Option<PathBuf>,
}

impl Places {
    /// None without a folder of the person that everything can be kept in.
    pub fn new(
        home: &Path,
        cache: &Path,
        config: &Path,
        data: &Path,
        state: &Path,
    ) -> Option<Self> {
        let real = home.canonicalize().ok()?;
        // The whole drive is not a folder of a person.
        real.parent()?;
        let inside = |path: &Path| {
            let from = path
                .strip_prefix(home)
                .or_else(|_| path.strip_prefix(&real))
                .ok()?;
            let plain = from
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)));
            (plain && from.components().next().is_some()).then(|| from.to_owned())
        };
        Some(Self {
            cache: inside(cache),
            config: inside(config),
            data: inside(data)?,
            state: inside(state),
            home: real,
        })
    }

    pub fn system() -> Option<Self> {
        let home = shellwiz::native::absolute("HOME")?;
        let folder = |name, usual: &str| {
            shellwiz::native::absolute(name).unwrap_or_else(|| home.join(usual))
        };
        Self::new(
            &home,
            &folder("XDG_CACHE_HOME", ".cache"),
            &folder("XDG_CONFIG_HOME", ".config"),
            &folder("XDG_DATA_HOME", ".local/share"),
            &folder("XDG_STATE_HOME", ".local/state"),
        )
    }

    /// Where the files wait for their 30 days, from `home`.
    pub fn cleaned(&self) -> PathBuf {
        self.data.join("ShellWiz/cleaned")
    }

    pub fn trash(&self) -> PathBuf {
        self.data.join("Trash")
    }
}

/// Seconds since 1970.
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

fn local(seconds: i64) -> libc::tm {
    let seconds = seconds as libc::time_t;
    // SAFETY: an all zero record is valid, and both pointers live through the call.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&seconds, &mut parts) };
    parts
}

/// `25 January 2027`.
pub fn day_text(seconds: i64) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let time = local(seconds);
    let month = MONTHS[(time.tm_mon as usize).min(11)];
    format!("{} {month} {}", time.tm_mday, time.tm_year + 1900)
}

/// The name of the folder for one clean-up.
pub fn folder_name(seconds: i64) -> String {
    let time = local(seconds);
    let day = civil::days(
        time.tm_year + 1900,
        time.tm_mon as u32 + 1,
        time.tm_mday as u32,
    );
    let (year, month, day) = civil::date(day);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}.{:02}.{:02}",
        time.tm_hour, time.tm_min, time.tm_sec
    )
}
