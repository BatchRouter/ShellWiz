use super::*;

/// A page with lines of different lengths, like text.
fn page(rows: usize) -> Vec<[u8; 4]> {
    let mut seed = 7_u32;
    let mut pixels = Vec::new();
    for row in 0..rows {
        if row % 9 == 0 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        }
        for x in 0..WIDTH {
            let word = (seed >> (x / 9 % 24)) & 1 == 1 && row % 9 > 2;
            let shade = if word { 40 } else { 250 };
            pixels.push([shade, shade, shade, 255]);
        }
    }
    pixels
}

const WIDTH: usize = 200;
const HEAD: usize = 20;
const FOOT: usize = 12;
const HEIGHT: usize = 220;

/// The window with a header, a line at the bottom and the page from `from`.
/// `line` is the shade of that line.
fn window(page: &[[u8; 4]], from: usize, line: u8) -> Picture {
    let seen = HEIGHT - HEAD - FOOT;
    let mut pixels = vec![[90, 90, 120, 255]; HEAD * WIDTH];
    pixels.extend_from_slice(&page[from * WIDTH..(from + seen) * WIDTH]);
    pixels.extend(vec![[line, line, 60, 255]; FOOT * WIDTH]);
    // A line at the edges, as GTK draws it where there is more.
    for row in [HEAD, HEIGHT - FOOT - 1] {
        let more = if row == HEAD {
            from > 0
        } else {
            (from + seen) * WIDTH < page.len()
        };
        if more {
            pixels[row * WIDTH..(row + 1) * WIDTH]
                .iter_mut()
                .step_by(9)
                .for_each(|pixel| *pixel = [150, 150, 150, 255]);
        }
    }
    // The scroll bar goes down while the page goes up.
    for row in 0..30 {
        let at = (HEAD + (from / 8).min(150) + row) * WIDTH + WIDTH - 4;
        pixels[at..at + 4].fill([128, 128, 128, 255]);
    }
    Picture::new([WIDTH, HEIGHT], pixels.concat()).unwrap()
}

/// What of a joined picture has to be the page, without the scroll bar.
fn is_page(joined: &Picture, page: &[[u8; 4]], rows: usize) -> bool {
    (0..rows).all(|row| {
        (0..WIDTH - 10)
            .all(|x| joined.at(x as i32, (HEAD + row) as i32) == Some(page[row * WIDTH + x]))
    })
}

#[test]
fn a_page_is_joined_without_doubled_or_missing_rows() {
    let page = page(900);
    let seen = HEIGHT - HEAD - FOOT;
    let mut joiner = Joiner::new(window(&page, 0, 30));
    let (mut from, mut clicks) = (0, 1);
    let mut steps = 0;
    loop {
        let next = (from + clicks as usize * 23).min(900 - seen);
        let step = joiner.add(&window(&page, next, 30));
        if next == from {
            assert_eq!(step, Step::Same);
            break;
        }
        assert_eq!(step, Step::Joined(next - from), "from {from}");
        from = next;
        clicks = joiner.clicks(clicks_rows(step));
        steps += 1;
    }
    // Large steps after the first one.
    assert!(steps < 12, "{steps} steps");
    let joined = joiner.finish();
    assert_eq!(joined.size, [WIDTH, HEAD + 900 + FOOT]);
    assert!(is_page(&joined, &page, 900));
    assert_eq!(
        joined.at(5, (HEAD + 900 + 3) as i32),
        Some([30, 30, 60, 255])
    );
}

fn clicks_rows(step: Step) -> usize {
    match step {
        Step::Joined(rows) => rows,
        _ => 0,
    }
}

#[test]
fn a_line_at_the_bottom_that_changes_is_shown_once() {
    let page = page(600);
    let mut joiner = Joiner::new(window(&page, 0, 30));
    for (from, line) in [(40, 60), (110, 90), (190, 130)] {
        assert!(matches!(
            joiner.add(&window(&page, from, line)),
            Step::Joined(_)
        ));
    }
    let joined = joiner.finish();
    let seen = HEIGHT - HEAD - FOOT;
    assert_eq!(joined.size[1], HEAD + 190 + seen + FOOT);
    // Its last row has the line at the edge, because the page goes on.
    assert!(is_page(&joined, &page, 190 + seen - 1));
}

#[test]
fn another_page_and_another_size_do_not_fit() {
    let page = page(600);
    let mut joiner = Joiner::new(window(&page, 0, 30));
    // Too far away: nothing of the first picture is left.
    assert_eq!(joiner.add(&window(&page, 300, 30)), Step::Lost);
    let small = Picture::new([10, 10], vec![0; 400]).unwrap();
    assert_eq!(joiner.add(&small), Step::Lost);
    // What was there before is kept.
    assert_eq!(joiner.finish(), window(&page, 0, 30));
}

#[test]
fn an_even_list_is_told_by_how_far_it_went_before() {
    // The same three lines again and again, with one that is different.
    let mut page = page(27).repeat(30);
    for pixel in &mut page[200 * WIDTH..204 * WIDTH] {
        *pixel = [10, 10, 10, 255];
    }
    let mut joiner = Joiner::new(window(&page, 0, 30));
    assert_eq!(joiner.add(&window(&page, 10, 30)), Step::Joined(10));
    let clicks = joiner.clicks(10) as usize;
    let next = 10 + clicks * 10;
    assert_eq!(
        joiner.add(&window(&page, next, 30)),
        Step::Joined(next - 10)
    );
}

#[test]
fn an_endless_page_ends_somewhere() {
    let page = page(LONGEST + 600);
    let mut joiner = Joiner::new(window(&page, 0, 30));
    let mut from = 0;
    let last = loop {
        from += 100;
        match joiner.add(&window(&page, from, 30)) {
            Step::Joined(100) => {}
            step => break step,
        }
    };
    assert_eq!(last, Step::Full);
    let height = joiner.finish().size[1];
    assert!((LONGEST..LONGEST + 100).contains(&height), "{height}");
}
