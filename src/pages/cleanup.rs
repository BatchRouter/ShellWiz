//! The card "Clean up" on the page Storage, and what was cleaned up below it.
mod done;
mod found;

use super::Shown;
use crate::{center, cleanup};
use eframe::egui::{Label, RichText, Ui};
use wiz_ui::{palette, settings::settings_card};

#[derive(Default)]
struct State {
    /// Looked up once, not while every frame is drawn.
    places: Option<Option<cleanup::Places>>,
    found: found::Found,
    done: done::Done,
}

/// `1 file`, `12,345 files`.
fn files(count: u64) -> String {
    let digits = count.to_string();
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{grouped} {}", if count == 1 { "file" } else { "files" })
}

const ROW: f32 = 20.;

/// A list of any length, of which only what can be seen is drawn.
fn list(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    rows: usize,
    mut row: impl FnMut(&mut Ui, usize),
) {
    eframe::egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(ROW * 10.)
        .auto_shrink([false, true])
        .show_rows(ui, ROW, rows, |ui, range| {
            for at in range {
                ui.horizontal(|ui| {
                    ui.set_height(ROW);
                    row(ui, at);
                });
            }
        });
}

/// A path that is cut short in the middle of the row, with the rest at the end.
fn entry(ui: &mut Ui, path: &std::path::Path, end: &str, button: impl FnOnce(&mut Ui)) {
    use eframe::egui::{Align, Layout};
    let muted = palette(ui.ctx()).muted;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        button(ui);
        ui.label(RichText::new(end).small().color(muted));
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let text = path.to_string_lossy();
            ui.add(Label::new(RichText::new(text.as_ref()).small()).truncate())
                .on_hover_text(text.as_ref());
        });
    });
}

pub fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let state = shown.state::<State>();
    ui.add_space(8.);
    let places = state.places.get_or_insert_with(cleanup::Places::system);
    let Some(places) = places.clone() else {
        settings_card(ui, "Clean up", None, |ui| {
            center::muted(ui, "Temporary files cannot be cleaned up for this account.");
        });
        return;
    };
    let mut changed = false;
    settings_card(ui, "Clean up", None, |ui| {
        changed = state.found.show(ui, &places);
    });
    if changed {
        state.done.reload();
    }
    state.done.show(ui, &places);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_grouped() {
        for (count, text) in [
            (0, "0 files"),
            (1, "1 file"),
            (999, "999 files"),
            (1000, "1,000 files"),
            (1_234_567, "1,234,567 files"),
        ] {
            assert_eq!(files(count), text);
        }
    }
}
