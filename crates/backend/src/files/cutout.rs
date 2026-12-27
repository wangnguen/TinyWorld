//! Removes the background of a picture. A small model (assets/models) marks what stands out, but it only sees a grid of 320
//! by 320, on which an arm or the leg of a chair is thinner than a place. So it looks three times: at the whole picture, at
//! the subject alone, and at four parts of the subject. A guided filter then fits the mark to the edges in the picture.

use super::model::Model;
use super::output::{Output, beside};
use super::parts::Parts;
use super::picture::Pictures;
use super::plane::{Part, Plane};
use super::{Frame, Outcome, Reason};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use std::path::{Path, PathBuf};

const MODEL: &[u8] = include_bytes!("../../../../assets/models/u2netp.onnx");
/// Side of the grid the model was made for, and what its sides have to be a multiple of.
const GRID: usize = 320;
const STEP: usize = 32;
/// Pictures with more pixels come out smaller, for the sake of memory.
const PIXELS: f64 = 4096.0 * 4096.0;
/// Side on which the picture is looked at and the mark is fitted to the edges, and how far it may move there. Twice as far
/// costs a tenth of all thin parts.
const FIT: u32 = 1024;
const REACH: usize = 4;
const SMOOTH: f32 = 1e-4;
/// Something has to be marked at least this surely, on at least this much of the picture.
const SURE: f32 = 0.6;
const LEAST: f32 = 0.005;
/// What is marked more than this belongs to the subject. Around it stays some room, as a part of its longer side.
const MARKED: f32 = 0.5;
const ROOM: f32 = 0.12;
/// When the subject goes on beyond that, there is more room, this many times at most. An edge is this part of the longer
/// side.
const WIDER: usize = 3;
const EDGES: usize = 64;
/// Each of the four parts takes this much of both sides, so that they overlap. Only what is this close to the subject, as
/// a part of its longer side, can still be added to it.
const QUARTER: f32 = 0.6;
const NEAR: f32 = 0.02;
/// Alpha below the first is background and above the second subject.
const EDGE: (f32, f32) = (0.2, 0.7);

/// Room around what stands out where its parts are shown, as a part of the longer side.
const MARGIN: f32 = 0.04;

/// A picture whose background is found but not removed yet.
pub(super) struct Cut {
    /// How much a place shows is `a * light + b`.
    a: Plane,
    b: Plane,
    /// As small as the mark, BGRA.
    small: Vec<u8>,
    parts: Parts,
}

impl Cut {
    pub fn of(pictures: &Pictures, path: &Path) -> Outcome<Self> {
        let shot = pictures.open(path, Some(pictures.side_for(path, PIXELS)?), 0)?;
        let scale = (f64::from(FIT) / f64::from(shot.width.max(shot.height))).min(1.0);
        let side = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
        let (width, height) = (side(shot.width), side(shot.height));
        let small = pictures.stretched(&shot, width, height)?;
        let (width, height) = (width as usize, height as usize);
        let mark = mark(&Model::load(MODEL)?, &colors(&small, width, height))?;
        let (a, b) = guide(&Plane::new(width, height, gray(&small)), &mark);
        let parts = Parts::of(&shown(&small, &a, &b));
        Ok(Self { a, b, small, parts })
    }

    /// Each separate thing in the picture without all others, at most `side` long.
    pub fn parts(&self, side: u32) -> Vec<Frame> {
        let alpha = shown(&self.small, &self.a, &self.b);
        let place = around(&alpha, MARGIN);
        let scale = (side as f32 / place.width().max(place.height()) as f32).min(1.0);
        let fitted = |v: usize| ((v as f32 * scale).round() as usize).max(1);
        let (width, height) = (fitted(place.width()), fitted(place.height()));
        let px = self.small.as_chunks::<4>().0;
        let part = |index: usize| {
            let own = |i: usize| {
                let at = |v: usize, side: usize| (v as f32 + 0.5) / side as f32;
                let at = (at(i % alpha.width, alpha.width), at(i / alpha.width, alpha.height));
                if self.parts.keeps(at, 1 << index) {
                    alpha.values[i]
                } else {
                    0.0
                }
            };
            let own: Vec<f32> = (0..alpha.values.len()).map(own).collect();
            // Blue, green, red and what shows of them.
            let planes = [0, 1, 2, 3].map(|c| {
                let color = |px: &[u8; 4]| if c == 3 { 255.0 } else { f32::from(px[c]) };
                let values = px.iter().zip(&own).map(|(px, own)| color(px) * own).collect();
                Plane::new(alpha.width, alpha.height, values).resized(place, width, height)
            });
            let bytes = (0..width * height).flat_map(|i| planes.each_ref().map(|plane| plane.values[i].round() as u8));
            Frame {
                width: width as u32,
                height: height as u32,
                bgra: STANDARD.encode(bytes.collect::<Vec<u8>>()),
            }
        };
        (0..self.parts.count).map(part).collect()
    }

