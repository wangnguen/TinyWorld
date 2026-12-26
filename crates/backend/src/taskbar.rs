//! Where the taskbar is free: the strip with the load of the computer stands there without covering anything. Windows
//! has no call for that, so the places of the buttons come from UI Automation, which tells them on Windows 10 and 11
//! alike; names are not read. Nothing is put into the taskbar and nothing there is changed.
//!
//! The thread only reads while somebody watches (`Watch::set`).

use crate::activity;
use crate::geometry::PhysicalRect;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

/// Windows does not tell when a button comes or goes, and a reading takes some 20 ms. So a glance at what usually changes
/// with the buttons comes this often, and a reading when something did, or once every `ANYWAY` glances.
const EVERY: Duration = Duration::from_secs(1);
const EVERY_IDLE: Duration = Duration::from_secs(5);
const ANYWAY: u32 = 15;
const IDLE_MS: u64 = 60_000;
/// Explorer may be starting again: only so many failed readings in a row mean that there is no taskbar to use.
const PATIENCE: u32 = 3;

/// The taskbar of one screen, in screen pixels of the desktop.
#[derive(Debug, Clone, PartialEq)]
pub struct Taskbar {
    /// Its window.
    pub id: isize,
    pub rect: PhysicalRect,
    /// Left and right ends of the room between its buttons, from left to right.
    pub free: Vec<(i32, i32)>,
    /// Windows shows it in light colors.
    pub light: bool,
}

/// Turns the readings on for a screen, and off.
pub struct Watch(Sender<Option<String>>);

impl Watch {
    /// Reads the taskbar on the screen `display` (such as `\\.\DISPLAY1`); `None` stops.
    pub fn set(&self, display: Option<String>) {
        let _ = self.0.send(display);
    }
}

/// Starts the thread, which waits for `Watch::set`. `send` gets the first reading and every change. `None`: there is no
/// taskbar with lasting room on that screen, because it hides by itself, stands upright or is not there.
pub fn spawn(send: impl Fn(Option<Taskbar>) + Send + 'static) -> Watch {
    let (tx, rx) = mpsc::channel::<Option<String>>();
    std::thread::spawn(move || {
        let reader = win32::Reader::new();
        let mut next = rx.recv();
        while let Ok(wanted) = next {
            let Some(display) = wanted else {
                next = rx.recv();
                continue;
            };
            let (mut sent, mut failed) = (None, 0);
            let (mut seen, mut glances) = (None, 0);
            next = loop {
                let now = win32::glance(&display);
                glances += 1;
                // Buttons slide to their places, so the glance after a change reads once more.
                let changed = seen.as_ref() != Some(&(now.clone(), false));
                if changed || failed > 0 || glances >= ANYWAY {
                    glances = 0;
                    let read = reader.as_ref().and_then(|reader| reader.read(&display));
                    failed = if read.is_some() { 0 } else { failed + 1 };
                    // The first answer comes at once, whatever it is.
                    if (read.is_some() || sent.is_none() || failed >= PATIENCE) && sent.as_ref() != Some(&read) {
                        send(read.clone());
                        sent = Some(read);
                    }
                    failed = failed.min(PATIENCE);
                }
                let moved = seen.as_ref().is_none_or(|(before, _)| *before != now);
                seen = Some((now, moved));
                let idle = activity::idle_ms().is_some_and(|ms| ms > IDLE_MS);
                match rx.recv_timeout(if idle { EVERY_IDLE } else { EVERY }) {
                    Ok(change) => break Ok(change),
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) => {}
                }
            };
        }
    });
    Watch(tx)
}

/// What is left of `left..right` beside the `busy` parts.
fn gaps(left: i32, right: i32, mut busy: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    busy.sort_unstable();
    let mut free = Vec::new();
    let mut from = left;
    for (start, end) in busy {
        if start > from {
            free.push((from, start.min(right)));
        }
        from = from.max(end);
        if from >= right {
            return free;
        }
    }
    free.push((from, right));
    free
}

