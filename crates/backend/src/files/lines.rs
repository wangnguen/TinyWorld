//! Finds where the words are on a photo, at any angle: the text recognition of Windows misses many lines of a sign, above
//! all on one seen from the side. The model is a small one of PaddleOCR (assets/models).

use super::Outcome;
use super::model::Model;

const MODEL: &[u8] = include_bytes!("../../../../assets/models/lines.onnx");
/// The longer side of a picture for the model, at most, and what its sides have to be a multiple of.
pub(super) const SIDE: u32 = 1280;
const STEP: usize = 32;
/// A place belongs to words when it is marked at least this much. Of all the places of a line that has to be at least so
/// much, and there have to be at least so many.
const MARKED: f32 = 0.2;
const SURE: f32 = 0.4;
const LEAST: usize = 12;
/// The model marks the core of a line: this much of it, over what is around it, is missing on each side.
const CORE: f64 = 1.4;
/// Lines are tilted by at most this much, told apart in steps (degrees).
const TILT: (i32, f64) = (30, 1.5);
/// What is this many times as high as wide is a pole or a frame.
const HIGH: f64 = 1.5;

/// A line of words: its middle, its width and height, and its angle (degrees).
#[derive(Debug, Clone, Copy)]
pub(super) struct Place {
    pub middle: (f64, f64),
    pub size: (f64, f64),
    pub tilt: f64,
}

impl Place {
    /// The same on a picture this many times as large.
    pub fn larger(self, times: f64) -> Self {
        let both = |(a, b): (f64, f64)| (a * times, b * times);
        Self {
            middle: both(self.middle),
            size: both(self.size),
            ..self
        }
    }
}

/// The lines on a picture that is at most `SIDE` long, from top to bottom.
pub(super) fn find(bgra: &[u8], width: usize, height: usize) -> Outcome<Vec<Place>> {
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];
    let (across, down) = (width.next_multiple_of(STEP), height.next_multiple_of(STEP));
    let mut values = vec![0.0; 3 * across * down];
    for (c, plane) in values.chunks_exact_mut(across * down).enumerate() {
        for (line, row) in plane.chunks_exact_mut(across).zip(bgra.chunks_exact(width * 4)) {
            for (to, px) in line.iter_mut().zip(row.as_chunks::<4>().0) {
                *to = (f32::from(px[c]) / 255.0 - MEAN[c]) / SPREAD[c];
            }
        }
    }
    let marks = Model::load(MODEL)?.run(3, across, values)?;
    Ok(places(&marks, across))
}

fn places(marks: &[f32], width: usize) -> Vec<Place> {
    let height = marks.len() / width;
    let mut left: Vec<bool> = marks.iter().map(|&v| v > MARKED).collect();
    let mut places = Vec::new();
    for start in 0..left.len() {
        if !std::mem::take(&mut left[start]) {
            continue;
        }
        let mut line = vec![start];
        let mut next = 0;
        while let Some(&at) = line.get(next) {
            let (x, y) = (at % width, at / width);
            for y in y.saturating_sub(1)..(y + 2).min(height) {
                for x in x.saturating_sub(1)..(x + 2).min(width) {
                    if std::mem::take(&mut left[y * width + x]) {
                        line.push(y * width + x);
                    }
                }
            }
            next += 1;
        }
        let sure = line.iter().map(|&at| marks[at]).sum::<f32>() / line.len() as f32;
        if line.len() >= LEAST && sure >= SURE {
            places.extend(place(&line, width));
        }
    }
    places
}

/// The smallest place around all of `line`.
fn place(line: &[usize], width: usize) -> Option<Place> {
    let points: Vec<(f64, f64)> = (line.iter())
        .map(|at| ((at % width) as f64 + 0.5, (at / width) as f64 + 0.5))
        .collect();
    let around = |step: i32| {
        let tilt = f64::from(step) * TILT.1;
        let (sin, cos) = tilt.to_radians().sin_cos();
        let (mut x, mut y) = ((f64::MAX, f64::MIN), (f64::MAX, f64::MIN));
        for (px, py) in &points {
            let (u, v) = (px * cos + py * sin, py * cos - px * sin);
            x = (x.0.min(u), x.1.max(u));
            y = (y.0.min(v), y.1.max(v));
        }
        let (u, v) = (f64::midpoint(x.0, x.1), f64::midpoint(y.0, y.1));
        Place {
            middle: (u * cos - v * sin, u * sin + v * cos),
            size: (x.1 - x.0 + 1.0, y.1 - y.0 + 1.0),
            tilt,
        }
    };
    // From upright outwards: a short line fits as well at many angles.
    let steps = (0..=TILT.0).flat_map(|step| [step, -step]);
    let smallest = steps
        .map(around)
        .min_by(|a, b| (a.size.0 * a.size.1).total_cmp(&(b.size.0 * b.size.1)))?;
    let (w, h) = smallest.size;
    let missing = w * h * CORE / (w + h);
    let size = (w + missing, h + missing);
    (size.1 <= size.0 * HIGH).then_some(Place { size, ..smallest })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tilted_line_keeps_its_angle() {
        // A bar 60 by 6 around the middle, tilted by 12 degrees, and a pole that is no line.
        let (width, height) = (128, 96);
        let (sin, cos) = 12.0_f64.to_radians().sin_cos();
        let marks: Vec<f32> = (0..width * height)
            .map(|at| {
                let (x, y) = ((at % width) as f64 - 60.0, (at / width) as f64 - 48.0);
                let bar = (x * cos + y * sin).abs() < 30.0 && (y * cos - x * sin).abs() < 3.0;
                let pole = (118..121).contains(&(at % width));
                if bar || pole { 0.9 } else { 0.05 }
            })
            .collect();
        let places = places(&marks, width);
        let [line] = &places[..] else {
            panic!("{places:?}");
        };
        assert!((line.tilt - 12.0).abs() <= 1.5, "{line:?}");
        assert!((line.middle.0 - 60.5).abs() < 1.5 && (line.middle.1 - 48.5).abs() < 1.5);
        assert!((60.0..76.0).contains(&line.size.0) && (10.0..18.0).contains(&line.size.1));
    }
}
