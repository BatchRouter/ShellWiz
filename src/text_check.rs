//! For the test box: writes down every text that does not fit where it is
//! drawn. Only in development builds, and only when `SHELLWIZ_TEXT_CHECK`
//! names the file.
use eframe::egui::{Context, LayerId, Rect, Shape, epaint::ClippedShape};
use std::{
    collections::HashSet,
    io::Write,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

/// One text of a frame.
struct Text<'a> {
    words: &'a str,
    place: Rect,
    seen: Rect,
    cut: bool,
}

fn file() -> Option<&'static PathBuf> {
    static FILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    FILE.get_or_init(|| std::env::var_os("SHELLWIZ_TEXT_CHECK").map(PathBuf::from))
        .as_ref()
}

/// Call after a window is drawn.
pub fn look(ctx: &Context, window: &str) {
    let Some(file) = file() else { return };
    let mut layers: Vec<LayerId> = ctx.memory(|memory| memory.layer_ids().collect());
    if !layers.contains(&LayerId::background()) {
        layers.push(LayerId::background());
    }
    let mut found = Vec::new();
    ctx.graphics(|graphics| {
        for layer in layers {
            if let Some(list) = graphics.get(layer) {
                let mut texts = Vec::new();
                list.all_entries()
                    .for_each(|shape| collect(&shape.shape, shape, &mut texts));
                found.extend(problems(&texts));
            }
        }
    });
    static SAID: Mutex<Option<HashSet<String>>> = Mutex::new(None);
    let mut said = SAID
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let said = said.get_or_insert_default();
    let new: String = found
        .into_iter()
        .map(|problem| format!("{window}: {problem}\n"))
        .filter(|line| said.insert(line.clone()))
        .collect();
    if new.is_empty() {
        return;
    }
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file);
    if let Err(error) = file.and_then(|mut file| file.write_all(new.as_bytes())) {
        crate::log(&format!("The text check was not written: {error}"));
    }
}

fn collect<'a>(shape: &'a Shape, all: &ClippedShape, texts: &mut Vec<Text<'a>>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|one| collect(one, all, texts)),
        Shape::Text(text) if !text.galley.text().trim().is_empty() => {
            if text.opacity_factor <= 0. {
                return;
            }
            for row in &text.galley.rows {
                let (Some(first), Some(last)) = (row.glyphs.first(), row.glyphs.last()) else {
                    continue;
                };
                let corner = text.pos + row.pos.to_vec2();
                let place = Rect::from_min_max(
                    corner + eframe::egui::vec2(first.pos.x, 0.),
                    corner + eframe::egui::vec2(last.max_x(), row.size.y),
                );
                // What is all outside is scrolled away, not cut off.
                if all.clip_rect.intersects(place) {
                    texts.push(Text {
                        words: text.galley.text(),
                        place,
                        seen: all.clip_rect,
                        cut: text.galley.elided,
                    });
                }
            }
        }
        _ => {}
    }
}

/// A text may reach this far out of its place without anybody seeing it.
const SPARE: f32 = 1.5;

fn problems(texts: &[Text<'_>]) -> Vec<String> {
    let mut found = Vec::new();
    for (at, one) in texts.iter().enumerate() {
        let words = one.words.replace('\n', " / ");
        if one.cut {
            found.push(format!("ends early: \"{words}\""));
        }
        // Lists scroll up and down, so only the sides tell of a place too small.
        if one.place.left() < one.seen.left() - SPARE
            || one.place.right() > one.seen.right() + SPARE
        {
            found.push(format!("wider than its place: \"{words}\""));
        }
        for other in &texts[at + 1..] {
            // A shadow is the same text again, a little to the side.
            if one.words == other.words {
                continue;
            }
            // Only what is seen of both can meet.
            let both = one.place.intersect(one.seen);
            let both = both.intersect(other.place.intersect(other.seen));
            // Lines of letters have air above and below, which may meet.
            if both.width() > SPARE && both.height() > 3. {
                let other = other.words.replace('\n', " / ");
                found.push(format!("on another: \"{words}\" and \"{other}\""));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn text(words: &str, x: f32, width: f32, cut: bool) -> Text<'_> {
        Text {
            words,
            place: Rect::from_min_size(pos2(x, 0.), vec2(width, 16.)),
            seen: Rect::from_min_size(pos2(0., 0.), vec2(100., 100.)),
            cut,
        }
    }

    #[test]
    fn finds_what_does_not_fit() {
        assert!(problems(&[text("fits", 0., 40., false), text("too", 50., 40., false)]).is_empty());
        let found = problems(&[
            text("long", 80., 40., false),
            text("short…", 0., 40., true),
            text("over", 20., 40., false),
            // A shadow, and a text that is scrolled out of its own list.
            text("over", 21., 40., false),
            Text {
                seen: Rect::from_min_size(pos2(0., 40.), vec2(100., 100.)),
                ..text("gone", 0., 40., false)
            },
        ]);
        assert_eq!(
            found,
            [
                "wider than its place: \"long\"",
                "ends early: \"short…\"",
                "on another: \"short…\" and \"over\"",
                "on another: \"short…\" and \"over\"",
            ]
        );
    }
}
