//! Buttons beside a pet: resting the pointer on a pet for about half a second shows round buttons on both sides: focus,
//! music, screenshot and settings on the left, chat, notes and reminder on the right. Every button keeps its place whichever
//! way the pet looks. They hide once the pointer leaves both the pet and the buttons. Drawn like the temperature tag
//! (`tag.rs`): cream fill, dark purple border and a drop shadow; the button under the pointer lights up. Near a screen edge
//! both columns stand on the free side. The bubble is above the head and the tag hides meanwhile, so nothing overlaps.

use crate::gfx::{Color, Gfx, Group, Layer, scale};
use crate::sim::terrain::Bounds;
use crate::sim::{Point, Rect, js_round};
use anyhow::Result;

/// Việc của một nút.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Chat,
    Notes,
    Remind,
    /// Lets the user cut out part of the screen.
    Screenshot,
    /// Gọi con này ra góc nghe nhạc.
    Music,
    /// Starts a focus session with the times set last, or ends the one that runs.
    Focus,
    /// Opens Settings.
    Settings,
}

/// The buttons on each side, from top to bottom.
const LEFT: &[Action] = &[Action::Focus, Action::Music, Action::Screenshot, Action::Settings];
const RIGHT: &[Action] = &[Action::Chat, Action::Notes, Action::Remind];
/// Đường kính một nút (CSS pixel).
const SIZE: f64 = 26.0;
/// Khoảng giữa hai nút.
const SPACING: f64 = 5.0;
/// Cách thân pet.
const GAP: f64 = 6.0;
/// Con trỏ cách hàng nút dưới chừng này vẫn tính là trên hàng nút (đi từ pet sang nút không bị ẩn giữa chừng).
const SLACK: f64 = 8.0;
const BORDER: f32 = 2.0;
const SHADOW: f32 = 2.0;
const ICON: f32 = 16.0;
const INK: Color = Color::hex(0x2a2340, 1.0);
const PAPER: Color = Color::hex(0xfffaf0, 1.0);
const HOT: Color = Color::hex(0xffe08a, 1.0);
const FADE_SECONDS: f32 = 0.12;

