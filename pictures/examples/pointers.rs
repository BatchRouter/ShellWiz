//! Every pointer in both looks on one sheet, as raw pixels: `pointers <file>`.
use shellwiz_pictures::pointer::{Colors, FORMS};

fn main() {
    let sizes = [24, 48, 96];
    let accent = [0x82, 0xc9, 0xff];
    let looks = [
        ([16, 22, 31], [255; 3], [236; 3]),
        ([250; 3], [16, 22, 31], [30, 38, 50]),
    ];
    let (cell, across) = (200, 8);
    let rows = FORMS.len().div_ceil(across) * 2;
    let wide = cell * across;
    let mut sheet = vec![0_u8; wide * cell * rows * 3];
    for (half, (body, edge, back)) in looks.into_iter().enumerate() {
        let first = wide * cell * rows / 2 * 3 * half;
        for pixel in sheet[first..first + wide * cell * rows / 2 * 3]
            .as_chunks_mut::<3>()
            .0
        {
            *pixel = back;
        }
        for (at, (form, _)) in FORMS.iter().enumerate() {
            let mut left = 4;
            for size in sizes {
                let drawing = form.draw(size, Colors { body, edge, accent }, 6);
                let side = drawing.side as usize;
                for (n, pixel) in drawing.rgba.as_chunks::<4>().0.iter().enumerate() {
                    let x = at % across * cell + left + n % side;
                    let y = (at / across + half * rows / 2) * cell + (cell - side) / 2 + n / side;
                    if x / cell != at % across {
                        continue;
                    }
                    for (to, from) in sheet[(y * wide + x) * 3..].iter_mut().zip(&pixel[..3]) {
                        *to = from + (u16::from(*to) * u16::from(255 - pixel[3]) / 255) as u8;
                    }
                }
                left += side / 2 + 14;
            }
        }
    }
    let file = std::env::args().nth(1).expect("a file");
    let head = format!("P6 {wide} {} 255\n", cell * rows).into_bytes();
    std::fs::write(file, [head, sheet].concat()).expect("written");
}
