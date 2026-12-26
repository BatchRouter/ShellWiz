use super::*;

const STOCKHOLM: (f64, f64) = (59.33, 18.07);

/// Seconds since 1970 of a date and time in UTC.
fn at(day: i64, hour: i64, minute: i64) -> i64 {
    day * DAYS + hour * 3600 + minute * 60
}

/// 26 December 2026, 21 March, 28 March and 21 June 2027.
const WINTER: i64 = 20_813;
const SPRING: i64 = 20_898;
const SUMMER_TIME: i64 = 20_905;
const MIDSUMMER: i64 = 20_990;

fn utc(_: i64) -> i64 {
    0
}

/// Central Europe in 2027: summer time from 28 March, 01:00 UTC.
fn europe(utc: i64) -> i64 {
    if utc >= at(SUMMER_TIME, 1, 0) {
        7200
    } else {
        3600
    }
}

fn times(from: u16, until: u16) -> Night {
    Night {
        on: true,
        sunset: false,
        from,
        until,
        warmth: 3000,
        ..Night::default()
    }
}

fn sun(place: (f64, f64)) -> Night {
    Night {
        sunset: true,
        place: Some(place),
        ..times(0, 0)
    }
}

#[test]
fn a_night_goes_over_midnight_and_takes_half_an_hour_to_come_and_go() {
    let night = times(22 * 60, 7 * 60);
    let now = |day, hour, minute| temperature(&night, at(day, hour, minute), &utc);
    assert_eq!(now(WINTER, 21, 59), DAY);
    assert_eq!(now(WINTER, 22, 0), DAY);
    assert_eq!(now(WINTER, 22, 15), 4750);
    assert_eq!(now(WINTER, 22, 30), 3000);
    assert_eq!(now(WINTER + 1, 0, 0), 3000);
    assert_eq!(now(WINTER + 1, 7, 0), 3000);
    assert_eq!(now(WINTER + 1, 7, 15), 4750);
    assert_eq!(now(WINTER + 1, 7, 30), DAY);
    let off = Night { on: false, ..night };
    assert_eq!(temperature(&off, at(WINTER, 23, 0), &utc), DAY);
    // The same two times are the whole day.
    assert_eq!(temperature(&times(60, 60), at(WINTER, 14, 0), &utc), 3000);
}

#[test]
fn set_times_follow_the_clock_on_the_wall_into_summer_time() {
    let night = times(22 * 60, 7 * 60);
    let now = |day, hour| temperature(&night, at(day, hour, 30), &europe);
    // 22:00 is 21:00 UTC before the change and 20:00 UTC after it.
    assert_eq!(now(SUMMER_TIME - 2, 20), DAY);
    assert_eq!(now(SUMMER_TIME - 2, 21), 3000);
    assert_eq!(now(SUMMER_TIME, 20), 3000);
    assert_eq!(
        turn(&night, at(SUMMER_TIME - 1, 22, 0), &europe),
        Turn::Until(at(SUMMER_TIME, 5, 0))
    );
}

#[test]
fn sunset_and_sunrise_are_about_where_the_tables_say() {
    // Stockholm at the equinox: the sun is up from about 04:50 to 17:05 UTC.
    let (rise, set) = daylight(SPRING, STOCKHOLM.0, STOCKHOLM.1).unwrap();
    assert!((rise - at(SPRING, 4, 49) as f64).abs() < 600.0, "{rise}");
    assert!((set - at(SPRING, 17, 7) as f64).abs() < 600.0, "{set}");
    let night = sun(STOCKHOLM);
    assert_eq!(temperature(&night, at(SPRING, 12, 0), &utc), DAY);
    assert_eq!(temperature(&night, at(SPRING, 22, 0), &utc), 3000);
    // West of Greenwich the evening is in the next day of UTC.
    let new_york = sun((40.71, -74.0));
    assert_eq!(temperature(&new_york, at(SPRING, 16, 0), &utc), DAY);
    assert_eq!(temperature(&new_york, at(SPRING + 1, 1, 0), &utc), 3000);
}

