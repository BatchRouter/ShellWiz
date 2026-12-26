//! The sign of a trial: how many minutes are left. A click asks what to do.

use super::colors;
use crate::{bar_edge::Dock, trial};
use eframe::egui::{Align2, Context, FontId, Rect, Sense, Ui, WidgetInfo, WidgetType, pos2, vec2};
use std::{cell::RefCell, process::Command, time::Duration};
use wiz_ui::watch::Files;

const LONG: f32 = 62.;
const TALL: f32 = 32.;

/// When it ends, read again when that was moved.
#[derive(Default)]
struct End {
    files: Option<Files>,
    left: Option<(std::time::Instant, Duration)>,
}

thread_local! {
    static END: RefCell<End> = RefCell::default();
}

fn left(ctx: &Context) -> Option<Duration> {
    let folder = trial::folder()?;
    END.with_borrow_mut(|end| {
        let first = end.files.is_none();
        let files = end
            .files
            .get_or_insert_with(|| Files::new(ctx, vec![trial::ends_file(&folder)]));
        if files.changed() || first {
            end.left = trial::left().map(|left| (std::time::Instant::now(), left));
        }
        let (read, left) = end.left?;
        Some(left.saturating_sub(read.elapsed()))
    })
}

/// The room along the bar, which is none outside of a trial.
pub fn width(dock: Dock) -> f32 {
    match trial::folder() {
        None => 0.,
        Some(_) if dock.vertical() => TALL,
        Some(_) => LONG,
    }
}

/// Minutes, rounded up so that it never says 0, and seconds at the end.
fn text(left: Duration) -> String {
    match left.as_secs() {
        seconds @ ..60 => format!("{seconds} s"),
        seconds => format!("{} min", seconds.div_ceil(60)),
    }
}

/// When the text changes the next time.
fn next(left: Duration) -> Duration {
    let step = if left <= Duration::from_secs(60) {
        1
    } else {
        60
    };
    let over = left.as_millis() % (step * 1000);
    Duration::from_millis(over as u64 + 20)
}

/// Draws it so that it ends at `end` along the bar.
pub fn show(ui: &mut Ui, dock: Dock, end: f32, middle: f32) {
    let Some(left) = left(ui.ctx()) else {
        return;
    };
    let rect = if dock.vertical() {
        Rect::from_min_size(pos2(middle - 24., end - TALL), vec2(48., TALL - 2.))
    } else {
        Rect::from_min_size(pos2(end - LONG, middle - 17.), vec2(LONG - 2., 34.))
    };
    let response = ui.interact(rect, ui.id().with("trial"), Sense::click());
    let text = text(left);
    let tip = "Trying it out. Click to end it or go on longer.";
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Button, true, format!("Trial, {text} left"))
    });
    let painter = ui.painter();
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 7., colors().surface);
    }
    let color = if left < Duration::from_secs(60) {
        colors().warning
    } else {
        colors().accent
    };
    let size = if dock.vertical() { 11. } else { 13. };
    let font = FontId::proportional(size);
    painter.text(rect.center(), Align2::CENTER_CENTER, &text, font, color);
    ui.ctx().request_repaint_after(next(left));
    if dock.tip(response, tip.to_owned()).clicked() {
        let asked = std::env::current_exe()
            .and_then(|program| Command::new(program).arg(trial::window::ASK).spawn());
        match asked {
            Ok(mut window) => drop(std::thread::spawn(move || window.wait())),
            Err(error) => crate::log(&format!("The trial could not ask: {error}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_changes_when_its_text_does() {
        let at = |millis| Duration::from_millis(millis);
        assert_eq!(text(at(900_000)), "15 min");
        assert_eq!(text(at(61_000)), "2 min");
        assert_eq!(text(at(59_500)), "59 s");
        for left in [899_990, 75_300, 60_000, 12_345] {
            let after = at(left).saturating_sub(next(at(left)));
            assert_ne!(text(at(left)), text(after), "{left}");
        }
    }
}
