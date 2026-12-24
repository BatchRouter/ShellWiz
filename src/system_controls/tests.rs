use std::cell::Cell;

use super::*;

const SECTIONS: [Section; 4] = [
    Section::Mouse,
    Section::Keyboard,
    Section::Accessibility,
    Section::Power,
];

fn pointer_speed() -> Row {
    Row {
        spec: catalog::settings(Section::Mouse, false)[0].settings[0],
        windows: Ok(10),
        draft: Some(12),
        error: None,
    }
}

#[test]
fn apply_requires_a_draft_and_verifies_the_windows_value() {
    let mut row = pointer_speed();
    let actual = Cell::new(10);
    let mut writes = 0;
    row.apply(
        || Ok(actual.get()),
        |before, after| {
            assert_eq!(before, 10);
            writes += 1;
            actual.set(after);
            Ok(())
        },
    );
    assert_eq!(writes, 1);
    assert_eq!(row.windows, Ok(12));
    assert_eq!(row.draft, None);
    assert!(row.error.is_none());
    row.apply(
        || panic!("a clean row needs no read"),
        |_, _| panic!("a clean row needs no write"),
    );
}

#[test]
fn a_concurrent_change_requires_review_and_failed_writes_keep_the_draft() {
    let mut row = pointer_speed();
    row.apply(
        || Ok(11),
        |_, _| panic!("the Windows value changed since editing"),
    );
    assert_eq!(row.windows, Ok(11));
    assert_eq!(row.draft, Some(12));
    assert!(
        row.error
            .as_ref()
            .unwrap()
            .contains(wording("changed in Windows", "changed elsewhere"))
    );
    row.apply(|| Ok(11), |_, _| Err("Denied".into()));
    assert_eq!(row.draft, Some(12));
    assert!(row.error.as_ref().unwrap().contains("Denied"));
    row.apply(|| Ok(11), |_, _| Ok(()));
    assert_eq!(row.draft, Some(12));
    assert!(
        row.error
            .as_ref()
            .unwrap()
            .contains(wording("Windows reports 11", "The system reports 11"))
    );
}

#[test]
fn system_cards_fit_at_350_and_900_points_without_staging_edits() {
    for width in [350.0, 900.0] {
        for section in SECTIONS {
            let cards = catalog::settings(section, true)
                .into_iter()
                .map(|group| Card {
                    title: group.title,
                    rows: group
                        .settings
                        .into_iter()
                        .map(|spec| Row {
                            spec,
                            // Include unusual native values to catch clamping during rendering.
                            windows: Ok(match spec.editor {
                                Editor::Slider(_, max, _) => max + 1,
                                Editor::Wheel => u32::MAX,
                                Editor::Choices(options) => options[0].0,
                            }),
                            draft: None,
                            error: None,
                        })
                        .collect(),
                })
                .collect();
            let mut view = SystemControls::default();
            view.pages[section as usize] = Some(Page {
                cards,
                plan: Err("Test fixture".into()),
                status: None,
            });
            let context = egui::Context::default();
            wiz_ui::configure_product_local(&context, wiz_ui::Product::ShellWiz);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 1200.0),
                )),
                ..Default::default()
            };
            let _output = context.run_ui(input, |ui| {
                let right = ui.max_rect().right();
                view.show(ui, section);
                assert!(
                    ui.min_rect().right() <= right + 1.0,
                    "settings content exceeds {width} points"
                );
            });
            let page = view.pages[section as usize].as_ref().unwrap();
            assert!(
                page.cards
                    .iter()
                    .flat_map(|card| &card.rows)
                    .all(|row| row.draft.is_none())
            );
        }
    }
}

#[test]
#[ignore = "reads current desktop settings without writing or printing values"]
fn windows_settings_readback_probe() {
    let mut total = 0;
    let mut readable = 0;
    for section in SECTIONS {
        let page = Page::load(section);
        for row in page.cards.iter().flat_map(|card| &card.rows) {
            total += 1;
            readable += usize::from(row.windows.is_ok());
            assert!(row.draft.is_none());
        }
    }
    println!("Windows system controls readable: {readable}/{total}");
    assert!(readable >= 10);
}
