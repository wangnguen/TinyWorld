//! Direct3D 11, Direct2D, DirectWrite và DirectComposition. Cửa sổ overlay không có bitmap riêng
//! (`WS_EX_NOREDIRECTIONBITMAP`): DWM ghép thẳng cây visual lên màn hình. Mỗi thứ vẽ được (pet, bóng thoại, thời
//! tiết...) là một `Layer`: visual có surface đúng cỡ. Đổi frame thì vẽ lại surface, đi lại thì chỉ đổi offset của
//! visual rồi `commit`, app không vẽ gì.

use anyhow::{Result, anyhow, bail};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::mem::ManuallyDrop;
use std::rc::Rc;
use windows::Win32::Foundation::{HMODULE, HWND, POINT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_FIGURE_BEGIN,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END, D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN,
    D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_ALIASED, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_CPU_READ, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_SOLID, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS,
    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE, D2D1_LINE_JOIN_ROUND,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_MAP_OPTIONS_READ, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES1, D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Bitmap1, ID2D1Brush, ID2D1DeviceContext,
    ID2D1DeviceContext5, ID2D1Factory1, ID2D1PathGeometry, ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle,
    ID2D1SvgDocument,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_FLAG,
    D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionDesktopDevice, IDCompositionSurface, IDCompositionTarget,
    IDCompositionVisual2, IDCompositionVisual3,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteInlineObject, IDWriteTextFormat, IDWriteTextLayout,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, Interface};
use windows_numerics::{Matrix3x2, Vector2};

/// Màu RGBA, mỗi kênh 0–1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    /// Từ mã hex `0xRRGGBB` và độ đục.
    pub const fn hex(rgb: u32, a: f32) -> Self {
        Self {
            r: ((rgb >> 16) & 0xff) as f32 / 255.0,
            g: ((rgb >> 8) & 0xff) as f32 / 255.0,
            b: (rgb & 0xff) as f32 / 255.0,
            a,
        }
    }

    /// Như `rgba(r, g, b, a)` của CSS.
    pub fn rgba(r: u8, g: u8, b: u8, a: f64) -> Self {
        Self {
            r: f32::from(r) / 255.0,
            g: f32::from(g) / 255.0,
            b: f32::from(b) / 255.0,
            a: a.clamp(0.0, 1.0) as f32,
        }
    }

    pub const TRANSPARENT: Self = Self {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    };

    fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: self.r,
            g: self.g,
            b: self.b,
            a: self.a,
        }
    }
}

