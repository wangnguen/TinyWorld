//! Nhạc, video đang phát trên máy qua bộ điều khiển media của Windows (GSMTC, như phím media trên bàn phím): YouTube
//! trên trình duyệt, Spotify, app nghe nhạc. Đọc tên bài, trạng thái, thời gian; phát, dừng, chuyển bài, tua; chỉnh âm
//! lượng của riêng app đang phát (Core Audio, cả trình duyệt chứ không riêng một tab).
//!
//! Trình duyệt không báo vị trí liên tục, chỉ báo lúc có sự kiện (phát, dừng, tua): vị trí lúc này tính bằng
//! `NowPlaying::position_at`. Có trình duyệt (Brave) không cho chuyển bài qua Windows dù đang mở playlist YouTube; tua
//! thì cho, nên bài tiếp là tua tới sát cuối bài để YouTube tự sang bài kế (`next_plan`), bài trước là phát lại từ đầu.

use serde::Serialize;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Tua tới cách cuối bài chừng này giây để YouTube tự sang bài kế (thử trên Brave: 1,5 giây là đủ).
pub const SKIP_LEAD: f64 = 1.5;

/// Bài đang phát, như Windows báo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    /// Mã app của Windows: `brave.exe`, `Chrome`, `MSEdge`, `Spotify.exe`...
    pub app: String,
    pub title: String,
    pub artist: String,
    pub playing: bool,
    /// Độ dài bài (giây), 0 nếu app không báo.
    pub duration: f64,
    /// Vị trí (giây) ở lúc `updated_ms`.
    pub position: f64,
    /// Lúc app báo vị trí (Unix ms).
    pub updated_ms: i64,
    pub rate: f64,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
}

impl NowPlaying {
    /// Vị trí (giây) ở lúc `now_ms`: đang phát thì cộng thêm thời gian đã trôi từ lần báo cuối, kẹp trong độ dài bài.
    pub fn position_at(&self, now_ms: i64) -> f64 {
        let elapsed = if self.playing {
            (now_ms - self.updated_ms).max(0) as f64 / 1000.0 * self.rate
        } else {
            0.0
        };
        let position = (self.position + elapsed).max(0.0);
        if self.duration > 0.0 {
            position.min(self.duration)
        } else {
            position
        }
    }
}

/// Giờ hiện tại (Unix ms), cùng mốc với `NowPlaying::updated_ms`.
pub fn unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Lệnh cho app đang phát.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Control {
    PlayPause,
    Next,
    Prev,
    /// Tua tới giây này.
    Seek(f64),
}

/// Lệnh không làm được.
#[derive(Debug, Clone, PartialEq)]
pub enum ControlError {
    /// Không có app nào đang phát.
    NoPlayer,
    /// App (mã app của Windows) không cho làm lệnh này.
    Refused(String),
}

/// Cách làm một lệnh chuyển bài.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Plan {
    /// Gọi thẳng lệnh của Windows (app cho phép).
    Command,
    /// Tua tới giây này.
    SeekTo(f64),
    /// App không cho làm.
    Refused,
}

/// Bài tiếp: app cho thì gọi lệnh, không thì tua tới sát cuối bài (playlist YouTube tự sang bài kế).
pub fn next_plan(now: &NowPlaying) -> Plan {
    if now.can_next {
        Plan::Command
    } else if now.can_seek && now.duration > SKIP_LEAD * 2.0 {
        Plan::SeekTo(now.duration - SKIP_LEAD)
    } else {
        Plan::Refused
    }
}

/// Bài trước: app cho thì gọi lệnh, không thì phát lại từ đầu bài.
pub fn prev_plan(now: &NowPlaying) -> Plan {
    if now.can_prev {
        Plan::Command
    } else if now.can_seek {
        Plan::SeekTo(0.0)
    } else {
        Plan::Refused
    }
}

/// Tên app từ mã app của Windows: "Spotify.exe" thành "Spotify", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"
/// thành "ZuneMusic", "Chrome" giữ nguyên.
pub fn app_name(id: &str) -> String {
    let last = id.rsplit(['\\', '!']).next().unwrap_or(id);
    let base = last
        .strip_suffix(".exe")
        .or_else(|| last.strip_suffix(".EXE"))
        .unwrap_or(last);
    let base = base.rsplit('.').next().unwrap_or(base);
    if base.is_empty() {
        id.to_owned()
    } else {
        base.to_owned()
    }
}

