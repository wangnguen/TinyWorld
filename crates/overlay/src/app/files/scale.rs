//! The sizes a video can be made to fit in, along a line to drag on. Every step along it is the same part of the size, so
//! that small videos and large ones are as easy to set.

use tinyworld_backend::files::Clip;

/// Limits that apps and sites have, in MB. The pointer catches on them.
const MARKS: [f64; 8] = [5.0, 10.0, 25.0, 50.0, 100.0, 250.0, 500.0, 1000.0];
/// How close to a mark that is, of the whole line.
const CATCH: f64 = 0.025;
/// Less than this between the ends is nothing to choose from.
const RANGE: f64 = 1.2;
/// Of the size of the video: with more than this it would stay as it is.
const MOST: f64 = 0.94;
const MB: f64 = 1e6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Scale {
    /// Its ends, in MB.
    low: f64,
    high: f64,
}

/// What a value of this size is rounded to.
fn step(mb: f64) -> f64 {
    match mb {
        mb if mb < 10.0 => 0.1,
        mb if mb < 100.0 => 1.0,
        mb if mb < 1000.0 => 10.0,
        _ => 100.0,
    }
}

impl Scale {
    /// `None` for a video that is about as small as it can be.
    pub fn of(clip: &Clip) -> Option<Self> {
        let (low, high) = (clip.least() as f64 / MB, clip.bytes as f64 * MOST / MB);
        let low = (low / step(low)).ceil() * step(low);
        let high = (high / step(high)).floor() * step(high);
        (high >= low * RANGE).then_some(Self { low, high })
    }

    /// Where `bytes` are on the line, from 0 to 1.
    pub fn place(&self, bytes: u64) -> f64 {
        self.at(bytes as f64 / MB)
    }

    fn at(&self, mb: f64) -> f64 {
        ((mb / self.low).ln() / (self.high / self.low).ln()).clamp(0.0, 1.0)
    }

    /// The bytes at a place on the line.
    pub fn bytes(&self, at: f64) -> u64 {
        let at = at.clamp(0.0, 1.0);
        let caught = self.marks().find(|&mark| (self.at(mark) - at).abs() < CATCH);
        let mb = caught.unwrap_or_else(|| {
            let mb = self.low * (self.high / self.low).powf(at);
            (mb / step(mb)).round() * step(mb)
        });
        (mb.clamp(self.low, self.high) * MB).round() as u64
    }

    /// Those of `MARKS` that are on the line, in MB.
    pub fn marks(&self) -> impl Iterator<Item = f64> + use<> {
        let Self { low, high } = *self;
        MARKS.into_iter().filter(move |mark| (low..=high).contains(mark))
    }

    /// Both ends and what lies between, in bytes.
    pub fn told(&self) -> Vec<(f64, u64)> {
        let ends = [self.low, self.high];
        let all = ends.into_iter().take(1).chain(self.marks()).chain([self.high]);
        all.map(|mb| (self.at(mb), (mb * MB).round() as u64)).collect()
    }

    /// Where it starts: at a limit that many apps have, or in the middle.
    pub fn start(&self) -> u64 {
        let known = self.marks().find(|mark| *mark == 25.0);
        self.bytes(known.map_or(0.5, |mark| self.at(mark)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: Scale = Scale { low: 1.7, high: 190.0 };

    #[test]
    fn every_place_is_a_round_size_within_the_ends() {
        let mut before = 0;
        for i in 0..=1000 {
            let bytes = WIDE.bytes(f64::from(i) / 1000.0);
            assert!((1_700_000..=190_000_000).contains(&bytes), "{bytes}");
            assert_eq!(bytes % 100_000, 0, "{bytes}");
            assert!(bytes >= before, "{before} {bytes}");
            before = bytes;
        }
        assert_eq!((WIDE.bytes(-1.0), WIDE.bytes(2.0)), (1_700_000, 190_000_000));
    }

    #[test]
    fn the_pointer_catches_on_the_marks() {
        for mark in WIDE.marks() {
            let bytes = (mark * MB) as u64;
            for off in [-0.02, 0.0, 0.02] {
                assert_eq!(WIDE.bytes(WIDE.place(bytes) + off), bytes);
            }
        }
        assert_eq!(WIDE.marks().count(), 5);
        assert_eq!(WIDE.start(), 25_000_000);
        assert_eq!(Scale { low: 1.0, high: 4.0 }.start(), 2_000_000);
    }
}
