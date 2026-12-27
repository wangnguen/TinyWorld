//! Pictures through the codecs of Windows (WIC): smaller, as JPG or PNG, turned. Whatever Windows can open works, HEIC and
//! AVIF too once their free extension is installed.

use super::ending::{Ending, ending};
use super::output::{Output, beside, stem};
use super::{Frame, Outcome, Reason, Trouble, extension};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_ContainerFormatTiff,
    GUID_ContainerFormatWebp, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA,
    IWICBitmap, IWICBitmapDecoder, IWICBitmapFrameDecode, IWICBitmapFrameEncode, IWICBitmapSource, IWICColorContext,
    IWICImagingFactory, IWICPixelFormatInfo2, WICBitmapCacheOnLoad, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICBitmapTransformFlipHorizontal,
    WICBitmapTransformOptions, WICBitmapTransformRotate0, WICBitmapTransformRotate90, WICBitmapTransformRotate180,
    WICBitmapTransformRotate270, WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::StructuredStorage::{IPropertyBag2, PROPBAG2, PROPVARIANT};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, HSTRING, Interface, PWSTR, w};

/// The longer side of a picture made smaller, enough for a large screen.
const SHARED_SIDE: u32 = 2560;
const SHARED_QUALITY: f32 = 0.8;
/// Tried when the first quality saves too little.
const LOW_QUALITY: f32 = 0.6;
const FINE_QUALITY: f32 = 0.93;
/// A result has to be at least this much smaller to be worth a file.
const WORTH: f64 = 0.95;
/// Rows looked at together for transparent pixels.
const ROWS: u32 = 64;

pub(super) struct Pictures(IWICImagingFactory);

/// Pixels ready to be saved, the right way up.
pub(super) struct Shot {
    source: IWICBitmapSource,
    pub width: u32,
    pub height: u32,
    see_through: bool,
    colors: Option<IWICColorContext>,
}

#[derive(Clone, Copy)]
enum Format {
    Jpg(f32),
    Png,
}

impl Format {
    fn ext(self) -> &'static str {
        match self {
            Self::Jpg(_) => "jpg",
            Self::Png => "png",
        }
    }
}

/// More than one picture, such as the pages of a fax or a drawing that moves. Results only hold the first, and the others
/// would be lost without a word.
///
/// # Safety
///
/// COM has to be ready on this thread.
unsafe fn has_pages(decoder: &IWICBitmapDecoder) -> windows::core::Result<bool> {
    // SAFETY: only asks which format it is and how many pictures there are.
    let (format, count) = unsafe { (decoder.GetContainerFormat()?, decoder.GetFrameCount()?) };
    match format {
        format if format == GUID_ContainerFormatWebp => Ok(count > 1),
        format if format == GUID_ContainerFormatTiff => {
            // SAFETY: the name of the tag is a constant, and the value is freed when it goes.
            let is_preview = |index| unsafe {
                let tags = decoder.GetFrame(index)?.GetMetadataQueryReader()?;
                let mut value = PROPVARIANT::default();
                tags.GetMetadataByName(w!("/ifd/{ushort=254}"), &mut value)?;
                // "Another picture of this file in a smaller size."
                windows::core::Result::Ok(u32::try_from(&value)? & 1 == 1)
            };
            Ok((1..count).any(|index| !is_preview(index).unwrap_or(false)))
        }
        // HEIC keeps parts of the same photo as pictures of their own.
        _ => Ok(false),
    }
}

/// A PNG that moves says so (`acTL`) before its first picture. Windows only knows that one.
fn moves(path: &Path) -> bool {
    let look = || -> std::io::Result<bool> {
        let mut file = BufReader::new(File::open(path)?);
        let mut start = [0; 8];
        file.read_exact(&mut start)?;
        if start != *b"\x89PNG\r\n\x1a\n" {
            return Ok(false);
        }
        loop {
            // The length of a chunk and its name; after what is in it comes a sum of four bytes.
            file.read_exact(&mut start)?;
            let [a, b, c, d, name @ ..] = start;
            match &name {
                b"acTL" => return Ok(true),
                b"IDAT" | b"IEND" => return Ok(false),
                _ => file.seek_relative(i64::from(u32::from_be_bytes([a, b, c, d])) + 4)?,
            }
        }
    };
    look().unwrap_or(false)
}

