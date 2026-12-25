use super::*;

/// Friday 25 December 2026, 21:59:05.
const NOW: LocalTime = LocalTime {
    year: 2026,
    month: 12,
    day: 25,
    weekday: 5,
    hour: 21,
    minute: 59,
    second: 5,
};

fn made(look: Appearance, there: Option<i64>) -> Face {
    compose("21:59", "Fri, 25 Dec", &look, NOW, there)
}

fn date(year: i32, month: u16, day: u16) -> LocalTime {
    LocalTime {
        year,
        month,
        day,
        ..LocalTime::default()
    }
}

#[test]
fn without_choices_it_is_as_before() {
    let face = made(Appearance::default(), None);
    assert_eq!(
        (face.time.as_str(), face.date.as_str()),
        ("21:59", "Fri, 25 Dec")
    );
    assert!(face.other.is_none());
}

#[test]
fn seconds_are_shown_in_both_kinds_of_hours() {
    let mut look = Appearance {
        clock_seconds: true,
        ..Appearance::default()
    };
    assert_eq!(made(look, None).time, "21:59:05");
    assert_eq!(made(look, None).widest_time(), "00:00:00");
    look.clock_12h = true;
    assert_eq!(made(look, None).time, "9:59:05 PM");
}

#[test]
fn the_weekday_can_be_left_out() {
    let look = Appearance {
        show_weekday: false,
        ..Appearance::default()
    };
    assert_eq!(made(look, None).date, "25 Dec");
}

#[test]
fn the_week_number_follows_the_date() {
    let look = Appearance {
        week_number: true,
        ..Appearance::default()
    };
    assert_eq!(made(look, None).date, "Fri, 25 Dec · W52");
}

#[test]
fn weeks_are_counted_as_iso_8601_says() {
    for (year, month, day, week) in [
        (2026, 1, 1, 1),
        (2026, 12, 31, 53),
        (2027, 1, 3, 53),
        (2027, 1, 4, 1),
        (2024, 12, 30, 1),
        (2021, 1, 1, 53),
        (2026, 12, 28, 53),
        (2026, 12, 27, 52),
    ] {
        assert_eq!(
            iso_week(date(year, month, day)),
            week,
            "{year}-{month}-{day}"
        );
    }
}

#[test]
fn the_second_clock_names_its_city_and_day() {
    let mut look = Appearance {
        second_zone: Zone::named("America/Argentina/Buenos_Aires").unwrap(),
        ..Appearance::default()
    };
    let today = days(2026, 12, 25) * DAY;
    let other = |look, there| made(look, Some(there)).other.unwrap();
    assert_eq!(
        other(look, today + 17 * 3600),
        ("17:00".into(), "Buenos Aires".into())
    );
    assert_eq!(other(look, today + DAY + 300).1, "Buenos Aires +1");
    look.clock_12h = true;
    assert_eq!(
        other(look, today - 3600),
        ("11:00 PM".into(), "Buenos Aires -1".into())
    );
}

#[test]
fn a_zone_is_saved_by_its_name() {
    let zone = Zone::named("Asia/Tokyo").unwrap();
    let text = serde_json::to_string(&zone).unwrap();
    assert_eq!(text, "\"Asia/Tokyo\"");
    assert_eq!(serde_json::from_str::<Zone>(&text).unwrap(), zone);
    assert_eq!(serde_json::from_str::<Zone>("\"\"").unwrap(), Zone::NONE);
    assert!(Zone::named(&"x".repeat(41)).is_none());
}
