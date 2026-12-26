//! Dates as numbers of days, and what the clock of a zone says when.

pub const DAY: i64 = 86_400;

/// Days from 1970 to a date.
pub fn days(year: i32, month: u32, day: u32) -> i64 {
    // Years from March have the leap day at the end.
    let months = i64::from(year) * 12 + i64::from(month) - 3;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12));
    let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leaps + (153 * month + 2) / 5 + i64::from(day) - 1 - 719_468
}

/// The year, month and day that many days after 1970.
pub fn date(day: i64) -> (i32, u32, u32) {
    let shifted = day + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let years = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * years + years / 4 - years / 100);
    let from_march = (5 * of_year + 2) / 153;
    let month_day = (of_year - (153 * from_march + 2) / 5 + 1) as u32;
    let month = if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    } as u32;
    let year = years + era * 400 + i64::from(month <= 2);
    (year as i32, month, month_day)
}

/// Monday is 0.
pub fn weekday(day: i64) -> u32 {
    (day + 3).rem_euclid(7) as u32
}

pub fn month_length(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        days(year + 1, 1, 1)
    } else {
        days(year, month + 1, 1)
    };
    (next - days(year, month, 1)) as u32
}

/// The moment at which a clock with this offset shows `local`, in seconds since
/// 1970. A time that the clock shows twice is the first of them. One that it
/// skips is the first moment after the gap.
pub fn moment(local: i64, offset: impl Fn(i64) -> i64) -> i64 {
    let one = local - offset(local - DAY);
    let other = local - offset(local + DAY);
    let (mut early, mut late) = (one.min(other), one.max(other));
    for found in [early, late] {
        if found + offset(found) == local {
            return found;
        }
    }
    while early < late {
        let middle = early + (late - early) / 2;
        if middle + offset(middle) >= local {
            late = middle;
        } else {
            early = middle + 1;
        }
    }
    early
}

/// A time of the day from seconds of local time.
pub fn clock_text(local: i64, twelve: bool) -> String {
    let minutes = local.rem_euclid(DAY) / 60;
    let text = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    if twelve {
        crate::clock::twelve_hour(&text)
    } else {
        text
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Central Europe in 2027: summer from 28 March to 31 October, 01:00 UTC.
    pub fn europe(utc: i64) -> i64 {
        let spring = days(2027, 3, 28) * DAY + 3600;
        let autumn = days(2027, 10, 31) * DAY + 3600;
        if (spring..autumn).contains(&utc) {
            7200
        } else {
            3600
        }
    }

    pub fn local(year: i32, month: u32, day: u32, hour: i64, minute: i64) -> i64 {
        days(year, month, day) * DAY + hour * 3600 + minute * 60
    }

    #[test]
    fn days_and_dates_go_both_ways() {
        assert_eq!(days(1970, 1, 1), 0);
        assert_eq!(weekday(days(2026, 12, 26)), 5);
        for day in -1000..40_000 {
            let (year, month, of_month) = date(day);
            assert_eq!(days(year, month, of_month), day);
        }
        assert_eq!(month_length(2028, 2), 29);
        assert_eq!(month_length(2027, 12), 31);
    }

    #[test]
    fn summer_time_keeps_the_time_on_the_clock() {
        let at = |month, day, hour, minute| moment(local(2027, month, day, hour, minute), europe);
        assert_eq!(at(3, 27, 7, 30), local(2027, 3, 27, 6, 30));
        assert_eq!(at(3, 28, 7, 30), local(2027, 3, 28, 5, 30));
        // 02:30 is skipped on 28 March: the clock goes from 02:00 to 03:00.
        assert_eq!(at(3, 28, 2, 30), local(2027, 3, 28, 1, 0));
        // It comes twice on 31 October. The first one counts.
        assert_eq!(at(10, 31, 2, 30), local(2027, 10, 31, 0, 30));
    }

    #[test]
    fn a_time_of_day_is_written_in_the_chosen_way() {
        assert_eq!(clock_text(DAY + 13 * 3600 + 300, false), "13:05");
        assert_eq!(clock_text(13 * 3600 + 300, true), "1:05 PM");
    }
}