/// What goes wrong while opening `path`.
pub(super) fn opening(path: &Path, e: windows::core::Error) -> Trouble {
    // Every Windows opens these: then it is no picture, whatever its name says.
    const KNOWN: [&str; 6] = ["jpg", "jpeg", "png", "bmp", "tif", "tiff"];
    let trouble = Trouble::from(e);
    let reason = if trouble.reason == Reason::Codec && !KNOWN.contains(&extension(path).as_str()) {
        Reason::Codec
    } else {
        Reason::Read
    };
    Trouble::new(reason, format!("{}: {}", path.display(), trouble.detail))
}

impl Pictures {
    pub fn new() -> Outcome<Self> {
        // SAFETY: COM is ready on this thread (`worker::serve`), and the object is counted.
        Ok(Self(unsafe {
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?
        }))
    }

    /// The longer side at which the picture has no more than `pixels`.
    pub fn side_for(&self, path: &Path, pixels: f64) -> Outcome<u32> {
        let (mut width, mut height) = (0, 0);
        // SAFETY: the name outlives the call, and both numbers have room for the answer.
        unsafe {
            self.0
                .CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
                .and_then(|decoder| decoder.GetFrame(0)?.GetSize(&mut width, &mut height))
                .map_err(|e| opening(path, e))?;
        }
        let scale = (pixels / (f64::from(width) * f64::from(height))).sqrt().min(1.0);
        Ok((f64::from(width.max(height)) * scale) as u32)
    }