#[test]
fn where_the_sun_does_not_set_or_rise_nothing_flickers() {
    let north = sun((78.2, 15.6));
    for hour in 0..24 {
        let summer = temperature(&north, at(MIDSUMMER, hour, 0), &utc);
        let winter = temperature(&north, at(WINTER, hour, 0), &utc);
        assert_eq!((summer, winter), (DAY, 3000), "{hour}");
    }
    assert_eq!(turn(&north, at(MIDSUMMER, 12, 0), &utc), Turn::Stays);
    assert_eq!(turn(&north, at(WINTER, 12, 0), &utc), Turn::Stays);
}

#[test]
fn without_a_place_the_evening_and_the_morning_are_fixed() {
    let night = Night {
        sunset: true,
        ..times(0, 0)
    };
    assert_eq!(temperature(&night, at(WINTER, 17, 0), &utc), DAY);
    assert_eq!(temperature(&night, at(WINTER, 19, 0), &utc), 3000);
}

#[test]
fn a_clock_that_jumps_gets_the_temperature_of_the_new_time() {
    let night = times(22 * 60, 7 * 60);
    assert_eq!(temperature(&night, at(WINTER, 23, 0), &utc), 3000);
    assert_eq!(temperature(&night, at(WINTER - 400, 12, 0), &utc), DAY);
    // A clock that was set back does not leave nights out for months.
    let skipping = Night {
        skip_until: at(WINTER + 90, 7, 0),
        ..night
    };
    assert_eq!(temperature(&skipping, at(WINTER, 23, 0), &utc), 3000);
}

#[test]
fn until_tomorrow_leaves_one_night_out() {
    let night = times(22 * 60, 7 * 60);
    let now = at(WINTER, 23, 0);
    let Turn::Until(end) = turn(&night, now, &utc) else {
        panic!("it is night");
    };
    let night = Night {
        skip_until: end,
        ..night
    };
    let at_time = |day, hour| temperature(&night, at(day, hour, 45), &utc);
    assert_eq!(at_time(WINTER, 23), DAY);
    // Nothing comes and goes when the skipped night ends.
    assert_eq!(temperature(&night, end + 60, &utc), DAY);
    assert_eq!(at_time(WINTER + 1, 23), 3000);
    assert_eq!(turn(&night, now, &utc), Turn::Starts(at(WINTER + 1, 22, 0)));
}

#[test]
fn a_press_fades_for_a_second_and_the_schedule_does_not() {
    let start = Instant::now();
    let mut fade = Fade::default();
    assert_eq!(fade.step(3000, start, true), DAY);
    assert!(fade.moving());
    assert_eq!(fade.step(3000, start + PRESS / 2, true), 4750);
    assert_eq!(fade.step(3000, start + PRESS, true), 3000);
    assert!(!fade.moving());
    // A step of the schedule is small and shows at once.
    assert_eq!(fade.step(3100, start + PRESS, true), 3100);
    assert!(!fade.moving());
    // Without animations it is there in the same moment.
    assert_eq!(fade.step(DAY, start + PRESS, false), DAY);
    assert!(!fade.moving());
}

#[test]
fn the_profile_stays_and_at_day_temperature_nothing_changes() {
    // A profile that is not a straight line.
    let channel = |gamma: f64| -> Vec<u16> {
        (0..256)
            .map(|step| ((f64::from(step) / 255.0).powf(gamma) * 65535.0).round() as u16)
            .collect()
    };
    let profile = [channel(1.1), channel(0.9), channel(1.0)];
    assert_eq!(tint(&profile, DAY), profile);
    let warm = tint(&profile, 3000);
    assert_eq!(warm[0], profile[0]);
    for step in 1..256 {
        assert!(warm[1][step] < profile[1][step]);
        assert!(warm[2][step] < warm[1][step], "blue goes first");
    }
    let share = |step: usize| f64::from(warm[2][step]) / f64::from(profile[2][step]);
    assert!((share(100) - share(255)).abs() < 0.01);
    assert!(share(255) > 0.3 && share(255) < 0.6);
}

#[test]
fn the_settings_file_keeps_what_it_has_not_heard_of() {
    let night: Night = serde_json::from_str(r#"{"on":true,"warmth":3400,"new":1}"#).unwrap();
    assert!(night.on && night.sunset);
    assert_eq!(night.warmth, 3400);
}