pub fn rect(x: f32, y: f32, width: f32, height: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

pub fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

/// Whether there is anything for `Gfx::commit` to send. Whatever changes a visual or its surface has to set it, or the
/// change stays unseen until the next one.
type Changed = Rc<Cell<bool>>;

pub struct Gfx {
    /// Chỉ để tạo bitmap và brush dùng chung; vẽ thì dùng device context mà surface trả về lúc `BeginDraw`.
    dc: ID2D1DeviceContext,
    factory: ID2D1Factory1,
    dwrite: IDWriteFactory,
    device: IDCompositionDesktopDevice,
    root: IDCompositionVisual2,
    target: Option<IDCompositionTarget>,
    /// Something changed since the last `commit`. The layers and groups made here share it.
    changed: Changed,
    _d3d: ID3D11Device,
}

impl Gfx {
    pub fn new(hwnd: HWND) -> Result<Self> {
        // SAFETY: every call gets objects made just before it and gives back counted references. The Direct2D factory
        // is for one thread, and none of its objects are `Send`, so they all stay on this one.
        unsafe {
            let d3d = d3d_device()?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&dxgi)?;
            let dc = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let device: IDCompositionDesktopDevice = DCompositionCreateDevice2(&d2d)?;
            let target = device.CreateTargetForHwnd(hwnd, true)?;
            let root = device.CreateVisual()?;
            target.SetRoot(&root)?;
            device.Commit()?;
            Ok(Self {
                dc,
                factory,
                dwrite,
                device,
                root,
                target: Some(target),
                changed: Changed::default(),
                _d3d: d3d,
            })
        }
    }

    /// Nét bo tròn hai đầu và chỗ gấp (`lineCap = lineJoin = "round"` của canvas).
    pub fn round_stroke(&self) -> Result<ID2D1StrokeStyle> {
        let properties = D2D1_STROKE_STYLE_PROPERTIES1 {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_SOLID,
            dashOffset: 0.0,
            transformType: D2D1_STROKE_TRANSFORM_TYPE_NORMAL,
        };
        // SAFETY: `properties` outlives the call, and there are no dashes to point to.
        Ok(unsafe { self.factory.CreateStrokeStyle(&properties, None)?.cast()? })
    }

    /// Đường gấp khúc qua `points`.
    pub fn polyline(&self, points: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        self.path(points, D2D1_FIGURE_BEGIN_HOLLOW, D2D1_FIGURE_END_OPEN)
    }

    /// The area inside `points`.
    pub fn polygon(&self, points: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        self.path(points, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED)
    }

    fn path(&self, points: &[(f32, f32)], begin: D2D1_FIGURE_BEGIN, end: D2D1_FIGURE_END) -> Result<ID2D1PathGeometry> {
        // SAFETY: the sink belongs to the path just made and is closed once, after its only figure.
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            if let Some((&(x, y), rest)) = points.split_first() {
                sink.BeginFigure(point(x, y), begin);
                for &(x, y) in rest {
                    sink.AddLine(point(x, y));
                }
                sink.EndFigure(end);
            }
            sink.Close()?;
            Ok(path.cast()?)
        }
    }

    /// Bỏ cây visual khỏi cửa sổ: một cửa sổ chỉ có một target DirectComposition, nên phải gọi trước khi tạo `Gfx`
    /// mới cho cùng cửa sổ (`is_device_lost`).
    pub fn release(&mut self) {
        self.changed.set(true);
        // SAFETY: takes the children off a visual, which keeps their references itself.
        unsafe {
            let _ = self.root.RemoveAllVisuals();
        }
        self.target = None;
        // SAFETY: only sends the changes made so far.
        unsafe {
            let _ = self.device.Commit();
        }
    }

    /// Bitmap trên GPU từ điểm ảnh BGRA nhân trước alpha.
    pub fn bitmap(&self, width: u32, height: u32, bgra: &[u8]) -> Result<ID2D1Bitmap1> {
        let properties = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: ManuallyDrop::new(None),
        };
        let pitch = pitch(width, height, bgra.len())?;
        // SAFETY: `bgra` holds `height` rows of `pitch` bytes (`pitch` made sure of it), and they are copied.
        let bitmap = unsafe {
            self.dc.CreateBitmap(
                D2D_SIZE_U { width, height },
                Some(bgra.as_ptr().cast()),
                pitch,
                &properties,
            )?
        };
        Ok(bitmap)
    }

    /// Kiểu chữ "Segoe UI" cỡ `size` (pixel), độ đậm `weight` (600, 700...), dòng cao `line` pixel.
    pub fn text_format(&self, size: f32, weight: i32, line: f32) -> Result<IDWriteTextFormat> {
        // SAFETY: both names are strings that outlive the call that copies them; a size that makes no sense is refused.
        unsafe {
            let format = self.dwrite.CreateTextFormat(
                &HSTRING::from("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT(weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                &HSTRING::from("vi-vn"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, line * 0.8)?;
            Ok(format)
        }
    }

    /// Dàn chữ `text` trong bề ngang `max_width`; trả về layout và cỡ thật (dòng dài nhất, tổng chiều cao).
    pub fn layout(
        &self,
        text: &str,
        format: &IDWriteTextFormat,
        max_width: f32,
    ) -> Result<(IDWriteTextLayout, f32, f32)> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: the layout copies the text, and `metrics` has room for the answer.
        unsafe {
            let layout = self.dwrite.CreateTextLayout(&wide, format, max_width, f32::MAX)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((layout, metrics.width, metrics.height))
        }
    }

    /// Dấu "…" cho chữ dài quá bị cắt (`IDWriteTextLayout::SetTrimming`), cùng kiểu chữ `format`.
    pub fn ellipsis(&self, format: &IDWriteTextFormat) -> Result<IDWriteInlineObject> {
        // SAFETY: `format` outlives the call.
        Ok(unsafe { self.dwrite.CreateEllipsisTrimmingSign(format)? })
    }

    /// Nhóm visual mới (không có hình), nằm trên mọi thứ đã có.
    pub fn group(&self) -> Result<Group> {
        // SAFETY: only makes an object.
        let visual = unsafe { self.device.CreateVisual()? };
        // Không có visual tham chiếu thì `insertAbove = false` mới là nằm trên mọi visual cùng cấp; `true` là nằm dưới.
        // SAFETY: the tree keeps its own reference to the visual.
        unsafe { self.root.AddVisual(&visual, false, None)? };
        self.changed.set(true);
        Ok(Group {
            visual,
            changed: self.changed.clone(),
        })
    }

    /// Lớp vẽ mới cỡ 0 (gọi `Layer::resize` trước khi vẽ), nằm trên cùng của `parent` (hoặc của cả overlay).
    pub fn layer(&self, parent: Option<&Group>) -> Result<Layer> {
        // SAFETY: only makes an object.
        let visual = unsafe { self.device.CreateVisual()? };
        let parent = parent.map_or(&self.root, |g| &g.visual);
        // SAFETY: the tree keeps its own reference to the visual.
        unsafe { parent.AddVisual(&visual, false, None)? };
        self.changed.set(true);
        Ok(Layer {
            changed: self.changed.clone(),
            visual,
            surface: None,
            width: 0,
            height: 0,
            visible: true,
            offset: (f32::NAN, f32::NAN),
        })
    }

    /// A layer that fills `hwnd`, another window of this thread. It shows as long as the target lives; a window can only
    /// have one, so the old one goes first when the graphics device is made again.
    pub fn window_layer(&self, hwnd: HWND) -> Result<(Layer, IDCompositionTarget)> {
        // SAFETY: Windows checks the handle, and the target keeps its own reference to the visual.
        let mut layer = unsafe {
            let target = self.device.CreateTargetForHwnd(hwnd, true)?;
            let visual = self.device.CreateVisual()?;
            target.SetRoot(&visual)?;
            self.changed.set(true);
            let layer = Layer {
                changed: self.changed.clone(),
                visual,
                surface: None,
                width: 0,
                height: 0,
                visible: true,
                offset: (f32::NAN, f32::NAN),
            };
            (layer, target)
        };
        layer.0.move_to(0.0, 0.0)?;
        Ok(layer)
    }

    /// Đưa `group` lên trên các visual khác của overlay.
    pub fn raise(&self, group: &Group) -> Result<()> {
        self.changed.set(true);
        // SAFETY: changes the order of the tree, which keeps its own references to the visuals.
        unsafe {
            self.root.RemoveVisual(&group.visual)?;
            self.root.AddVisual(&group.visual, false, None)?;
        }
        Ok(())
    }

    /// Puts a layer made with `layer(None)` in front of everything there is now.
    pub fn bring_to_front(&self, layer: &Layer) -> Result<()> {
        self.changed.set(true);
        // SAFETY: changes the order of the tree, which keeps its own references to the visuals.
        unsafe {
            self.root.RemoveVisual(&layer.visual)?;
            self.root.AddVisual(&layer.visual, false, None)?;
        }
        Ok(())
    }

    /// Bỏ `group` khỏi overlay.
    pub fn remove(&self, group: &Group) {
        self.changed.set(true);
        // SAFETY: takes a visual out of the tree; `group` still has its own reference.
        unsafe {
            let _ = self.root.RemoveVisual(&group.visual);
        }
    }

    fn surface(&self, width: u32, height: u32) -> Result<IDCompositionSurface> {
        // SAFETY: takes plain values and makes an object.
        Ok(unsafe {
            self.device
                .CreateSurface(width, height, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_ALPHA_MODE_PREMULTIPLIED)?
        })
    }

    /// Lớp hiện dần lên trong `seconds` giây (như `animation: ... ease-out` của CSS). DWM tự chạy animation, app
    /// không phải thức dậy vẽ.
    pub fn fade_in(&self, layer: &Layer, seconds: f32) -> Result<()> {
        self.fade(layer, 0.0, 1.0, seconds)
    }

    /// The same between any two opacities.
    pub fn fade(&self, layer: &Layer, from: f32, to: f32, seconds: f32) -> Result<()> {
        self.changed.set(true);
        let more = to - from;
        // SAFETY: the curve has one part and ends after it, and the visual keeps its own reference to the animation.
        unsafe {
            let animation = self.device.CreateAnimation()?;
            // `from` + `more` · (1 - (1 - t/T)²): slower towards the end.
            animation.AddCubic(0.0, from, 2.0 * more / seconds, -more / (seconds * seconds), 0.0)?;
            animation.End(f64::from(seconds), to)?;
            let visual: IDCompositionVisual3 = layer.visual.cast()?;
            visual.SetOpacity(&animation)?;
        }
        Ok(())
    }

    /// Sends all changes (surfaces drawn again, visuals moved) to DWM at once. Without any it does nothing: a pet that
    /// walks moves by whole pixels, so it often stands in the same place for two pictures, and an empty commit still
    /// costs half as much as a real one.
    pub fn commit(&self) -> Result<()> {
        if !self.changed.get() {
            return Ok(());
        }
        // SAFETY: only sends the changes made so far.
        unsafe { self.device.Commit()? };
        self.changed.set(false);
        Ok(())
    }
}

