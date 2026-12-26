//! The cities of the time zone table, with where they are. The world clock
//! knows the same ones.
use std::sync::OnceLock;

const TABLES: [&str; 4] = [
    // This one names a city for every country.
    "/usr/share/zoneinfo/zone.tab",
    "/etc/zoneinfo/zone.tab",
    "/usr/share/zoneinfo/zone1970.tab",
    "/etc/zoneinfo/zone1970.tab",
];

#[derive(Clone, PartialEq, Debug)]
pub struct City {
    pub name: String,
    /// Empty for a place that was typed in.
    pub zone: String,
    pub lat: f64,
    pub lon: f64,
}

static CITIES: OnceLock<Vec<City>> = OnceLock::new();

/// Reads the table. Not while drawing.
pub fn load() {
    CITIES.get_or_init(|| {
        let text = TABLES
            .iter()
            .find_map(|path| std::fs::read_to_string(path).ok());
        parse(&text.unwrap_or_default())
    });
}

/// `+5920` or `-0740023`: degrees, minutes and maybe seconds.
fn angle(text: &str, degrees: usize) -> Option<f64> {
    let sign = match text.get(..1)? {
        "+" => 1.,
        "-" => -1.,
        _ => return None,
    };
    let digits = &text[1..];
    if !matches!(digits.len() - degrees.min(digits.len()), 2 | 4)
        || !digits.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let number = |from: usize, to: usize| digits.get(from..to)?.parse::<f64>().ok();
    let seconds = number(degrees + 2, degrees + 4).unwrap_or(0.);
    let whole = number(0, degrees)? + number(degrees, degrees + 2)? / 60. + seconds / 3600.;
    Some(sign * whole)
}

fn parse(table: &str) -> Vec<City> {
    let city = |line: &str| {
        let mut fields = line.split('\t').skip(1);
        let place = fields.next()?;
        let zone = fields.next()?;
        let split = place.get(1..)?.find(['+', '-'])? + 1;
        let (lat, lon) = place.split_at(split);
        Some(City {
            name: zone.rsplit('/').next()?.replace('_', " "),
            zone: zone.to_owned(),
            lat: angle(lat, 2)?,
            lon: angle(lon, 3)?,
        })
    };
    let lines = table.lines().filter(|line| !line.starts_with('#'));
    let mut cities: Vec<_> = lines.filter_map(city).collect();
    cities.sort_by(|a, b| a.name.cmp(&b.name));
    cities
}

#[cfg(any(target_os = "linux", windows, test))]
fn of(cities: &[City], zone: &str) -> Option<(f64, f64)> {
    let city = cities.iter().find(|city| city.zone == zone)?;
    Some((city.lat, city.lon))
}

/// Where the city of a time zone is. It reads files.
#[cfg(target_os = "linux")]
pub fn of_zone(zone: &str) -> Option<(f64, f64)> {
    load();
    of(CITIES.get()?, zone)
}

/// The same from a table that comes with the program.
#[cfg(windows)]
pub fn in_table(table: &str, zone: &str) -> Option<(f64, f64)> {
    of(&parse(table), zone)
}

/// `59.33, 18.07`, for a place that is not in the table.
fn typed_place(text: &str) -> Option<City> {
    let (lat, lon) = text.split_once([',', ' '])?;
    let number = |text: &str, most: f64| {
        let value: f64 = text.trim().parse().ok()?;
        (value.abs() <= most).then_some(value)
    };
    let (lat, lon) = (number(lat, 90.)?, number(lon, 180.)?);
    Some(City {
        name: format!("{}, {}", super::data::cut(lat), super::data::cut(lon)),
        zone: String::new(),
        lat,
        lon,
    })
}

/// The first cities that start as typed.
fn matching(cities: &[City], typed: &str, most: usize) -> Vec<City> {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() {
        return Vec::new();
    }
    if let Some(place) = typed_place(&typed) {
        return vec![place];
    }
    let starts = |city: &&City| city.name.to_lowercase().starts_with(&typed);
    cities.iter().filter(starts).take(most).cloned().collect()
}

pub fn search(typed: &str, most: usize) -> Vec<City> {
    matching(CITIES.get().map_or(&[], Vec::as_slice), typed, most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cities_are_found_with_their_place() {
        let cities = parse(
            "# a comment\nSE\t+5920+01803\tEurope/Stockholm\n\
             US\t+404251-0740023\tAmerica/New_York\tEastern\nXX\tnowhere\tA/B\n",
        );
        assert_eq!(cities.len(), 2);
        let found = matching(&cities, "new y", 3);
        assert_eq!(found[0].name, "New York");
        assert!((found[0].lat - 40.714_166).abs() < 1e-3);
        assert!((found[0].lon + 74.006_388).abs() < 1e-3);
        assert_eq!(matching(&cities, "STOCK", 3)[0].zone, "Europe/Stockholm");
        assert!(of(&cities, "Europe/Stockholm").unwrap().0 > 59.);
        assert_eq!(of(&cities, "Europe/Nowhere"), None);
        assert_eq!(matching(&cities, " ", 3), []);
        assert_eq!(matching(&cities, "57.719 11.97", 3)[0].name, "57.71, 11.97");
        assert_eq!(matching(&cities, "95, 1", 3), []);
    }
}
