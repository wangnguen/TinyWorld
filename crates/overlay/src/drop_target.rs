//! Files dragged from Explorer or another app onto a pet (OLE drag and drop).
//!
//! Windows calls the target on the thread of the window while messages are handled. The app says beforehand which pet is
//! below the pointer (`aim`), the target answers from that, and the app collects what happened (`take_events`). The
//! result of a drop is always a copy: the app that files come from must never remove them.

use anyhow::Result;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tinyworld_backend::files::spellings;
use windows::Win32::Foundation::{HWND, POINT, POINTL};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0,
    TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    OleInitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{
    CFSTR_DROPDESCRIPTION, CFSTR_FILEDESCRIPTORA, CFSTR_FILEDESCRIPTORW, CLSID_DragDropHelper, DROPDESCRIPTION,
    DROPIMAGE_COPY, DROPIMAGE_INVALID, DROPIMAGE_NONE, DragQueryFileW, HDROP, IDropTargetHelper,
};
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::{PCWSTR, Ref, implement, w};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Files are held over this pet, or not any more. No paths: they are only told once they are let go.
    Over {
        pet: u32,
        paths: Vec<PathBuf>,
    },
    Away,
    /// Let go over this pet, at this point of the screen (physical pixels).
    Drop {
        pet: u32,
        paths: Vec<PathBuf>,
        at: (i32, i32),
    },
}

/// Where files are held: over this pet or what belongs to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aim {
    /// `None`: a pet that has no time for them now. They cannot be let go, and it does not hear of them.
    pub pet: Option<u32>,
    /// What it would do with them there, or why it has no time.
    pub text: String,
    /// Said for something that is no file yet, such as a picture on a website.
    pub foreign: String,
}

/// An app that hangs may never say that it let go.
const PATIENCE: Duration = Duration::from_secs(2);
/// What programs for archives call the folders for files dragged out of them, right in the one for temporary files. They
/// remove them again, with a result that would lie there.
const PASSING: [&str; 6] = ["7ze", "7zo", "rar$", "bnz.", "temp1_", "peazip"];

/// What is dragged over the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    Nothing,
    Files,
    /// Text, a link and so on: the window below gets it.
    Other,
}

thread_local! {
    /// What is below the pointer.
    static AIM: RefCell<Option<Aim>> = const { RefCell::new(None) };
    static HELD: Cell<Held> = const { Cell::new(Held::Nothing) };
    /// Since when no button is down while files are still held.
    static LET_GO: Cell<Option<Instant>> = const { Cell::new(None) };
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
}

/// Who would get files let go right now.
pub fn aim(at: Option<Aim>) {
    AIM.with(|aim| *aim.borrow_mut() = at);
}

/// What happened since the last call.
pub fn take_events() -> Vec<Event> {
    EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()))
}

fn tell(event: Event) {
    EVENTS.with(|events| events.borrow_mut().push(event));
}

/// Whether files may be held at the pointer; `pressed`: a mouse button is down. The app that files come from hands them
/// over a moment after the button came up: until then they are still held, or they would be lost.
pub fn may_hold(pressed: bool) -> bool {
    let held = HELD.get();
    if pressed {
        LET_GO.set(None);
        return held != Held::Other;
    }
    if held == Held::Files {
        let since = LET_GO.get().unwrap_or_else(Instant::now);
        LET_GO.set(Some(since));
        return since.elapsed() < PATIENCE;
    }
    HELD.set(Held::Nothing);
    false
}

/// Something is being dragged with a picture at the pointer, as Explorer does. Only asks when files may be held.
pub fn is_dragging() -> bool {
    // SAFETY: looks for a window by a constant name.
    HELD.get() == Held::Files
        || unsafe { FindWindowW(w!("SysDragImage"), PCWSTR::null()) }.is_ok_and(|hwnd| !hwnd.is_invalid())
}

/// A window that takes files while this lives.
pub struct DropTarget(HWND);

