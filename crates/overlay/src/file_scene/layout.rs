//! Where the parts of `file_scene` go, in CSS pixels of the overlay. The boxes stand beside the pet, the sheet of paper
//! takes the side where there is room, and nothing moves once it is there.

use crate::sim::terrain::Bounds;
use crate::sim::{Point, Rect};

/// Front of a box beside a pet of the usual height, and how far its open flaps stick out above it. Together a box is as
/// tall as the pet, and grows with it.
pub const BOX: (f64, f64) = (60.0, 51.0);
pub const FLAP: f64 = 13.0;
const GAP: f64 = 8.0;
/// Pets from imports come in all sizes; a box stays one that can be hit and seen.
const SIZES: (f64, f64) = (0.5, 2.5);
/// Below this size words on a box could not be read: the one below the files has them on a tag above it.
const WORDS: f64 = 0.7;
/// Room for the tag above the boxes and beside them.
pub const TAG: (f64, f64) = (24.0, 40.0);
/// Between the pet and what stands beside it.
const BESIDE: f64 = 9.0;
const EDGE: f64 = 6.0;
/// Around a pet where files bring the boxes (CSS pixels): it is a small target for a hand that holds something.
pub const REACH: f64 = 64.0;
/// Around the pet and its boxes where files stay held once they are up. Further out, or a hand right at the edge would make
/// them go and come again and again.
const HOLD: f64 = 80.0;

/// A sheet with jobs, and one with more to read.
pub const NARROW: f64 = 208.0;
pub const WIDE: f64 = 256.0;
pub const HEAD: f64 = 48.0;
pub const PAD: f64 = 12.0;
/// A job, and a group of files.
pub const JOB_ROW: f64 = 28.0;
pub const GROUP_ROW: f64 = 21.0;
pub const FILM: f64 = 46.0;
/// How far the ends of the film and of the scale stand from the edge of the sheet, for the handles to stick out.
const FILM_SIDE: f64 = 18.0;
/// The chosen size, the line to drag on and the sizes along it. Where the line is in it, and how far from it the pointer
/// takes hold.
pub const SCALE: f64 = 62.0;
const SCALE_LINE: f64 = 36.0;
const GRIP: f64 = 13.0;
/// The field for a password with some room around it, and the button at its end.
pub const SECRET: f64 = 42.0;
const SECRET_FIELD: f64 = 30.0;
const EYE: f64 = 32.0;
/// A picture that can be turned, and the buttons beside it.
pub const TURN: f64 = 128.0;
const TURN_BUTTON: f64 = 40.0;
const BUTTON: f64 = 28.0;
const FOOT: f64 = 8.0;

/// The card with the work, in the taskbar or on the ground.
pub const CARD: (f64, f64) = (232.0, 46.0);
pub const CROSS: f64 = 30.0;

/// Boxes side by side on the ground at both sides of a pet.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub base: f64,
    /// 1.0 beside a pet of the usual height.
    pub size: f64,
    /// Left ends, from left to right.
    pub lefts: Vec<f64>,
}

impl Row {
    /// Up to `count` boxes around a pet of this width and height that stands at `foot`: as many to the left as to the
    /// right, or more on one side when the other ends there.
    pub fn new(foot: Point, (width, height): (f64, f64), count: usize, bounds: &Bounds) -> Self {
        let size = (height / (BOX.1 + FLAP)).clamp(SIZES.0, SIZES.1);
        let gap = GAP * size;
        let step = BOX.0 * size + gap;
        let (left, right) = (foot.x - width / 2.0 - BESIDE, foot.x + width / 2.0 + BESIDE);
        let fit = |room: f64| ((room - EDGE + gap) / step).floor().max(0.0) as usize;
        let (most_left, most_right) = (fit(left - bounds.left), fit(bounds.right - right));
        let on_right = (count - count / 2).min(most_right);
        let on_left = (count - on_right).min(most_left);
        let on_right = (count - on_left).min(most_right);
        let lefts = (0..on_left)
            .map(|i| left + gap - (on_left - i) as f64 * step)
            .chain((0..on_right).map(|i| right + i as f64 * step))
            .collect();
        Self {
            base: foot.y,
            size,
            lefts,
        }
    }

    /// The boxes are large enough to be read.
    pub fn has_words(&self) -> bool {
        self.size >= WORDS
    }

    fn width(&self) -> f64 {
        BOX.0 * self.size
    }