/// Mã app của Windows và tên file chạy của một tiến trình có phải cùng một app không ("brave.exe" với
/// `C:\...\brave.exe`, "MSEdge" với `msedge.exe`, "Chrome" với `chrome.exe`).
pub fn same_app(app: &str, exe_path: &str) -> bool {
    let exe = exe_path.rsplit(['\\', '/']).next().unwrap_or(exe_path);
    let exe = exe
        .strip_suffix(".exe")
        .or_else(|| exe.strip_suffix(".EXE"))
        .unwrap_or(exe);
    !exe.is_empty() && app_name(app).eq_ignore_ascii_case(exe)
}

/// Độ to (0–1) của app đang phát, luồng nền đọc (`meter`): góc nhạc cho nốt nhạc bay nhiều ít, pet nhún theo. Chỉ đọc
/// khi có app để nghe (`Meter::watch`), không thì luồng ngủ. Chỉ đọc mức tiếng Windows tính sẵn, không thu âm thanh.
#[derive(Default)]
pub struct Meter {
    level: AtomicU32,
    app: Mutex<Option<String>>,
}

impl Meter {
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    /// Nghe app `app` (mã app của Windows); `None`: thôi nghe (góc nhạc ẩn).
    pub fn watch(&self, app: Option<&str>) {
        let mut current = self.app.lock().unwrap_or_else(PoisonError::into_inner);
        if current.as_deref() != app {
            *current = app.map(str::to_owned);
        }
    }

