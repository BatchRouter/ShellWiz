use super::*;
use crate::civil::tests::{europe, local};
use crate::civil::{days, moment};

const MONDAY: u8 = 1;
const SUNDAY: u8 = 1 << 6;

fn utc(year: i32, month: u32, day: u32, hour: i64, minute: i64) -> i64 {
    moment(local(year, month, day, hour, minute), europe)
}

fn alarm(at: u16, days: u8, now: i64) -> State {
    let mut state = State::default();
    assert!(state.add_alarm("Wake", at, days, now, &europe));
    state
}

#[test]
fn an_alarm_is_set_for_the_next_time_on_the_clock() {
    let now = utc(2027, 3, 27, 12, 0);
    let state = alarm(7 * 60 + 30, 0, now);
    // The clock is moved that night, and it still rings at 07:30.
    assert_eq!(state.alarms[0].next, local(2027, 3, 28, 7, 30));
    assert_eq!(state.next_due(&europe), Some(local(2027, 3, 28, 5, 30)));
    let later_today = alarm(12 * 60 + 1, 0, now);
    assert_eq!(later_today.alarms[0].next, local(2027, 3, 27, 12, 1));
}

#[test]
fn a_skipped_time_rings_when_the_clock_goes_on() {
    let now = utc(2027, 3, 27, 12, 0);
    let mut state = alarm(2 * 60 + 30, 127, now);
    let due = state.next_due(&europe).unwrap();
    assert_eq!(due, local(2027, 3, 28, 1, 0));
    assert!(state.take_due(due - 1, &europe).is_empty());
    assert_eq!(state.take_due(due, &europe).len(), 1);
    assert_eq!(state.alarms[0].next, local(2027, 3, 29, 2, 30));
}

#[test]
fn a_time_that_comes_twice_rings_once() {
    let mut state = alarm(2 * 60 + 30, 127, utc(2027, 10, 30, 12, 0));
    let first = state.next_due(&europe).unwrap();
    assert_eq!(state.take_due(first, &europe).len(), 1);
    assert!(state.take_due(first + 3600, &europe).is_empty());
}

#[test]
fn weekdays_go_over_midnight() {
    // 26 December 2027 is a Sunday.
    assert_eq!(crate::civil::weekday(days(2027, 12, 26)), 6);
    let now = utc(2027, 12, 26, 23, 59);
    let mut state = alarm(1, MONDAY | SUNDAY, now);
    assert_eq!(state.alarms[0].next, local(2027, 12, 27, 0, 1));
    state.take_due(utc(2027, 12, 27, 0, 1), &europe);
    assert_eq!(state.alarms[0].next, local(2028, 1, 2, 0, 1));
    assert!(state.alarms[0].on);
}

#[test]
fn after_sleep_an_alarm_rings_for_ten_minutes_and_then_is_missed() {
    let set = utc(2027, 5, 1, 6, 0);
    let ring = utc(2027, 5, 1, 7, 0);
    let due = alarm(7 * 60, 0, set).take_due(ring + LATE, &europe);
    assert!(!due[0].late);
    let mut state = alarm(7 * 60, 0, set);
    let due = state.take_due(ring + LATE + 1, &europe);
    assert!(due[0].late);
    assert_eq!(due[0].local, local(2027, 5, 1, 7, 0));
    assert_eq!(state.alarms[0].missed, Some(local(2027, 5, 1, 7, 0)));
    assert!(!state.alarms[0].on);
    // Days asleep give one notice, not one for each day.
    let mut daily = alarm(7 * 60, 127, set);
    assert_eq!(daily.take_due(ring + 5 * 86_400, &europe).len(), 1);
    assert_eq!(daily.alarms[0].next, local(2027, 5, 7, 7, 0));
}

#[test]
fn a_timer_that_ended_meanwhile_says_so_once() {
    let mut state = State::default();
    assert!(state.add_timer("", 10, 1000));
    assert!(!state.add_timer("", 0, 1000));
    assert!(!state.add_timer("", LONGEST_MINUTES + 1, 1000));
    assert!(state.take_due(1599, &europe).is_empty());
    let mut late = state.clone();
    assert!(!state.take_due(1600, &europe)[0].late);
    let due = late.take_due(9000, &europe);
    assert!(due[0].late);
    assert_eq!(due[0].local, 1600 + 3600);
    assert!(late.take_due(9000, &europe).is_empty());
    assert!(late.timers.is_empty());
}

#[test]
fn turning_an_alarm_off_keeps_it() {
    let now = utc(2027, 5, 1, 6, 0);
    let mut state = alarm(7 * 60, 0, now);
    let id = state.alarms[0].id;
    state.turn(id, false, now, &europe);
    assert_eq!(state.next_due(&europe), None);
    assert_eq!(state.alarms.len(), 1);
    state.turn(id, true, utc(2027, 5, 1, 8, 0), &europe);
    assert_eq!(state.alarms[0].next, local(2027, 5, 2, 7, 0));
    state.remove(id);
    assert!(state.alarms.is_empty());
}

#[test]
fn the_stopwatch_counts_only_while_it_runs() {
    let mut watch = Stopwatch::default();
    watch.lap(5);
    watch.start_or_pause(1000);
    watch.lap(3500);
    watch.start_or_pause(4000);
    assert_eq!(watch.counted(90_000), 3000);
    watch.start_or_pause(10_000);
    assert_eq!(watch.counted(11_200), 4200);
    assert_eq!(watch.laps, [2500]);
    assert_eq!(counted(4200), "0:04.2");
    assert_eq!(left(3723), "1:02:03");
    assert_eq!(left(-4), "0:00");
}

#[test]
fn typed_times_and_minutes_are_read() {
    for (text, found) in [
        ("07:30", Some(450)),
        ("7.05", Some(425)),
        ("2359", Some(1439)),
        ("730", Some(450)),
        ("24:00", None),
        ("7:5", None),
        ("+7:30", None),
        ("", None),
        ("7", None),
        ("å1", None),
    ] {
        assert_eq!(read_time(text), found, "{text}");
    }
    for (text, found) in [
        ("timer 10", Some(10)),
        ("Timer 5 min", Some(5)),
        ("timer 90m", Some(90)),
        ("timer", None),
        ("timer 0", None),
        ("timer 10 eggs", None),
        ("timers 10", None),
        ("timer 9999", None),
    ] {
        assert_eq!(asked(text), found, "{text}");
    }
}
