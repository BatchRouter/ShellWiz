//! The table of time zones, with where the city of each one is.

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

/// Latitude and longitude as the table writes them, one after the other.
pub fn position(text: &str) -> Option<(f64, f64)> {
    let split = text.get(1..)?.find(['+', '-'])? + 1;
    let (latitude, longitude) = text.split_at_checked(split)?;
    Some((angle(latitude, 2)?, angle(longitude, 3)?))
}

/// Where the city of a time zone is, by a table like `zone.tab`.
pub fn find(table: &str, zone: &str) -> Option<(f64, f64)> {
    let line = table
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find(|line| line.split('\t').nth(2) == Some(zone))?;
    position(line.split('\t').nth(1)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_city_of_a_zone_is_found() {
        let table = "# a comment\nSE\t+5920+01803\tEurope/Stockholm\nXX\tnowhere\tA/B\n";
        let (latitude, longitude) = find(table, "Europe/Stockholm").unwrap();
        assert!((latitude - 59.333).abs() < 0.01 && (longitude - 18.05).abs() < 0.01);
        assert_eq!(find(table, "Europe/Nowhere"), None);
        assert_eq!(find(table, "A/B"), None);
        let in_the_program = include_str!("../assets/zone.tab");
        assert!(find(in_the_program, "America/New_York").unwrap().1 < -70.);
    }
}