/// Bytes in a row of a BGRA picture. An error when `bytes` of them cannot hold all the rows: the driver, which only gets
/// a pointer, would read past the end.
fn pitch(width: u32, height: u32, bytes: usize) -> Result<u32> {
    width
        .checked_mul(4)
        .filter(|&pitch| u64::from(pitch) * u64::from(height) <= bytes as u64)
        .ok_or_else(|| anyhow!("{bytes} bytes are too few for a picture of {width}x{height}"))
}

/// Lỗi `error` là do mất thiết bị GPU (driver cập nhật hay khởi động lại, đổi card màn hình): phải tạo lại `Gfx`
/// và mọi lớp vẽ.
pub fn is_device_lost(error: &anyhow::Error) -> bool {
    use windows::Win32::Foundation::D2DERR_RECREATE_TARGET;
    use windows::Win32::Graphics::Dxgi::{DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET};
    error.chain().any(|cause| {
        cause.downcast_ref::<windows::core::Error>().is_some_and(|e| {
            [
                DXGI_ERROR_DEVICE_REMOVED,
                DXGI_ERROR_DEVICE_RESET,
                D2DERR_RECREATE_TARGET,
            ]
            .contains(&e.code())
        })
    })
}

/// Vẽ vào bộ nhớ, không cần cửa sổ (dựng ảnh cho trang giới thiệu, `pond::frames`): mỗi lần `paint` trả về điểm ảnh
/// RGBA thường (không nhân trước alpha), hàng nối hàng.
pub struct Offscreen {
    dc: ID2D1DeviceContext,
    target: ID2D1Bitmap1,
    read: ID2D1Bitmap1,
    pub width: u32,
    pub height: u32,
    _d3d: ID3D11Device,
}

