//! Cửa sổ overlay: phủ vùng làm việc của một màn hình, luôn nằm trên, không lấy focus, không hiện trên taskbar hay
//! Alt+Tab. `WS_EX_TOOLWINDOW` còn giữ cho Chrome, Edge không tính overlay là cửa sổ che kín trang (Google Meet thấy
//! trang bị che thì tắt video người khác chia sẻ). Chuột đi xuyên qua nhờ `WS_EX_LAYERED | WS_EX_TRANSPARENT`; bỏ
//! `WS_EX_TRANSPARENT` lúc con trỏ nằm trên pet để click và kéo được.
//!
//! Thủ tục cửa sổ chỉ ghi lại sự kiện (`take_input`); vòng lặp chính xử lý ở lượt sau.

use anyhow::{Result, bail};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU8, Ordering};
use tinyworld_backend::ai_news::News;
use tinyworld_backend::geometry::PhysicalRect;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::MapWindowPoints;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, INPUT, INPUT_0, INPUT_MOUSE, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
    MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL,
    MOUSEINPUT, ReleaseCapture, SendInput, SetCapture,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, FindWindowW, GW_HWNDPREV, GWL_EXSTYLE, GetClassNameW,
    GetCursorPos, GetMessageTime, GetSystemMetrics, GetWindow, GetWindowLongPtrW, HHOOK, HTCLIENT, HWND_TOPMOST,
    IDC_ARROW, IDC_HAND, IDC_SIZEALL, IsWindowVisible, LWA_ALPHA, LoadCursorW, MA_NOACTIVATE, MSLLHOOKSTRUCT,
    PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SM_SWAPBUTTON, SMTO_ABORTIFHUNG, SW_HIDE,
    SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SYSTEM_PARAMETERS_INFO_ACTION,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SendMessageTimeoutW, SetCursor, SetLayeredWindowAttributes,
    SetWindowDisplayAffinity, SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW, ShowWindow, SystemParametersInfoW,
    UnhookWindowsHookEx, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WH_MOUSE_LL, WM_APP, WM_CAPTURECHANGED, WM_COPYDATA,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE,
    WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP, WindowFromPoint,
};
use windows::core::{PCWSTR, w};

/// Bản dev và bản cài chạy song song được: khác tên lớp cửa sổ (và khác mutex, thư mục dữ liệu).
#[cfg(debug_assertions)]
pub const CLASS: PCWSTR = w!("TinyWorldOverlayDev");
#[cfg(not(debug_assertions))]
pub const CLASS: PCWSTR = w!("TinyWorldOverlay");

/// Luồng khác nhờ vòng lặp chính thức dậy (có event, có lệnh từ cửa sổ Cài đặt).
const WM_WAKE: u32 = WM_APP + 1;
/// Marks the `WM_COPYDATA` of `tell_running` ("TWAI"), which is small.
const AI_NEWS: usize = 0x5457_4149;
const AI_NEWS_MAX: usize = 4096;
/// How long the process of a hook waits for the running app (ms).
const TELL_TIMEOUT: u32 = 3000;

/// Sự kiện chuột và hệ thống, toạ độ là pixel của cửa sổ (có thể âm hoặc vượt cửa sổ lúc đang giữ chuột).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Down {
        x: i32,
        y: i32,
        time: u32,
    },
    Move {
        x: i32,
        y: i32,
        time: u32,
    },
    Up {
        x: i32,
        y: i32,
        time: u32,
    },
    /// Mất quyền giữ chuột (cửa sổ khác lấy), như `pointercancel`.
    Cancel,
    /// Click chuột phải.
    Context {
        x: i32,
        y: i32,
    },
    /// A click with the middle button.
    Middle {
        x: i32,
        y: i32,
    },
    /// Lăn chuột (`WHEEL_DELTA` = 120 mỗi nấc, dương là lăn lên) ở chỗ con trỏ đang đứng.
    Wheel {
        delta: i32,
    },
    /// Màn hình đổi độ phân giải, DPI, taskbar: đo lại ngay.
    Display,
    /// Mở app lần nữa: hiện lại pet nếu đang ẩn.
    Show,
    /// The shortcut for the Tasks box was pressed (`quick_key`).
    QuickKey,
}

/// What the pointer looks like over the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Look {
    Arrow,
    /// Something to click.
    Hand,
    /// Something to take hold of.
    Move,
}