impl DropTarget {
    pub fn register(hwnd: HWND) -> Result<Self> {
        let target: IDropTarget = Target::default().into();
        // SAFETY: gets this thread, which made the window and handles its messages, ready for OLE. The window keeps its
        // own reference to the target until `Drop`.
        unsafe {
            OleInitialize(None)?;
            RegisterDragDrop(hwnd, &target)?;
        }
        Ok(Self(hwnd))
    }
}

impl Drop for DropTarget {
    fn drop(&mut self) {
        aim(None);
        HELD.set(Held::Nothing);
        // SAFETY: registered in `register`; a window that is gone is only reported.
        unsafe {
            let _ = RevokeDragDrop(self.0);
        }
    }
}

#[implement(IDropTarget)]
#[derive(Default)]
struct Target {
    /// What is being dragged over the window, if it is files or could become some.
    data: RefCell<Option<IDataObject>>,
    /// It could: there is no path to them yet.
    foreign: Cell<bool>,
    /// Draws the picture at the pointer; only there during a drag.
    helper: RefCell<Option<IDropTargetHelper>>,
    over: Cell<Option<u32>>,
    /// The words at the pointer.
    said: RefCell<Option<String>>,
}

impl Target {
    /// Follows `AIM` and gives the answer for the app that files come from.
    fn follow(&self, allowed: DROPEFFECT) -> DROPEFFECT {
        let data = self.data.borrow();
        let Some(data) = &*data else {
            return DROPEFFECT_NONE;
        };
        let aim = AIM.with(|aim| aim.borrow().clone());
        let foreign = self.foreign.get();
        let pet = aim.as_ref().and_then(|aim| aim.pet).filter(|_| !foreign);
        if pet != self.over.replace(pet) {
            tell(pet.map_or(Event::Away, |pet| Event::Over {
                pet,
                paths: files(data),
            }));
        }
        let text = aim
            .map(|aim| if foreign { aim.foreign } else { aim.text })
            .filter(|text| !text.is_empty());
        if *self.said.borrow() != text {
            describe(data, text.as_deref(), pet.is_some());
            self.said.borrow_mut().clone_from(&text);
        }
        match pet.and(text) {
            None => DROPEFFECT_NONE,
            Some(_) if allowed.contains(DROPEFFECT_COPY) => DROPEFFECT_COPY,
            // Enough to read them, and it does not move them either.
            Some(_) if allowed.contains(DROPEFFECT_LINK) => DROPEFFECT_LINK,
            Some(_) => DROPEFFECT_NONE,
        }
    }