impl Offscreen {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        // SAFETY: like `Gfx::new`. The bitmaps start without pixels, so there is no memory to read, and `size` and the
        // properties outlive the calls.
        unsafe {
            let d3d = d3d_device()?;
            let dxgi: IDXGIDevice = d3d.cast()?;
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dc = factory
                .CreateDevice(&dxgi)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let properties = |options| D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: options,
                colorContext: ManuallyDrop::new(None),
            };
            let size = D2D_SIZE_U { width, height };
            let target = dc.CreateBitmap(size, None, 0, &properties(D2D1_BITMAP_OPTIONS_TARGET))?;
            let read = dc.CreateBitmap(
                size,
                None,
                0,
                &properties(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW),
            )?;
            dc.SetTarget(&target);
            Ok(Self {
                dc,
                target,
                read,
                width,
                height,
                _d3d: d3d,
            })
        }
    }

    pub fn paint(&self, paint: impl FnOnce(&Canvas) -> Result<()>) -> Result<Vec<u8>> {
        let (width, height) = (self.width as usize, self.height as usize);
        // SAFETY: `target` is set and the drawing ends before its pixels are read. `read` has the same size, so its map
        // has `height` rows of `pitch` bytes, each with at least the four bytes of `width` pixels, and it stays until
        // `Unmap`, after the last row was used.
        unsafe {
            self.dc.BeginDraw();
            let canvas = Canvas {
                dc: self.dc.clone(),
                origin: (0.0, 0.0),
                brushes: RefCell::default(),
            };
            canvas.reset();
            canvas.dc.Clear(Some(&Color::TRANSPARENT.d2d()));
            let result = paint(&canvas);
            self.dc.EndDraw(None, None)?;
            result?;
            self.read.CopyFromBitmap(None, &self.target, None)?;
            let map = self.read.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity(width * height * 4);
            for y in 0..height {
                let row = std::slice::from_raw_parts(map.bits.add(y * map.pitch as usize), width * 4);
                for px in row.as_chunks::<4>().0 {
                    let a = px[3];
                    let straight = |c: u8| {
                        if a == 0 {
                            0
                        } else {
                            ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8
                        }
                    };
                    out.extend([straight(px[2]), straight(px[1]), straight(px[0]), a]);
                }
            }
            self.read.Unmap()?;
            Ok(out)
        }
    }
}

/// The driver does its work on the thread that draws. With threads of its own it takes some 17 MB more on Intel graphics,
/// and with a single processor core they left the pets at half their frames. The overlay draws too little to need them.
const ONE_THREAD: D3D11_CREATE_DEVICE_FLAG = D3D11_CREATE_DEVICE_FLAG(
    D3D11_CREATE_DEVICE_BGRA_SUPPORT.0 | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS.0,
);

fn d3d_device() -> Result<ID3D11Device> {
    // A driver that refuses the flag goes without it. Without a usable GPU (virtual machine, broken driver) the processor
    // draws through WARP.
    for (driver, flags) in [
        (D3D_DRIVER_TYPE_HARDWARE, ONE_THREAD),
        (D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_BGRA_SUPPORT),
        (D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_BGRA_SUPPORT),
    ] {
        let mut device = None;
        // SAFETY: `device` has room for the answer; without a list of feature levels Windows takes its own.
        let created = unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                flags,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
        };
        if let (Ok(()), Some(device)) = (created, device) {
            return Ok(device);
        }
    }
    bail!("không tạo được thiết bị Direct3D 11")
}

/// Nhóm các lớp của một pet, để đưa cả con lên trên con khác.
pub struct Group {
    visual: IDCompositionVisual2,
    changed: Changed,
}

impl Group {
    /// Bỏ `layer` (tạo bằng `Gfx::layer(Some(self))`) khỏi nhóm.
    pub fn remove_layer(&self, layer: &Layer) {
        self.changed.set(true);
        // SAFETY: takes a visual out of the tree; `layer` still has its own reference.
        unsafe {
            let _ = self.visual.RemoveVisual(&layer.visual);
        }
    }

