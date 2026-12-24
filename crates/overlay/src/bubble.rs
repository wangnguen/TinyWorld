//! Speech bubble trên đầu pet, vẽ như `.bubble` trong overlay.css: chữ Segoe UI 600 13px, dòng cao 1.35, khung kem
//! viền tím đậm bo góc, bóng đổ xuống 2px, đuôi chỉ vào giữa đầu. Câu nhiều dòng (bấm đúp: giờ, ngày, thời tiết) xuống
//! dòng đúng chỗ; câu dài tự xuống dòng ở bề ngang 200px rồi co khung lại vừa dòng dài nhất.

use crate::gfx::{Color, Gfx, Layer, rotation};
use anyhow::Result;
use windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT;
use windows::Win32::Graphics::DirectWrite::IDWriteTextLayout;
use windows_numerics::Matrix3x2;

const FONT_SIZE: f32 = 13.0;
const LINE: f32 = FONT_SIZE * 1.35;
const MAX_WIDTH: f32 = 200.0;
const PAD_X: f32 = 10.0;
const PAD_Y: f32 = 5.0;
const BORDER: f32 = 2.0;
const RADIUS: f32 = 10.0;
const SHADOW: f32 = 2.0;
/// Đuôi: hình vuông 10px (cả viền 12px) xoay 45 độ, tâm ở dưới mép trong của khung.
const TAIL: f32 = 12.0;
/// Phần dưới khung còn chừa cho đuôi và bóng (CSS pixel).
const BELOW: f32 = 10.0;
const INK: Color = Color::hex(0x2a2340, 1.0);
const PAPER: Color = Color::hex(0xfffaf0, 1.0);
const FADE_SECONDS: f32 = 0.15;
/// Badge on the top right corner ("NEW"): text size, height, side padding and how far it sticks out of the frame.
const BADGE_FONT: f32 = 9.0;
const BADGE_HEIGHT: f32 = 15.0;
const BADGE_PAD: f32 = 6.0;
const BADGE_UP: f32 = 8.0;
const BADGE_RIGHT: f32 = 4.0;
const BADGE_EDGE: f32 = 1.5;
const BADGE_FILL: Color = Color::hex(0xff6b6b, 1.0);
const BADGE_TEXT: Color = Color::hex(0xffffff, 1.0);

pub struct Bubble {
    layer: Layer,
    text: String,
    layout: Option<IDWriteTextLayout>,
    badge: String,
    /// Text of the badge and its width (CSS pixels).
    badge_layout: Option<(IDWriteTextLayout, f32)>,
    /// Cỡ khung cả viền (CSS pixel), không tính đuôi và bóng.
    pub width: f64,
    pub height: f64,
    /// Lần vẽ trước: chỗ đuôi và pixel màn hình cho một CSS pixel.
    drawn: Option<(i64, f64)>,
}

/// Như `offsetWidth/offsetHeight` của trình duyệt: cỡ khung làm tròn tới pixel.
fn outer(width: f32, height: f32) -> (f64, f64) {
    (
        f64::from(width.ceil() + 2.0 * (PAD_X + BORDER)),
        f64::from((height + 2.0 * (PAD_Y + BORDER)).round()),
    )
}

impl Bubble {
    pub fn new(mut layer: Layer) -> Result<Self> {
        layer.set_visible(false)?;
        Ok(Self {
            layer,
            text: String::new(),
            layout: None,
            badge: String::new(),
            badge_layout: None,
            width: 0.0,
            height: 0.0,
            drawn: None,
        })
    }

    /// Shows `text` with an optional `badge` on the corner; an empty text hides the bubble. A new text is measured again
    /// and fades in.
    pub fn set_text(&mut self, gfx: &Gfx, text: &str, badge: &str, px: f64) -> Result<()> {
        if text == self.text && badge == self.badge {
            return Ok(());
        }
        self.text = text.to_owned();
        self.badge = badge.to_owned();
        self.badge_layout = None;
        self.drawn = None;
        if text.is_empty() {
            self.layout = None;
            return self.layer.set_visible(false);
        }
        let px = px as f32;
        let format = gfx.text_format(FONT_SIZE * px, 600, LINE * px)?;
        let (layout, width, height) = gfx.layout(&pre_line(text), &format, MAX_WIDTH * px)?;
        // Co khung lại vừa dòng dài nhất (câu dài bị xuống dòng thì khung vẫn rộng bằng max-width).
        unsafe { layout.SetMaxWidth((width / px).ceil() * px + 0.5)? };
        (self.width, self.height) = outer(width / px, height / px);
        self.layout = Some(layout);
        if !badge.is_empty() {
            let format = gfx.text_format(BADGE_FONT * px, 700, BADGE_HEIGHT * px)?;
            let (layout, width, _) = gfx.layout(badge, &format, MAX_WIDTH * px)?;
            self.badge_layout = Some((layout, width / px));
        }
        self.layer.set_visible(true)?;
        gfx.fade_in(&self.layer, FADE_SECONDS)?;
        Ok(())
    }