    fn height(&self) -> f64 {
        (BOX.1 + FLAP) * self.size
    }

    /// All of them with their flaps, and with room for the tag.
    pub fn whole(&self) -> Rect {
        let (first, last) = (self.lefts.first().copied(), self.lefts.last().copied());
        let (first, last) = (first.unwrap_or_default(), last.unwrap_or_default());
        let (above, beside) = if self.has_words() { (0.0, GAP * self.size) } else { TAG };
        Rect {
            x: first - beside,
            y: self.base - self.height() - above,
            width: last - first + self.width() + 2.0 * beside,
            height: self.height() + above,
        }
    }

    /// The box that is closest to `point`, or `None` for the pet between them, whose picture is at `body`. They stand side
    /// by side, so only the way to the left or to the right counts.
    pub fn closest(&self, body: &Rect, point: Point) -> Option<usize> {
        let away = |left: f64, width: f64| (left - point.x).max(point.x - left - width).max(0.0);
        let boxes = self.lefts.iter().map(|left| away(*left, self.width()));
        let (index, box_away) = boxes.enumerate().min_by(|(_, a), (_, b)| a.total_cmp(b))?;
        (box_away < away(body.x, body.width)).then_some(index)
    }

    pub fn middle(&self, index: usize) -> f64 {
        self.lefts.get(index).map_or(0.0, |left| left + self.width() / 2.0)
    }

    /// Where files stay held over this pet, whose picture is at `body`.
    pub fn zone(&self, body: &Rect) -> Rect {
        let around = grown(body, HOLD);
        if self.lefts.is_empty() {
            return around;
        }
        let whole = self.whole();
        let left = around.x.min(whole.x);
        let right = (around.x + around.width).max(whole.x + whole.width);
        let top = around.y.min(whole.y - HOLD);
        // Below the feet too: the pet may stand on a window.
        let bottom = (around.y + around.height).max(self.base);
        Rect {
            x: left,
            y: top,
            width: right - left,
            height: bottom - top,
        }
    }
}

pub fn grown(rect: &Rect, by: f64) -> Rect {
    Rect {
        x: rect.x - by,
        y: rect.y - by,
        width: rect.width + 2.0 * by,
        height: rect.height + 2.0 * by,
    }
}

/// A sheet of this `size`, standing on the ground beside a pet of this width at `foot`. `right`: the side it should
/// take.
pub fn sheet(foot: Point, width: f64, right: bool, size: (f64, f64), bounds: &Bounds) -> Rect {
    let away = width / 2.0 + BESIDE;
    let sides = [foot.x - away - size.0, foot.x + away];
    // The same side for any sheet: one may follow another.
    let fits = |right: bool| {
        if right {
            foot.x + away + WIDE <= bounds.right - EDGE
        } else {
            foot.x - away - WIDE >= bounds.left + EDGE
        }
    };
    let right = if fits(right) || !fits(!right) { right } else { !right };
    let x = sides[usize::from(right)];
    Rect {
        x: x.min(bounds.right - EDGE - size.0).max(bounds.left + EDGE),
        // On a window high up it may reach below the ground of the pet.
        y: (foot.y - size.1).max(bounds.top + EDGE),
        width: size.0,
        height: size.1,
    }
}

/// Height of a sheet with a body of this height, with buttons or not.
pub fn sheet_height(body: f64, buttons: bool) -> f64 {
    HEAD + 5.0 + body + FOOT + if buttons { BUTTON + FOOT } else { 0.0 }
}

/// The part of the sheet between its head and its buttons.
pub fn body(sheet: &Rect) -> Point {
    Point {
        x: sheet.x,
        y: sheet.y + HEAD + 5.0,
    }
}

/// "Do it" and "leave it".
pub fn buttons(sheet: &Rect) -> [Rect; 2] {
    let width = (sheet.width - 2.0 * PAD - FOOT) / 2.0;
    [0.0, 1.0].map(|i| Rect {
        x: sheet.x + PAD + i * (width + FOOT),
        y: sheet.y + sheet.height - FOOT - BUTTON,
        width,
        height: BUTTON,
    })
}

/// The pictures along a video.
pub fn film(sheet: &Rect) -> Rect {
    Rect {
        x: sheet.x + FILM_SIDE,
        y: body(sheet).y + 5.0,
        width: sheet.width - 2.0 * FILM_SIDE,
        height: FILM,
    }
}