    /// Đưa `layer` (của nhóm này) lên trên các lớp khác trong nhóm.
    pub fn raise_layer(&self, layer: &Layer) -> Result<()> {
        self.changed.set(true);
        // SAFETY: changes the order of the tree, which keeps its own references to the visuals.
        unsafe {
            self.visual.RemoveVisual(&layer.visual)?;
            self.visual.AddVisual(&layer.visual, false, None)?;
        }
        Ok(())
    }
}

/// Một visual có surface riêng.
pub struct Layer {
    changed: Changed,
    visual: IDCompositionVisual2,
    surface: Option<IDCompositionSurface>,
    pub width: u32,
    pub height: u32,
    visible: bool,
    offset: (f32, f32),
}

impl Layer {
    /// Đổi cỡ surface (pixel); cỡ mới thì phải vẽ lại cả surface. `true` nếu đã đổi.
    pub fn resize(&mut self, gfx: &Gfx, width: u32, height: u32) -> Result<bool> {
        let (width, height) = (width.max(1), height.max(1));
        if self.surface.is_some() && width == self.width && height == self.height {
            return Ok(false);
        }
        self.changed.set(true);
        let surface = gfx.surface(width, height)?;
        // SAFETY: the visual keeps its own reference to the surface.
        unsafe { self.visual.SetContent(&surface)? };
        self.surface = Some(surface);
        self.width = width;
        self.height = height;
        Ok(true)
    }

    /// Vẽ lại cả surface: xoá trong suốt rồi gọi `paint` với device context, gốc toạ độ ở góc trên trái surface.
    pub fn draw(&self, paint: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
        let Some(surface) = &self.surface else {
            return Ok(());
        };
        self.changed.set(true);
        // SAFETY: `offset` has room for the answer. What was drawn ends with `EndDraw` even when `paint` fails, and a
        // context that is used after it only reports an error.
        unsafe {
            let mut offset = POINT::default();
            let dc: ID2D1DeviceContext = surface.BeginDraw(None, &mut offset)?;
            let canvas = Canvas {
                dc,
                origin: (offset.x as f32, offset.y as f32),
                brushes: RefCell::default(),
            };
            canvas.reset();
            canvas.dc.Clear(Some(&Color::TRANSPARENT.d2d()));
            canvas.dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let result = paint(&canvas);
            surface.EndDraw()?;
            result
        }
    }

    /// Đặt góc trên trái (pixel của overlay). Chỉ có hiệu lực sau `Gfx::commit`.
    pub fn move_to(&mut self, x: f32, y: f32) -> Result<()> {
        if self.offset == (x, y) {
            return Ok(());
        }
        self.changed.set(true);
        self.offset = (x, y);
        // SAFETY: takes plain values.
        unsafe {
            self.visual.SetOffsetX2(x)?;
            self.visual.SetOffsetY2(y)?;
        }
        Ok(())
    }

    pub fn set_visible(&mut self, visible: bool) -> Result<()> {
        if self.visible == visible {
            return Ok(());
        }
        self.changed.set(true);
        self.visible = visible;
        let visual: IDCompositionVisual3 = self.visual.cast()?;
        // SAFETY: takes a plain value.
        unsafe { visual.SetVisible(visible)? };
        Ok(())
    }

    pub fn set_opacity(&self, opacity: f32) -> Result<()> {
        self.changed.set(true);
        let visual: IDCompositionVisual3 = self.visual.cast()?;
        // SAFETY: takes a plain value.
        unsafe { visual.SetOpacity2(opacity)? };
        Ok(())
    }

    /// Biến đổi quanh góc trên trái của visual (xoay, lật), như `transform` của CSS sau `translate`.
    pub fn set_transform(&self, transform: &Matrix3x2) -> Result<()> {
        self.changed.set(true);
        // SAFETY: the matrix is copied.
        unsafe { self.visual.SetTransform2(transform)? };
        Ok(())
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        // Its window, if it has one, and its memory only go with the next `commit`.
        self.changed.set(true);
    }
}

/// Device context đang vẽ một surface; toạ độ tính từ góc trên trái surface (đã cộng `origin` của atlas).
pub struct Canvas {
    dc: ID2D1DeviceContext,
    origin: (f32, f32),
    /// Brush một màu đã tạo trong lần vẽ này, theo màu: cảnh pixel (ao, cây, cá) tô hàng trăm ô cùng vài chục màu mỗi
    /// khung, tạo lại brush mỗi ô thì phí. Chỉ sống trong một lần vẽ (thiết bị GPU mới thì brush mới).
    brushes: RefCell<HashMap<[u32; 4], ID2D1SolidColorBrush>>,
}

impl Canvas {
    /// Bỏ mọi biến đổi đã đặt, về gốc của surface.
    pub fn reset(&self) {
        self.transform(&Matrix3x2::identity());
    }