    /// Opens a picture the way it is meant to be seen, turned by `turns` more quarters and at most `side` long.
    pub fn open(&self, path: &Path, side: Option<u32>, turns: u32) -> Outcome<Shot> {
        self.has_all(path)?;
        let name = HSTRING::from(path);
        // SAFETY: the name outlives the call, and each object is made by the one before it.
        let (frame, pages) = unsafe {
            self.0
                .CreateDecoderFromFilename(&name, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
                .and_then(|decoder| Ok((decoder.GetFrame(0)?, has_pages(&decoder)?)))
                .map_err(|e| opening(path, e))?
        };
        if pages || moves(path) {
            return Err(Trouble::new(Reason::Pages, path.display()));
        }
        self.shot(&frame, side, turns)
            .map_err(|e| Trouble::new(e.reason, format!("{}: {}", path.display(), e.detail)))
    }

    /// `Reason::Half` for a picture whose download broke off.
    pub fn has_all(&self, path: &Path) -> Outcome<()> {
        let half = match ending(path) {
            Ending::There => false,
            Ending::Missing => true,
            Ending::Unclear => self.takes_what_follows(path)?,
        };
        if half {
            return Err(Trouble::new(Reason::Half, path.display()));
        }
        Ok(())
    }

    /// A JPG without the mark at its end is whole when it looks the same whatever comes after it. Where pixels are missing
    /// Windows takes them from there.
    fn takes_what_follows(&self, path: &Path) -> Outcome<bool> {
        /// More zeros than this at the end are a place kept free for what never came.
        const FREE: usize = 16;
        let mut bytes = std::fs::read(path)?;
        let until = |bytes: &[u8], what: u8| bytes.iter().rposition(|b| *b != what).map_or(0, |last| last + 1);
        let free = until(&bytes, 0);
        if bytes.len() - free > FREE {
            bytes.truncate(free);
        }
        // Half of a mark would change what comes next.
        bytes.truncate(until(&bytes, 0xff));
        let length = bytes.len();
        bytes.extend([0xff, 0xd9]);
        let first = self.sum(&bytes).map_err(|e| opening(path, e))?;
        bytes.truncate(length);
        bytes.extend([0xb5; 256]);
        bytes.extend([0xff, 0xd9]);
        Ok(self.sum(&bytes).ok() != Some(first))
    }

    /// Stands for all pixels of the picture in `bytes`.
    fn sum(&self, bytes: &[u8]) -> windows::core::Result<u64> {
        let (mut width, mut height) = (0, 0);
        // SAFETY: `bytes` outlive all that reads them, which goes at the end of the function, and both numbers have room for
        // the answer.
        let source = unsafe {
            let stream = self.0.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let options = WICDecodeMetadataCacheOnDemand;
            let decoder = (self.0).CreateDecoderFromStream(&stream, std::ptr::null(), options)?;
            let source = WICConvertBitmapSource(&GUID_WICPixelFormat24bppBGR, &decoder.GetFrame(0)?)?;
            source.GetSize(&mut width, &mut height)?;
            source
        };
        let mut hasher = DefaultHasher::new();
        let mut rows = vec![0; width as usize * 3 * ROWS as usize];
        for top in (0..height).step_by(ROWS as usize) {
            let area = WICRect {
                X: 0,
                Y: top as i32,
                Width: width as i32,
                Height: ROWS.min(height - top) as i32,
            };
            // SAFETY: `rows` has room for this many rows, which lie inside.
            unsafe { source.CopyPixels(&area, width * 3, &mut rows)? };
            hasher.write(&rows);
        }
        Ok(hasher.finish())
    }

    fn shot(&self, frame: &IWICBitmapFrameDecode, side: Option<u32>, turns: u32) -> Outcome<Shot> {
        let (mut width, mut height) = (0, 0);
        // SAFETY: both numbers have room for the answer.
        unsafe { frame.GetSize(&mut width, &mut height)? };
        let see_through = self.has_alpha(frame)?;
        let colors = self.colors(frame);
        let mut source: IWICBitmapSource = frame.cast()?;
        if let Some(side) = side.filter(|&side| width.max(height) > side) {
            let scale = f64::from(side) / f64::from(width.max(height));
            let scaled = |v: u32| ((f64::from(v) * scale).round() as u32).max(1);
            (width, height) = (scaled(width), scaled(height));
            // SAFETY: the scaler keeps its own reference to the picture.
            source = unsafe {
                let scaler = self.0.CreateBitmapScaler()?;
                scaler.Initialize(&source, width, height, WICBitmapInterpolationModeFant)?;
                scaler.cast()?
            };
        }
        let format = if see_through {
            GUID_WICPixelFormat32bppBGRA
        } else {
            GUID_WICPixelFormat24bppBGR
        };
        source = self.converted(&source, &format)?;
        let turn = turned(orientation(frame), turns);
        if turn != WICBitmapTransformRotate0 {
            // Turned pictures are read by columns, which a codec can only do by starting over: hold the pixels.
            // SAFETY: each object keeps its own reference to the one before it.
            source = unsafe {
                let held = self.0.CreateBitmapFromSource(&source, WICBitmapCacheOnLoad)?;
                let rotator = self.0.CreateBitmapFlipRotator()?;
                rotator.Initialize(&held, turn)?;
                rotator.cast()?
            };
            // SAFETY: both numbers have room for the answer.
            unsafe { source.GetSize(&mut width, &mut height)? };
        }
        let mut shot = Shot {
            source,
            width,
            height,
            see_through,
            colors,
        };
        if see_through {
            // Read once and held: many PNGs could be see-through but are not.
            // SAFETY: the new picture holds its own copy of the pixels.
            shot.source = unsafe {
                self.0
                    .CreateBitmapFromSource(&shot.source, WICBitmapCacheOnLoad)?
                    .cast()?
            };
            shot.see_through = shot.is_see_through()?;
        }
        Ok(shot)
    }

    fn has_alpha(&self, frame: &IWICBitmapFrameDecode) -> Outcome<bool> {
        // SAFETY: only asks about formats; every object is counted.
        unsafe {
            let format = frame.GetPixelFormat()?;
            let info = self.0.CreateComponentInfo(&format)?.cast::<IWICPixelFormatInfo2>();
            // A palette may hold a see-through color without the format saying so.
            let indexed = [1, 2, 3, 4].iter().any(|bits| {
                format
                    == GUID::from_values(
                        0x6fddc324,
                        0x4e03,
                        0x4bfe,
                        [0xb1, 0x85, 0x3d, 0x77, 0x76, 0x8d, 0xc9, *bits],
                    )
            });
            Ok(indexed || info.is_ok_and(|info| info.SupportsTransparency().is_ok_and(|yes| yes.as_bool())))
        }
    }

    /// The color profile of the picture, if it is one for RGB: the results are RGB whatever the picture was.
    fn colors(&self, frame: &IWICBitmapFrameDecode) -> Option<IWICColorContext> {
        // SAFETY: the list has room for one profile and the buffer for its bytes, as both calls are told.
        unsafe {
            let mut list = [Some(self.0.CreateColorContext().ok()?)];
            let mut count = 0;
            frame.GetColorContexts(&mut list, &mut count).ok()?;
            let context = list[0].take().filter(|_| count > 0)?;
            let mut size = 0;
            context.GetProfileBytes(&mut [], &mut size).ok()?;
            let mut bytes = vec![0; size as usize];
            context.GetProfileBytes(&mut bytes, &mut size).ok()?;
            (bytes.get(16..20)? == b"RGB ").then_some(context)
        }
    }

    fn save(&self, shot: &Shot, path: &Path, format: Format) -> Outcome<()> {
        let source = match format {
            Format::Jpg(_) if shot.see_through => self.on_white(shot)?,
            _ => shot.source.clone(),
        };
        let name = HSTRING::from(path);
        let container = match format {
            Format::Jpg(_) => &GUID_ContainerFormatJpeg,
            Format::Png => &GUID_ContainerFormatPng,
        };
        let mut pixels = if matches!(format, Format::Png) && shot.see_through {
            GUID_WICPixelFormat32bppBGRA
        } else {
            GUID_WICPixelFormat24bppBGR
        };
        // SAFETY: the name, the format and the options outlive the calls that read them, and every object is counted.
        unsafe {
            let stream = self.0.CreateStream()?;
            stream.InitializeFromFilename(&name, GENERIC_WRITE.0)?;
            let encoder = self.0.CreateEncoder(container, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut frame, mut options) = (None::<IWICBitmapFrameEncode>, None::<IPropertyBag2>);
            encoder.CreateNewFrame(&mut frame, &mut options)?;
            let frame = frame.ok_or(Reason::Unknown)?;
            if let (Format::Jpg(quality), Some(options)) = (format, &options) {
                let option = PROPBAG2 {
                    pstrName: PWSTR(w!("ImageQuality").as_ptr().cast_mut()),
                    ..Default::default()
                };
                options.Write(1, &option, &VARIANT::from(quality))?;
            }
            frame.Initialize(options.as_ref())?;
            frame.SetSize(shot.width, shot.height)?;
            frame.SetPixelFormat(&mut pixels)?;
            if let Some(colors) = &shot.colors {
                let _ = frame.SetColorContexts(&[Some(colors.clone())]);
            }
            frame.WriteSource(&source, std::ptr::null())?;
            frame.Commit()?;
            encoder.Commit()?;
        }
        Ok(())
    }

    /// The picture over white, for a format without transparency.
    fn on_white(&self, shot: &Shot) -> Outcome<IWICBitmapSource> {
        let mut pixels = shot.pixels()?;
        for px in pixels.as_chunks_mut::<4>().0 {
            let alpha = u32::from(px[3]);
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * alpha + 255 * (255 - alpha) + 127) / 255) as u8;
            }
            px[3] = 255;
        }
        let flat = self.picture_of(shot.width, shot.height, &pixels, None)?;
        self.converted(&flat.source, &GUID_WICPixelFormat24bppBGR)
    }

    /// A see-through picture from BGRA pixels, with the colors of `like`.
    pub fn picture_of(&self, width: u32, height: u32, bgra: &[u8], like: Option<&Shot>) -> Outcome<Shot> {
        // SAFETY: the pixels are copied, and the slice tells how many there are.
        let bitmap = unsafe {
            self.0
                .CreateBitmapFromMemory(width, height, &GUID_WICPixelFormat32bppBGRA, width * 4, bgra)?
        };
        Ok(Shot {
            source: bitmap.cast()?,
            width,
            height,
            see_through: true,
            colors: like.and_then(|shot| shot.colors.clone()),
        })
    }

    pub fn save_png(&self, shot: &Shot, path: &Path) -> Outcome<()> {
        self.save(shot, path, Format::Png)
    }

    /// `shot` stretched to `width` by `height`, as BGRA.
    pub fn stretched(&self, shot: &Shot, width: u32, height: u32) -> Outcome<Vec<u8>> {
        // SAFETY: each object keeps its own reference to the one before it.
        let source = unsafe {
            let scaler = self.0.CreateBitmapScaler()?;
            scaler.Initialize(&shot.source, width, height, WICBitmapInterpolationModeFant)?;
            scaler.cast()?
        };
        let small = Shot {
            source,
            width,
            height,
            see_through: shot.see_through,
            colors: None,
        };
        self.bgra(&small)
    }

    /// The pixels of `shot` as BGRA, whether it is see-through or not.
    pub fn bgra(&self, shot: &Shot) -> Outcome<Vec<u8>> {
        let shot = Shot {
            source: self.converted(&shot.source, &GUID_WICPixelFormat32bppBGRA)?,
            colors: None,
            ..*shot
        };
        shot.pixels()
    }

    /// A smaller copy of `path`; `Reason::Small` when there is nothing to gain.
    pub fn shrink(&self, path: &Path, dir: &Path, stem: &str) -> Outcome<(PathBuf, u64)> {
        let before = std::fs::metadata(path).map_err(Trouble::read(path))?.len();
        let shot = self.open(path, Some(SHARED_SIDE), 0)?;
        let tries: &[Format] = if shot.see_through {
            &[Format::Png]
        } else {
            &[Format::Jpg(SHARED_QUALITY), Format::Jpg(LOW_QUALITY)]
        };
        for &format in tries {
            let out = Output::new(dir, stem, format.ext());
            self.save(&shot, &out.path, format)?;
            let after = out.bytes();
            if (after as f64) < before as f64 * WORTH {
                return Ok((out.keep()?, after));
            }
        }
        Err(Reason::Small.into())
    }

    pub fn convert(&self, path: &Path, to_png: bool) -> Outcome<(PathBuf, u64)> {
        let shot = self.open(path, None, 0)?;
        let format = if to_png { Format::Png } else { Format::Jpg(FINE_QUALITY) };
        self.write(&shot, beside(path), &stem(path), format)
    }

    /// Turned by this many quarters to the right.
    pub fn rotate(&self, path: &Path, turns: u32, name: &str) -> Outcome<(PathBuf, u64)> {
        let shot = self.open(path, None, turns)?;
        self.like(path, &shot, &shot, name)
    }

    /// The whole picture as it is meant to be seen, at most `side` long.
    pub fn small(&self, path: &Path, side: u32) -> Outcome<Frame> {
        let shot = self.open(path, Some(side), 0)?;
        let flat = Shot {
            source: self.converted(&shot.source, &GUID_WICPixelFormat32bppPBGRA)?,
            colors: None,
            ..shot
        };
        Ok(Frame {
            width: flat.width,
            height: flat.height,
            bgra: STANDARD.encode(flat.pixels()?),
        })
    }

    /// Saves `changed`, made from `shot` of `path`: PNGs stay PNGs, everything else becomes a JPG.
    pub fn like(&self, path: &Path, shot: &Shot, changed: &Shot, name: &str) -> Outcome<(PathBuf, u64)> {
        let format = if shot.see_through || extension(path) == "png" {
            Format::Png
        } else {
            Format::Jpg(FINE_QUALITY)
        };
        self.write(changed, beside(path), name, format)
    }

    /// A copy of `shot` for Direct2D to draw on.
    pub fn canvas(&self, shot: &Shot) -> Outcome<IWICBitmap> {
        let source = self.converted(&shot.source, &GUID_WICPixelFormat32bppPBGRA)?;
        // SAFETY: the new picture holds its own copy of the pixels.
        Ok(unsafe { self.0.CreateBitmapFromSource(&source, WICBitmapCacheOnLoad)? })
    }

    /// What was drawn on the `canvas` of `shot`.
    pub fn shot_of(&self, canvas: &IWICBitmap, shot: &Shot) -> Outcome<Shot> {
        let format = if shot.see_through {
            GUID_WICPixelFormat32bppBGRA
        } else {
            GUID_WICPixelFormat24bppBGR
        };
        Ok(Shot {
            source: self.converted(&canvas.cast()?, &format)?,
            colors: shot.colors.clone(),
            ..*shot
        })
    }

    fn converted(&self, source: &IWICBitmapSource, format: &GUID) -> Outcome<IWICBitmapSource> {
        // SAFETY: the converter keeps its own reference to the picture and copies the format.
        unsafe {
            let converter = self.0.CreateFormatConverter()?;
            converter.Initialize(
                source,
                format,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            Ok(converter.cast()?)
        }
    }

    fn write(&self, shot: &Shot, dir: &Path, name: &str, format: Format) -> Outcome<(PathBuf, u64)> {
        let out = Output::new(dir, name, format.ext());
        self.save(shot, &out.path, format)?;
        let after = out.bytes();
        Ok((out.keep()?, after))
    }
}

