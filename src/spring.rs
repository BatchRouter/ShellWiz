//! How something goes on that a hand let go of. It keeps the speed of the hand
//! and is pulled to its place. The pull is just so strong that it never swings:
//! at most it goes a little too far and comes back once.

/// How strong the pull is. After a quarter of a second about 1 % is left.
const PULL: f64 = 26.0;

/// `away` is how far it is from its place, and `speed` how much that grows in a
/// second. Returns both for `seconds` later. Exact for a step of any length, so
/// it looks the same on a slow and on a fast display.
pub fn after(away: f64, speed: f64, seconds: f64) -> (f64, f64) {
    let gain = speed + PULL * away;
    let left = (-PULL * seconds).exp();
    (
        (away + gain * seconds) * left,
        (speed - PULL * gain * seconds) * left,
    )
}

/// The speed that something may have on its way without going too far at all.
pub fn no_further(away: f64, speed: f64) -> f64 {
    if away > 0.0 {
        speed.max(-PULL * away)
    } else {
        speed.min(-PULL * away)
    }
}

/// Close enough that nobody sees a difference.
pub fn rests(away: f64, speed: f64) -> bool {
    away.abs() < 0.3 && speed.abs() < 12.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All places on the way, one for each picture of a display.
    fn way(away: f64, speed: f64, pictures: f64) -> Vec<f64> {
        let mut now = (away, speed);
        let mut way = vec![away];
        while !rests(now.0, now.1) {
            now = after(now.0, now.1, 1.0 / pictures);
            way.push(now.0);
            assert!(way.len() < 200, "it never rests");
        }
        way
    }

    fn turns(way: &[f64]) -> usize {
        let steps: Vec<f64> = way.windows(2).map(|two| two[1] - two[0]).collect();
        steps.windows(2).filter(|two| two[0] * two[1] < 0.0).count()
    }

    #[test]
    fn it_comes_to_rest_soon_and_never_swings_twice() {
        for (away, speed) in [
            (300.0, 0.0),
            (300.0, 2500.0),
            (-300.0, 4000.0),
            (300.0, -20000.0),
            (0.0, 3000.0),
        ] {
            let way = way(away, speed, 60.0);
            assert!(way.len() < 40, "{away} {speed}: {} pictures", way.len());
            assert!(turns(&way) <= 1, "{away} {speed}: {way:?}");
        }
    }

    #[test]
    fn a_slow_display_shows_the_same_way() {
        let (slow, fast) = (way(200.0, 900.0, 30.0), way(200.0, 900.0, 120.0));
        for (index, place) in slow.iter().enumerate().take(8) {
            assert!((place - fast[index * 4]).abs() < 0.001);
        }
    }

    #[test]
    fn a_held_back_speed_never_goes_past_the_place() {
        for (away, speed) in [(200.0, -30000.0), (-200.0, 30000.0), (-50.0, 100.0)] {
            let way = way(away, no_further(away, speed), 60.0);
            assert!(way.iter().all(|place| place * away >= 0.0));
        }
        assert_eq!(no_further(200.0, 500.0), 500.0);
    }
}