    /// Đặt biến đổi `m` (tính trong toạ độ của surface).
    pub fn transform(&self, m: &Matrix3x2) {
        let shift = Matrix3x2::translation(self.origin.0, self.origin.1);
        // SAFETY: the matrix is copied.
        unsafe { self.dc.SetTransform(&(*m * shift)) };
    }

    /// Vẽ khít lưới điểm ảnh, không làm mịn viền (hình kiểu pixel art: tròn, nét đều sắc); `false` thì làm mịn lại như
    /// thường. Device context dùng chung giữa các lớp, nên vẽ xong phải tắt.
    pub fn pixel_art(&self, on: bool) {
        let mode = if on {
            D2D1_ANTIALIAS_MODE_ALIASED
        } else {
            D2D1_ANTIALIAS_MODE_PER_PRIMITIVE
        };
        // SAFETY: takes a plain value.
        unsafe { self.dc.SetAntialiasMode(mode) };
    }

    /// Brush một màu `color`, dùng lại brush cùng màu đã tạo trong lần vẽ này. Đừng đổi màu, độ đục của brush trả về:
    /// chỗ khác đang dùng chung.
    pub fn brush(&self, color: Color) -> Result<ID2D1SolidColorBrush> {
        let key = [color.r, color.g, color.b, color.a].map(f32::to_bits);
        if let Some(brush) = self.brushes.borrow().get(&key) {
            return Ok(brush.clone());
        }
        // SAFETY: the color is copied.
        let brush = unsafe { self.dc.CreateSolidColorBrush(&color.d2d(), None)? };
        self.brushes.borrow_mut().insert(key, brush.clone());
        Ok(brush)
    }

    /// Số brush một màu đã tạo trong lần vẽ này (đo cache).
    #[cfg(test)]
    pub fn brushes_made(&self) -> usize {
        self.brushes.borrow().len()
    }