impl Shot {
    fn copy(&self, top: u32, rows: u32, into: &mut [u8]) -> Outcome<()> {
        let part = WICRect {
            X: 0,
            Y: top as i32,
            Width: self.width as i32,
            Height: rows as i32,
        };
        // SAFETY: the slice tells how much room there is for the rows, each `width` pixels of four bytes.
        unsafe { self.source.CopyPixels(&part, self.width * 4, into)? };
        Ok(())
    }

    /// All pixels of a picture in BGRA.
    fn pixels(&self) -> Outcome<Vec<u8>> {
        let mut pixels = vec![0; self.width as usize * self.height as usize * 4];
        self.copy(0, self.height, &mut pixels)?;
        Ok(pixels)
    }

    fn is_see_through(&self) -> Outcome<bool> {
        let row = self.width as usize * 4;
        let mut buffer = vec![0; row * ROWS as usize];
        let mut top = 0;
        while top < self.height {
            let rows = ROWS.min(self.height - top);
            let part = &mut buffer[..row * rows as usize];
            self.copy(top, rows, part)?;
            if part.as_chunks::<4>().0.iter().any(|px| px[3] < 250) {
                return Ok(true);
            }
            top += rows;
        }
        Ok(false)
    }
}

/// How the camera was held, from 1 to 8 as in EXIF; 1 is upright.
fn orientation(frame: &IWICBitmapFrameDecode) -> u32 {
    let mut value = PROPVARIANT::default();
    // SAFETY: `value` has room for the answer and frees it when it goes.
    let known = unsafe {
        frame
            .GetMetadataQueryReader()
            .and_then(|reader| reader.GetMetadataByName(w!("System.Photo.Orientation"), &raw mut value))
    };
    known
        .ok()
        .and_then(|()| u16::try_from(&value).ok())
        .map_or(1, u32::from)
}

