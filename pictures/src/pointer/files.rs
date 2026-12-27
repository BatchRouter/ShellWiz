//! The files that systems keep pointers in: Xcursor on Linux, and `.cur` and
//! `.ani` on Windows.
use super::{Colors, Drawing, Form, PACE, STEPS};

fn frames(form: Form) -> impl Iterator<Item = u32> {
    0..if form.moves() { STEPS } else { 1 }
}

/// All sizes in one file, as libXcursor reads it.
pub fn xcursor(form: Form, sizes: &[u32], colors: Colors) -> Vec<u8> {
    const PICTURE: u32 = 0xfffd_0002;
    const HEAD: u32 = 16;
    const ENTRY: u32 = 12;
    const PICTURE_HEAD: u32 = 36;
    let pictures: Vec<_> = sizes
        .iter()
        .flat_map(|size| frames(form).map(|step| (*size, form.draw(*size, colors, step))))
        .collect();
    let count = pictures.len() as u32;
    let mut out = b"Xcur".to_vec();
    let mut put = |numbers: &[u32]| out.extend(numbers.iter().flat_map(|n| n.to_le_bytes()));
    put(&[HEAD, 0x1_0000, count]);
    let mut at = HEAD + ENTRY * count;
    for (size, picture) in &pictures {
        put(&[PICTURE, *size, at]);
        at += PICTURE_HEAD + picture.rgba.len() as u32;
    }
    let delay = if form.moves() { PACE } else { 0 };
    for (size, Drawing { side, hot, rgba }) in &pictures {
        let [x, y] = *hot;
        put(&[PICTURE_HEAD, PICTURE, *size, 1, *side, *side, x, y, delay]);
        for [r, g, b, a] in rgba.as_chunks::<4>().0 {
            put(&[u32::from_le_bytes([*b, *g, *r, *a])]);
        }
    }
    out
}

/// All sizes of one picture in a `.cur` file.
fn cur(form: Form, sizes: &[u32], colors: Colors, step: u32) -> Vec<u8> {
    let pictures: Vec<_> = sizes
        .iter()
        .map(|size| form.draw(*size, colors, step))
        .collect();
    let mut out = Vec::new();
    let short = |out: &mut Vec<u8>, n: u32| out.extend((n as u16).to_le_bytes());
    for n in [0, 2, pictures.len() as u32] {
        short(&mut out, n);
    }
    let bodies: Vec<_> = pictures.iter().map(bitmap).collect();
    let mut at = 6 + 16 * pictures.len();
    for (picture, body) in pictures.iter().zip(&bodies) {
        // A side of 256 is written as 0.
        out.extend([picture.side as u8, picture.side as u8, 0, 0]);
        for n in picture.hot {
            short(&mut out, n);
        }
        out.extend((body.len() as u32).to_le_bytes());
        out.extend((at as u32).to_le_bytes());
        at += body.len();
    }
    out.extend(bodies.concat());
    out
}

/// A bitmap as icons have it: from the bottom up, with a mask of one bit for
/// each pixel below it, and the colors not multiplied with what they cover.
fn bitmap(Drawing { side, rgba, .. }: &Drawing) -> Vec<u8> {
    let side = *side;
    let mask = side.div_ceil(32) * 4;
    let mut out = Vec::new();
    let size = rgba.len() as u32 + mask * side;
    for n in [40, side, side * 2, 32 << 16 | 1, 0, size, 0, 0, 0, 0] {
        out.extend(n.to_le_bytes());
    }
    let rows = rgba.chunks_exact(side as usize * 4).rev();
    for [r, g, b, a] in rows.clone().flat_map(|row| row.as_chunks::<4>().0) {
        let plain = |value: &u8| {
            let whole = u16::from(*value) * 255;
            whole.checked_div(u16::from(*a)).unwrap_or(0).min(255) as u8
        };
        out.extend([plain(b), plain(g), plain(r), *a]);
    }
    for row in rows {
        let mut bits = vec![0_u8; mask as usize];
        for (x, pixel) in row.as_chunks::<4>().0.iter().enumerate() {
            if pixel[3] == 0 {
                bits[x / 8] |= 0x80 >> (x % 8);
            }
        }
        out.extend(bits);
    }
    out
}