/// The picture on a button (SVG 16×16, dark purple lines). Fixed strings, nothing of the user's gets in. `focusing`: a
/// focus session runs, so its button shows that it ends it.
fn icon_svg(action: Action, focusing: bool) -> &'static str {
    match action {
        // Bong bóng chat có ba chấm.
        Action::Chat => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2.5 4.2a1.7 1.7 0 0 1 1.7-1.7h7.6a1.7 1.7 0 0 1 1.7 1.7v5.1a1.7 1.7 0 0 1-1.7 1.7H7.2L4.4 13.3v-2.3h-.2a1.7 1.7 0 0 1-1.7-1.7z" fill="#cfe3ff" stroke="#2a2340" stroke-width="1.3" stroke-linejoin="round"/><circle cx="5.6" cy="6.8" r=".9" fill="#2a2340"/><circle cx="8" cy="6.8" r=".9" fill="#2a2340"/><circle cx="10.4" cy="6.8" r=".9" fill="#2a2340"/></svg>"##
        }
        // Tờ ghi chú gập góc, có dòng chữ.
        Action::Notes => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M3.2 2.2h7.3l2.3 2.3v9.3H3.2z" fill="#fff3a6" stroke="#2a2340" stroke-width="1.3" stroke-linejoin="round"/><path d="M10.3 2.4v2.3h2.3" fill="none" stroke="#2a2340" stroke-width="1.1" stroke-linejoin="round"/><path d="M5.2 7.2h5.6M5.2 9.4h5.6M5.2 11.6h3.6" stroke="#2a2340" stroke-width="1.1" stroke-linecap="round"/></svg>"##
        }
        // Nốt nhạc móc đôi.
        Action::Music => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M6.2 11.6V3.6l7-1.6v8" fill="none" stroke="#2a2340" stroke-width="1.3" stroke-linejoin="round"/><path d="M6.2 5.6l7-1.6" stroke="#2a2340" stroke-width="1.3"/><ellipse cx="4.4" cy="11.9" rx="2.1" ry="1.7" fill="#d9c8ff" stroke="#2a2340" stroke-width="1.2"/><ellipse cx="11.4" cy="10.3" rx="2.1" ry="1.7" fill="#d9c8ff" stroke="#2a2340" stroke-width="1.2"/></svg>"##
        }
        // Camera with a lens and a shutter button.
        Action::Screenshot => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M5.2 4.4l1-1.7h3.6l1 1.7h1.7a1.4 1.4 0 0 1 1.4 1.4v5.8a1.4 1.4 0 0 1-1.4 1.4h-9a1.4 1.4 0 0 1-1.4-1.4V5.8a1.4 1.4 0 0 1 1.4-1.4z" fill="#c9f0dc" stroke="#2a2340" stroke-width="1.3" stroke-linejoin="round"/><circle cx="8" cy="8.7" r="2.4" fill="#fffaf0" stroke="#2a2340" stroke-width="1.3"/></svg>"##
        }
        // Stopwatch with a stop sign.
        Action::Focus if focusing => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="9.2" r="5" fill="#ffb3a6" stroke="#2a2340" stroke-width="1.3"/><path d="M6.4 1.8h3.2M8 1.8v2.2M12.2 4.2l.9.9" fill="none" stroke="#2a2340" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/><rect x="6.1" y="7.3" width="3.8" height="3.8" rx=".6" fill="#2a2340"/></svg>"##
        }
        // Stopwatch.
        Action::Focus => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="9.2" r="5" fill="#ffe3a0" stroke="#2a2340" stroke-width="1.3"/><path d="M6.4 1.8h3.2M8 1.8v2.2M12.2 4.2l.9.9M8 6.4v2.8l1.8 1.3" fill="none" stroke="#2a2340" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
        }
        // Gear.
        Action::Settings => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M8 1.2v13.6M1.2 8h13.6M3.2 3.2l9.6 9.6M12.8 3.2l-9.6 9.6" fill="none" stroke="#2a2340" stroke-width="2.6" stroke-linecap="round"/><circle cx="8" cy="8" r="4.6" fill="#ffc9dd" stroke="#2a2340" stroke-width="1.3"/><circle cx="8" cy="8" r="1.7" fill="#fffaf0" stroke="#2a2340" stroke-width="1.3"/></svg>"##
        }
        // Đồng hồ báo thức có hai chuông.
        Action::Remind => {
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><path d="M2.4 5.1a2.4 2.4 0 0 1 3-3M13.6 5.1a2.4 2.4 0 0 0-3-3" fill="none" stroke="#2a2340" stroke-width="1.3" stroke-linecap="round"/><circle cx="8" cy="8.8" r="4.9" fill="#ffd0c2" stroke="#2a2340" stroke-width="1.3"/><path d="M8 6.2v2.8l1.9 1.2M4.6 13.6l-.9 1M11.4 13.6l.9 1" fill="none" stroke="#2a2340" stroke-width="1.2" stroke-linecap="round"/></svg>"##
        }
    }
}

pub struct PetActions {
    /// Nhóm riêng để đưa các nút lên trên các pet lúc hiện.
    group: Group,
    columns: [Column; 2],
    shown: bool,
    hot: Option<Action>,
    /// A focus session runs.
    focusing: bool,
}

/// The buttons on one side of the pet.
struct Column {
    layer: Layer,
    actions: &'static [Action],
    /// Top left corner (CSS pixels) while the buttons show.
    origin: Option<Point>,
    /// Drawn last: the button that is lit, whether a focus session ran and the screen pixels of one CSS pixel.
    drawn: Option<(Option<Action>, bool, f64)>,
}