    /// Saves the picture with those parts whose bit is in `keep`.
    pub fn save(&self, pictures: &Pictures, path: &Path, name: &str, keep: u32) -> Outcome<(PathBuf, u64)> {
        let shot = pictures.open(path, Some(pictures.side_for(path, PIXELS)?), 0)?;
        let mut pixels = pictures.bgra(&shot)?;
        let (width, height) = (shot.width as usize, shot.height as usize);
        let (across, down) = (self.a.steps(width, true), self.a.steps(height, false));
        let part = |at: usize, side: usize| (at as f32 + 0.5) / side as f32;
        for (y, line) in pixels.chunks_exact_mut(width * 4).enumerate() {
            for (x, px) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let kept = self.parts.keeps((part(x, width), part(y, height)), keep);
                let at = (across[x], down[y]);
                let alpha = self.a.at(at.0, at.1) * light(px) + self.b.at(at.0, at.1);
                // What was see-through stays so.
                px[3] = if kept {
                    (curve(alpha) * f32::from(px[3])).round() as u8
                } else {
                    0
                };
            }
        }
        let result = pictures.picture_of(shot.width, shot.height, &pixels, Some(&shot))?;
        let out = Output::new(beside(path), name, "png");
        pictures.save_png(&result, &out.path)?;
        let after = out.bytes();
        Ok((out.keep()?, after))
    }
}

/// Background below `EDGE`, subject above it, and soft between them.
fn curve(alpha: f32) -> f32 {
    let alpha = ((alpha - EDGE.0) / (EDGE.1 - EDGE.0)).clamp(0.0, 1.0);
    alpha * alpha * (3.0 - 2.0 * alpha)
}

/// How much each place of `bgra` shows in the end.
fn shown(bgra: &[u8], a: &Plane, b: &Plane) -> Plane {
    let px = bgra.as_chunks::<4>().0.iter();
    let values = (px.zip(&a.values).zip(&b.values))
        .map(|((px, a), b)| curve(a * light(px) + b) * f32::from(px[3]) / 255.0)
        .collect();
    Plane::new(a.width, a.height, values)
}

fn light(px: &[u8; 4]) -> f32 {
    (0.114 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.299 * f32::from(px[2])) / 255.0
}

fn gray(bgra: &[u8]) -> Vec<f32> {
    bgra.as_chunks::<4>().0.iter().map(light).collect()
}

/// Red, green and blue.
fn colors(bgra: &[u8], width: usize, height: usize) -> [Plane; 3] {
    let px = bgra.as_chunks::<4>().0;
    [2, 1, 0].map(|c| Plane::new(width, height, px.iter().map(|px| f32::from(px[c])).collect()))
}

/// How much each place of the picture stands out, from 0 to 1.
fn mark(model: &Model, picture: &[Plane; 3]) -> Outcome<Plane> {
    let whole = look(model, picture, picture[0].whole(), (GRID, GRID))?;
    let share = |mark: &Plane| {
        let sure = mark.values.iter().filter(|&&v| v > SURE).count();
        sure as f32 / whole.values.len() as f32
    };
    if share(&whole) < LEAST {
        return Err(Reason::NoSubject.into());
    }
    let mut subject = around(&whole, ROOM);
    // The subject keeps its shape: this look says what belongs to it.
    let look_closer = |subject: Part| {
        let longer = subject.width().max(subject.height());
        let fitted = |side: usize| ((side * GRID).div_ceil(longer).div_ceil(STEP) * STEP).min(GRID);
        look(
            model,
            picture,
            subject,
            (fitted(subject.width()), fitted(subject.height())),
        )
    };
    let mut closer = look_closer(subject)?;
    for _ in 0..WIDER {
        let wider = widened(&closer, subject, &whole);
        if wider == subject {
            break;
        }
        // The first look only saw a part of it.
        let next = look_closer(wider)?;
        if share(&next) < share(&closer) {
            break;
        }
        (subject, closer) = (wider, next);
    }
    if share(&closer) < LEAST {
        // Without what is around it the subject is not one any more.
        return Ok(whole);
    }
    let (width, height) = (subject.width(), subject.height());
    let longer = width.max(height);
    let mut mark = closer.clone();
    if longer > GRID {
        let parts = parts(model, picture, subject)?;
        let reach = ((longer as f32 * NEAR) as usize).max(3);
        let marked = Plane::new(
            width,
            height,
            closer.values.iter().map(|&v| f32::from(v > MARKED)).collect(),
        );
        let near = marked.mean(reach);
        for ((to, part), near) in mark.values.iter_mut().zip(parts.values).zip(near.values) {
            if near > 0.0 {
                *to = to.max(part);
            }
        }
    }
    let mut values = vec![0.0; whole.values.len()];
    for (y, row) in mark.values.chunks_exact(width).enumerate() {
        values[(subject.y.0 + y) * whole.width + subject.x.0..][..width].copy_from_slice(row);
    }
    Ok(Plane::new(whole.width, whole.height, values))
}