thread_local! {
    static EVENTS: RefCell<Vec<Input>> = const { RefCell::new(Vec::new()) };
    static NEWS: RefCell<Vec<News>> = const { RefCell::new(Vec::new()) };
}

static HWND_VALUE: AtomicIsize = AtomicIsize::new(0);
/// The windows of the overlay are left out of shared, recorded and captured pictures of the screen (`set_unseen`).
static UNSEEN: AtomicBool = AtomicBool::new(false);
/// Windows 10, version 2004. Older ones would show others a blank area instead, as large as the overlay.
const UNSEEN_BUILD: u32 = 19041;
static LOOK: AtomicU8 = AtomicU8::new(Look::Arrow as u8);

/// Các sự kiện từ lần gọi trước.
pub fn take_input() -> Vec<Input> {
    EVENTS.with(|input| std::mem::take(&mut *input.borrow_mut()))
}

/// What Claude Code and Codex told since the last call.
pub fn take_news() -> Vec<News> {
    NEWS.with(|news| std::mem::take(&mut *news.borrow_mut()))
}

fn show_message() -> u32 {
    // SAFETY: the name is a constant that ends in 0.
    unsafe { RegisterWindowMessageW(w!("TinyWorld.Show")) }
}

/// Đánh thức vòng lặp chính từ luồng bất kỳ.
pub fn wake() {
    let hwnd = HWND_VALUE.load(Ordering::Relaxed);
    if hwnd != 0 {
        // SAFETY: only posts a message; a window that is gone does not get it.
        unsafe {
            let _ = PostMessageW(Some(HWND(hwnd as _)), WM_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Có bản đang chạy thì nhờ nó hiện lại pet; trả `true` nếu đã gửi được.
pub fn signal_running() -> bool {
    // SAFETY: looks for a window by a constant name and posts a message to it.
    unsafe {
        match FindWindowW(CLASS, PCWSTR::null()) {
            Ok(hwnd) if !hwnd.is_invalid() => PostMessageW(Some(hwnd), show_message(), WPARAM(0), LPARAM(0)).is_ok(),
            _ => false,
        }
    }
}

/// Passes `news` on to the copy that is running, from the process a hook has started.
pub fn tell_running(news: &News) -> bool {
    let Ok(text) = serde_json::to_vec(news) else {
        return false;
    };
    let data = COPYDATASTRUCT {
        dwData: AI_NEWS,
        cbData: text.len() as u32,
        lpData: text.as_ptr() as *mut _,
    };
    // SAFETY: looks for a window by a constant name; `data` and `text` outlive the call, which waits for the answer and
    // of which Windows copies the bytes into the other process.
    unsafe {
        match FindWindowW(CLASS, PCWSTR::null()) {
            Ok(hwnd) if !hwnd.is_invalid() => {
                let to = LPARAM(&raw const data as isize);
                SendMessageTimeoutW(hwnd, WM_COPYDATA, WPARAM(0), to, SMTO_ABORTIFHUNG, TELL_TIMEOUT, None).0 != 0
            }
            _ => false,
        }
    }
}

/// The news in a `WM_COPYDATA`. Any program can send one: whatever does not look like news is dropped.
///
/// # Safety
/// `lparam` is the one of a `WM_COPYDATA` that is being handled.
unsafe fn read_news(lparam: LPARAM) -> Option<News> {
    // SAFETY: Windows passes a `COPYDATASTRUCT` with its own copy of `cbData` bytes, until the message is answered.
    let bytes = unsafe {
        let data = (lparam.0 as *const COPYDATASTRUCT).as_ref()?;
        let size = data.cbData as usize;
        if data.dwData != AI_NEWS || data.lpData.is_null() || size > AI_NEWS_MAX {
            return None;
        }
        std::slice::from_raw_parts(data.lpData.cast::<u8>(), size)
    };
    serde_json::from_slice(bytes).ok().map(News::checked)
}

/// Tạo overlay (ẩn, chuột đi xuyên sẵn) ở `rect` (pixel vật lý, toạ độ desktop).
pub fn create(rect: PhysicalRect) -> Result<HWND> {
    // SAFETY: `class` outlives the call that copies it, its name is a constant that ends in 0, and `window_proc` is
    // there as long as the program.
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            bail!("RegisterClassExW: {}", windows::core::Error::from_thread());
        }
        let style = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST
            | WS_EX_NOACTIVATE
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT;
        let hwnd = CreateWindowExW(
            style,
            CLASS,
            w!("TinyWorld"),
            WS_POPUP,
            rect.x,
            rect.y,
            rect.width as i32,
            rect.height as i32,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        // Cửa sổ layered chưa đặt độ mờ thì không hiện gì.
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        HWND_VALUE.store(hwnd.0 as isize, Ordering::Relaxed);
        Ok(hwnd)
    }
}

/// Đặt cửa sổ đúng chỗ, đúng cỡ (pixel vật lý).
pub fn place(hwnd: HWND, rect: PhysicalRect) {
    // SAFETY: only moves a window; Windows checks the handle.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            rect.x,
            rect.y,
            rect.width as i32,
            rect.height as i32,
            SWP_NOACTIVATE,
        );
    }
}

/// Brings the overlay back above all plain windows. Windows can leave it below them while it is still marked to stay on
/// top, and some of its own windows with it. Files let go over a pet would then end up in the window in front. Any thread
/// may call this.
pub fn stay_on_top() {
    const MOST: usize = 2000;
    let hwnd = HWND(HWND_VALUE.load(Ordering::Relaxed) as _);
    // SAFETY: only asks about windows, one that is gone by now is refused, and moves our own without waiting for its thread.
    unsafe {
        if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() {
            return;
        }
        let above = std::iter::successors(GetWindow(hwnd, GW_HWNDPREV).ok(), |&w| GetWindow(w, GW_HWNDPREV).ok());
        let is_plain = |w: &HWND| {
            IsWindowVisible(*w).as_bool() && GetWindowLongPtrW(*w, GWL_EXSTYLE) & WS_EX_TOPMOST.0 as isize == 0
        };
        let Some(plain) = above.take(MOST).find(is_plain) else {
            return;
        };
        let mut class = [0; 64];
        let length = usize::try_from(GetClassNameW(plain, &mut class)).unwrap_or(0);
        log!("The overlay was below {}", String::from_utf16_lossy(&class[..length]));
        let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_ASYNCWINDOWPOS;
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
    }
}

pub fn set_visible(hwnd: HWND, visible: bool) {
    // SAFETY: only shows or hides a window; Windows checks the handle.
    unsafe {
        let _ = ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}

/// Leaves the overlay out of what others get to see of the screen, such as in a meeting. The user still sees it. Windows
/// can do so since `UNSEEN_BUILD`; before that the overlay stays as it is.
pub fn set_unseen(hwnd: HWND, unseen: bool) {
    UNSEEN.store(unseen, Ordering::Relaxed);
    keep_unseen(hwnd);
}

pub fn is_unseen() -> bool {
    UNSEEN.load(Ordering::Relaxed)
}

/// Makes `hwnd`, a window of this program, follow `set_unseen`.
pub fn keep_unseen(hwnd: HWND) {
    if is_unseen() && tinyworld_backend::shell::windows_build() < UNSEEN_BUILD {
        log!("This version of Windows cannot hide the overlay from others");
        return;
    }
    let affinity = if is_unseen() { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
    // SAFETY: only changes how our own window is captured.
    if let Err(e) = unsafe { SetWindowDisplayAffinity(hwnd, affinity) } {
        log!("Could not change whether others see the overlay: {e}");
    }
}

/// `true`: chuột đi xuyên overlay xuống app bên dưới.
pub fn set_click_through(hwnd: HWND, enabled: bool) {
    // SAFETY: only changes the style of a window, which is not a pointer; Windows checks the handle.
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let flag = WS_EX_TRANSPARENT.0 as isize;
        let next = if enabled { style | flag } else { style & !flag };
        if next != style {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
}

/// Changes the pointer as soon as the hit test finds something else; only touches it while the overlay takes the mouse.
pub fn set_look(hwnd: HWND, look: Look) {
    if LOOK.swap(look as u8, Ordering::Relaxed) == look as u8 {
        return;
    }
    let mut point = POINT::default();
    // SAFETY: `point` has room for the answer, and the rest only asks what is there.
    unsafe {
        if GetCursorPos(&mut point).is_ok() && WindowFromPoint(point) == hwnd {
            apply_look();
        }
    }
}

/// The pointer that `set_look` was told; for any thread.
pub fn apply_look() {
    let icon = match LOOK.load(Ordering::Relaxed) {
        look if look == Look::Hand as u8 => IDC_HAND,
        look if look == Look::Move as u8 => IDC_SIZEALL,
        _ => IDC_ARROW,
    };
    // SAFETY: the pointers of Windows are shared: loading one takes no memory to give back.
    unsafe {
        if let Ok(cursor) = LoadCursorW(None, icon) {
            SetCursor(Some(cursor));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

fn send(events: &[(MOUSE_EVENT_FLAGS, i32)]) {
    let events: Vec<INPUT> = (events.iter())
        .map(|&(flags, data)| INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dwFlags: flags,
                    mouseData: data as u32,
                    ..Default::default()
                },
            },
        })
        .collect();
    // SAFETY: sends the events of the list, whose size is the one Windows expects.
    unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
}

/// Clicks where the pointer is, for whatever window takes it there now.
pub fn click(button: Button) {
    // Events are about the buttons of the mouse, which the user may have swapped.
    // SAFETY: only reads a setting.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let (down, up) = match button {
        Button::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        button if (button == Button::Right) != swapped => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        _ => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
    };
    send(&[(down, 0), (up, 0)]);
}

/// Turns the wheel there.
pub fn turn_wheel(delta: i32) {
    send(&[(MOUSEEVENTF_WHEEL, delta)]);
}

thread_local! {
    /// The right or the middle button is down on the overlay, which holds the mouse for it.
    static OTHER_HELD: Cell<bool> = const { Cell::new(false) };
    static WHEEL_HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
}

/// `SPI_GETMOUSEWHEELROUTING` và giá trị "lăn chuột vào cửa sổ dưới con trỏ" (cài đặt "Scroll inactive windows when I
/// hover over them" của Windows 10/11 đang bật).
const SPI_GETMOUSEWHEELROUTING: u32 = 0x201C;
const MOUSEWHEEL_ROUTING_MOUSE_POS: u32 = 2;

/// Con trỏ nằm trên tờ ghi chú dán (`true`) thì lăn chuột phải tới overlay để cuộn tờ. Windows bật "Scroll inactive
/// windows" thì tự gửi `WM_MOUSEWHEEL` tới overlay; tắt thì nó gửi cho cửa sổ đang có focus, nên lúc đó mới đặt hook chuột
/// cấp thấp, chỉ bắt lăn chuột, và gỡ ngay khi con trỏ rời tờ giấy.
pub fn set_wheel_hook(over_sticky: bool) {
    let hooked = WHEEL_HOOK.with(Cell::get);
    if over_sticky == hooked.is_some() {
        return;
    }
    // SAFETY: `routing` is the `u32` this setting writes. `wheel_hook` is there as long as the program and runs on this
    // thread, and the hook is taken off once.
    unsafe {
        if let Some(hook) = hooked {
            let _ = UnhookWindowsHookEx(hook);
            WHEEL_HOOK.with(|cell| cell.set(None));
            return;
        }
        let mut routing = 0u32;
        let read = SystemParametersInfoW(
            SYSTEM_PARAMETERS_INFO_ACTION(SPI_GETMOUSEWHEELROUTING),
            0,
            Some((&mut routing as *mut u32).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
        if read.is_ok() && routing == MOUSEWHEEL_ROUTING_MOUSE_POS {
            return;
        }
        let module = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
        if let Ok(hook) = SetWindowsHookExW(WH_MOUSE_LL, Some(wheel_hook), module, 0) {
            WHEEL_HOOK.with(|cell| cell.set(Some(hook)));
        }
    }
}

/// Lăn chuột lúc con trỏ trên tờ dán: đưa cho vòng lặp chính, không cho cửa sổ đang có focus cuộn theo.
unsafe extern "system" fn wheel_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam.0 as u32 == WM_MOUSEWHEEL {
        // SAFETY: with this code and message Windows passes a `MSLLHOOKSTRUCT` that lives until the hook returns.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let delta = i32::from((info.mouseData >> 16) as u16 as i16);
        EVENTS.with(|input| input.borrow_mut().push(Input::Wheel { delta }));
        return LRESULT(1);
    }
    // SAFETY: passes on what Windows gave to this hook.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// Giữ chuột (nhận cả khi con trỏ ra ngoài overlay) hoặc thả.
pub fn capture(hwnd: HWND, held: bool) {
    // SAFETY: only takes or lets go of the mouse; Windows checks the handle.
    unsafe {
        if held {
            SetCapture(hwnd);
        } else {
            let _ = ReleaseCapture();
        }
    }
}

fn point(lparam: LPARAM) -> (i32, i32) {
    let value = lparam.0 as u32;
    (
        i32::from((value & 0xffff) as u16 as i16),
        i32::from((value >> 16) as u16 as i16),
    )
}

/// Passes a mouse message of `from`, a window beside the overlay, on to the overlay, with its place there.
pub fn hand_on(from: HWND, msg: u32, lparam: LPARAM) {
    let (x, y) = point(lparam);
    let mut at = [POINT { x, y }];
    let overlay = HWND(HWND_VALUE.load(Ordering::Relaxed) as _);
    // SAFETY: `at` holds the one point; an overlay that is gone gets nothing.
    unsafe {
        MapWindowPoints(Some(from), Some(overlay), &mut at);
        let packed = (at[0].y as u16 as u32) << 16 | at[0].x as u16 as u32;
        let _ = PostMessageW(Some(overlay), msg, WPARAM(0), LPARAM(packed as isize));
    }
}

/// The window `by` (in `lparam`) took the mouse from a window beside the overlay.
pub fn lost_mouse(by: LPARAM) {
    let overlay = HWND(HWND_VALUE.load(Ordering::Relaxed) as _);
    // SAFETY: only posts a message.
    unsafe {
        let _ = PostMessageW(Some(overlay), WM_CAPTURECHANGED, WPARAM(0), by);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let push = |event| EVENTS.with(|input| input.borrow_mut().push(event));
    // SAFETY: only reads the time of the message being handled.
    let time = || unsafe { GetMessageTime() } as u32;
    match msg {
        WM_SETCURSOR if lparam.0 as u16 == HTCLIENT as u16 && LOOK.load(Ordering::Relaxed) != Look::Arrow as u8 => {
            apply_look();
            LRESULT(1)
        }
        // Bấm vào pet không cướp focus của app đang dùng.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            let (x, y) = point(lparam);
            push(Input::Down { x, y, time: time() });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = point(lparam);
            push(Input::Move { x, y, time: time() });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = point(lparam);
            push(Input::Up { x, y, time: time() });
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            // Cửa sổ khác lấy mất quyền giữ chuột (tự thả bằng `capture(false)` thì `lparam` là 0).
            if lparam.0 != 0 && lparam.0 != hwnd.0 as isize {
                push(Input::Cancel);
            }
            LRESULT(0)
        }
        // The button comes up here too, even if the overlay lets the mouse through by then.
        WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            // SAFETY: this thread made the window; a drag with the left button keeps the mouse.
            if unsafe { GetCapture() }.is_invalid() {
                OTHER_HELD.with(|held| held.set(true));
                capture(hwnd, true);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP | WM_MBUTTONUP => {
            if OTHER_HELD.with(|held| held.replace(false)) {
                capture(hwnd, false);
            }
            let (x, y) = point(lparam);
            push(if msg == WM_RBUTTONUP {
                Input::Context { x, y }
            } else {
                Input::Middle { x, y }
            });
            LRESULT(0)
        }
        // Chỉ tới được khi overlay đang nhận chuột (con trỏ trên tờ ghi chú dán, pet...); toạ độ kèm theo là của màn hình
        // nên lấy chỗ con trỏ đã biết.
        WM_MOUSEWHEEL => {
            push(Input::Wheel {
                delta: i32::from((wparam.0 >> 16) as u16 as i16),
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            push(Input::Display);
            // SAFETY: passes on what Windows gave to this procedure.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_HOTKEY => {
            push(Input::QuickKey);
            LRESULT(0)
        }
        WM_COPYDATA => {
            // SAFETY: `lparam` is the one of this message.
            let news = unsafe { read_news(lparam) };
            let known = news.is_some();
            NEWS.with(|list| list.borrow_mut().extend(news));
            LRESULT(known.into())
        }
        WM_WAKE => LRESULT(0),
        WM_DESTROY => {
            // SAFETY: takes a plain value.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ if msg == show_message() => {
            push(Input::Show);
            LRESULT(0)
        }
        // SAFETY: passes on what Windows gave to this procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
