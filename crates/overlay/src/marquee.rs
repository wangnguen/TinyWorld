//! Words that are too long for their room run: they stand still for `PAUSE` seconds, drift to the left, and the same
//! words follow after `GAP`. Once those stand where the first ones began, it starts again.

pub const PAUSE: f64 = 1.5;
/// CSS pixels per second, for the music corner.
pub const SPEED: f64 = 28.0;
/// CSS pixels between the end of the words and the same words again.
pub const GAP: f32 = 36.0;

/// How far words of this `width` have drifted to the left after `elapsed` seconds, with `speed` pixels in each. They stay where they are when they fit
/// into the room that is `available`.
pub fn marquee(width: f32, available: f32, elapsed: f64, speed: f64) -> f64 {
    if width <= available {
        return 0.0;
    }
    let cycle = f64::from(width + GAP);
    let period = PAUSE + cycle / speed;
    let phase = elapsed.max(0.0) % period;
    ((phase - PAUSE).max(0.0) * speed).min(cycle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_words_run_again_and_again_and_short_ones_stand_still() {
        let room = 100.0;
        assert_eq!(marquee(room - 1.0, room, 5.0, SPEED), 0.0, "they fit");
        let width = room + 100.0;
        assert_eq!(marquee(width, room, 1.0, SPEED), 0.0, "first they can be read");
        let moved = marquee(width, room, PAUSE + 2.0, SPEED);
        assert!((moved - 2.0 * SPEED).abs() < 1e-6);
        let period = PAUSE + f64::from(width + GAP) / SPEED;
        assert!(
            (marquee(width, room, period + PAUSE + 2.0, SPEED) - moved).abs() < 1e-6,
            "and again"
        );
    }
}
