pub fn pixels() -> Vec<u8> {
    let mut rgba = Vec::new();
    for y in 0..64 {
        for x in 0..64 {
            let u = (x as f32 - 5.) / 54.;
            let v = (y as f32 - 15.) / 34.;
            let dist = (((x as f32 - 31.5).abs() - 18.).max(0.).powi(2)
                + ((y as f32 - 31.5).abs() - 18.).max(0.).powi(2))
            .sqrt();
            let mut px = if dist > 13.5 {
                [0, 0, 0, 0]
            } else {
                [15, 28, 44, 255]
            };
            if (0.0..1.0).contains(&v) {
                for (a, b, col) in [
                    (0.0, 0.22, [99, 165, 249, 255]),
                    (0.44, 0.22, [143, 216, 255, 255]),
                    (0.44, 0.58, [65, 155, 217, 255]),
                    (0.8, 0.58, [115, 240, 208, 255]),
                ] {
                    if ((u - a - (b - a) * v) - 0.098).abs() < 0.1 {
                        px = col
                    }
                }
            }
            rgba.extend(px);
        }
    }
    rgba
}
