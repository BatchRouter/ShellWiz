use super::{
    accents,
    draw::{accent_places, places},
    layout::{Key, Kind, Layout, Modifier, rows},
    press::{LONG, Presses, Send, Stays},
};
use eframe::egui::{Rect, pos2, vec2};

/// Latin-1 signs have their own number as symbol, the rest these.
fn number(sign: char) -> u32 {
    let number = u32::from(sign);
    if number < 0x100 {
        number
    } else {
        0x0100_0000 + number
    }
}

fn layout(keys: &[(u8, [char; 4])]) -> Layout {
    Layout {
        keys: keys
            .iter()
            .map(|(code, signs)| (*code, signs.map(|s| (s != ' ').then_some(s))))
            .collect(),
    }
}

fn swedish() -> Layout {
    layout(&[
        (3, ['2', '"', '@', ' ']),
        (18, ['e', 'E', '€', ' ']),
        (26, ['å', 'Å', ' ', ' ']),
        (39, ['ö', 'Ö', ' ', ' ']),
        (86, ['<', '>', '|', ' ']),
    ])
}

fn key(layout: &Layout, code: u8) -> Key {
    let all = rows(layout).into_iter().flatten();
    let mut all = all.filter(|key| key.code == code && key.kind != Kind::Hide);
    all.next().expect("the key")
}

fn stroke(code: u8, held: &[Modifier]) -> Option<Send> {
    let held = held.to_vec();
    Some(Send::Stroke { code, held })
}

/// The key goes down and up again at once.
fn tap(presses: &mut Presses, key: Key, layout: &Layout) -> Option<Send> {
    let down = presses.press(key, layout, 0.);
    let up = presses.release(None);
    down.or(up)
}

#[test]
fn only_keys_with_a_sign_are_there_and_altgr_only_when_it_gives_something() {
    let swedish = swedish();
    let codes: Vec<u8> = rows(&swedish)
        .into_iter()
        .flatten()
        .map(|k| k.code)
        .collect();
    for wanted in [3, 18, 26, 39, 86, 15, 1, 57, 105, Modifier::AltGr.code()] {
        assert!(codes.contains(&wanted), "{wanted} in {codes:?}");
    }
    assert!(!codes.contains(&17));
    let plain = layout(&[(18, ['e', 'E', ' ', ' '])]);
    let all = rows(&plain).into_iter().flatten();
    assert!(all.into_iter().all(|k| k.code != Modifier::AltGr.code()));
}

#[test]
fn a_modifier_is_down_for_one_key_and_twice_until_pressed_again() {
    let layout = swedish();
    let mut presses = Presses::default();
    let shift = key(&layout, Modifier::Shift.code());
    let two = key(&layout, 3);
    assert_eq!(presses.press(shift, &layout, 0.), None);
    assert_eq!(presses.stays(Modifier::Shift), Stays::Once);
    assert_eq!(
        tap(&mut presses, two, &layout),
        stroke(3, &[Modifier::Shift])
    );
    assert_eq!(tap(&mut presses, two, &layout), stroke(3, &[]));

    presses.press(shift, &layout, 0.);
    presses.press(shift, &layout, 0.);
    assert_eq!(presses.stays(Modifier::Shift), Stays::Locked);
    for _ in 0..3 {
        assert_eq!(
            tap(&mut presses, two, &layout),
            stroke(3, &[Modifier::Shift])
        );
    }
    presses.press(shift, &layout, 0.);
    assert_eq!(presses.stays(Modifier::Shift), Stays::Up);
}

#[test]
fn several_modifiers_go_with_one_key() {
    let layout = swedish();
    let mut presses = Presses::default();
    for code in [Modifier::Ctrl.code(), Modifier::Alt.code()] {
        presses.press(key(&layout, code), &layout, 0.);
    }
    let e = key(&layout, 18);
    // With Ctrl no accents are offered, so it goes out as it is pressed.
    let held = [Modifier::Ctrl, Modifier::Alt];
    assert_eq!(presses.press(e, &layout, 0.), stroke(18, &held));
}

#[test]
fn a_held_key_repeats_and_stops_when_let_go() {
    let layout = swedish();
    let mut presses = Presses::default();
    let back = key(&layout, 14);
    assert_eq!(presses.press(back, &layout, 1.), stroke(14, &[]));
    let (early, wait) = presses.tick(1.1, &[]);
    assert_eq!(early, None);
    assert!((wait.unwrap() - (LONG - 0.1)).abs() < 1e-9);
    assert_eq!(presses.tick(1. + LONG, &[]).0, stroke(14, &[]));
    assert_eq!(presses.tick(1. + LONG + 0.01, &[]).0, None);
    assert_eq!(presses.tick(1. + LONG + 0.05, &[]).0, stroke(14, &[]));
    assert_eq!(presses.release(None), None);
    assert_eq!(presses.tick(9., &[]), (None, None));
}