    fn stops(&self, stops: &[(f32, Color)]) -> Result<windows::Win32::Graphics::Direct2D::ID2D1GradientStopCollection> {
        let stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|(position, color)| D2D1_GRADIENT_STOP {
                position: *position,
                color: color.d2d(),
            })
            .collect();
        let target: &ID2D1RenderTarget = &self.dc;
        // SAFETY: the stops are a slice that is copied, with its own length.
        Ok(unsafe { target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)? })
    }

    /// Như `createRadialGradient(cx, cy, 0, cx, cy, r)` của canvas.
    pub fn radial(&self, cx: f32, cy: f32, r: f32, stops: &[(f32, Color)]) -> Result<ID2D1Brush> {
        let properties = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
            center: point(cx, cy),
            gradientOriginOffset: point(0.0, 0.0),
            radiusX: r,
            radiusY: r,
        };
        let collection = self.stops(stops)?;
        // SAFETY: `properties` is copied, and the brush keeps its own reference to the stops.
        let brush = unsafe { self.dc.CreateRadialGradientBrush(&properties, None, &collection)? };
        Ok(brush.cast()?)
    }

    /// Như `createLinearGradient(x0, y0, x1, y1)` của canvas.
    pub fn linear(&self, from: (f32, f32), to: (f32, f32), stops: &[(f32, Color)]) -> Result<ID2D1Brush> {
        let properties = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: point(from.0, from.1),
            endPoint: point(to.0, to.1),
        };
        let collection = self.stops(stops)?;
        // SAFETY: `properties` is copied, and the brush keeps its own reference to the stops.
        let brush = unsafe { self.dc.CreateLinearGradientBrush(&properties, None, &collection)? };
        Ok(brush.cast()?)
    }

    pub fn fill_rect(&self, x: f32, y: f32, width: f32, height: f32, brush: &ID2D1Brush) {
        // SAFETY: draws with a shape and a brush that outlive the call.
        unsafe { self.dc.FillRectangle(&rect(x, y, width, height), brush) };
    }

    /// Xoá vùng chữ nhật về trong suốt (phần pet bị cửa sổ che).
    pub fn clear_rect(&self, x: f32, y: f32, width: f32, height: f32) {
        // SAFETY: the shape is copied, and the clip is taken off again.
        unsafe {
            self.dc
                .PushAxisAlignedClip(&rect(x, y, width, height), D2D1_ANTIALIAS_MODE_ALIASED);
            self.dc.Clear(Some(&Color::TRANSPARENT.d2d()));
            self.dc.PopAxisAlignedClip();
        }
    }

    /// Chỉ vẽ trong vùng chữ nhật cho tới `pop_clip`.
    pub fn push_clip(&self, x: f32, y: f32, width: f32, height: f32) {
        // SAFETY: the shape is copied. A clip that is never taken off only makes the end of the drawing report an
        // error.
        unsafe {
            self.dc
                .PushAxisAlignedClip(&rect(x, y, width, height), D2D1_ANTIALIAS_MODE_ALIASED)
        };
    }

    pub fn pop_clip(&self) {
        // SAFETY: takes nothing. Without a clip the end of the drawing only reports an error.
        unsafe { self.dc.PopAxisAlignedClip() };
    }

    pub fn line(&self, from: (f32, f32), to: (f32, f32), brush: &ID2D1Brush, width: f32) {
        // SAFETY: draws with a brush that outlives the call.
        unsafe {
            self.dc
                .DrawLine(point(from.0, from.1), point(to.0, to.1), brush, width, None)
        };
    }

    /// Như `line` với kiểu nét `stroke` (bo tròn...).
    pub fn styled_line(
        &self,
        from: (f32, f32),
        to: (f32, f32),
        brush: &ID2D1Brush,
        width: f32,
        stroke: &ID2D1StrokeStyle,
    ) {
        // SAFETY: draws with a brush and a style that outlive the call.
        unsafe {
            self.dc
                .DrawLine(point(from.0, from.1), point(to.0, to.1), brush, width, stroke)
        };
    }

    pub fn stroke(&self, path: &ID2D1PathGeometry, brush: &ID2D1Brush, width: f32, stroke: &ID2D1StrokeStyle) {
        // SAFETY: draws with a path, a brush and a style that outlive the call.
        unsafe { self.dc.DrawGeometry(path, brush, width, stroke) };
    }

    pub fn fill(&self, path: &ID2D1PathGeometry, brush: &ID2D1Brush) {
        // SAFETY: draws with a path and a brush that outlive the call.
        unsafe { self.dc.FillGeometry(path, brush, None) };
    }

    /// Hình tròn tâm (`cx`, `cy`) bán kính `r`.
    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, brush: &ID2D1Brush) {
        let ellipse = D2D1_ELLIPSE {
            point: point(cx, cy),
            radiusX: r,
            radiusY: r,
        };
        // SAFETY: draws with a shape and a brush that outlive the call.
        unsafe { self.dc.FillEllipse(&ellipse, brush) };
    }

    /// Hình elip tâm (`cx`, `cy`), bán trục `rx`, `ry`.
    pub fn fill_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, brush: &ID2D1Brush) {
        let ellipse = D2D1_ELLIPSE {
            point: point(cx, cy),
            radiusX: rx,
            radiusY: ry,
        };
        // SAFETY: draws with a shape and a brush that outlive the call.
        unsafe { self.dc.FillEllipse(&ellipse, brush) };
    }

    /// Viền elip (vòng sóng lan trên mặt nước).
    pub fn stroke_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, brush: &ID2D1Brush, width: f32) {
        let ellipse = D2D1_ELLIPSE {
            point: point(cx, cy),
            radiusX: rx,
            radiusY: ry,
        };
        // SAFETY: draws with a shape and a brush that outlive the call.
        unsafe { self.dc.DrawEllipse(&ellipse, brush, width, None) };
    }

    pub fn fill_rounded(&self, shape: &D2D1_ROUNDED_RECT, brush: &ID2D1Brush) {
        // SAFETY: draws with a shape and a brush that outlive the call.
        unsafe { self.dc.FillRoundedRectangle(shape, brush) };
    }

    pub fn stroke_rounded(&self, shape: &D2D1_ROUNDED_RECT, brush: &ID2D1Brush, width: f32) {
        // SAFETY: draws with a shape and a brush that outlive the call.
        unsafe { self.dc.DrawRoundedRectangle(shape, brush, width, None) };
    }

    /// The whole of `bitmap`, stretched to fill `to`.
    pub fn image(&self, bitmap: &ID2D1Bitmap1, to: &D2D_RECT_F, mode: D2D1_INTERPOLATION_MODE) {
        self.faded_image(bitmap, to, mode, 1.0);
    }

    /// The same, showing only this much of it (0 to 1).
    pub fn faded_image(&self, bitmap: &ID2D1Bitmap1, to: &D2D_RECT_F, mode: D2D1_INTERPOLATION_MODE, part: f32) {
        // SAFETY: draws a bitmap of this device to a place that outlives the call.
        unsafe { self.dc.DrawBitmap(bitmap, Some(to), part, mode, None, None) };
    }

    pub fn text(&self, layout: &IDWriteTextLayout, x: f32, y: f32, brush: &ID2D1Brush) {
        self.draw_text(layout, x, y, brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
    }

    /// Like `text`, with emoji in their own colours.
    pub fn color_text(&self, layout: &IDWriteTextLayout, x: f32, y: f32, brush: &ID2D1Brush) {
        self.draw_text(layout, x, y, brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
    }

    fn draw_text(
        &self,
        layout: &IDWriteTextLayout,
        x: f32,
        y: f32,
        brush: &ID2D1Brush,
        options: D2D1_DRAW_TEXT_OPTIONS,
    ) {
        // SAFETY: the layout and the brush live through the call, which keeps neither.
        unsafe { self.dc.DrawTextLayout(point(x, y), layout, brush, options) };
    }

    /// Vẽ hình SVG `svg` (chuỗi cố định trong code) vừa khung `size`×`size` tại (`x`, `y`).
    pub fn svg(&self, svg: &str, x: f32, y: f32, size: f32) -> Result<()> {
        let dc5: ID2D1DeviceContext5 = self.dc.cast()?;
        // SAFETY: the stream copies the text, whose length it gets, and everything given back is a counted reference.
        let document: ID2D1SvgDocument = unsafe {
            let stream = SHCreateMemStream(Some(svg.as_bytes())).ok_or_else(|| anyhow!("SHCreateMemStream"))?;
            dc5.CreateSvgDocument(
                &stream,
                D2D_SIZE_F {
                    width: size,
                    height: size,
                },
            )?
        };
        let mut previous = Matrix3x2::default();
        // SAFETY: `previous` has room for the answer, and the document is one of this context.
        unsafe {
            self.dc.GetTransform(&mut previous);
            self.dc.SetTransform(&(Matrix3x2::translation(x, y) * previous));
            dc5.DrawSvgDocument(&document);
            self.dc.SetTransform(&previous);
        }
        Ok(())
    }
}

/// Lật ngang quanh trục giữa khung rộng `width`, rồi dời tới (`x`, `y`).
pub fn mirrored(x: f32, y: f32, width: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: -1.0,
        M12: 0.0,
        M21: 0.0,
        M22: 1.0,
        M31: x + width,
        M32: y,
    }
}

