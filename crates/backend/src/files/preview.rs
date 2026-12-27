//! The small picture Explorer shows for a file: the first frame of a video, a picture itself, the icon of the rest.

use super::Frame;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use std::path::Path;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    GetDIBits, GetObjectW, HBITMAP,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT};
use windows::core::HSTRING;

/// On a thread of its own: the extensions of Explorer that make these pictures want one with an apartment.
pub(super) fn picture(path: &Path, side: u32) -> Option<Frame> {
    // SAFETY: gets this thread ready for COM; passes no pointers.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let size = side as i32;
    // SAFETY: the name outlives the call. The bitmap is ours and is deleted once.
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let bitmap = item.GetImage(SIZE { cx: size, cy: size }, SIIGBF_RESIZETOFIT).ok()?;
        let pixels = pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        let (width, height, bgra) = pixels?;
        Some(Frame {
            width,
            height,
            bgra: STANDARD.encode(bgra),
        })
    }
}

/// # Safety
/// `bitmap` is a bitmap that nobody else changes meanwhile.
unsafe fn pixels(bitmap: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    let mut about = BITMAP::default();
    // SAFETY: `about` has room for the size that is passed along, and `bgra` for `height` rows of `width` pixels, as the
    // header says.
    let mut bgra = unsafe {
        if GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut about).cast())) == 0 {
            return None;
        }
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: about.bmWidth,
                // From top to bottom.
                biHeight: -about.bmHeight,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; about.bmWidth as usize * about.bmHeight as usize * 4];
        let dc = CreateCompatibleDC(None);
        let rows = GetDIBits(
            dc,
            bitmap,
            0,
            about.bmHeight as u32,
            Some(bgra.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if rows != about.bmHeight {
            return None;
        }
        bgra
    };
    let px = bgra.as_chunks_mut::<4>().0;
    // Old extensions leave the alpha empty; the colors of the others are premultiplied already.
    if px.iter().all(|px| px[3] == 0) {
        px.iter_mut().for_each(|px| px[3] = 255);
    }
    Some((about.bmWidth as u32, about.bmHeight as u32, bgra))
}