    fn over_now(&self) {
        *self.data.borrow_mut() = None;
        *self.helper.borrow_mut() = None;
        if HELD.get() == Held::Files {
            HELD.set(Held::Nothing);
        }
        self.over.set(None);
        *self.said.borrow_mut() = None;
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        // SAFETY: OLE passes a pointer to the effects that are allowed, which takes the answer.
        let effect = unsafe { &mut *effect };
        let listed = data.as_ref().is_some_and(has_files);
        let known = listed && !data.as_ref().is_some_and(|data| are_passing(&files(data)));
        self.foreign
            .set(!known && (listed || data.as_ref().is_some_and(could_be_files)));
        HELD.set(if known || self.foreign.get() {
            Held::Files
        } else {
            Held::Other
        });
        LET_GO.set(None);
        *self.data.borrow_mut() = data.as_ref().filter(|_| known || self.foreign.get()).cloned();
        *effect = self.follow(*effect);
        // SAFETY: COM is ready on this thread, and the data and the point outlive the calls.
        unsafe {
            let helper: Option<IDropTargetHelper> =
                CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER).ok();
            if let (Some(helper), Some(data)) = (&helper, data.as_ref()) {
                let _ = helper.DragEnter(HWND::default(), data, &here(point), *effect);
            }
            *self.helper.borrow_mut() = helper;
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        // SAFETY: as in `DragEnter`.
        let effect = unsafe { &mut *effect };
        *effect = self.follow(*effect);
        if let Some(helper) = &*self.helper.borrow() {
            // SAFETY: the point outlives the call.
            let _ = unsafe { helper.DragOver(&here(point), *effect) };
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        if let Some(helper) = &*self.helper.borrow() {
            // SAFETY: takes nothing.
            let _ = unsafe { helper.DragLeave() };
        }
        if self.over.take().is_some() {
            if let Some(data) = &*self.data.borrow() {
                describe(data, None, false);
            }
            tell(Event::Away);
        }
        self.over_now();
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        // SAFETY: as in `DragEnter`.
        let effect = unsafe { &mut *effect };
        *effect = self.follow(*effect);
        if let (Some(helper), Some(data)) = (&*self.helper.borrow(), data.as_ref()) {
            // SAFETY: the data and the point outlive the call.
            let _ = unsafe { helper.Drop(data, &here(point), *effect) };
        }
        if let (Some(pet), Some(data)) = (self.over.take(), data.as_ref()) {
            let paths = files(data);
            tell(if paths.is_empty() || *effect == DROPEFFECT_NONE {
                Event::Away
            } else {
                Event::Drop {
                    pet,
                    paths,
                    at: (point.x, point.y),
                }
            });
        }
        self.over_now();
        Ok(())
    }
}

fn here(point: &POINTL) -> POINT {
    POINT { x: point.x, y: point.y }
}

fn format(id: u16) -> FORMATETC {
    FORMATETC {
        cfFormat: id,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn has_files(data: &IDataObject) -> bool {
    // SAFETY: the format outlives the call.
    unsafe { data.QueryGetData(&format(CF_HDROP.0)) }.is_ok()
}

/// The app only makes files of it once it is let go in a folder.
fn could_be_files(data: &IDataObject) -> bool {
    // SAFETY: the names of the formats are constants, and each format outlives its call.
    [CFSTR_FILEDESCRIPTORW, CFSTR_FILEDESCRIPTORA]
        .iter()
        .any(|name| unsafe { data.QueryGetData(&format(RegisterClipboardFormatW(*name) as u16)) }.is_ok())
}

/// Whether one of `paths` lies in a folder that a program for archives removes again. Only the folder for temporary files
/// is looked up on the disk, since thousands of files can hang on the pointer.
fn are_passing(paths: &[PathBuf]) -> bool {
    let temps: Vec<PathBuf> = spellings(std::env::temp_dir()).collect();
    paths.iter().any(|path| {
        let inside = temps.iter().find_map(|temp| path.strip_prefix(temp).ok());
        let folder = inside.and_then(|path| path.components().next());
        folder.is_some_and(|folder| {
            let name = folder.as_os_str().to_string_lossy().to_lowercase();
            PASSING.iter().any(|start| name.starts_with(start))
        })
    })
}

fn files(data: &IDataObject) -> Vec<PathBuf> {
    // SAFETY: a `CF_HDROP` holds a list of files until its medium is released, which happens once, after the last name
    // was copied into a buffer with room for it and the 0 at its end.
    unsafe {
        let Ok(mut medium) = data.GetData(&format(CF_HDROP.0)) else {
            return Vec::new();
        };
        let list = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(list, u32::MAX, None);
        let paths = (0..count)
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(list, i, None) as usize + 1];
                let length = DragQueryFileW(list, i, Some(&mut name)) as usize;
                PathBuf::from(String::from_utf16_lossy(&name[..length]))
            })
            .filter(|path| path.is_absolute())
            .collect();
        ReleaseStgMedium(&mut medium);
        paths
    }
}