/// Xoay `angle` radian quanh điểm (`cx`, `cy`).
pub fn rotation(angle: f32, cx: f32, cy: f32) -> Matrix3x2 {
    let (sin, cos) = angle.sin_cos();
    Matrix3x2 {
        M11: cos,
        M12: sin,
        M21: -sin,
        M22: cos,
        M31: cx - cos * cx + sin * cy,
        M32: cy - sin * cx - cos * cy,
    }
}

/// Phóng to quanh gốc.
pub fn scale(sx: f32, sy: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: sx,
        M12: 0.0,
        M21: 0.0,
        M22: sy,
        M31: 0.0,
        M32: 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_needs_all_its_bytes() {
        assert_eq!(pitch(3, 2, 24).unwrap(), 12);
        assert!(pitch(3, 2, 23).is_err());
        assert!(pitch(u32::MAX, u32::MAX, usize::MAX).is_err(), "too wide to count");
        assert!(pitch(u32::MAX / 4, u32::MAX, 24).is_err());
    }

    #[test]
    #[ignore = "needs DirectComposition in a session of Windows"]
    fn only_a_change_is_sent() -> Result<()> {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP};
        use windows::core::{PCWSTR, w};

        let (style, name) = (WINDOW_EX_STYLE::default(), PCWSTR::null());
        // SAFETY: a hidden window of a class that comes with Windows; there is no name.
        let hwnd = unsafe {
            CreateWindowExW(
                style,
                w!("STATIC"),
                name,
                WS_POPUP,
                0,
                0,
                64,
                64,
                None,
                None,
                None,
                None,
            )?
        };
        let result = (|| -> Result<()> {
            let gfx = Gfx::new(hwnd)?;
            // Whether there was something to send.
            let sent = || -> Result<bool> {
                let waiting = gfx.changed.get();
                gfx.commit()?;
                assert!(!gfx.changed.get());
                Ok(waiting)
            };
            assert!(!sent()?, "nothing was made yet");
            let group = gfx.group()?;
            let mut layer = gfx.layer(Some(&group))?;
            assert!(sent()?, "a new layer");
            assert!(layer.resize(&gfx, 8, 8)?);
            layer.move_to(1.0, 2.0)?;
            assert!(sent()?, "a new size and place");
            assert!(!layer.resize(&gfx, 8, 8)?);
            layer.move_to(1.0, 2.0)?;
            layer.set_visible(true)?;
            assert!(!sent()?, "all as before");
            layer.move_to(2.0, 2.0)?;
            assert!(sent()?, "moved");
            layer.draw(|_| Ok(()))?;
            assert!(sent()?, "drawn again");
            layer.set_visible(false)?;
            assert!(sent()?, "hidden");
            layer.set_opacity(0.5)?;
            assert!(sent()?, "faded");
            gfx.raise(&group)?;
            assert!(sent()?, "in front");
            gfx.fade_in(&layer, 1.0)?;
            assert!(sent()?, "fades in");
            drop(layer);
            assert!(sent()?, "gone");
            Ok(())
        })();
        // SAFETY: this thread made the window.
        let _ = unsafe { DestroyWindow(hwnd) };
        result
    }
}
