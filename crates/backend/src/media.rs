//! Nhạc, video đang phát trên máy qua bộ điều khiển media của Windows (GSMTC, như phím media trên bàn phím): YouTube
//! trên trình duyệt, Spotify, app nghe nhạc. Đọc tên bài, trạng thái, thời gian; phát, dừng, chuyển bài, tua; chỉnh âm
//! lượng của riêng app đang phát (Core Audio, cả trình duyệt chứ không riêng một tab).
//!
//! Trình duyệt không báo vị trí liên tục, chỉ báo lúc có sự kiện (phát, dừng, tua): vị trí lúc này tính bằng
//! `NowPlaying::position_at`. Có trình duyệt (Brave) không cho chuyển bài qua Windows dù đang mở playlist YouTube; tua
//! thì cho, nên bài tiếp là tua tới sát cuối bài để YouTube tự sang bài kế (`next_plan`), bài trước là phát lại từ đầu.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
pub use tinyworld_core::media::*;

/// Giờ hiện tại (Unix ms), cùng mốc với `NowPlaying::updated_ms`.
pub fn unix_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Tên app từ mã app của Windows: "Spotify.exe" thành "Spotify", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"
/// thành "ZuneMusic", "Chrome" giữ nguyên.
pub fn app_name(id: &str) -> String {
    let last = id.rsplit(['\\', '!']).next().unwrap_or(id);
    // Web apps installed from a browser: "Chrome._crx_abc" plays through Chrome.
    let last = last.split("._crx_").next().unwrap_or(last);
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
    use super::{
        Candidate, Control, ControlError, NowPlaying, Plan, best, next_plan, other_sounding_tab, prev_plan, same_app,
    };
    use std::collections::HashMap;
    use std::sync::mpsc::{self, RecvTimeoutError};
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session,
        GlobalSystemMediaTransportControlsSessionManager as Sessions,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
    use windows::Win32::Media::Audio::{
        AudioSessionStateActive, AudioSessionStateExpired, DEVICE_STATE_ACTIVE, IAudioSessionControl2,
        IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eRender,
    };
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::core::Interface;

    /// Không có sự kiện nào thì cứ chừng này đọc lại một lần, phòng khi sót sự kiện.
    const SAFETY: Duration = Duration::from_secs(5);
    /// Several apps could be the one playing: sound has no event, so listen again this often.
    const UNSURE: Duration = Duration::from_secs(2);
    /// Sound comes from a browser that reports a paused page: look for the other tab this often. Browsers keep marking a
    /// tab as sounding for about two seconds after it stops.
    const SUSPICIOUS: Duration = Duration::from_millis(700);
    /// An app counts as heard for this long, across quiet passages.
    const HEARD: Duration = Duration::from_secs(8);
    /// Peaks below this are silence.
    const SILENCE: f32 = 0.0001;
    /// Reading the tabs of a browser takes up to a few hundred ms.
    const TABS: Duration = Duration::from_secs(4);
    /// An app that does not answer within this time is skipped: a hung browser must not freeze the panel on an old song.
    const ANSWER: Duration = Duration::from_secs(3);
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

    /// Readies this thread for COM. One that already uses it in another way keeps that way, which does as well.
    fn init_com() {
        // SAFETY: passes no pointers. Nothing in the app ends COM on a thread, so what was made there stays usable.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    }

    /// Theo dõi bài đang phát ở luồng riêng; mỗi lần đổi gọi `on_change` (`None`: không có gì đang phát).
    pub fn spawn(on_change: impl Fn(Option<NowPlaying>) + Send + 'static) {
        std::thread::spawn(move || {
            init_com();
            loop {
                if let Err(e) = watch(&on_change) {
                    log!("Không theo dõi được nhạc đang phát: {e}");
                    // Nothing is known any more: do not keep showing the last song.
                    set_followed(None);
                    on_change(None);
                }
                std::thread::sleep(RETRY);
            }
        });
    }

    /// The result of `$op`, or an error when it takes longer than `ANSWER`.
    macro_rules! answer {
        ($op:expr) => {
            $op.and_then(|op| {
                let start = Instant::now();
                // 0 is `AsyncStatus::Started`.
                while op.Status()?.0 == 0 {
                    if start.elapsed() > ANSWER {
                        let _ = op.Cancel();
                        return Err(windows::Win32::Foundation::E_ABORT.into());
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                op.GetResults()
            })
        };
    }

    /// App and title of the session being followed, so that commands go to that one.
    static FOLLOWED: Mutex<Option<(String, String)>> = Mutex::new(None);

    fn followed() -> Option<(String, String)> {
        FOLLOWED.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_followed(session: Option<(String, String)>) {
        *FOLLOWED.lock().unwrap_or_else(PoisonError::into_inner) = session;
    }

    fn watch(on_change: &impl Fn(Option<NowPlaying>)) -> windows::core::Result<()> {
        let manager = answer!(Sessions::RequestAsync())?;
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
        let mut ears = Ears::default();
        loop {
            let now = ears.pick(&manager);
            if last.as_ref() != Some(&now) {
                on_change(now.clone());
                last = Some(now);
            }
            let mut resubscribe = false;
            match rx.recv_timeout(ears.again.unwrap_or(SAFETY)) {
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

    /// Chooses the session to follow (`best`) by listening to the apps.
    #[derive(Default)]
    struct Ears {
        /// When each app was last heard.
        heard: HashMap<String, Instant>,
        /// Last reading of the tabs: when, for which app and reported title, and the tab that sounds instead.
        tabs: Option<(Instant, String, String, Option<String>)>,
        /// The choice can change without an event from Windows: when to look again.
        again: Option<Duration>,
    }

    impl Ears {
        fn pick(&mut self, manager: &Sessions) -> Option<NowPlaying> {
            let current = manager
                .GetCurrentSession()
                .and_then(|s| s.SourceAppUserModelId())
                .map(|id| id.to_string())
                .ok();
            let mut found: Vec<NowPlaying> = manager
                .GetSessions()
                .map(|list| list.into_iter().filter_map(|s| read(&s)).collect())
                .unwrap_or_default();
            // Tests: follow one app only, whatever else plays on the computer.
            #[cfg(debug_assertions)]
            if let Ok(only) = std::env::var("TINYWORLD_MEDIA_APP") {
                found.retain(|now| now.app.eq_ignore_ascii_case(&only));
            }
            let before = followed().map(|(app, _)| app);
            let in_browser = |now: &NowPlaying| crate::playlist::is_browser(&now.app);
            let unsure = found.len() > 1 || found.iter().any(|now| !now.playing && in_browser(now));
            self.again = unsure.then_some(UNSURE);
            let mut sounding = Vec::new();
            if unsure {
                for now in &found {
                    if sounding.contains(&now.app) {
                        continue;
                    }
                    let (sound, muted) = listen(&now.app);
                    if sound {
                        sounding.push(now.app.clone());
                    }
                    // The user turned the followed app down to nothing: it is still the one to control.
                    if sound || (muted && before.as_ref() == Some(&now.app)) {
                        self.heard.insert(now.app.clone(), Instant::now());
                    }
                }
            }
            self.heard.retain(|_, at| at.elapsed() < HEARD);
            let candidates: Vec<Candidate> = found
                .iter()
                .map(|now| Candidate {
                    playing: now.playing,
                    heard: self.heard.contains_key(&now.app),
                    track: now.can_seek && now.duration > 0.0,
                    followed: before.as_ref() == Some(&now.app),
                    current: current.as_ref() == Some(&now.app),
                })
                .collect();
            let chosen = best(&candidates).map(|i| found.swap_remove(i));
            set_followed(chosen.as_ref().map(|now| (now.app.clone(), now.title.clone())));
            let now = chosen?;
            if !now.playing && in_browser(&now) && sounding.contains(&now.app) {
                let Some(title) = self.other_tab(&now) else {
                    self.again = Some(SUSPICIOUS);
                    return Some(now);
                };
                return Some(NowPlaying {
                    title,
                    artist: String::new(),
                    playing: true,
                    duration: 0.0,
                    position: 0.0,
                    // A fixed time: this value is compared to notice changes.
                    updated_ms: 0,
                    rate: 0.0,
                    can_next: false,
                    can_prev: false,
                    can_seek: false,
                    elsewhere: true,
                    app: now.app,
                });
            }
            Some(now)
        }

        /// The tab of the browser that sounds while Windows reports the paused `now`.
        fn other_tab(&mut self, now: &NowPlaying) -> Option<String> {
            if let Some((at, app, title, tab)) = &self.tabs
                && at.elapsed() < if tab.is_some() { TABS } else { SUSPICIOUS }
                && *app == now.app
                && *title == now.title
            {
                return tab.clone();
            }
            let tab = other_sounding_tab(&tab_titles(&now.app), &now.title);
            self.tabs = Some((Instant::now(), now.app.clone(), now.title.clone(), tab.clone()));
            tab
        }
    }

    /// Whether sound comes out of `app` right now, and whether its volume is at zero.
    fn listen(app: &str) -> (bool, bool) {
        const SAMPLES: u32 = 5;
        let Ok(sessions) = sessions_of(app) else {
            return (false, false);
        };
        let meters: Vec<IAudioMeterInformation> = sessions.iter().filter_map(|s| s.cast().ok()).collect();
        for i in 0..SAMPLES {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(40));
            }
            if meters
                .iter()
                // SAFETY: takes nothing and gives back a number.
                .any(|m| unsafe { m.GetPeakValue() }.is_ok_and(|peak| peak > SILENCE))
            {
                return (true, false);
            }
        }
        let muted = sessions
            .first()
            .and_then(|s| s.cast::<ISimpleAudioVolume>().ok())
            // SAFETY: takes nothing and gives back a number.
            .and_then(|v| unsafe { v.GetMasterVolume() }.ok())
            .is_some_and(|level| level <= 0.01);
        (false, muted)
    }

    fn read(session: &Session) -> Option<NowPlaying> {
        let app = session.SourceAppUserModelId().ok()?.to_string();
        let info = session.GetPlaybackInfo().ok()?;
        let status = info.PlaybackStatus().ok()?;
        if status == Status::Closed {
            return None;
        }
        let properties = answer!(session.TryGetMediaPropertiesAsync()).ok()?;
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
            if let Ok(time) = timeline.LastUpdatedTime()
                && time.UniversalTime > 0
            {
                updated_ms = time.UniversalTime / 10_000 - EPOCH_1601_MS;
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
            elsewhere: false,
        })
    }

    /// Does `control` on `app` (`None`: the followed app, else the one Windows picks) and returns what plays afterwards.
    /// Waits for COM and WinRT: call it on a background thread.
    pub fn control(app: Option<&str>, control: Control) -> Result<NowPlaying, ControlError> {
        let none = || ControlError::NoPlayer;
        init_com();
        let manager = answer!(Sessions::RequestAsync()).map_err(|_| none())?;
        let followed = followed();
        let wanted = app.or(followed.as_ref().map(|(app, _)| app.as_str()));
        let mut same: Vec<Session> = manager
            .GetSessions()
            .map_err(|_| none())?
            .into_iter()
            .filter(|s| wanted.is_some_and(|app| s.SourceAppUserModelId().is_ok_and(|id| id == app)))
            .collect();
        // Two windows of one browser with separate profiles share an app id: take the one on the panel.
        let shown = if same.len() > 1 {
            same.iter().position(|s| {
                read(s).is_some_and(|now| followed.as_ref().is_some_and(|(a, t)| *a == now.app && *t == now.title))
            })
        } else {
            None
        };
        let session = match app {
            _ if !same.is_empty() => same.swap_remove(shown.unwrap_or(0)),
            Some(_) => return Err(none()),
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
        if !answer!(request).unwrap_or(false) {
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

    /// Âm lượng (0–1) của app `app` (mọi luồng âm thanh của nó), `None` nếu nó không phát tiếng.
    pub fn app_volume(app: &str) -> Option<f32> {
        volumes(app)
            .ok()?
            .first()
            // SAFETY: takes nothing and gives back a number.
            .and_then(|v| unsafe { v.GetMasterVolume() }.ok())
    }

    /// Đặt âm lượng (0–1) cho mọi luồng âm thanh của app `app`. Trả về có đặt được không.
    pub fn set_app_volume(app: &str, level: f32) -> bool {
        let Ok(list) = volumes(app) else { return false };
        let level = level.clamp(0.0, 1.0);
        let mut done = false;
        for volume in list {
            // SAFETY: takes a level from 0 to 1; there may be no context.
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

    /// Audio sessions of `app` on every output in use (Windows can send one app to the headphones and the rest to the
    /// speakers), the ones making sound first. A browser can have several.
    fn sessions_of(app: &str) -> windows::core::Result<Vec<IAudioSessionControl2>> {
        init_com();
        // SAFETY: this thread is ready for COM (`init_com`), and every call gets an object that was just given back,
        // with a counted reference.
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let outputs = devices.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let mut found = Vec::new();
            for output in 0..outputs.GetCount()? {
                // One broken output does not hide the others.
                let Ok(list) = outputs
                    .Item(output)
                    .and_then(|device| device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None))
                    .and_then(|manager| manager.GetSessionEnumerator())
                else {
                    continue;
                };
                for i in 0..list.GetCount()? {
                    let control: IAudioSessionControl2 = list.GetSession(i)?.cast()?;
                    let Ok(pid) = control.GetProcessId() else { continue };
                    let state = control.GetState().unwrap_or(AudioSessionStateExpired);
                    if pid != 0
                        && state != AudioSessionStateExpired
                        && exe_path(pid).is_some_and(|path| same_app(app, &path))
                    {
                        found.push((state != AudioSessionStateActive, control));
                    }
                }
            }
            found.sort_by_key(|(idle, _)| *idle);
            Ok(found.into_iter().map(|(_, control)| control).collect())
        }
    }

    /// Đọc độ to mỗi `METER_TICK` lúc có app để nghe; danh sách luồng âm thanh của app làm mới mỗi `METER_REFRESH`
    /// (trình duyệt mở tab mới là luồng mới).
    pub fn spawn_meter(meter: std::sync::Arc<super::Meter>) {
        const METER_TICK: Duration = Duration::from_millis(50);
        const METER_IDLE: Duration = Duration::from_millis(300);
        const METER_REFRESH: Duration = Duration::from_secs(2);
        std::thread::spawn(move || {
            init_com();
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
                    // SAFETY: takes nothing and gives back a number.
                    .filter_map(|m| unsafe { m.GetPeakValue() }.ok())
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
        init_com();
        // SAFETY: this thread is ready for COM (`init_com`), and every call gets an object that was just given back,
        // with a counted reference.
        unsafe {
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
    fn collect_tabs(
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
        // SAFETY: `walker`, `parent` and each child are counted references that outlive the calls.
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
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        };
        // SAFETY: `buffer` has room for `len` characters, and `len` comes back no longer than that. The handle is ours
        // and is closed once.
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

    #[test]
    fn ten_app_dang_phat() {
        assert_eq!(app_name("Spotify.exe"), "Spotify");
        assert_eq!(app_name("Chrome"), "Chrome");
        assert_eq!(
            app_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "ZuneMusic"
        );
        assert_eq!(app_name(r"C:\Program Files\VLC\vlc.exe"), "vlc");
        assert_eq!(app_name("Chrome._crx_cinhimbnkkaeohfgghhklpk"), "Chrome");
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