/// On the film, or right beside it: the handles stick out.
pub fn on_film(sheet: &Rect, point: Point) -> bool {
    let film = film(sheet);
    let area = Rect {
        x: film.x - 10.0,
        width: film.width + 20.0,
        ..grown(&film, 4.0)
    };
    inside(&area, point)
}

/// Where a picture that can be turned shows, whichever way it stands, and the buttons at both sides of it.
pub fn turns(sheet: &Rect) -> (Rect, [Rect; 2]) {
    let (middle, top) = (sheet.x + sheet.width / 2.0, body(sheet).y + 4.0);
    let button = |x: f64| Rect {
        x: x - TURN_BUTTON / 2.0,
        y: top + (TURN - TURN_BUTTON) / 2.0,
        width: TURN_BUTTON,
        height: TURN_BUTTON,
    };
    let picture = Rect {
        x: middle - TURN / 2.0,
        y: top,
        width: TURN,
        height: TURN,
    };
    let away = (sheet.width + TURN) / 4.0;
    (picture, [button(middle - away), button(middle + away)])
}

/// The field for a password, and the button in it that shows the letters.
pub fn secret(sheet: &Rect) -> (Rect, Rect) {
    let field = Rect {
        x: sheet.x + PAD,
        y: body(sheet).y + 5.0,
        width: sheet.width - 2.0 * PAD,
        height: SECRET_FIELD,
    };
    let eye = Rect {
        x: field.x + field.width - EYE,
        width: EYE,
        ..field
    };
    (field, eye)
}

/// Where the letters go in that field, `line` high.
pub fn secret_line(sheet: &Rect, line: f64) -> Rect {
    let (field, eye) = secret(sheet);
    Rect {
        x: field.x + 9.0,
        y: field.y + (field.height - line) / 2.0,
        width: eye.x - field.x - 11.0,
        height: line,
    }
}

/// Where all that stands out of a picture shows.
pub fn things(sheet: &Rect) -> Rect {
    Rect {
        x: sheet.x + PAD,
        y: body(sheet).y + 4.0,
        width: sheet.width - 2.0 * PAD,
        height: TURN,
    }
}

/// The whole of something of this size, as large as it fits in the middle of `area`.
pub fn fitted(area: &Rect, (width, height): (f64, f64)) -> Rect {
    let zoom = (area.width / width).min(area.height / height);
    let (width, height) = (width * zoom, height * zoom);
    Rect {
        x: area.x + (area.width - width) / 2.0,
        y: area.y + (area.height - height) / 2.0,
        width,
        height,
    }
}

/// The line with the sizes for a video. It has no height.
pub fn scale(sheet: &Rect) -> Rect {
    Rect {
        y: body(sheet).y + SCALE_LINE,
        height: 0.0,
        ..film(sheet)
    }
}

pub fn on_scale(sheet: &Rect, point: Point) -> bool {
    inside(&grown(&scale(sheet), GRIP), point)
}

/// How long the film and the scale are.
pub fn line_width(sheet: &Rect) -> f64 {
    film(sheet).width
}

/// How far along the film or the scale the pointer is: 0 at its beginning, 1 at its end, and beyond that beside it.
pub fn along(sheet: &Rect, point: Point) -> f64 {
    let film = film(sheet);
    (point.x - film.x) / film.width
}

/// The card on the ground, where there is no taskbar to put it in: on the side of the pet where its sheet would be.
pub fn card_on_ground(foot: Point, width: f64, right: bool, bounds: &Bounds) -> Rect {
    Rect {
        y: bounds.floor - CARD.1,
        ..sheet(foot, width, right, CARD, bounds)
    }
}

/// The cross at the end of the card.
pub fn on_cross(card: &Rect, point: Point) -> bool {
    inside(card, point) && point.x >= card.x + card.width - CROSS
}

