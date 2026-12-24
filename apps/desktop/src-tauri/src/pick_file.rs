//! The Windows "Open" dialog.

#[cfg(windows)]
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW,
};

/// Longest path the dialog can return, in UTF-16 units.
const PATH_MAX: usize = 4096;

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Text up to the terminating zero.
fn narrow(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// Asks for a zip file, starting in `folder`; `None` when the user cancels. Blocks until the dialog closes. `owner` is the
/// window handle the dialog stays on top of.
#[cfg(windows)]
pub fn zip(owner: isize, title: &str, folder: &str) -> Option<String> {
    let (title, folder) = (wide(title), wide(folder));
    let filter = wide("Zip (*.zip)\0*.zip\0");
    let mut path = vec![0u16; PATH_MAX];
    let mut request = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as _,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: PATH_MAX as u32,
        lpstrInitialDir: folder.as_ptr(),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // SAFETY: every string ends with a zero and outlives the call, and `nMaxFile` is the length of `path`.
    let chosen = unsafe { GetOpenFileNameW(&mut request) } != 0;
    chosen.then(|| narrow(&path))
}

#[cfg(not(windows))]
pub fn zip(_owner: isize, _title: &str, _folder: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_survives_the_trip_to_windows() {
        let path = r"C:\Tài liệu\bản lưu.zip";
        let mut buffer = wide(path);
        assert_eq!(buffer.last(), Some(&0));
        buffer.extend([7; 5]);
        assert_eq!(narrow(&buffer), path);
    }
}
