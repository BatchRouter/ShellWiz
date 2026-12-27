//! The time in other cities, from the time zones that the search knows.
use super::{layout::Size, *};
use eframe::egui::{Context, Key, Ui, UiBuilder};
use std::sync::mpsc::{self, Receiver};
use wiz_ui::{Button, Icon};

const ROW: f32 = 28.;
const HEAD: f32 = 36.;

pub fn rows(size: Size) -> usize {
    match size {
        Size::Small => 2,
        Size::Medium => 4,
        Size::Large => 6,
    }
}

pub fn size(size: Size) -> Vec2 {
    let width = of_size(size, [vec2(200., 0.), vec2(WIDTH, 0.), vec2(320., 0.)]).x;
    vec2(width, HEAD + rows(size) as f32 * ROW + 10.)
}

/// What a city's row says: the time, and the day when it is another one.
#[derive(Clone, PartialEq, Debug)]
struct Time {
    city: String,
    text: String,
}

/// `21:00 in Tokyo, tomorrow` as the search answers it.
fn parse(city: &str, answer: &str) -> Option<Time> {
    let (time, place) = answer.split_once(" in ")?;
    let text = match place.split_once(", ") {
        Some((_, day)) => format!("{day} {time}"),
        None => time.to_owned(),
    };
    Some(Time {
        city: city.to_owned(),
        text,
    })
}

fn time_in(city: &str, twelve_hours: bool) -> Option<Time> {
    let answers = crate::zones::answers(&format!("time in {city}"), twelve_hours);
    parse(city, answers.first()?)
}

/// What the answers were asked for: the minute, the cities and the clock.
type Asked = (u64, Vec<String>, bool);

#[derive(Default)]
pub struct World {
    times: Vec<Time>,
    asked: Option<Asked>,
    answer: Option<Receiver<Vec<Time>>>,
    typed: String,
    check: Option<Receiver<Option<String>>>,
    unknown: bool,
}

pub enum Change {
    Add(String),
    Remove(usize),
}

fn minute() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |time| time.as_secs() / 60)
}

impl World {
    /// Asks away from the drawing, once a minute, because it reads files.
    fn refresh(&mut self, ctx: &Context, cities: &[String], twelve_hours: bool) {
        if let Some(times) = self
            .answer
            .as_ref()
            .and_then(|answer| answer.try_recv().ok())
        {
            self.times = times;
            self.answer = None;
        }
        let wanted = (minute(), cities.to_vec(), twelve_hours);
        if self.answer.is_some() || self.asked.as_ref() == Some(&wanted) {
            return;
        }
        let (send, answer) = mpsc::channel();
        let cities = cities.to_vec();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let times = cities
                .iter()
                .filter_map(|city| time_in(city, twelve_hours))
                .collect();
            let _ = send.send(times);
            ctx.request_repaint();
        });
        self.answer = Some(answer);
        self.asked = Some(wanted);
    }

    /// Each city with what its clock says, for other places than the widget.
    pub(super) fn times(
        &mut self,
        ctx: &Context,
        cities: &[String],
        twelve_hours: bool,
    ) -> Vec<(String, String)> {
        self.refresh(ctx, cities, twelve_hours);
        let time = |city: &String| {
            let found = self.times.iter().find(|time| time.city == *city);
            let text = found.map_or_else(String::new, |time| time.text.clone());
            (city.clone(), text)
        };
        cities.iter().map(time).collect()
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        size: Size,
        cities: &[String],
        twelve_hours: bool,
        editing: bool,
    ) -> Option<Change> {
        self.refresh(ui.ctx(), cities, twelve_hours);
        card(ui.painter(), rect, false);
        line(ui.painter(), rect, 20., "World clock", "");
        let mut change = None;
        for (index, city) in cities.iter().take(rows(size)).enumerate() {
            let y = HEAD + index as f32 * ROW + ROW / 2.;
            let time = self.times.iter().find(|time| time.city == *city);
            let value = time.map_or("", |time| &time.text);
            if editing {
                line(ui.painter(), rect, y, city, "");
                let at = pos2(rect.right() - 24., rect.top() + y);
                let cross = Rect::from_center_size(at, Vec2::splat(24.));
                let label = format!("Remove {city}");
                if ui.put(cross, Button::icon(Icon::Close, &label)).clicked() {
                    change = Some(Change::Remove(index));
                }
            } else {
                line(ui.painter(), rect, y, city, value);
            }
        }
        if editing && cities.len() < rows(size) {
            let top = rect.top() + HEAD + cities.len() as f32 * ROW;
            let field = Rect::from_min_max(
                pos2(rect.left() + 14., top),
                pos2(rect.right() - 14., top + ROW),
            );
            change = self.field(ui, field).or(change);
        }
        change
    }

    fn field(&mut self, ui: &mut Ui, rect: Rect) -> Option<Change> {
        let hint = if self.unknown {
            "No city matches"
        } else {
            "Add a city"
        };
        let mut child = ui.new_child(UiBuilder::new().max_rect(rect).id_salt("city"));
        let field = wiz_ui::text_edit(&child, &mut self.typed)
            .hint_text(hint)
            .char_limit(40)
            .desired_width(rect.width())
            .show(&mut child)
            .response;
        if field.changed() {
            self.unknown = false;
        }
        if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            let city = self.typed.trim().to_owned();
            let (send, check) = mpsc::channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = send.send(time_in(&city, false).map(|time| titled(&time.city)));
                ctx.request_repaint();
            });
            self.check = Some(check);
        }
        let found = self.check.as_ref()?.try_recv().ok()?;
        self.check = None;
        self.unknown = found.is_none();
        let city = found?;
        self.typed.clear();
        Some(Change::Add(city))
    }
}

/// `new york` as `New York`.
fn titled(city: &str) -> String {
    let words = city.split_whitespace().map(|word| {
        let mut letters = word.chars();
        letters.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(letters).collect()
        })
    });
    words.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_of_the_search_become_rows() {
        assert_eq!(parse("Tokyo", "21:00 in Tokyo").unwrap().text, "21:00");
        assert_eq!(
            parse("Auckland", "1:00 AM in Auckland, tomorrow")
                .unwrap()
                .text,
            "tomorrow 1:00 AM"
        );
        assert_eq!(parse("x", "nothing"), None);
        assert_eq!(titled("new  york"), "New York");
        for city in super::super::layout::CITIES {
            assert!(time_in(city, false).is_some(), "{city}");
        }
    }
}
