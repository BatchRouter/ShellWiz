use super::*;
use crate::civil::tests::europe;

/// This computer is in Central Europe, and `Far/East` is nine hours ahead.
fn zones(zone: Option<&str>, utc: i64) -> Option<i64> {
    match zone {
        None => Some(europe(utc)),
        Some("Europe/Test") => Some(europe(utc)),
        Some("Far/East") => Some(9 * 3600),
        Some(_) => None,
    }
}

fn day(year: i32, month: u32, day: u32) -> i64 {
    civil::days(year, month, day)
}

fn events(lines: &str, from: i64, to: i64) -> Vec<Event> {
    let text = format!("BEGIN:VEVENT\nUID:a\n{lines}\nEND:VEVENT");
    expand(super::super::ics::read(&text), from, to, None, &zones)
}

/// `month-day` of every time in 2027.
fn dates(lines: &str) -> Vec<String> {
    let found = events(lines, day(2027, 1, 1), day(2028, 1, 1));
    found
        .iter()
        .map(|event| {
            let (_, month, of_month) = civil::date(event.start.div_euclid(DAY));
            format!("{month}-{of_month}")
        })
        .collect()
}

#[test]
fn daily_rules_count_and_end() {
    let start = "DTSTART:20270101T100000\n";
    let rule = |rule: &str| dates(&format!("{start}RRULE:{rule}"));
    assert_eq!(rule("FREQ=DAILY;COUNT=3"), ["1-1", "1-2", "1-3"]);
    assert_eq!(
        rule("FREQ=DAILY;INTERVAL=10;UNTIL=20270121T100000"),
        ["1-1", "1-11", "1-21"]
    );
    assert_eq!(rule("FREQ=DAILY;UNTIL=20270102"), ["1-1", "1-2"]);
    assert_eq!(rule("FREQ=DAILY;BYDAY=MO;COUNT=3"), ["1-1", "1-4", "1-11"]);
    // Exceptions still count.
    let without = format!("{start}RRULE:FREQ=DAILY;COUNT=3\nEXDATE:20270102T100000");
    assert_eq!(dates(&without), ["1-1", "1-3"]);
}

#[test]
fn weekly_rules_with_days_and_week_starts() {
    // 5 January 2027 is a Tuesday.
    let start = "DTSTART:20270105T100000\n";
    let rule = |rule: &str| dates(&format!("{start}RRULE:{rule}"));
    assert_eq!(rule("FREQ=WEEKLY;COUNT=3"), ["1-5", "1-12", "1-19"]);
    assert_eq!(
        rule("FREQ=WEEKLY;BYDAY=TU,TH;COUNT=4"),
        ["1-5", "1-7", "1-12", "1-14"]
    );
    // The start of the week decides which Sunday belongs to it.
    let two = "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,SU;COUNT=4";
    assert_eq!(
        rule(&format!("{two};WKST=MO")),
        ["1-5", "1-10", "1-19", "1-24"]
    );
    assert_eq!(
        rule(&format!("{two};WKST=SU")),
        ["1-5", "1-17", "1-19", "1-31"]
    );
}

#[test]
fn monthly_and_yearly_rules() {
    let of = |start: &str, rule: &str| dates(&format!("DTSTART:{start}\nRRULE:{rule}"));
    // Months that have no 31st are skipped.
    assert_eq!(
        of("20270131T090000", "FREQ=MONTHLY;COUNT=3"),
        ["1-31", "3-31", "5-31"]
    );
    assert_eq!(
        of("20270112T090000", "FREQ=MONTHLY;BYDAY=2TU;COUNT=3"),
        ["1-12", "2-9", "3-9"]
    );
    assert_eq!(
        of("20270129T090000", "FREQ=MONTHLY;BYDAY=-1FR;COUNT=3"),
        ["1-29", "2-26", "3-26"]
    );
    assert_eq!(
        of("20270131T090000", "FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3"),
        ["1-31", "2-28", "3-31"]
    );
    assert_eq!(of("20200301T090000", "FREQ=YEARLY"), ["3-1"]);
    assert_eq!(of("20240229T090000", "FREQ=YEARLY"), Vec::<String>::new());
    assert_eq!(
        of("20270314T090000", "FREQ=YEARLY;BYMONTH=3,9;BYDAY=2SU"),
        ["3-14", "9-12"]
    );
    // A part that is not read leaves only the first time.
    assert_eq!(
        of("20270104T090000", "FREQ=MONTHLY;BYDAY=MO;BYSETPOS=1"),
        ["1-4"]
    );
    assert_eq!(of("20270104T090000", "FREQ=HOURLY"), ["1-4"]);
}