/// Height of a column of `buttons` (CSS pixels).
fn height(buttons: usize) -> f64 {
    (SIZE + SPACING) * buttons as f64 - SPACING
}

/// Top left corners of the columns `LEFT` and `RIGHT` beside `body`. At a screen edge both stand on the free side, still in
/// this order. Centered on the body, inside `bounds`.
fn spots(body: Rect, bounds: &Bounds) -> [Point; 2] {
    let left = body.x - GAP - SIZE;
    let right = body.x + body.width + GAP;
    let next = SIZE + SPACING;
    let (left, right) = if left < bounds.left + GAP {
        (right, right + next)
    } else if right + SIZE > bounds.right - GAP {
        (left - next, left)
    } else {
        (left, right)
    };
    let spot = |x: f64, buttons: usize| {
        let height = height(buttons);
        let y = (body.y + (body.height - height) / 2.0)
            .max(bounds.top + GAP)
            .min(bounds.floor - height);
        Point { x, y }
    };
    [spot(left, LEFT.len()), spot(right, RIGHT.len())]
}

impl PetActions {
    pub fn new(gfx: &Gfx) -> Result<Self> {
        let group = gfx.group()?;
        let column = |actions| -> Result<Column> {
            let mut layer = gfx.layer(Some(&group))?;
            layer.set_visible(false)?;
            Ok(Column {
                layer,
                actions,
                origin: None,
                drawn: None,
            })
        };
        let columns = [column(LEFT)?, column(RIGHT)?];
        Ok(Self {
            group,
            columns,
            shown: false,
            hot: None,
            focusing: false,
        })
    }

    /// Đang hiện.
    pub fn shown(&self) -> bool {
        self.shown
    }

    /// Đặt các nút hai bên thân pet `body` trong `bounds`; `None` là ẩn.
    pub fn place(&mut self, gfx: &Gfx, body: Option<Rect>, bounds: &Bounds, px: f64) -> Result<()> {
        let Some(body) = body else {
            if self.shown {
                self.shown = false;
                self.hot = None;
                for column in &mut self.columns {
                    column.origin = None;
                    column.layer.set_visible(false)?;
                }
            }
            return Ok(());
        };
        if !self.shown {
            self.shown = true;
            // Pet tạo sau nằm trên: đưa các nút lên trên cùng mỗi lần hiện.
            gfx.raise(&self.group)?;
            for column in &mut self.columns {
                column.layer.set_visible(true)?;
                gfx.fade_in(&column.layer, FADE_SECONDS)?;
            }
        }
        for (column, at) in self.columns.iter_mut().zip(spots(body, bounds)) {
            column.place(gfx, at, self.hot, self.focusing, px)?;
        }
        Ok(())
    }

    /// Nút dưới `point` (CSS pixel của overlay).
    pub fn hit(&self, point: Point) -> Option<Action> {
        self.columns.iter().find_map(|column| column.hit(point))
    }

    /// `point` nằm trên (hay sát) một cột nút: con trỏ đang đi từ pet sang nút, chưa ẩn.
    pub fn near(&self, point: Point) -> bool {
        self.columns
            .iter()
            .filter_map(|column| Some((column.origin?, column.actions.len())))
            .any(|(at, buttons)| within(at, height(buttons), point))
    }

    /// Đổi nút đang sáng (con trỏ nằm trên). Trả về `true` nếu có đổi (phải vẽ lại).
    pub fn set_hot(&mut self, hot: Option<Action>) -> bool {
        let changed = hot != self.hot;
        self.hot = hot;
        changed
    }

    /// A focus session runs, so its button ends it.
    pub fn set_focusing(&mut self, focusing: bool) {
        self.focusing = focusing;
    }
}

/// `point` is on the column of this height at `origin` or within `SLACK` of it.
fn within(origin: Point, height: f64, point: Point) -> bool {
    point.x >= origin.x - SLACK
        && point.x <= origin.x + SIZE + SLACK
        && point.y >= origin.y - SLACK
        && point.y <= origin.y + height + SLACK
}

