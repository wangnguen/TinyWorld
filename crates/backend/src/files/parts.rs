//! The separate things in a picture without its background, so that some of them can be left out.

use super::plane::Plane;
use std::cmp::Reverse;
use std::collections::VecDeque;

/// Longer side of the grid they are told apart on.
const GRID: usize = 256;
/// What shows less than this belongs to none.
const SEEN: f32 = 0.4;
/// Smaller ones, in places and as a part of the largest, go with the closest one. So do those beyond this many.
const LEAST: (usize, f32) = (20, 0.05);
const MOST: usize = 8;
const NONE: u8 = u8::MAX;

pub(super) struct Parts {
    width: usize,
    height: usize,
    /// For each place the part it goes with, the largest first.
    owners: Vec<u8>,
    pub count: usize,
}

impl Parts {
    /// `alpha`: how much each place shows, from 0 to 1.
    pub fn of(alpha: &Plane) -> Self {
        let scale = (GRID as f32 / alpha.width.max(alpha.height) as f32).min(1.0);
        let side = |v: usize| ((v as f32 * scale).round() as usize).max(1);
        let (width, height) = (side(alpha.width), side(alpha.height));
        let small = alpha.resized(alpha.whole(), width, height);
        let mut left: Vec<bool> = small.values.iter().map(|&v| v > SEEN).collect();
        let mut parts: Vec<Vec<usize>> = Vec::new();
        for start in 0..left.len() {
            if !std::mem::take(&mut left[start]) {
                continue;
            }
            let mut part = vec![start];
            let mut next = 0;
            while let Some(&at) = part.get(next) {
                part.extend(around(at, (width, height)).filter(|&at| std::mem::take(&mut left[at])));
                next += 1;
            }
            parts.push(part);
        }
        parts.sort_by_key(|part| Reverse(part.len()));
        let least = parts.first().map_or(0.0, |largest| largest.len() as f32 * LEAST.1);
        parts.retain(|part| part.len() >= LEAST.0 && part.len() as f32 >= least);
        parts.truncate(MOST);
        let count = parts.len().max(1);
        let mut owners = vec![if parts.is_empty() { 0 } else { NONE }; width * height];
        for (owner, part) in (0..).zip(&parts) {
            part.iter().for_each(|&at| owners[at] = owner);
        }
        // From all of them outwards, so that each place goes with the closest.
        let mut edge: VecDeque<usize> = parts.into_iter().flatten().collect();
        while let Some(at) = edge.pop_front() {
            for next in around(at, (width, height)) {
                if owners[next] == NONE {
                    owners[next] = owners[at];
                    edge.push_back(next);
                }
            }
        }
        Self {
            width,
            height,
            owners,
            count,
        }
    }

    /// Whether `keep`, a bit for each part, has the one at this place. The place is told from 0 to 1.
    pub fn keeps(&self, (x, y): (f32, f32), keep: u32) -> bool {
        let at = |part: f32, side: usize| ((part * side as f32) as usize).min(side - 1);
        let owner = self.owners[at(y, self.height) * self.width + at(x, self.width)];
        keep >> owner & 1 == 1
    }
}

/// The places beside `at`, also from corner to corner.
fn around(at: usize, (width, height): (usize, usize)) -> impl Iterator<Item = usize> {
    let (x, y) = (at % width, at / width);
    (y.saturating_sub(1)..(y + 2).min(height))
        .flat_map(move |y| (x.saturating_sub(1)..(x + 2).min(width)).map(move |x| y * width + x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn things_apart_can_be_left_out_one_by_one() {
        let mut alpha = Plane::new(200, 100, vec![0.0; 20_000]);
        let mut fill = |x: std::ops::Range<usize>, y: std::ops::Range<usize>| {
            y.for_each(|y| alpha.values[y * 200 + x.start..y * 200 + x.end].fill(1.0));
        };
        fill(20..60, 20..80);
        fill(120..150, 30..70);
        // A speck beside the second one.
        fill(160..162, 40..42);
        let parts = Parts::of(&alpha);
        assert_eq!(parts.count, 2);
        let kept = |x: f32, y: f32| [1, 2].map(|keep| parts.keeps((x / 200.0, y / 100.0), keep));
        assert_eq!(kept(40.0, 50.0), [true, false], "the largest comes first");
        assert_eq!(kept(130.0, 50.0), [false, true]);
        assert_eq!(kept(161.0, 41.0), [false, true], "the speck goes with the closest");
        assert_eq!(kept(199.9, 99.9), [false, true]);
        assert!(parts.keeps((0.2, 0.5), u32::MAX) && parts.keeps((0.65, 0.5), u32::MAX));
    }

    #[test]
    fn one_thing_or_none_is_one_part() {
        for value in [0.0, 1.0] {
            let parts = Parts::of(&Plane::new(30, 30, vec![value; 900]));
            assert!(parts.count == 1 && parts.keeps((0.5, 0.5), 1));
        }
    }
}