#[test]
fn times_stay_on_the_clock_of_their_zone() {
    let weekly = "DTSTART;TZID=Europe/Test:20270321T090000\nRRULE:FREQ=WEEKLY;COUNT=2";
    let found = events(weekly, day(2027, 3, 1), day(2027, 4, 1));
    // 09:00 before and after summer time began.
    assert!(
        found
            .iter()
            .all(|event| event.start.rem_euclid(DAY) == 9 * 3600)
    );
    // Nine hours ahead: 08:00 there is 00:00 the same day in winter here.
    let far = "DTSTART;TZID=/x.org/Tzfile/Far/East:20270105T080000\nDURATION:PT1H";
    let found = events(far, day(2027, 1, 5), day(2027, 1, 6));
    assert_eq!(found[0].start, day(2027, 1, 5) * DAY);
    assert_eq!(found[0].end - found[0].start, 3600);
    let utc = "DTSTART:20270601T120000Z\nDTEND:20270601T130000Z";
    let found = events(utc, day(2027, 6, 1), day(2027, 6, 2));
    assert_eq!(found[0].start.rem_euclid(DAY), 14 * 3600);
}

#[test]
fn whole_days_and_days_outside_the_window() {
    let two = "DTSTART;VALUE=DATE:20270110\nDTEND;VALUE=DATE:20270112";
    let found = events(two, day(2027, 1, 11), day(2027, 1, 20));
    assert!(found[0].all_day);
    assert!(found[0].on(day(2027, 1, 11)) && !found[0].on(day(2027, 1, 12)));
    assert!(events(two, day(2027, 1, 12), day(2027, 1, 20)).is_empty());
    // A rule from long ago reaches today.
    let old = "DTSTART;VALUE=DATE:19990101\nRRULE:FREQ=DAILY";
    assert_eq!(events(old, day(2027, 1, 1), day(2027, 1, 8)).len(), 7);
}

#[test]
fn a_moved_or_cancelled_time_takes_the_place_of_the_ruled_one() {
    let text = "BEGIN:VEVENT\nUID:a\nSUMMARY:Daily\nDTSTART:20270101T100000\n\
        RRULE:FREQ=DAILY;COUNT=3\nEND:VEVENT\n\
        BEGIN:VEVENT\nUID:a\nSUMMARY:Moved\nRECURRENCE-ID:20270102T100000\n\
        DTSTART:20270105T150000\nEND:VEVENT\n\
        BEGIN:VEVENT\nUID:a\nRECURRENCE-ID:20270103T100000\n\
        DTSTART:20270103T100000\nSTATUS:CANCELLED\nEND:VEVENT";
    let items = super::super::ics::read(text);
    let found = expand(items, day(2027, 1, 1), day(2027, 2, 1), None, &zones);
    let titles: Vec<_> = found.iter().map(|event| event.title.as_str()).collect();
    assert_eq!(titles, ["Daily", "Moved"]);
}

#[test]
fn whole_days_stay_whole_when_the_clock_is_moved() {
    // The clock goes forward on 28 March 2027 and back on 31 October.
    for (month, last) in [(3, 28), (10, 31)] {
        let covered = |lines: String| {
            let found = events(&lines, day(2027, month, 1), day(2027, month + 1, 10));
            (day(2027, month, 1)..day(2027, month + 1, 10))
                .filter(|&at| found[0].on(at))
                .collect::<Vec<_>>()
        };
        let start = format!("DTSTART;VALUE=DATE:2027{month:02}{last}");
        let next = if month == 3 { "20270329" } else { "20271101" };
        let one = format!("{start}\nDTEND;VALUE=DATE:{next}");
        assert_eq!(covered(one), [day(2027, month, last)]);
        let two = format!(
            "DTSTART;VALUE=DATE:2027{month:02}{}\nDTEND;VALUE=DATE:{next}",
            last - 1
        );
        assert_eq!(
            covered(two),
            [day(2027, month, last - 1), day(2027, month, last)]
        );
    }
}