    fn app(&self) -> Option<String> {
        self.app.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_level(&self, level: f32) {
        self.level.store(level.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}

/// Tạo `Meter` và luồng đọc độ to cho nó.
pub fn meter() -> Arc<Meter> {
    let meter = Arc::new(Meter::default());
    #[cfg(windows)]
    imp::spawn_meter(meter.clone());
    meter
}

#[cfg(windows)]
pub use imp::{app_volume, control, set_app_volume, spawn, tab_titles};

#[cfg(not(windows))]
pub fn tab_titles(_app: &str) -> Vec<String> {
    Vec::new()
}
#[cfg(not(windows))]
pub fn spawn(_on_change: impl Fn(Option<NowPlaying>) + Send + 'static) {}
#[cfg(not(windows))]
pub fn control(_app: Option<&str>, _control: Control) -> Result<NowPlaying, ControlError> {
    Err(ControlError::NoPlayer)
}
#[cfg(not(windows))]
pub fn app_volume(_app: &str) -> Option<f32> {
    None
}
#[cfg(not(windows))]
pub fn set_app_volume(_app: &str, _level: f32) -> bool {
    false
}

#[cfg(windows)]
mod imp {
    use super::{next_plan, prev_plan, same_app, Control, ControlError, NowPlaying, Plan};
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::time::Duration;
    use windows::core::Interface;
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Sessions,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
        MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

    /// Không có sự kiện nào thì cứ chừng này đọc lại một lần, phòng khi sót sự kiện.
    const SAFETY: Duration = Duration::from_secs(5);
    /// Nhận sự kiện xong chờ chừng này cho hết loạt rồi mới đọc (đổi bài báo liền mấy sự kiện).
    const SETTLE: Duration = Duration::from_millis(150);
    /// Không lấy được bộ điều khiển media thì chừng này sau thử lại.
    const RETRY: Duration = Duration::from_secs(30);
    /// Chuyển bài xong đọc lại tên bài tối đa chừng này lần, mỗi lần cách `SETTLE` (khoảng 9 giây: tua tới cuối bài
    /// thì YouTube phải phát hết đoạn cuối rồi tải bài kế, thử trên Brave mất hơn 4,5 giây).
    const TRACK_WAIT_STEPS: u32 = 60;
    /// Mốc 1601-01-01 của `DateTime` (đơn vị 100 ns) tính theo Unix ms.
    const EPOCH_1601_MS: i64 = 11_644_473_600_000;

    /// Sự kiện báo về luồng theo dõi: danh sách app đang phát đổi (phải đăng ký lại), hay chỉ cần đọc lại.
    enum Wake {
        Sessions,
        Changed,
    }

    /// Theo dõi bài đang phát ở luồng riêng; mỗi lần đổi gọi `on_change` (`None`: không có gì đang phát).
    pub fn spawn(on_change: impl Fn(Option<NowPlaying>) + Send + 'static) {
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            loop {
                if let Err(e) = watch(&on_change) {
                    log!("Không theo dõi được nhạc đang phát: {e}");
                }
                std::thread::sleep(RETRY);
            }
        });
    }

    fn watch(on_change: &impl Fn(Option<NowPlaying>)) -> windows::core::Result<()> {
        let manager = Sessions::RequestAsync()?.join()?;
        let (tx, rx) = mpsc::channel();
        let sessions_tx = tx.clone();
        manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = sessions_tx.send(Wake::Sessions);
            Ok(())
        }))?;
        let current_tx = tx.clone();
        manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = current_tx.send(Wake::Changed);
            Ok(())
        }))?;
        let mut subscribed = subscribe(&manager, &tx, Vec::new());
        let mut last: Option<Option<NowPlaying>> = None;
        loop {
            let now = pick(&manager);
            if last.as_ref() != Some(&now) {
                on_change(now.clone());
                last = Some(now);
            }
            let mut resubscribe = false;
            match rx.recv_timeout(SAFETY) {
                Ok(wake) => {
                    resubscribe |= matches!(wake, Wake::Sessions);
                    std::thread::sleep(SETTLE);
                    while let Ok(wake) = rx.try_recv() {
                        resubscribe |= matches!(wake, Wake::Sessions);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
            if resubscribe {
                subscribed = subscribe(&manager, &tx, subscribed);
            }
        }
    }

    /// Bỏ đăng ký các app cũ, đăng ký sự kiện (tên bài, trạng thái, thời gian) của mọi app đang có.
    fn subscribe(
        manager: &Sessions,
        tx: &mpsc::Sender<Wake>,
        old: Vec<(Session, [i64; 3])>,
    ) -> Vec<(Session, [i64; 3])> {
        for (session, [a, b, c]) in old {
            let _ = session.RemoveMediaPropertiesChanged(a);
            let _ = session.RemovePlaybackInfoChanged(b);
            let _ = session.RemoveTimelinePropertiesChanged(c);
        }
        let Ok(sessions) = manager.GetSessions() else {
            return Vec::new();
        };
        sessions
            .into_iter()
            .filter_map(|session| {
                let (t1, t2, t3) = (tx.clone(), tx.clone(), tx.clone());
                let a = session
                    .MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = t1.send(Wake::Changed);
                        Ok(())
                    }))
                    .ok()?;
                let b = session
                    .PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = t2.send(Wake::Changed);
                        Ok(())
                    }))
                    .ok()?;
                let c = session
                    .TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = t3.send(Wake::Changed);
                        Ok(())
                    }))
                    .ok()?;
                Some((session, [a, b, c]))
            })
            .collect()
    }

    /// App nên theo: app đang phát (ưu tiên app Windows đang chọn), không có thì app Windows đang chọn.
    fn pick(manager: &Sessions) -> Option<NowPlaying> {
        let current = manager.GetCurrentSession().ok();
        let current_id = current.as_ref().and_then(|s| s.SourceAppUserModelId().ok());
        let mut playing = Vec::new();
        if let Ok(sessions) = manager.GetSessions() {
            for session in sessions {
                if let Some(now) = read(&session) {
                    if now.playing {
                        playing.push((session.SourceAppUserModelId().ok() == current_id, now));
                    }
                }
            }
        }
        if let Some(index) = playing.iter().position(|(is_current, _)| *is_current) {
            return Some(playing.swap_remove(index).1);
        }
        if let Some((_, now)) = playing.into_iter().next() {
            return Some(now);
        }
        current.as_ref().and_then(read)
    }

    fn read(session: &Session) -> Option<NowPlaying> {
        let app = session.SourceAppUserModelId().ok()?.to_string();
        let info = session.GetPlaybackInfo().ok()?;
        let status = info.PlaybackStatus().ok()?;
        if status == Status::Closed {
            return None;
        }
        let properties = session.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
        let title = properties.Title().map(|t| t.to_string()).unwrap_or_default();
        if title.trim().is_empty() {
            return None;
        }
        let artist = properties.Artist().map(|t| t.to_string()).unwrap_or_default();
        let controls = info.Controls().ok()?;
        let playing = status == Status::Playing;
        let rate = info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0);
        let (mut duration, mut position, mut updated_ms) = (0.0, 0.0, super::unix_ms());
        if let Ok(timeline) = session.GetTimelineProperties() {
            let seconds = |span: windows::Foundation::TimeSpan| span.Duration as f64 / 1e7;
            let start = timeline.StartTime().map(seconds).unwrap_or(0.0);
            duration = (timeline.EndTime().map(seconds).unwrap_or(0.0) - start).max(0.0);
            position = (timeline.Position().map(seconds).unwrap_or(0.0) - start).max(0.0);
            if let Ok(time) = timeline.LastUpdatedTime() {
                if time.UniversalTime > 0 {
                    updated_ms = time.UniversalTime / 10_000 - EPOCH_1601_MS;
                }
            }
        }
        Some(NowPlaying {
            app,
            title,
            artist,
            playing,
            duration,
            position,
            updated_ms,
            rate: if rate > 0.0 { rate } else { 1.0 },
            can_next: controls.IsNextEnabled().unwrap_or(false),
            can_prev: controls.IsPreviousEnabled().unwrap_or(false),
            can_seek: controls.IsPlaybackPositionEnabled().unwrap_or(false),
        })
    }

    /// Làm `control` cho app `app` (`None`: app Windows đang chọn). Trả về bài đang phát sau lệnh. Chờ COM, WinRT: gọi
    /// ở luồng nền.
    pub fn control(app: Option<&str>, control: Control) -> Result<NowPlaying, ControlError> {
        let none = || ControlError::NoPlayer;
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let manager = Sessions::RequestAsync().and_then(|r| r.join()).map_err(|_| none())?;
        let session = match app {
            Some(app) => manager
                .GetSessions()
                .map_err(|_| none())?
                .into_iter()
                .find(|s| s.SourceAppUserModelId().is_ok_and(|id| id == app))
                .ok_or_else(none)?,
            None => manager.GetCurrentSession().map_err(|_| none())?,
        };
        let now = read(&session).ok_or_else(none)?;
        let refused = || ControlError::Refused(now.app.clone());
        let plan = match control {
            Control::PlayPause => Plan::Command,
            Control::Next => next_plan(&now),
            Control::Prev => prev_plan(&now),
            Control::Seek(seconds) if now.can_seek => Plan::SeekTo(seconds.clamp(0.0, now.duration.max(0.0))),
            Control::Seek(_) => Plan::Refused,
        };
        let request = match (control, plan) {
            (_, Plan::Refused) => return Err(refused()),
            (_, Plan::SeekTo(seconds)) => session.TryChangePlaybackPositionAsync((seconds * 1e7) as i64),
            (Control::Next, Plan::Command) => session.TrySkipNextAsync(),
            (Control::Prev, Plan::Command) => session.TrySkipPreviousAsync(),
            _ => session.TryTogglePlayPauseAsync(),
        };
        if !request.and_then(|r| r.join()).unwrap_or(false) {
            return Err(refused());
        }
        if !matches!(control, Control::Next | Control::Prev) {
            // App cập nhật trạng thái, vị trí chậm một chút.
            std::thread::sleep(SETTLE * 2);
            return Ok(read(&session).unwrap_or(now));
        }
        // Chuyển bài: chờ app báo tên bài mới (trình duyệt có khi mất vài giây, tua tới cuối bài còn phải chờ hết bài).
        for _ in 0..TRACK_WAIT_STEPS {
            std::thread::sleep(SETTLE);
            if let Some(next) = read(&session).filter(|next| next.title != now.title) {
                return Ok(next);
            }
        }
        Ok(read(&session).unwrap_or(now))
    }

    /// Âm lượng (0–1) của app `app` (mọi luồng âm thanh của nó trên loa mặc định), `None` nếu nó không phát tiếng.
    pub fn app_volume(app: &str) -> Option<f32> {
        volumes(app)
            .ok()?
            .first()
            .and_then(|v| unsafe { v.GetMasterVolume() }.ok())
    }

    /// Đặt âm lượng (0–1) cho mọi luồng âm thanh của app `app`. Trả về có đặt được không.
    pub fn set_app_volume(app: &str, level: f32) -> bool {
        let Ok(list) = volumes(app) else { return false };
        let level = level.clamp(0.0, 1.0);
        let mut done = false;
        for volume in list {
            done |= unsafe { volume.SetMasterVolume(level, std::ptr::null()) }.is_ok();
        }
        done
    }

    fn volumes(app: &str) -> windows::core::Result<Vec<ISimpleAudioVolume>> {
        sessions_of(app)?
            .iter()
            .map(|s| s.cast::<ISimpleAudioVolume>())
            .collect()
    }

    /// Các luồng âm thanh của app `app` trên loa mặc định (trình duyệt có thể có vài luồng).
    fn sessions_of(app: &str) -> windows::core::Result<Vec<IAudioSessionControl2>> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let manager: IAudioSessionManager2 = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)?
                .Activate(CLSCTX_ALL, None)?;
            let list = manager.GetSessionEnumerator()?;
            let mut found = Vec::new();
            for i in 0..list.GetCount()? {
                let control: IAudioSessionControl2 = list.GetSession(i)?.cast()?;
                let Ok(pid) = control.GetProcessId() else { continue };
                if pid != 0 && exe_path(pid).is_some_and(|path| same_app(app, &path)) {
                    found.push(control);
                }
            }
            Ok(found)
        }
    }

    /// Đọc độ to mỗi `METER_TICK` lúc có app để nghe; danh sách luồng âm thanh của app làm mới mỗi `METER_REFRESH`
    /// (trình duyệt mở tab mới là luồng mới).
    pub fn spawn_meter(meter: std::sync::Arc<super::Meter>) {
        const METER_TICK: Duration = Duration::from_millis(50);
        const METER_IDLE: Duration = Duration::from_millis(300);
        const METER_REFRESH: Duration = Duration::from_secs(2);
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let mut watching: Option<String> = None;
            let mut meters: Vec<IAudioMeterInformation> = Vec::new();
            let mut refreshed = std::time::Instant::now();
            loop {
                let Some(app) = meter.app() else {
                    meter.set_level(0.0);
                    meters.clear();
                    watching = None;
                    std::thread::sleep(METER_IDLE);
                    continue;
                };
                if watching.as_deref() != Some(app.as_str()) || refreshed.elapsed() >= METER_REFRESH {
                    meters = sessions_of(&app)
                        .map(|list| {
                            list.iter()
                                .filter_map(|s| s.cast::<IAudioMeterInformation>().ok())
                                .collect()
                        })
                        .unwrap_or_default();
                    watching = Some(app);
                    refreshed = std::time::Instant::now();
                }
                let peak = meters
                    .iter()
                    .filter_map(|m| m.GetPeakValue().ok())
                    .fold(0.0f32, f32::max);
                meter.set_level(peak);
                std::thread::sleep(METER_TICK);
            }
        });
    }

    /// Tên các tab trong các cửa sổ trình duyệt Chromium (Edge, Chrome, Brave...) của app `app`, qua UI Automation. Tab
    /// chỉ có ở cây gốc (raw view), không vào nội dung trang (`Document`). Mất vài chục tới vài trăm ms: gọi ở luồng nền.
    pub fn tab_titles(app: &str) -> Vec<String> {
        use windows::Win32::System::Com::CLSCTX_INPROC_SERVER;
        use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Children};
        let mut tabs = Vec::new();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let Ok(uia) = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER) else {
                return tabs;
            };
            let (Ok(root), Ok(walker), Ok(all)) =
                (uia.GetRootElement(), uia.RawViewWalker(), uia.CreateTrueCondition())
            else {
                return tabs;
            };
            let Ok(windows) = root.FindAll(TreeScope_Children, &all) else {
                return tabs;
            };
            for i in 0..windows.Length().unwrap_or(0) {
                let Ok(window) = windows.GetElement(i) else { continue };
                // Cửa sổ trình duyệt Chromium.
                if window
                    .CurrentClassName()
                    .is_ok_and(|class| class != "Chrome_WidgetWin_1")
                {
                    continue;
                }
                let pid = window.CurrentProcessId().unwrap_or(0) as u32;
                if pid != 0 && exe_path(pid).is_some_and(|path| same_app(app, &path)) {
                    collect_tabs(&walker, &window, 0, &mut tabs);
                }
            }
        }
        tabs
    }

    /// Tên các `TabItem` dưới `parent` (tối đa `TAB_DEPTH` tầng).
    unsafe fn collect_tabs(
        walker: &windows::Win32::UI::Accessibility::IUIAutomationTreeWalker,
        parent: &windows::Win32::UI::Accessibility::IUIAutomationElement,
        depth: u32,
        tabs: &mut Vec<String>,
    ) {
        use windows::Win32::UI::Accessibility::{UIA_DocumentControlTypeId, UIA_TabItemControlTypeId};
        const TAB_DEPTH: u32 = 14;
        if depth > TAB_DEPTH {
            return;
        }
        unsafe {
            let mut child = walker.GetFirstChildElement(parent).ok();
            while let Some(element) = child {
                let kind = element.CurrentControlType();
                if kind == Ok(UIA_TabItemControlTypeId) {
                    if let Ok(name) = element.CurrentName() {
                        tabs.push(name.to_string());
                    }
                } else if kind != Ok(UIA_DocumentControlTypeId) {
                    collect_tabs(walker, &element, depth + 1, tabs);
                }
                child = walker.GetNextSiblingElement(&element).ok();
            }
        }
    }

    /// Đường dẫn file chạy của tiến trình `pid`.
    fn exe_path(pid: u32) -> Option<String> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut buffer = [0u16; 1024];
            let mut len = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut len);
            CloseHandle(process);
            (ok != 0).then(|| String::from_utf16_lossy(&buffer[..len as usize]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cần trình duyệt đang mở: `cargo test -p tinyworld-backend doc_ten_tab -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn doc_ten_tab_trinh_duyet() {
        for app in ["MSEdge", "Chrome", "brave.exe"] {
            let start = std::time::Instant::now();
            let tabs = tab_titles(app);
            println!("{app}: {} tab, {:?}", tabs.len(), start.elapsed());
        }
    }

    fn song() -> NowPlaying {
        NowPlaying {
            app: "brave.exe".into(),
            title: "Bài".into(),
            artist: String::new(),
            playing: true,
            duration: 236.0,
            position: 55.0,
            updated_ms: 1_000_000,
            rate: 1.0,
            can_next: false,
            can_prev: false,
            can_seek: true,
        }
    }

    #[test]
    fn vi_tri_cong_thoi_gian_da_troi_khi_dang_phat() {
        let now = song();
        assert_eq!(now.position_at(1_010_000), 65.0);
        assert_eq!(now.position_at(999_000), 55.0);
        assert_eq!(now.position_at(9_000_000), 236.0);
        let paused = NowPlaying {
            playing: false,
            ..song()
        };
        assert_eq!(paused.position_at(1_010_000), 55.0);
        let fast = NowPlaying { rate: 2.0, ..song() };
        assert_eq!(fast.position_at(1_010_000), 75.0);
    }

    #[test]
    fn chuyen_bai_khi_app_khong_cho_thi_tua() {
        assert_eq!(next_plan(&song()), Plan::SeekTo(236.0 - SKIP_LEAD));
        assert_eq!(prev_plan(&song()), Plan::SeekTo(0.0));
        let edge = NowPlaying {
            can_next: true,
            can_prev: true,
            ..song()
        };
        assert_eq!(next_plan(&edge), Plan::Command);
        assert_eq!(prev_plan(&edge), Plan::Command);
        let locked = NowPlaying {
            can_seek: false,
            ..song()
        };
        assert_eq!(next_plan(&locked), Plan::Refused);
        assert_eq!(prev_plan(&locked), Plan::Refused);
        let unknown = NowPlaying {
            duration: 0.0,
            ..song()
        };
        assert_eq!(next_plan(&unknown), Plan::Refused);
    }

    #[test]
    fn ten_app_dang_phat() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("Chrome"), "Chrome");
        assert_eq!(
            app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "ZuneMusic"
        );
        assert_eq!(app_name(r"C:\Program Files\VLC\vlc.exe"), "vlc");
    }

    #[test]
    fn tien_trinh_cung_app() {
        assert!(same_app(
            "brave.exe",
            r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe"
        ));
        assert!(same_app(
            "MSEdge",
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"
        ));
        assert!(same_app(
            "Chrome",
            r"C:\Program Files\Google\Chrome\Application\chrome.exe"
        ));
        assert!(!same_app(
            "Chrome",
            r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe"
        ));
    }
}