/// What to do to a picture held like `orientation` so that it is upright, and then turned by `turns` quarters.
fn turned(orientation: u32, turns: u32) -> WICBitmapTransformOptions {
    // Quarters clockwise, after mirroring from left to right.
    let (quarters, mirrored) = match orientation {
        2 => (0, true),
        3 => (2, false),
        4 => (2, true),
        5 => (3, true),
        6 => (1, false),
        7 => (1, true),
        8 => (3, false),
        _ => (0, false),
    };
    let quarter = [
        WICBitmapTransformRotate0,
        WICBitmapTransformRotate90,
        WICBitmapTransformRotate180,
        WICBitmapTransformRotate270,
    ][((quarters + turns) % 4) as usize];
    if mirrored {
        WICBitmapTransformOptions(quarter.0 | WICBitmapTransformFlipHorizontal.0)
    } else {
        quarter
    }
}

#[cfg(test)]
mod tests {
    use super::super::output::tests::Folder;
    use super::*;

    #[test]
    fn a_png_that_moves_is_told_by_its_chunks() {
        let folder = Folder::new("moves");
        let png = |chunks: &[(&[u8; 4], &[u8])]| {
            let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
            for (name, data) in chunks {
                bytes.extend((data.len() as u32).to_be_bytes());
                bytes.extend(*name);
                bytes.extend(*data);
                bytes.extend([0; 4]);
            }
            folder.write("a.png", &bytes)
        };
        let long = vec![b'x'; 200_000];
        assert!(moves(&png(&[
            (b"IHDR", &[0; 13]),
            (b"tEXt", &long),
            (b"acTL", &[0; 8]),
            (b"IDAT", b"")
        ])));
        // The letters alone, in a comment or in the pixels, do not count.
        assert!(!moves(&png(&[
            (b"IHDR", &[0; 13]),
            (b"tEXt", b"by an acTL tool"),
            (b"IDAT", b"acTL")
        ])));
        assert!(!moves(&png(&[(b"IHDR", &[0; 13])])), "cut off");
        assert!(!moves(&folder.write("b.png", b"no picture")));
    }
}
