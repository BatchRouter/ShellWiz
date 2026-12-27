//! How the date below the clock is written.
use serde::{Deserialize, Serialize};
use shellwiz::LocalTime;

pub const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
pub const MONTHS: [&str; 12] = [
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

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum DateStyle {
    #[default]
    Short,
    Year,
    DaySlash,
    MonthSlash,
    Dots,
    YearFirst,
    /// Written by the person, with the letters that `write` knows.
    Own,
}

impl DateStyle {
    pub const ALL: [Self; 7] = [
        Self::Short,
        Self::Year,
        Self::DaySlash,
        Self::MonthSlash,
        Self::Dots,
        Self::YearFirst,
        Self::Own,
    ];

    /// `None` for one's own.
    pub fn pattern(self) -> Option<&'static str> {
        Some(match self {
            Self::Short => "d MMM",
            Self::Year => "d MMM yyyy",
            Self::DaySlash => "dd/MM/yyyy",
            Self::MonthSlash => "MM/dd/yyyy",
            Self::Dots => "dd.MM.yyyy",
            Self::YearFirst => "yyyy-MM-dd",
            Self::Own => return None,
        })
    }
}

/// The parts that a pattern of one's own can have.
pub const PARTS: [&str; 9] = [
    "ddd", "dddd", "d", "MMM", "MMMM", "MM", "yyyy", "yy", "'week' w",
];

/// The date in a pattern such as `dddd d MMMM yyyy`, as spreadsheets and Windows
/// write them. `w` is the week, and text between `'` stays as it is.
pub fn write(pattern: &str, date: LocalTime, week: i64) -> String {
    let day = DAYS[usize::from(date.weekday) % 7];
    let month = MONTHS[usize::from(date.month).clamp(1, 12) - 1];
    let mut text = String::new();
    let mut letters = pattern.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter == '\'' {
            text.extend(letters.by_ref().take_while(|next| *next != '\''));
            continue;
        }
        let mut count = 1;
        while matches!(letter, 'd' | 'M' | 'y' | 'w') && letters.next_if_eq(&letter).is_some() {
            count += 1;
        }
        text += &match (letter, count) {
            ('d', 1) => date.day.to_string(),
            ('d', 2) => format!("{:02}", date.day),
            ('d', 3) => day[..3].into(),
            ('d', _) => day.into(),
            ('M', 1) => date.month.to_string(),
            ('M', 2) => format!("{:02}", date.month),
            ('M', 3) => month[..3].into(),
            ('M', _) => month.into(),
            ('y', 1 | 2) => format!("{:02}", date.year.rem_euclid(100)),
            ('y', _) => date.year.to_string(),
            ('w', 1) => week.to_string(),
            ('w', _) => format!("{week:02}"),
            _ => letter.into(),
        };
    }
    text
}