mod win32 {
    use super::{Taskbar, gaps};
    use crate::geometry::PhysicalRect;
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
    };
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::Win32::UI::Accessibility::{
        AutomationElementMode_None, CUIAutomation, IUIAutomation, IUIAutomationCacheRequest, TreeScope_Descendants,
        UIA_BoundingRectanglePropertyId, UIA_CONTROLTYPE_ID, UIA_ControlTypePropertyId, UIA_GroupControlTypeId,
        UIA_ListControlTypeId, UIA_PaneControlTypeId, UIA_ToolBarControlTypeId, UIA_WindowControlTypeId,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, GetClassNameW, GetWindowRect, IsWindowVisible,
    };
    use windows::core::{BOOL, PCWSTR, w};

    /// The taskbar of the main screen and those of the others.
    const TASKBARS: [PCWSTR; 2] = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];
    /// These span the room between the buttons too, so only what is in them counts.
    const HOLDERS: [UIA_CONTROLTYPE_ID; 5] = [
        UIA_PaneControlTypeId,
        UIA_GroupControlTypeId,
        UIA_ToolBarControlTypeId,
        UIA_ListControlTypeId,
        UIA_WindowControlTypeId,
    ];
    const HOLDER_WINDOWS: [&str; 3] = [
        "ReBarWindow32",
        "WorkerW",
        "Windows.UI.Composition.DesktopWindowContentBridge",
    ];

    pub struct Reader {
        uia: IUIAutomation,
        wanted: IUIAutomationCacheRequest,
    }

    impl Reader {
        /// Stays on the thread that calls this.
        pub fn new() -> Option<Self> {
            // SAFETY: starts COM on this thread and makes an object that only this thread uses.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
                // Everything needed comes in one answer instead of two questions for each button.
                let wanted = uia.CreateCacheRequest().ok()?;
                wanted.AddProperty(UIA_BoundingRectanglePropertyId).ok()?;
                wanted.AddProperty(UIA_ControlTypePropertyId).ok()?;
                wanted.SetAutomationElementMode(AutomationElementMode_None).ok()?;
                Some(Self { uia, wanted })
            }
        }

        pub fn read(&self, display: &str) -> Option<Taskbar> {
            let (hwnd, bar) = TASKBARS.iter().find_map(|class| on_screen(*class, display))?;
            let mut busy = self.buttons(hwnd)?;
            busy.extend(windows_in(hwnd));
            Some(Taskbar {
                id: hwnd.0 as isize,
                rect: PhysicalRect {
                    x: bar.left,
                    y: bar.top,
                    width: (bar.right - bar.left) as u32,
                    height: (bar.bottom - bar.top) as u32,
                },
                free: gaps(bar.left, bar.right, busy),
                light: light(),
            })
        }

        /// Left and right ends of everything on the taskbar. `None` if there is not even a Start button.
        fn buttons(&self, hwnd: HWND) -> Option<Vec<(i32, i32)>> {
            // SAFETY: plain COM calls; the elements only live in here.
            unsafe {
                let root = self.uia.ElementFromHandle(hwnd).ok()?;
                let all = self.uia.CreateTrueCondition().ok()?;
                let found = root.FindAllBuildCache(TreeScope_Descendants, &all, &self.wanted).ok()?;
                let mut busy = Vec::new();
                for i in 0..found.Length().ok()? {
                    let Ok(element) = found.GetElement(i) else { continue };
                    if element.CachedControlType().is_ok_and(|kind| HOLDERS.contains(&kind)) {
                        continue;
                    }
                    if let Ok(rect) = element.CachedBoundingRectangle() {
                        busy.extend(span(rect));
                    }
                }
                (!busy.is_empty()).then_some(busy)
            }
        }
    }

    /// What usually changes when a button comes or goes: the windows in the taskbar and how many windows are open.
    pub fn glance(display: &str) -> (Vec<(i32, i32)>, usize) {
        unsafe extern "system" fn count(hwnd: HWND, data: LPARAM) -> BOOL {
            // SAFETY: `data` is the counter below, which outlives the search.
            unsafe {
                if IsWindowVisible(hwnd).as_bool() {
                    *(data.0 as *mut usize) += 1;
                }
            }
            true.into()
        }
        let (mut children, mut windows) = (Vec::new(), 0usize);
        if let Some((hwnd, bar)) = TASKBARS.iter().find_map(|class| on_screen(*class, display)) {
            children.push((bar.left, bar.right));
            each_child(hwnd, |_, rect| children.extend(rect.and_then(span)));
        }
        // SAFETY: `count` only runs during this call.
        unsafe {
            let _ = EnumWindows(Some(count), LPARAM(&raw mut windows as isize));
        }
        (children, windows)
    }

    fn span(rect: RECT) -> Option<(i32, i32)> {
        (rect.right > rect.left && rect.bottom > rect.top).then_some((rect.left, rect.right))
    }

    /// The notification area, the search box of Windows 10 and whatever other programs put into the taskbar.
    fn windows_in(taskbar: HWND) -> Vec<(i32, i32)> {
        let mut busy = Vec::new();
        each_child(taskbar, |class, rect| {
            if !HOLDER_WINDOWS.contains(&class) {
                busy.extend(rect.and_then(span));
            }
        });
        busy
    }

    /// Calls `each` with the class of every window right in the taskbar, and its place if it shows.
    fn each_child(taskbar: HWND, mut each: impl FnMut(&str, Option<RECT>)) {
        let mut child = None;
        // SAFETY: only reads windows; one that closes meanwhile just ends the search.
        while let Ok(next) = unsafe { FindWindowExW(Some(taskbar), child, None, None) } {
            child = Some(next);
            let mut name = [0u16; 64];
            // SAFETY: `name` and `rect` have room for the answers.
            let (length, rect) = unsafe {
                let mut rect = RECT::default();
                let shown = IsWindowVisible(next).as_bool() && GetWindowRect(next, &mut rect).is_ok();
                (GetClassNameW(next, &mut name), shown.then_some(rect))
            };
            each(&String::from_utf16_lossy(&name[..length.max(0) as usize]), rect);
        }
    }

    /// The taskbar of this class on `display`, if it lies flat and always shows: one that hides by itself stands inside
    /// the work area.
    fn on_screen(class: PCWSTR, display: &str) -> Option<(HWND, RECT)> {
        let mut last = None;
        // SAFETY: only reads windows; `info` and `rect` have room for the answers.
        unsafe {
            while let Ok(hwnd) = FindWindowExW(None, last, class, None) {
                last = Some(hwnd);
                let mut info = MONITORINFOEXW::default();
                info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let known = GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()).as_bool();
                let name = String::from_utf16_lossy(&info.szDevice);
                if !known || name.trim_end_matches('\0') != display {
                    continue;
                }
                let mut rect = RECT::default();
                GetWindowRect(hwnd, &mut rect).ok()?;
                let work = info.monitorInfo.rcWork;
                let apart = rect.bottom <= work.top || rect.top >= work.bottom;
                let flat = rect.right - rect.left > rect.bottom - rect.top;
                return (apart && flat && IsWindowVisible(hwnd).as_bool()).then_some((hwnd, rect));
            }
        }
        None
    }

    /// Dark where Windows does not tell, like before it had light taskbars.
    fn light() -> bool {
        let (mut value, mut bytes) = (0u32, size_of::<u32>() as u32);
        // SAFETY: `value` has the four bytes that `bytes` tells, and only a DWORD is accepted.
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                w!("SystemUsesLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some((&raw mut value).cast()),
                Some(&mut bytes),
            )
        };
        read.is_ok() && value != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_room_between_the_buttons() {
        // Windows 11 with the buttons in the middle; they come in any order and touch or overlap.
        let busy = vec![(2173, 2560), (870, 938), (938, 1097), (1005, 1060), (1097, 1691)];
        assert_eq!(gaps(0, 2560, busy), [(0, 870), (1691, 2173)]);
        // Windows 10: the buttons begin at the left.
        assert_eq!(gaps(0, 1920, vec![(0, 700), (1600, 1920)]), [(700, 1600)]);
        // A screen to the left of the main one, and a button that sticks out.
        assert_eq!(
            gaps(-1920, 0, vec![(-1900, -1000), (-50, 10)]),
            [(-1920, -1900), (-1000, -50)]
        );
        assert_eq!(gaps(0, 100, vec![(0, 100)]), []);
        assert_eq!(gaps(0, 100, Vec::new()), [(0, 100)]);
    }

    /// Prints what this computer has: run with `--ignored --nocapture`.
    #[test]
    #[ignore = "reads the taskbar of this computer"]
    fn reads_the_taskbar() {
        let reader = win32::Reader::new().unwrap();
        let start = std::time::Instant::now();
        for _ in 0..20 {
            reader.read(r"\\.\DISPLAY1");
        }
        println!("{:?} for each reading", start.elapsed() / 20);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            win32::glance(r"\\.\DISPLAY1");
        }
        println!("{:?} for each glance", start.elapsed() / 100);
        println!("{:?}", win32::glance(r"\\.\DISPLAY1"));
        println!("{:?}", reader.read(r"\\.\DISPLAY1"));
        assert_eq!(reader.read("no such screen"), None);
    }
}