/// The words below the picture at the pointer, instead of "Copy to Overlay". Those that cannot be let go there get the sign
/// for that, with the reason.
fn describe(data: &IDataObject, text: Option<&str>, takes: bool) {
    let mut message = [0; 260];
    if let Some(text) = text {
        // The last place stays 0.
        for (to, from) in message[..259].iter_mut().zip(text.encode_utf16()) {
            *to = from;
        }
    }
    let words = DROPDESCRIPTION {
        r#type: match text {
            Some(_) if takes => DROPIMAGE_COPY,
            Some(_) => DROPIMAGE_NONE,
            None => DROPIMAGE_INVALID,
        },
        szMessage: message,
        szInsert: [0; 260],
    };
    // SAFETY: the memory has the size of the description, which is copied into it, and belongs to the data object once it
    // took it. Without room for it there is no description.
    unsafe {
        let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, size_of::<DROPDESCRIPTION>()) else {
            return;
        };
        let to = GlobalLock(memory).cast::<DROPDESCRIPTION>();
        if !to.is_null() {
            to.write_unaligned(words);
            let _ = GlobalUnlock(memory);
        }
        let id = RegisterClipboardFormatW(CFSTR_DROPDESCRIPTION) as u16;
        let mut medium = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: memory },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        };
        if data.SetData(&format(id), &medium, true).is_err() {
            ReleaseStgMedium(&mut medium);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tinyworld_backend::files::real_name;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName};
    use windows::core::HSTRING;

    #[test]
    fn files_out_of_an_archive_are_no_files_yet() {
        let temp = std::env::temp_dir();
        // The build machine has a short name in TEMP, and Explorer tells the long one.
        let real = real_name(&temp).unwrap();
        for path in [r"7zE4F2A1B\a.jpg", r"Rar$DRa12.345\a.jpg", r"BNZ.65a\x\a.jpg"] {
            assert!(are_passing(&[temp.join("a.jpg"), temp.join(path)]), "{path}");
            assert!(are_passing(&[real.join(path)]), "{path}");
        }
        assert!(!are_passing(&[temp.join("a.jpg"), r"C:\7zE4F2A1B\a.jpg".into()]));
    }

    #[test]
    fn files_of_explorer_reach_the_pet_as_a_copy() {
        let path = std::env::temp_dir().join(format!("tinyworld bánh {}.txt", std::process::id()));
        std::fs::write(&path, "x").unwrap();
        let path = real_name(&path).unwrap();
        // SAFETY: COM is ready on this thread; everything outlives its calls.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_path()), None).unwrap();
            let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).unwrap();
            let target: IDropTarget = Target::default().into();
            let point = POINTL { x: 40, y: 50 };
            let keys = MODIFIERKEYS_FLAGS(1);
            let offered = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0 | 2);

            // Beside a pet: nothing happens.
            let mut effect = offered;
            target.DragEnter(&data, keys, point, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_NONE);
            assert!(take_events().is_empty());
            let over = |text: &str| {
                Some(Aim {
                    pet: Some(7),
                    text: text.into(),
                    foreign: String::new(),
                })
            };
            aim(Some(Aim {
                pet: None,
                text: "Đợi chút".into(),
                foreign: String::new(),
            }));
            effect = offered;
            target.DragOver(keys, point, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_NONE, "it has no time");
            assert!(take_events().is_empty(), "and hears of them once it has");
            aim(over(""));
            effect = offered;
            target.DragOver(keys, point, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_NONE, "beside the boxes");
            aim(over("Nén nhỏ"));
            effect = offered;
            target.DragOver(keys, point, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_COPY, "never a move");
            effect = offered;
            target.DragOver(keys, point, &mut effect).unwrap();
            effect = offered;
            target.Drop(&data, keys, point, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_COPY);
            let dropped = Event::Drop {
                pet: 7,
                paths: vec![path.clone()],
                at: (40, 50),
            };
            let held = Event::Over {
                pet: 7,
                paths: vec![path.clone()],
            };
            assert_eq!(take_events(), [held.clone(), dropped]);

            // The pointer is asked for between letting go and the drop: they are still held.
            effect = offered;
            aim(over("Nén nhỏ"));
            target.DragEnter(&data, keys, point, &mut effect).unwrap();
            assert!(may_hold(true) && may_hold(false) && is_dragging());
            effect = offered;
            target.Drop(&data, keys, point, &mut effect).unwrap();
            assert_eq!(effect, DROPEFFECT_COPY);
            assert!(!may_hold(false));
            assert_eq!(take_events().len(), 2);

            // Not for a pet: the window below gets it until the button is up.
            HELD.set(Held::Other);
            assert!(!may_hold(true) && !may_hold(false) && may_hold(true));

            // Taken away again.
            effect = offered;
            target.DragEnter(&data, keys, point, &mut effect).unwrap();
            target.DragLeave().unwrap();
            assert_eq!(take_events(), [held, Event::Away]);
            aim(None);
        }
        std::fs::remove_file(&path).unwrap();
    }
}