impl Column {
    fn hit(&self, point: Point) -> Option<Action> {
        let origin = self.origin?;
        let r = SIZE / 2.0;
        self.actions.iter().enumerate().find_map(|(i, action)| {
            let cx = origin.x + r;
            let cy = origin.y + i as f64 * (SIZE + SPACING) + r;
            ((point.x - cx).hypot(point.y - cy) <= r + 1.0).then_some(*action)
        })
    }

    fn place(&mut self, gfx: &Gfx, at: Point, hot: Option<Action>, focusing: bool, px: f64) -> Result<()> {
        self.origin = Some(at);
        let hot = hot.filter(|action| self.actions.contains(action));
        let resized = self.layer.resize(
            gfx,
            (SIZE * px).ceil() as u32,
            ((height(self.actions.len()) + f64::from(SHADOW)) * px).ceil() as u32,
        )?;
        let look = (hot, focusing, px);
        if resized || self.drawn != Some(look) {
            self.drawn = Some(look);
            self.draw(hot, focusing, px)?;
        }
        self.layer.move_to(
            (js_round(at.x) * px).round() as f32,
            (js_round(at.y) * px).round() as f32,
        )
    }

    fn draw(&self, hot: Option<Action>, focusing: bool, px: f64) -> Result<()> {
        let k = px as f32;
        let r = (SIZE / 2.0) as f32;
        self.layer.draw(|canvas| {
            canvas.transform(&scale(k, k));
            let ink = canvas.brush(INK)?;
            let paper = canvas.brush(PAPER)?;
            let light = canvas.brush(HOT)?;
            let shadow = canvas.brush(Color::rgba(42, 35, 64, 0.35))?;
            for (i, action) in self.actions.iter().enumerate() {
                let cy = i as f32 * (SIZE + SPACING) as f32 + r;
                canvas.fill_circle(r, cy + SHADOW, r, &shadow);
                canvas.fill_circle(r, cy, r, &ink);
                let fill = if hot == Some(*action) { &light } else { &paper };
                canvas.fill_circle(r, cy, r - BORDER, fill);
            }
            // Hình vẽ theo pixel màn hình cho nét: bỏ phép phóng to, tính chỗ bằng tay.
            canvas.reset();
            for (i, action) in self.actions.iter().enumerate() {
                let cy = i as f32 * (SIZE + SPACING) as f32 + r;
                canvas.svg(
                    icon_svg(*action, focusing),
                    (r - ICON / 2.0) * k,
                    (cy - ICON / 2.0) * k,
                    ICON * k,
                )?;
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds() -> Bounds {
        Bounds {
            left: 0.0,
            right: 1000.0,
            top: 0.0,
            floor: 600.0,
        }
    }

    const BODY: Rect = Rect {
        x: 400.0,
        y: 500.0,
        width: 60.0,
        height: 60.0,
    };

    fn columns(x: f64) -> [f64; 2] {
        spots(Rect { x, ..BODY }, &bounds()).map(|at| at.x)
    }

    #[test]
    fn one_column_on_each_side_of_the_pet() {
        assert_eq!(columns(400.0), [400.0 - GAP - SIZE, 460.0 + GAP]);
        // Never below the work area.
        let [left, right] = spots(BODY, &bounds());
        assert!(left.y + height(LEFT.len()) <= 600.0 && right.y + height(RIGHT.len()) <= 600.0);
    }

    #[test]
    fn at_a_screen_edge_both_columns_stand_on_the_free_side_in_the_same_order() {
        let next = SIZE + SPACING;
        let (left, right) = (940.0 - GAP - SIZE, 60.0 + GAP);
        assert_eq!(columns(940.0), [left - next, left]);
        assert_eq!(columns(0.0), [right, right + next]);
    }
}