/// `subject` with more room on each side where the mark on it goes right up to the end.
fn widened(mark: &Plane, subject: Part, whole: &Plane) -> Part {
    let (width, height) = (mark.width, mark.height);
    let longer = width.max(height);
    let (edge, more) = (longer.div_ceil(EDGES), longer / 3);
    let marked = |x: std::ops::Range<usize>, y: std::ops::Range<usize>| {
        let count = y
            .flat_map(|y| x.clone().map(move |x| (x, y)))
            .filter(|(x, y)| mark.values[y * width + x] > MARKED)
            .count();
        count > edge * edge
    };
    let (left, right) = (
        marked(0..edge.min(width), 0..height),
        marked(width - edge.min(width)..width, 0..height),
    );
    let (top, bottom) = (
        marked(0..width, 0..edge.min(height)),
        marked(0..width, height - edge.min(height)..height),
    );
    let side = |(from, to): (usize, usize), (before, after): (bool, bool), end: usize| {
        let from = if before { from.saturating_sub(more) } else { from };
        (from, if after { (to + more).min(end) } else { to })
    };
    Part {
        x: side(subject.x, (left, right), whole.width),
        y: side(subject.y, (top, bottom), whole.height),
    }
}

/// Looks at `part` of the picture on a grid of this size. The answer has the size of the part.
fn look(model: &Model, picture: &[Plane; 3], part: Part, (width, height): (usize, usize)) -> Outcome<Plane> {
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const SPREAD: [f32; 3] = [0.229, 0.224, 0.225];
    let seen = picture.each_ref().map(|plane| plane.resized(part, width, height));
    let brightest = seen.iter().flat_map(|plane| &plane.values).copied().fold(1.0, f32::max);
    // All of the red first, then green, then blue.
    let values = (seen.iter().zip(MEAN).zip(SPREAD))
        .flat_map(|((plane, mean), spread)| plane.values.iter().map(move |v| (v / brightest - mean) / spread))
        .collect();
    let mark = Plane::new(width, height, model.run(3, width, values)?);
    let (across, down) = (mark.steps(part.width(), true), mark.steps(part.height(), false));
    let values = down
        .iter()
        .flat_map(|&y| across.iter().map(move |&x| (x, y)))
        .map(|(x, y)| mark.at(x, y))
        .collect();
    Ok(Plane::new(part.width(), part.height(), values))
}

/// Where the subject is, with this much room around it, as a part of its longer side.
fn around(mark: &Plane, room: f32) -> Part {
    let (mut x, mut y) = ((mark.width, 0), (mark.height, 0));
    for (i, _) in mark.values.iter().enumerate().filter(|(_, v)| **v > MARKED) {
        let at = (i % mark.width, i / mark.width);
        x = (x.0.min(at.0), x.1.max(at.0 + 1));
        y = (y.0.min(at.1), y.1.max(at.1 + 1));
    }
    if x.0 >= x.1 {
        return mark.whole();
    }
    let room = ((x.1 - x.0).max(y.1 - y.0) as f32 * room) as usize;
    let wider = |(from, to): (usize, usize), end: usize| (from.saturating_sub(room), (to + room).min(end));
    Part {
        x: wider(x, mark.width),
        y: wider(y, mark.height),
    }
}

