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
    compose("21:59", "Fri, 25 Dec", &look, NOW, 52, there)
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
fn the_date_can_be_written_in_other_ways() {
    let mut look = Appearance {
        date_style: DateStyle::Dots,
        ..Appearance::default()
    };
    assert_eq!(made(look, None).date, "Fri, 25.12.2026");
    look.show_weekday = false;
    look.week_number = true;
    assert_eq!(made(look, None).date, "25.12.2026 · W52");
    // One's own says by itself whether it has them.
    look.date_style = DateStyle::Own;
    look.date_own = Word::new("dddd d MMMM, 'week' w").unwrap();
    assert_eq!(made(look, None).date, "Friday 25 December, week 52");
    look.date_own = Word::NONE;
    assert_eq!(made(look, None).date, "");
}

#[test]
fn a_pattern_keeps_what_it_does_not_know() {
    let second = date(2007, 3, 4);
    for (pattern, text) in [
        ("d/M/yy", "4/3/07"),
        ("dd MMM yyyy", "04 Mar 2007"),
        ("ww", "09"),
        ("Tag d.", "Tag 4."),
        ("'day' d", "day 4"),
        ("d 'not closed", "4 not closed"),
        ("år yyyy", "år 2007"),
        ("", ""),
    ] {
        assert_eq!(date::write(pattern, second, 9), text, "{pattern}");
    }
    let odd = LocalTime::default();
    assert_eq!(date::write("ddd MMM", odd, 1), "Sun Jan");
}

#[test]
fn the_second_clock_names_its_city_and_day() {
    let mut look = Appearance {
        second_zone: Word::new("America/Argentina/Buenos_Aires").unwrap(),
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
fn a_word_is_saved_as_its_text() {
    let zone = Word::new("Asia/Tokyo").unwrap();
    let text = serde_json::to_string(&zone).unwrap();
    assert_eq!(text, "\"Asia/Tokyo\"");
    assert_eq!(serde_json::from_str::<Word>(&text).unwrap(), zone);
    assert_eq!(serde_json::from_str::<Word>("\"\"").unwrap(), Word::NONE);
    assert!(Word::new(&"x".repeat(41)).is_none());
}
