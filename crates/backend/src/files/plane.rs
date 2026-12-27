//! Pictures as numbers, for the models: one value for every place.

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Plane {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f32>,
}

/// A part of a plane: from, up to but without, first across and then down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Part {
    pub x: (usize, usize),
    pub y: (usize, usize),
}

impl Part {
    pub fn width(&self) -> usize {
        self.x.1 - self.x.0
    }

    pub fn height(&self) -> usize {
        self.y.1 - self.y.0
    }
}

/// Between which two places a value lies, and how close to the second.
pub(super) type Step = (usize, usize, f32);

impl Plane {
    pub fn new(width: usize, height: usize, values: Vec<f32>) -> Self {
        Self { width, height, values }
    }

    pub fn whole(&self) -> Part {
        Part {
            x: (0, self.width),
            y: (0, self.height),
        }
    }

    /// Where the places of a side of `count` lie on this plane.
    pub fn steps(&self, count: usize, across: bool) -> Vec<Step> {
        let own = if across { self.width } else { self.height };
        let scale = own as f32 / count as f32;
        (0..count)
            .map(|i| {
                let at = ((i as f32 + 0.5) * scale - 0.5).clamp(0.0, (own - 1) as f32);
                let first = at as usize;
                (first, (first + 1).min(own - 1), at - first as f32)
            })
            .collect()
    }

    pub fn at(&self, (x0, x1, fx): Step, (y0, y1, fy): Step) -> f32 {
        let (top, bottom) = (y0 * self.width, y1 * self.width);
        let blend = |a: f32, b: f32, f: f32| a + (b - a) * f;
        blend(
            blend(self.values[top + x0], self.values[top + x1], fx),
            blend(self.values[bottom + x0], self.values[bottom + x1], fx),
            fy,
        )
    }

    /// `part` of this plane in another size. Where it gets smaller every value counts, not only the nearest.
    pub fn resized(&self, part: Part, width: usize, height: usize) -> Self {
        let across = shares(part.width(), width);
        let mut rows = Vec::with_capacity(width * part.height());
        for y in part.y.0..part.y.1 {
            let row = &self.values[y * self.width + part.x.0..][..part.width()];
            rows.extend(across.iter().map(|(first, shares)| {
                let values = &row[*first..];
                shares.iter().zip(values).map(|(share, v)| share * v).sum::<f32>()
            }));
        }
        let mut values = vec![0.0; width * height];
        for (line, (first, shares)) in values.chunks_exact_mut(width).zip(shares(part.height(), height)) {
            for (share, row) in shares.iter().zip(rows[first * width..].chunks_exact(width)) {
                for (to, v) in line.iter_mut().zip(row) {
                    *to += share * v;
                }
            }
        }
        Self::new(width, height, values)
    }

    pub fn with(&self, other: &Self, f: impl Fn(f32, f32) -> f32) -> Self {
        let values = self.values.iter().zip(&other.values).map(|(&a, &b)| f(a, b)).collect();
        Self::new(self.width, self.height, values)
    }

    /// The mean of the square around each value, which reaches `reach` to every side.
    pub fn mean(&self, reach: usize) -> Self {
        let line = |values: &mut dyn Iterator<Item = f32>, count: usize| -> Vec<f32> {
            let mut sums = Vec::with_capacity(count + 1);
            let mut sum = 0.0f64;
            sums.push(0.0);
            for v in values {
                sum += f64::from(v);
                sums.push(sum);
            }
            (0..count)
                .map(|i| {
                    let (from, to) = (i.saturating_sub(reach), (i + reach + 1).min(count));
                    ((sums[to] - sums[from]) / (to - from) as f64) as f32
                })
                .collect()
        };
        let (width, height) = (self.width, self.height);
        let mut across: Vec<f32> = Vec::with_capacity(self.values.len());
        for row in self.values.chunks_exact(width) {
            across.extend(line(&mut row.iter().copied(), width));
        }
        let mut values = vec![0.0; across.len()];
        for x in 0..width {
            let column = line(&mut across[x..].iter().step_by(width).copied(), height);
            for (y, v) in column.into_iter().enumerate() {
                values[y * width + x] = v;
            }
        }
        Self::new(width, height, values)
    }
}

/// For each of `to` places along a side of `from`: the first that counts and how much each from there on does.
fn shares(from: usize, to: usize) -> Vec<(usize, Vec<f32>)> {
    let scale = from as f32 / to as f32;
    let reach = scale.max(1.0);
    (0..to)
        .map(|i| {
            let middle = (i as f32 + 0.5) * scale;
            let first = ((middle - reach).round().max(0.0) as usize).min(from - 1);
            let end = ((middle + reach).round() as usize).clamp(first + 1, from);
            let mut shares: Vec<f32> = (first..end)
                .map(|at| (1.0 - (at as f32 + 0.5 - middle).abs() / reach).max(0.0))
                .collect();
            let sum: f32 = shares.iter().sum();
            if sum > 0.0 {
                shares.iter_mut().for_each(|share| *share /= sum);
            } else {
                shares[0] = 1.0;
            }
            (first, shares)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plane_keeps_its_values_when_it_grows() {
        let small = Plane::new(2, 1, vec![0.0, 1.0]);
        let large = small.resized(small.whole(), 4, 2);
        assert_eq!(large.values, [0.0, 0.25, 0.75, 1.0, 0.0, 0.25, 0.75, 1.0]);
        let (across, down) = (small.steps(4, true), small.steps(2, false));
        assert_eq!(small.at(across[1], down[0]), 0.25);
    }

    #[test]
    fn every_value_counts_when_it_shrinks() {
        // A line one place wide would be lost if only the nearest counted.
        let thin = Plane::new(90, 1, (0..90).map(|x| if x == 31 { 9.0 } else { 0.0 }).collect());
        let small = thin.resized(thin.whole(), 10, 1);
        assert!((small.values.iter().sum::<f32>() - 1.0).abs() < 0.01, "{small:?}");
        // Only the part that is asked for.
        let part = Part { x: (31, 32), y: (0, 1) };
        assert_eq!(thin.resized(part, 2, 2).values, [9.0; 4]);
    }
}