/// The file for Windows: `.ani` for forms that move, and `.cur` for the others.
pub fn windows(form: Form, sizes: &[u32], colors: Colors) -> Vec<u8> {
    if !form.moves() {
        return cur(form, sizes, colors, 0);
    }
    let chunk = |name: &[u8; 4], body: &[u8]| {
        let mut out = name.to_vec();
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        // Each part starts at an even place.
        out.resize(out.len().next_multiple_of(2), 0);
        out
    };
    let head: Vec<u8> = [
        36,
        STEPS,
        STEPS,
        0,
        0,
        0,
        0,
        // Sixtieths of a second.
        (PACE * 60 / 1000).max(1),
        // The pictures are whole icon files.
        1,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let mut pictures = b"fram".to_vec();
    for step in frames(form) {
        pictures.extend(chunk(b"icon", &cur(form, sizes, colors, step)));
    }
    let mut all = b"ACON".to_vec();
    all.extend(chunk(b"anih", &head));
    all.extend(chunk(b"LIST", &pictures));
    chunk(b"RIFF", &all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLORS: Colors = Colors {
        body: [16, 22, 31],
        edge: [255, 255, 255],
        accent: [0x82, 0xc9, 0xff],
    };

    fn number(file: &[u8], at: usize) -> u32 {
        u32::from_le_bytes(file[at..at + 4].try_into().unwrap())
    }

    #[test]
    fn an_xcursor_file_says_where_each_picture_is() {
        let file = xcursor(Form::Wait, &[24, 48], COLORS);
        assert_eq!(&file[..4], b"Xcur");
        let count = number(&file, 12);
        assert_eq!(count, STEPS * 2);
        let mut end = 0;
        for entry in 0..count as usize {
            let size = number(&file, 16 + entry * 12 + 4);
            let at = number(&file, 16 + entry * 12 + 8) as usize;
            assert_eq!(number(&file, at), 36);
            assert_eq!(number(&file, at + 8), size);
            let side = number(&file, at + 16);
            assert_eq!(side, size * 4 / 3);
            assert_eq!(number(&file, at + 32), PACE);
            end = at + 36 + (side * side * 4) as usize;
        }
        assert_eq!(end, file.len());
    }

    #[test]
    fn a_cur_file_keeps_where_it_clicks_and_its_colors() {
        let file = windows(Form::Arrow, &[24, 48], COLORS);
        assert_eq!(file[..6], [0, 0, 2, 0, 2, 0]);
        assert_eq!(file[6..14], [32, 32, 0, 0, 6, 0, 4, 0]);
        let (long, at) = (number(&file, 14) as usize, number(&file, 18) as usize);
        assert_eq!(at, 6 + 2 * 16);
        assert_eq!(long, 40 + 32 * 32 * 4 + 32 * 4);
        assert_eq!(number(&file, 6 + 16 + 12) as usize, at + long);
        // Inside the arrow, 14 rows from the top and so 17 from the bottom.
        let pixel = at + 40 + (17 * 32 + 10) * 4;
        assert_eq!(file[pixel..pixel + 4], [31, 22, 16, 255]);
    }

    #[test]
    fn the_parts_of_an_ani_file_add_up() {
        let file = windows(Form::Busy, &[24], COLORS);
        assert_eq!(number(&file, 4) as usize + 8, file.len());
        assert_eq!(&file[8..16], b"ACONanih");
        let list = 20 + 36;
        assert_eq!(&file[list..list + 4], b"LIST");
        let mut at = list + 12;
        for _ in 0..STEPS {
            assert_eq!(&file[at..at + 4], b"icon");
            at += 8 + number(&file, at + 4).next_multiple_of(2) as usize;
        }
        assert_eq!(at, file.len());
    }
}
