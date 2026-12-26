//! What is kept: the answer to the question, the place and the unit in
//! `weather.json`, and what was fetched in `weather-data.json`.
use super::{data::Cached, places::City};
use crate::widgets::native;
use serde_json::{Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

/// How many places are remembered, so that going back and forth between them
/// does not ask the service each time.
const PLACES: usize = 5;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Unit {
    /// As the region says.
    #[default]
    Region,
    Celsius,
    Fahrenheit,
}

const UNITS: [(Unit, &str); 3] = [
    (Unit::Region, "region"),
    (Unit::Celsius, "celsius"),
    (Unit::Fahrenheit, "fahrenheit"),
];

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Settings {
    /// `None` until the person has answered.
    pub allowed: Option<bool>,
    /// Its coordinates are cut already.
    pub place: Option<City>,
    pub unit: Unit,
}

impl Settings {
    fn read(value: &Value) -> Self {
        let place = value.get("place").and_then(|place| {
            let text = |name: &str| place.get(name).and_then(Value::as_str);
            Some(City {
                name: text("name")?.to_owned(),
                zone: text("zone").unwrap_or_default().to_owned(),
                lat: place.get("lat")?.as_f64()?,
                lon: place.get("lon")?.as_f64()?,
            })
        });
        let unit = value.get("unit").and_then(Value::as_str);
        let unit = UNITS.into_iter().find(|(_, name)| unit == Some(name));
        Self {
            allowed: value.get("allowed").and_then(Value::as_bool),
            place,
            unit: unit.map_or(Unit::Region, |(unit, _)| unit),
        }
    }

    fn write(&self) -> Vec<u8> {
        let cut = |degrees| super::data::cut(degrees).parse::<f64>().ok();
        let place = self.place.as_ref().map(|city| {
            json!({ "name": city.name, "zone": city.zone, "lat": cut(city.lat), "lon": cut(city.lon) })
        });
        let unit = UNITS.into_iter().find(|(unit, _)| *unit == self.unit);
        let value = json!({
            "allowed": self.allowed,
            "place": place,
            "unit": unit.map(|(_, name)| name),
        });
        format!("{value:#}").into_bytes()
    }
}

/// One thread at a time reads, changes and writes.
pub fn lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The two files, in one folder.
#[derive(Clone)]
pub struct Files {
    settings: PathBuf,
    data: PathBuf,
}

impl Files {
    pub fn own() -> Option<Self> {
        Some(Self {
            settings: native::file("weather.json")?,
            data: native::file("weather-data.json")?,
        })
    }

    #[cfg(test)]
    pub fn in_folder(folder: &Path) -> Self {
        Self {
            settings: folder.join("weather.json"),
            data: folder.join("weather-data.json"),
        }
    }

    pub fn settings(&self) -> Settings {
        read(&self.settings).map_or_else(Settings::default, |value| Settings::read(&value))
    }

    fn all(&self) -> Vec<Cached> {
        let value = read(&self.data).unwrap_or_default();
        serde_json::from_value(value).unwrap_or_default()
    }

    pub fn cached(&self, lat: &str, lon: &str) -> Option<Cached> {
        self.all()
            .into_iter()
            .find(|cached| cached.lat == lat && cached.lon == lon)
    }

    pub fn keep(&self, new: Cached) -> io::Result<()> {
        let mut all = self.all();
        all.retain(|cached| cached.lat != new.lat || cached.lon != new.lon);
        all.insert(0, new);
        all.truncate(PLACES);
        native::replace(&self.data, &serde_json::to_vec(&all)?)
    }

    /// Writes the settings. Turning the weather off takes the place and what
    /// was fetched with it.
    pub fn store(&self, mut settings: Settings) -> io::Result<()> {
        if settings.allowed == Some(false) {
            settings.place = None;
            match fs::remove_file(&self.data) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        native::replace(&self.settings, &settings.write())
    }
}

fn read(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_it_off_takes_the_place_and_the_data_away() {
        let folder = std::env::temp_dir().join(format!("shellwiz-weather-{}", std::process::id()));
        let files = Files::in_folder(&folder);
        assert_eq!(files.settings(), Settings::default());
        let mut settings = Settings {
            allowed: Some(true),
            place: Some(City {
                name: "Stockholm".into(),
                zone: "Europe/Stockholm".into(),
                lat: 59.333_333,
                lon: 18.05,
            }),
            unit: Unit::Fahrenheit,
        };
        files.store(settings.clone()).unwrap();
        assert_eq!(files.settings().place.unwrap().lat, 59.33);
        let cached = Cached {
            lat: "59.33".into(),
            lon: "18.05".into(),
            asked: 5,
            ..Cached::default()
        };
        files.keep(cached.clone()).unwrap();
        assert_eq!(files.cached("59.33", "18.05"), Some(cached));
        settings.allowed = Some(false);
        files.store(settings).unwrap();
        let after = files.settings();
        assert_eq!((after.allowed, after.place), (Some(false), None));
        assert_eq!(after.unit, Unit::Fahrenheit);
        assert_eq!(files.cached("59.33", "18.05"), None);
        fs::remove_dir_all(folder).unwrap();
    }
}