    /// Đặt khung ở (`x`, `y`) (góc trên trái, CSS pixel của overlay), đuôi ở `tail` CSS pixel tính từ mép trong bên
    /// trái của khung.
    pub fn place(&mut self, gfx: &Gfx, x: f64, y: f64, tail: f64, px: f64) -> Result<()> {
        let Some(layout) = &self.layout else {
            return Ok(());
        };
        // The badge sticks out of the frame, so the layer grows by that much above and to the right.
        let (up, right) = if self.badge_layout.is_some() {
            (BADGE_UP, BADGE_RIGHT)
        } else {
            (0.0, 0.0)
        };
        let width = ((self.width + f64::from(right)) * px).ceil() as u32;
        let height = ((self.height + f64::from(up + BELOW)) * px).ceil() as u32;
        let resized = self.layer.resize(gfx, width, height)?;
        let key = ((tail * 4.0).round() as i64, px);
        if resized || self.drawn != Some(key) {
            self.drawn = Some(key);
            let (w, h, k) = (self.width as f32, self.height as f32, px as f32);
            let tail = tail as f32;
            let layout = layout.clone();
            let badge = self.badge_layout.clone();
            self.layer.draw(|canvas| {
                let scale = crate::gfx::scale(k, k) * Matrix3x2::translation(0.0, up * k);
                canvas.transform(&scale);
                let ink = canvas.brush(INK)?;
                let paper = canvas.brush(PAPER)?;
                let shadow = canvas.brush(Color::rgba(42, 35, 64, 0.35))?;
                let rounded = |x: f32, y: f32, w: f32, h: f32, r: f32| D2D1_ROUNDED_RECT {
                    rect: crate::gfx::rect(x, y, w, h),
                    radiusX: r,
                    radiusY: r,
                };
                unsafe {
                    canvas
                        .dc
                        .FillRoundedRectangle(&rounded(0.0, SHADOW, w, h, RADIUS), &shadow);
                    canvas.dc.FillRoundedRectangle(&rounded(0.0, 0.0, w, h, RADIUS), &ink);
                    let inner = RADIUS - BORDER;
                    canvas.dc.FillRoundedRectangle(
                        &rounded(BORDER, BORDER, w - 2.0 * BORDER, h - 2.0 * BORDER, inner),
                        &paper,
                    );
                }
                // Đuôi: vuông nền kem có viền phải và dưới, xoay 45 độ quanh tâm.
                let (cx, cy) = (BORDER + tail, h - BORDER + 1.0);
                canvas.transform(&(rotation(std::f32::consts::FRAC_PI_4, cx, cy) * scale));
                let left = cx - TAIL / 2.0;
                let top = cy - TAIL / 2.0;
                canvas.fill_rect(left, top, TAIL, TAIL, &paper);
                canvas.fill_rect(left + TAIL - BORDER, top, BORDER, TAIL, &ink);
                canvas.fill_rect(left, top + TAIL - BORDER, TAIL, BORDER, &ink);
                canvas.reset();
                canvas.text(&layout, (BORDER + PAD_X) * k, (BORDER + PAD_Y + up) * k, &ink);
                if let Some((text, text_width)) = badge {
                    let bw = text_width.ceil() + 2.0 * BADGE_PAD;
                    let left = w + right - bw;
                    let radius = BADGE_HEIGHT / 2.0;
                    let fill = canvas.brush(BADGE_FILL)?;
                    let white = canvas.brush(BADGE_TEXT)?;
                    canvas.transform(&crate::gfx::scale(k, k));
                    unsafe {
                        canvas
                            .dc
                            .FillRoundedRectangle(&rounded(left, 0.0, bw, BADGE_HEIGHT, radius), &ink);
                        let (inner_w, inner_h) = (bw - 2.0 * BADGE_EDGE, BADGE_HEIGHT - 2.0 * BADGE_EDGE);
                        canvas.dc.FillRoundedRectangle(
                            &rounded(left + BADGE_EDGE, BADGE_EDGE, inner_w, inner_h, radius - BADGE_EDGE),
                            &fill,
                        );
                    }
                    canvas.reset();
                    canvas.text(&text, (left + BADGE_PAD) * k, 0.0, &white);
                }
                Ok(())
            })?;
        }
        self.layer
            .move_to((x * px).round() as f32, ((y - f64::from(up)) * px).round() as f32)
    }
}

/// Như `white-space: pre-line`: giữ xuống dòng, gộp khoảng trắng liền nhau, bỏ khoảng trắng đầu và cuối dòng.
fn pre_line(text: &str) -> String {
    text.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn giu_xuong_dong_gop_khoang_trang() {
        assert_eq!(
            pre_line("  15:04 ·  Thứ Năm\nÂm lịch 21/8 "),
            "15:04 · Thứ Năm\nÂm lịch 21/8"
        );
    }

    #[test]
    fn co_khung_nhu_trinh_duyet() {
        assert_eq!(outer(57.3, 17.55), (82.0, 32.0));
    }
}
