//! What a column, or a bar off the bottom edge, draws in its own way.
use super::*;
use crate::clock::Face;

const TIME: (f32, f32) = (14.0, 17.0);
const DATE: (f32, f32) = (10.5, 13.0);

/// The height of one row, which grows with the text.
fn pitch(painter: &Painter, (_, height): (f32, f32)) -> f32 {
    height * crate::sizes::text(painter.ctx())
}

/// The rows of the clock in a column. No text is ever turned on its side.
pub(super) struct Clock {
    timer: Option<String>,
    time: Vec<String>,
    date: Vec<String>,
    /// Something of the face is left out, so the tooltip has to say it.
    pub(super) short: bool,
}

/// Keeps `text` in one row if it fits, and breaks it at its spaces, or a time
/// at its colons, if not. `None` when a part of it is still too wide.
fn rows(text: &str, fits: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    if fits(text) {
        return Some(vec![text.to_owned()]);
    }
    let mut found: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let parts = if fits(word) {
            vec![word]
        } else {
            word.split(':').collect()
        };
        for part in parts {
            if !fits(part) {
                return None;
            }
            match found.last_mut() {
                Some(row) if fits(&format!("{row} {part}")) && !word.contains(':') => {
                    row.push(' ');
                    row.push_str(part);
                }
                _ => found.push(part.to_owned()),
            }
        }
    }
    Some(found)
}

/// The date without its weekday and week, which a column has no room for.
fn day(date: &str) -> &str {
    let date = date.split_once(", ").map_or(date, |(_, rest)| rest);
    date.split_once(" · ").map_or(date, |(day, _)| day)
}

pub(super) fn clock(painter: &Painter, face: &Face, room: f32, show_date: bool) -> Clock {
    let fits = |(size, _): (f32, f32), weight: f32| {
        move |text: &str| {
            let font = fonts::font(painter.ctx(), size, weight);
            let galley = painter.layout_no_wrap(text.to_owned(), font, colors().text);
            galley.size().x <= room
        }
    };
    let time = rows(&face.time, fits(TIME, fonts::LABEL));
    let time = time.unwrap_or_else(|| vec![face.time.clone()]);
    let date = show_date
        .then(|| rows(day(&face.date), fits(DATE, fonts::REGULAR)))
        .flatten()
        .unwrap_or_default();
    let all = date.join(" ") == face.date;
    let short = !face.date.is_empty() && !all || face.other.is_some();
    let timer = face.timer.clone();
    Clock {
        timer,
        time,
        date,
        short,
    }
}

impl Clock {
    pub(super) fn height(&self, painter: &Painter) -> f32 {
        (self.lines(painter) + 8.0).max(36.0)
    }

    fn lines(&self, painter: &Painter) -> f32 {
        let timer = usize::from(self.timer.is_some());
        let time = self.time.len() as f32 * pitch(painter, TIME);
        time + (self.date.len() + timer) as f32 * pitch(painter, DATE)
    }

    pub(super) fn paint(&self, painter: &Painter, rect: Rect) {
        let mut top = rect.center().y - self.lines(painter) * 0.5;
        if let Some(timer) = &self.timer {
            let middle = pos2(rect.center().x, top + pitch(painter, DATE) * 0.5);
            let font = fonts::font(painter.ctx(), DATE.0, fonts::LABEL);
            painter.text(middle, Align2::CENTER_CENTER, timer, font, colors().accent);
            top += pitch(painter, DATE);
        }
        let parts = [
            (&self.time, TIME, fonts::LABEL, colors().text),
            (&self.date, DATE, fonts::REGULAR, colors().muted),
        ];
        for (rows, row_of, weight, color) in parts {
            let (size, height) = (row_of.0, pitch(painter, row_of));
            for row in rows {
                let middle = pos2(rect.center().x, top + height * 0.5);
                let font = fonts::font(painter.ctx(), size, weight);
                painter.text(middle, Align2::CENTER_CENTER, row, font, color);
                top += height;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clock_breaks_into_rows_only_when_it_has_to() {
        let fits = |limit: usize| move |text: &str| text.len() <= limit;
        let found = |text, limit| rows(text, fits(limit));
        assert_eq!(found("14:32", 6), Some(vec!["14:32".to_owned()]));
        let two = Some(vec!["2:32".to_owned(), "PM".to_owned()]);
        assert_eq!(found("2:32 PM", 5), two);
        let parts = Some(vec!["14".to_owned(), "32".to_owned()]);
        assert_eq!(found("14:32", 3), parts);
        let joined = Some(vec!["25 Dec".to_owned(), "2026".to_owned()]);
        assert_eq!(found("25 Dec 2026", 7), joined);
        assert_eq!(found("Christmas", 4), None);
        assert_eq!(day("Fri, 25 Dec · W52"), "25 Dec");
        assert_eq!(day("25/12"), "25/12");
    }
}
