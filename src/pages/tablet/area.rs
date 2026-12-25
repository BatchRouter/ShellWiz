//! The part of the tablet that is used, as the desktop keeps it: how much is
//! left out at the left, right, top and bottom, each as a part of the whole.

/// What has to stay, so the tablet can still be used.
pub const LEAST: f64 = 0.1;

/// Brings a kept value back inside the tablet.
pub fn inside(area: &[f64]) -> [f64; 4] {
    let mut edges = [0.; 4];
    for (edge, &value) in edges.iter_mut().zip(area) {
        *edge = if value.is_finite() {
            value.clamp(0., 1. - LEAST)
        } else {
            0.
        };
    }
    for pair in edges.chunks_mut(2) {
        let most = ((1. - LEAST - pair[0]) * 1000.).round() / 1000.;
        pair[1] = pair[1].min(most).max(0.);
    }
    edges
}

pub fn parse(printed: &str) -> [f64; 4] {
    let numbers: Vec<f64> = printed
        .trim_start_matches("@ad")
        .trim()
        .trim_matches(['[', ']'])
        .split(',')
        .filter_map(|number| number.trim().parse().ok())
        .collect();
    inside(&numbers)
}

pub fn print(area: [f64; 4]) -> String {
    let [left, right, top, bottom] = inside(&area);
    format!("[{left:.3}, {right:.3}, {top:.3}, {bottom:.3}]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_area_outside_the_tablet_is_brought_back() {
        assert_eq!(inside(&[-0.5, 2., f64::NAN, 0.2]), [0., 0.9, 0., 0.2]);
        assert_eq!(inside(&[0.6, 0.6, 1.5, 0.5]), [0.6, 0.3, 0.9, 0.]);
        assert_eq!(inside(&[]), [0.; 4]);
        assert_eq!(parse("[0.25, 0.0, 0.1, 7.0]"), [0.25, 0., 0.1, 0.8]);
        assert_eq!(print([0.25, 0., 0., 0.]), "[0.250, 0.000, 0.000, 0.000]");
    }
}