#[test]
fn a_long_press_offers_the_accents_of_the_letter() {
    let layout = swedish();
    let mut presses = Presses::default();
    let e = key(&layout, 18);
    // A short touch writes the letter itself.
    assert_eq!(presses.press(e, &layout, 0.), None);
    assert_eq!(presses.release(None), stroke(18, &[]));
    assert_eq!(presses.press(e, &layout, 0.), None);
    assert_eq!(presses.tick(LONG, &[]), (None, None));
    let (_, offered) = presses.offered().expect("accents");
    assert_eq!(&offered[..2], ['é', 'è']);
    assert_eq!(presses.release(Some(1)), Some(Send::Text('è')));
    // Let go beside them, it writes the letter.
    presses.press(e, &layout, 0.);
    presses.tick(LONG, &[]);
    assert_eq!(presses.release(None), stroke(18, &[]));
}

#[test]
fn accents_keep_the_case_of_the_letter() {
    assert!(accents::of('E').contains(&'É'));
    assert!(!accents::of('S').contains(&'ß'));
    assert_eq!(accents::of('α'), ['ά']);
    assert_eq!(accents::of('Ω'), ['Ώ']);
    assert!(accents::of('7').is_empty());
}

#[test]
fn every_key_is_inside_and_large_enough_for_a_finger() {
    let full: Vec<(u8, [char; 4])> = (2..=13)
        .chain(16..=27)
        .chain(30..=41)
        .chain(43..=53)
        .chain([86])
        .map(|code| (code, ['x', 'X', 'y', ' ']))
        .collect();
    let layout = layout(&full);
    let area = Rect::from_min_size(pos2(8., 30.), vec2(804., 260.));
    let places = places(area, &layout);
    for (key, place) in &places {
        assert!(area.expand(0.5).contains_rect(*place), "{key:?} {place:?}");
        assert!(
            place.width() >= 40. && place.height() >= 40.,
            "{key:?} {place:?}"
        );
    }
    for (index, (_, place)) in places.iter().enumerate() {
        let mut later = places.iter().skip(index + 1);
        assert!(later.all(|(_, other)| !place.shrink(0.5).intersects(*other)));
    }
    let top = places[1].1;
    let offered = accent_places(area, top, 6);
    assert!(offered.iter().all(|a| a.top() > top.bottom()));
    let corner = Rect::from_min_size(pos2(780., 200.), vec2(30., 45.));
    let offered = accent_places(area, corner, 8);
    assert!(offered.iter().all(|a| a.right() <= area.right() + 0.5));
}

#[cfg(target_os = "linux")]
mod said_by_the_system {
    use super::super::native::{codes, layout_of};
    use super::*;

    fn marks(layout: &Layout, code: u8) -> String {
        let marks = layout.marks(code).into_iter();
        marks.map(|sign| sign.unwrap_or(' ')).collect()
    }

    fn keys(all: &[(u8, [char; 4])]) -> Layout {
        layout_of(
            all.iter()
                .map(|(code, signs)| (*code, signs.map(|s| if s == ' ' { 0 } else { number(s) }))),
        )
    }

    #[test]
    fn swedish_and_german_letters_and_their_dead_keys() {
        let se = keys(&[(26, ['å', 'Å', ' ', ' '])]);
        assert_eq!(marks(&se, 26), "åÅ  ");
        // The key left of Backspace leaves an accent for the next letter.
        let se = layout_of([(13, [0xfe51, 0xfe50, u32::from('±'), 0])]);
        assert_eq!(marks(&se, 13), "´`± ");
        let de = keys(&[(21, ['z', 'Z', ' ', ' ']), (12, ['ß', '?', '\\', ' '])]);
        assert_eq!(marks(&de, 21), "zZ  ");
        assert_eq!(marks(&de, 12), "ß?\\ ");
    }

    #[test]
    fn french_has_digits_with_shift() {
        let fr = layout_of([
            (3, [u32::from('é'), u32::from('2'), u32::from('~'), 0]),
            (16, [u32::from('a'), u32::from('A'), u32::from('æ'), 0]),
            (26, [0xfe52, 0xfe57, 0, 0]),
        ]);
        assert_eq!(marks(&fr, 3), "é2~ ");
        assert_eq!(marks(&fr, 16), "aAæ ");
        assert_eq!(marks(&fr, 26), "^¨  ");
    }

    #[test]
    fn greek_has_symbols_of_its_own_numbers() {
        // XKB names them Greek_alpha, Greek_ALPHA and Greek_finalsmallsigma.
        let gr = layout_of([(30, [0x7e1, 0x7c1, 0, 0]), (17, [0x7f3, 0x7d2, 0, 0])]);
        assert_eq!(marks(&gr, 30), "αΑ  ");
        assert_eq!(marks(&gr, 17), "ςΣ  ");
    }

    #[test]
    fn keys_without_a_sign_are_left_out() {
        let layout = layout_of([(14, [0xff08, 0xff08, 0, 0]), (57, [0x20, 0x20, 0, 0])]);
        assert_eq!(layout, Layout::default());
    }

    #[test]
    fn the_held_keys_are_pressed_first() {
        assert_eq!(codes(30, &[Modifier::Ctrl, Modifier::Shift]), [29, 42, 30]);
    }
}