/// Four looks at parts of `subject`. Where they overlap the one counts more whose middle is closer.
fn parts(model: &Model, picture: &[Plane; 3], subject: Part) -> Outcome<Plane> {
    let (width, height) = (subject.width(), subject.height());
    let part = |side: usize| ((side as f32 * QUARTER) as usize).max(1);
    let (across, down) = (part(width), part(height));
    let mut sum = vec![0.0; width * height];
    let mut weights = vec![0.0; width * height];
    for (left, top) in [
        (0, 0),
        (width - across, 0),
        (0, height - down),
        (width - across, height - down),
    ] {
        let place = Part {
            x: (subject.x.0 + left, subject.x.0 + left + across),
            y: (subject.y.0 + top, subject.y.0 + top + down),
        };
        let seen = look(model, picture, place, (GRID, GRID))?;
        for (i, v) in seen.values.iter().enumerate() {
            let (x, y) = (i % across, i / across);
            let inside = |at: usize, side: usize| (at + 1).min(side - at) as f32 / side as f32;
            let weight = inside(x, across).min(inside(y, down));
            let to = (top + y) * width + left + x;
            sum[to] += v * weight;
            weights[to] += weight;
        }
    }
    let values = sum.iter().zip(&weights).map(|(v, weight)| v / weight).collect();
    Ok(Plane::new(width, height, values))
}

/// The guided filter of He and others: `alpha = a * light + b` around each place, so that the mark follows the edges of the
/// picture.
fn guide(light: &Plane, mark: &Plane) -> (Plane, Plane) {
    let (mean_light, mean_mark) = (light.mean(REACH), mark.mean(REACH));
    let both = light.with(mark, |i, p| i * p).mean(REACH);
    let square = light.with(light, |i, _| i * i).mean(REACH);
    let shared = both.with(&mean_light.with(&mean_mark, |i, p| i * p), |a, b| a - b);
    let spread = square.with(&mean_light, |s, i| s - i * i);
    let a = shared.with(&spread, |s, v| s / (v + SMOOTH));
    let b = mean_mark.with(&a.with(&mean_light, |a, i| a * i), |p, ai| p - ai);
    (a.mean(REACH), b.mean(REACH))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_moves_to_the_edge_in_the_picture() {
        // Bright from column 30 on, marked from column 32 on with a soft edge.
        let light = Plane::new(
            64,
            32,
            (0..64 * 32).map(|i| if i % 64 >= 30 { 0.9 } else { 0.1 }).collect(),
        );
        let soft = |x: usize| ((x as f32 - 29.0) / 6.0).clamp(0.0, 1.0);
        let mark = Plane::new(64, 32, (0..64 * 32).map(|i| soft(i % 64)).collect());
        let (a, b) = guide(&light, &mark);
        let alpha = |x: usize| {
            let i = 16 * 64 + x;
            a.values[i] * light.values[i] + b.values[i]
        };
        assert!(alpha(29) < 0.1 && alpha(30) > 0.4, "{} {}", alpha(29), alpha(30));
        assert!(alpha(2).abs() < 0.02 && (alpha(61) - 1.0).abs() < 0.02);
    }

    #[test]
    fn the_subject_keeps_some_room_inside_the_picture() {
        let mut mark = Plane::new(100, 60, vec![0.0; 6000]);
        for y in 5..45 {
            mark.values[y * 100 + 50..][..50].fill(0.9);
        }
        let part = around(&mark, ROOM);
        assert_eq!((part.x, part.y), ((44, 100), (0, 51)));
        assert_eq!(
            around(&Plane::new(8, 8, vec![0.1; 64]), ROOM).x,
            (0, 8),
            "nothing: all of it"
        );
    }

    #[test]
    fn a_ball_with_a_thin_handle_stands_out() {
        // A dark ball with a bar on a light ground: a bar three places wide is lost on a grid of 320 for the whole.
        let (width, height) = (900, 700);
        let dark = |x: usize, y: usize| {
            let (dx, dy) = (x as f32 - 450.0, y as f32 - 260.0);
            dx * dx + dy * dy < 120.0 * 120.0 || ((445..455).contains(&x) && (260..620).contains(&y))
        };
        let values: Vec<f32> = (0..width * height)
            .map(|i| if dark(i % width, i / width) { 40.0 } else { 225.0 })
            .collect();
        let plane = Plane::new(width, height, values);
        let mark = mark(&Model::load(MODEL).unwrap(), &[plane.clone(), plane.clone(), plane]).unwrap();
        let at = |x: usize, y: usize| mark.values[y * width + x];
        assert!(at(450, 260) > 0.8 && at(60, 60) < 0.1 && at(840, 650) < 0.1);
        assert!(at(450, 500) > 0.5, "the bar: {}", at(450, 500));
    }
}