pub fn inside(rect: &Rect, point: Point) -> bool {
    (rect.x..rect.x + rect.width).contains(&point.x) && (rect.y..rect.y + rect.height).contains(&point.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Bounds = Bounds {
        left: 0.0,
        right: 1280.0,
        top: 0.0,
        floor: 760.0,
    };

    fn at(x: f64) -> Point {
        Point { x, y: 760.0 }
    }

    #[test]
    fn boxes_stand_beside_the_pet_and_on_the_screen() {
        for (width, height) in [(30.0, 32.0), (60.0, 64.0), (120.0, 128.0)] {
            let body = |x: f64| Rect {
                x: x - width / 2.0,
                y: 760.0 - height,
                width,
                height,
            };
            for x in [0.0, 20.0, 130.0, 640.0, 1100.0, 1280.0] {
                for count in 1..=4 {
                    let row = Row::new(at(x), (width, height), count, &SCREEN);
                    assert_eq!(row.lefts.len(), count, "pet at {x}");
                    assert_eq!(row.height(), height, "as tall as the pet");
                    for (i, left) in row.lefts.iter().enumerate() {
                        assert!(*left >= 0.0 && left + row.width() <= 1280.0, "{row:?}");
                        assert!(
                            left + row.width() < x - width / 2.0 || *left > x + width / 2.0,
                            "{row:?}"
                        );
                        let middle = Point {
                            x: row.middle(i),
                            y: 740.0,
                        };
                        assert_eq!(row.closest(&body(x), middle), Some(i));
                    }
                    assert!(row.lefts.windows(2).all(|pair| pair[1] - pair[0] >= row.width()));
                }
            }
        }
        let row = Row::new(at(640.0), (60.0, 64.0), 4, &SCREEN);
        assert_eq!(row.lefts.iter().filter(|left| **left < 640.0).count(), 2);
        // On a very small screen there are fewer.
        let small = Bounds { right: 220.0, ..SCREEN };
        assert_eq!(Row::new(at(110.0), (60.0, 64.0), 4, &small).lefts.len(), 2);
    }

    #[test]
    fn files_stay_held_all_the_way_from_the_pet_to_the_last_box() {
        let row = Row::new(at(640.0), (60.0, 64.0), 4, &SCREEN);
        let body = Rect {
            x: 610.0,
            y: 680.0,
            width: 60.0,
            height: 80.0,
        };
        let zone = row.zone(&body);
        let (from, to) = (row.middle(0) as i32, row.middle(3) as i32);
        assert!((from..to).all(|x| inside(
            &zone,
            Point {
                x: f64::from(x),
                y: 720.0
            }
        )));
        assert!(!inside(&zone, Point { x: 640.0, y: 560.0 }));
        // Where files bring the boxes they also keep them.
        let near = grown(&body, REACH);
        for (x, y) in [(0.0, 0.0), (0.5, 0.0), (1.0, 0.5), (0.5, 1.0), (1.0, 1.0)] {
            let point = Point {
                x: near.x + near.width * x,
                y: near.y + near.height * y,
            };
            assert!(inside(&zone, point), "{point:?}");
        }
        // Nothing in there is nowhere: between two boxes, above them and beside the last one is the one that is closest.
        let closest = |x: f64, y: f64| row.closest(&body, Point { x, y });
        assert_eq!(closest(640.0, 640.0), None, "the pet, also from above");
        assert_eq!(closest(row.lefts[3] - 1.0, 750.0), Some(3));
        assert_eq!(closest(row.lefts[3] - 7.0, 650.0), Some(2));
        assert_eq!(closest(zone.x + 1.0, 700.0), Some(0));
        assert_eq!(closest(zone.x + zone.width - 1.0, 755.0), Some(3));
        let near = (row.lefts[1] + BOX.0, body.x);
        assert_eq!(
            (closest(near.0 + 2.0, 700.0), closest(near.1 - 2.0, 700.0)),
            (Some(1), None)
        );
        let none = Row {
            lefts: Vec::new(),
            ..row
        };
        assert_eq!(none.closest(&body, at(600.0)), None);
        assert!(inside(&none.zone(&body), Point { x: 600.0, y: 700.0 }));
    }

    #[test]
    fn the_sheet_never_covers_the_pet_where_there_is_room() {
        for x in [40.0, 640.0, 1240.0] {
            for right in [false, true] {
                let sheet = sheet(at(x), 60.0, right, (NARROW, 300.0), &SCREEN);
                assert!(sheet.x >= 0.0 && sheet.x + sheet.width <= 1280.0 && sheet.y >= 0.0);
                assert_eq!(sheet.y + sheet.height, 760.0);
                assert!(sheet.x > x + 30.0 || sheet.x + sheet.width < x - 30.0, "{sheet:?}");
            }
        }
        let high = Point { x: 640.0, y: 100.0 };
        assert!(sheet(high, 60.0, true, (WIDE, 300.0), &SCREEN).y >= 0.0);
        let card = card_on_ground(at(1200.0), 120.0, true, &SCREEN);
        assert!(card.x + card.width < 1140.0 && card.y + card.height == 760.0);
    }
}
