//! Writes a few words of the user into the lower right corner of a picture, light with a dark edge, so that they can be read
//! on anything.

use super::picture::{Pictures, Shot};
use super::{Outcome, Reason};
use std::path::{Path, PathBuf};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1CreateFactory, ID2D1Factory,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_FAR, DWRITE_TEXT_ALIGNMENT_TRAILING, DWriteCreateFactory,
    IDWriteFactory,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::{HSTRING, w};

/// Height of the letters as a part of the shorter side of the picture, and at least (pixels).
const SIZE: f32 = 0.045;
const LEAST: f32 = 12.0;

pub(super) fn stamp(pictures: &Pictures, path: &Path, words: &str, name: &str) -> Outcome<(PathBuf, u64)> {
    let words = words.trim();
    if words.is_empty() {
        return Err(Reason::NoText.into());
    }
    let shot = pictures.open(path, None, 0)?;
    let stamped = draw(pictures, &shot, words)?;
    pictures.like(path, &shot, &stamped, name)
}

fn draw(pictures: &Pictures, shot: &Shot, words: &str) -> Outcome<Shot> {
    let canvas = pictures.canvas(shot)?;
    let (width, height) = (shot.width as f32, shot.height as f32);
    let size = (width.min(height) * SIZE).max(LEAST);
    let text: Vec<u16> = words.encode_utf16().collect();
    // SAFETY: every object is made right before it is used and is counted; the text, the area and the colors outlive the
    // calls that read them.
    unsafe {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            // One unit is one pixel.
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let target = factory.CreateWicBitmapRenderTarget(&canvas, &properties)?;
        let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let format = write.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_SEMI_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            &HSTRING::from("vi-vn"),
        )?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
        format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_FAR)?;
        let color = |light: f32, a: f32| D2D1_COLOR_F {
            r: light,
            g: light,
            b: light,
            a,
        };
        let (dark, white) = (
            target.CreateSolidColorBrush(&color(0.0, 0.4), None)?,
            target.CreateSolidColorBrush(&color(1.0, 0.9), None)?,
        );
        let edge = size * 0.6;
        let line = (size * 0.045).max(1.0);
        target.BeginDraw();
        let ring = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];
        let places = ring.map(|at| (at, &dark)).into_iter().chain([((0.0, 0.0), &white)]);
        for ((dx, dy), brush) in places {
            let area = D2D_RECT_F {
                left: edge + dx * line,
                top: edge + dy * line,
                right: width - edge + dx * line,
                bottom: height - edge * 0.7 + dy * line,
            };
            target.DrawText(
                &text,
                &format,
                &area,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        target.EndDraw(None, None)?;
    }
    pictures.shot_of(&canvas, shot)
}
