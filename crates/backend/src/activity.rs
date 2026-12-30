//! Health and work: screen time, break, water and bedtime reminders, Ctrl+S spam, and whether the user is typing.
//!
//! Every second it reads the time of the last input (`GetLastInputInfo` tells when a key or the mouse was used, not which
//! key) and the cursor position. The user is at the computer between two inputs less than `AWAY_MS` apart, and also
//! without input while an app keeps the screen on, as video players and calls do (`WATCHING_MS` at most). A longer gap, or
//! a session locked for `LOCKED_MS`, is a break and the stretch starts again. Input while the mouse stands still is
//! typing: pets don't chat then. Screen time, the longest stretch and the number of breaks are saved by day in
//! `stats.json`.

use crate::error::AppResult;
use crate::events::{Event, Host};
use crate::settings::Settings;
use crate::storage::write_atomic;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_secs(1);
/// Two signs of the user at least this far apart: they were away in between, which is not screen time.
const AWAY_MS: u64 = 5 * 60 * 1000;
/// Without input, a video or a call counts as sitting there for this long at most: the user may have left it running.
const WATCHING_MS: u64 = 60 * 60 * 1000;
/// Locking the computer for this long is a break.
const LOCKED_MS: u64 = 2 * 60 * 1000;
/// Still typing this long after the last key.
const TYPING_HOLD_MS: u64 = 5 * 1000;
/// The bedtime reminder needs input this recent: someone is really there.
const ACTIVE_NOW_MS: u64 = 60 * 1000;
/// Bedtime lasts this long: one reminder in it, and the pets sleep soundly until it is over.
pub const BEDTIME_MINUTES: u16 = 2 * 60;
const DAY_MINUTES: u16 = 24 * 60;
const SAVE_EVERY_MS: u64 = 60 * 1000;
/// Days of numbers to keep.
const KEEP_DAYS: usize = 30;
/// This many Ctrl+S presses within this many ms are spam.
const SAVE_SPAM_COUNT: usize = 5;
const SAVE_SPAM_WINDOW_MS: u64 = 10 * 1000;

/// The settings that the loop needs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Config {
    pub screen_time: bool,
    pub break_reminder: bool,
    pub break_minutes: u16,
    pub water_reminder: bool,
    pub water_minutes: u16,
    pub bedtime_reminder: bool,
    pub bedtime: u16,
}

impl From<&Settings> for Config {
    fn from(s: &Settings) -> Self {
        Self {
            screen_time: s.screen_time,
            break_reminder: s.break_reminder,
            break_minutes: s.break_minutes,
            water_reminder: s.water_reminder,
            water_minutes: s.water_minutes,
            bedtime_reminder: s.bedtime_reminder,
            bedtime: s.bedtime,
        }
    }
}

/// Event `reminder`, matches `Reminder` in packages/core: a pet says a line.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Reminder {
    /// Sat for `minutes` minutes in a row.
    Break {
        minutes: u64,
    },
    Water,
    /// Time for bed: the pets say so once and go to sleep.
    Bedtime,
    SaveSpam,
}

/// Numbers of one day (local time), in ms.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Day {
    pub active_ms: u64,
    /// Longest stretch of the day.
    pub longest_ms: u64,
    /// Breaks taken after a stretch.
    pub breaks: u32,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct StatsFile {
    /// By day ("2026-10-01"), oldest first.
    days: BTreeMap<String, Day>,
}

/// One reading of the loop.
pub struct Sample<'a> {
    /// Clock of the loop (ms, only goes up).
    pub now: u64,
    /// Time since the last input (ms).
    pub idle: u64,
    /// There was input since the previous reading.
    pub input: bool,
    /// The cursor moved since the previous reading.
    pub cursor_moved: bool,
    /// An app keeps the screen on: a video or a call is running.
    pub watching: bool,
    /// The session is locked (Win+L).
    pub locked: bool,
    /// Local day, "2026-10-01".
    pub date: &'a str,
    /// Local minute of the day.
    pub minute: u16,
}

/// What the overlay has to know after a reading.
#[derive(Debug, Default, PartialEq)]
pub struct Effects {
    /// Typing has just started or stopped.
    pub busy: Option<bool>,
    pub reminder: Option<Reminder>,
}

/// Counting and reminding, without Win32 calls so that it can be tested.
#[derive(Default)]
pub struct Tracker {
    config: Config,
    days: BTreeMap<String, Day>,
    dirty: bool,
    /// When the user was last known to be at the computer.
    last_seen: Option<u64>,
    locked_at: Option<u64>,
    /// Goes up while the user is away, so that a changed number means they took a break.
    rests: u64,
    /// Current stretch (ms) for the break reminder, counted even when screen time is off.
    session: u64,
    /// The part of `session` that was added to screen time, shown in the Health tab.
    counted: u64,
    /// `session` at the last break reminder.
    reminded_at: u64,
    /// Time at the computer (ms) since the last water reminder; a break does not reset it.
    since_water: u64,
    last_bedtime: Option<u64>,
    last_typing: Option<u64>,
    busy: bool,
}

impl Tracker {
    pub fn configure(&mut self, config: Config) {
        if (config.bedtime_reminder, config.bedtime) != (self.config.bedtime_reminder, self.config.bedtime) {
            self.last_bedtime = None;
        }
        self.config = config;
    }

    /// Current stretch for the break reminder (the Health tab shows `counted_session_ms`).
    #[cfg(test)]
    pub fn session_ms(&self) -> u64 {
        self.session
    }

    /// The part of the current stretch that counts as screen time (only since it was turned on).
    pub fn counted_session_ms(&self) -> u64 {
        self.counted
    }

    pub fn days(&self) -> &BTreeMap<String, Day> {
        &self.days
    }

    pub fn tick(&mut self, s: &Sample) -> Effects {
        let mut fx = Effects::default();
        if s.locked {
            // Input here is someone at the lock screen, not at work.
            let since = *self.locked_at.get_or_insert(s.now);
            if s.now.saturating_sub(since) >= LOCKED_MS {
                self.rest(s.date);
                self.last_seen = None;
            }
        } else {
            self.locked_at = None;
            self.follow(s);
            if s.input && !s.cursor_moved {
                self.last_typing = Some(s.now);
            }
        }

        let busy = self
            .last_typing
            .is_some_and(|t| s.now.saturating_sub(t) < TYPING_HOLD_MS);
        if busy != self.busy {
            self.busy = busy;
            fx.busy = Some(busy);
        }

        let every = u64::from(self.config.break_minutes) * 60 * 1000;
        if self.config.break_reminder && every > 0 && self.session >= self.reminded_at + every {
            self.reminded_at = self.session;
            fx.reminder = Some(Reminder::Break {
                minutes: self.session / 60_000,
            });
        }
        let water = u64::from(self.config.water_minutes) * 60 * 1000;
        if fx.reminder.is_none() && self.config.water_reminder && water > 0 && self.since_water >= water {
            self.since_water = 0;
            fx.reminder = Some(Reminder::Water);
        }
        if fx.reminder.is_none()
            && self.config.bedtime_reminder
            && !s.locked
            && s.idle < ACTIVE_NOW_MS
            && is_bedtime(s.minute, self.config.bedtime)
            && self
                .last_bedtime
                .is_none_or(|t| s.now.saturating_sub(t) >= u64::from(BEDTIME_MINUTES) * 60 * 1000)
        {
            self.last_bedtime = Some(s.now);
            fx.reminder = Some(Reminder::Bedtime);
        }
        fx
    }

    /// Unlocked: adds the time since the user was last seen, or starts a break when that is too long ago.
    fn follow(&mut self, s: &Sample) {
        let since = |last: u64| s.now.saturating_sub(last);
        // A video that starts after the user has left does not bring them back.
        let watching = s.watching && s.idle < WATCHING_MS && self.last_seen.is_some_and(|last| since(last) < AWAY_MS);
        let seen = if watching {
            s.now
        } else if s.input {
            s.now.saturating_sub(s.idle)
        } else {
            if self.last_seen.is_none_or(|last| since(last) >= AWAY_MS) {
                self.rest(s.date);
            }
            return;
        };
        if let Some(last) = self.last_seen {
            let gap = seen.saturating_sub(last);
            if gap < AWAY_MS {
                self.credit(gap, s);
            } else {
                self.rest(s.date);
            }
        }
        self.last_seen = self.last_seen.max(Some(seen));
    }

    /// The user is on a break (day `date`): the stretch is over, and it counts as a break if it was screen time.
    fn rest(&mut self, date: &str) {
        self.rests += 1;
        if self.counted > 0 && self.config.screen_time {
            self.days.entry(date.to_string()).or_default().breaks += 1;
            self.dirty = true;
        }
        self.session = 0;
        self.counted = 0;
        self.reminded_at = 0;
    }

    fn credit(&mut self, ms: u64, s: &Sample) {
        self.session += ms;
        self.since_water += ms;
        if !self.config.screen_time {
            return;
        }
        self.counted += ms;
        let day = self.days.entry(s.date.to_string()).or_default();
        day.active_ms += ms;
        // A stretch across midnight: today only gets its own part.
        day.longest_ms = day.longest_ms.max(self.counted.min(day.active_ms));
        while self.days.len() > KEEP_DAYS {
            self.days.pop_first();
        }
        self.dirty = true;
    }

    pub fn clear(&mut self) {
        self.days.clear();
        self.dirty = true;
    }
}

/// `minute` of the day is within `BEDTIME_MINUTES` after `bedtime`, also across midnight.
fn is_bedtime(minute: u16, bedtime: u16) -> bool {
    (minute + DAY_MINUTES - bedtime) % DAY_MINUTES < BEDTIME_MINUTES
}

/// Notices Ctrl+S pressed again and again.
#[derive(Default)]
pub struct SaveSpam {
    presses: VecDeque<u64>,
}

impl SaveSpam {
    /// Ctrl+S was pressed at `now` (ms): `true` at `SAVE_SPAM_COUNT` presses within `SAVE_SPAM_WINDOW_MS`, then it starts
    /// over.
    pub fn press(&mut self, now: u64) -> bool {
        self.presses.push_back(now);
        while self
            .presses
            .front()
            .is_some_and(|&t| now.saturating_sub(t) > SAVE_SPAM_WINDOW_MS)
        {
            self.presses.pop_front();
        }
        if self.presses.len() >= SAVE_SPAM_COUNT {
            self.presses.clear();
            return true;
        }
        false
    }
}

/// State of the app: the counter, its file and the Ctrl+S switch.
pub struct Activity {
    path: PathBuf,
    tracker: Mutex<Tracker>,
    save_spam: AtomicBool,
    spam: Mutex<SaveSpam>,
}

/// Command `get_stats`, matches `ScreenStats` in packages/core.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsView {
    /// Today in local time.
    pub today: String,
    pub session_ms: u64,
    pub days: BTreeMap<String, Day>,
}

impl Activity {
    /// A broken file starts over (the next save replaces it).
    pub fn load(data_dir: &Path, settings: &Settings) -> Self {
        let path = data_dir.join("stats.json");
        let file = fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<StatsFile>(&bytes).ok())
            .unwrap_or_default();
        let tracker = Tracker {
            days: file.days,
            ..Tracker::default()
        };
        let activity = Self {
            path,
            tracker: Mutex::new(tracker),
            save_spam: AtomicBool::new(false),
            spam: Mutex::new(SaveSpam::default()),
        };
        activity.configure(settings);
        activity
    }

    pub fn configure(&self, settings: &Settings) {
        self.lock().configure(Config::from(settings));
        self.save_spam.store(settings.save_spam, Ordering::Relaxed);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Tracker> {
        self.tracker.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn save_spam_enabled(&self) -> bool {
        self.save_spam.load(Ordering::Relaxed)
    }

    /// A number that changes when the user takes a break (`Tracker::rests`).
    pub fn rests(&self) -> u64 {
        self.lock().rests
    }

    /// Ctrl+S was pressed: `true` if it is spam.
    pub fn save_pressed(&self, now: u64) -> bool {
        self.spam.lock().unwrap_or_else(|e| e.into_inner()).press(now)
    }

    pub fn stats(&self) -> StatsView {
        let tracker = self.lock();
        StatsView {
            today: local_time().0,
            session_ms: tracker.counted_session_ms(),
            days: tracker.days().clone(),
        }
    }

    /// Deletes all saved numbers.
    pub fn clear(&self) -> AppResult<()> {
        let mut tracker = self.lock();
        tracker.clear();
        Self::write(&self.path, &tracker)?;
        tracker.dirty = false;
        Ok(())
    }

    /// Writes `stats.json` if something changed.
    pub fn flush(&self) {
        let mut tracker = self.lock();
        if !tracker.dirty {
            return;
        }
        match Self::write(&self.path, &tracker) {
            Ok(()) => tracker.dirty = false,
            Err(e) => log!("Không lưu được stats.json: {e}"),
        }
    }

    fn write(path: &Path, tracker: &Tracker) -> AppResult<()> {
        let file = StatsFile {
            days: tracker.days.clone(),
        };
        write_atomic(path, &serde_json::to_vec_pretty(&file)?)
    }
}

/// Reads the input every second; sends `Event::ActivityChanged` when typing starts or stops and `Event::Reminder` when one
/// is due.
pub fn spawn(activity: Arc<Activity>, host: Arc<dyn Host>) {
    thread::spawn(move || {
        let start = Instant::now();
        let mut last_tick = None;
        let mut last_cursor = None;
        let mut last_save = 0;
        loop {
            thread::sleep(TICK);
            let Some((idle, tick)) = last_input() else {
                continue;
            };
            let now = u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX);
            let cursor = cursor_position();
            let cursor_moved = cursor != last_cursor;
            last_cursor = cursor;
            let input = last_tick.is_some_and(|t| t != tick);
            last_tick = Some(tick);
            let (date, minute) = local_time();
            let fx = activity.lock().tick(&Sample {
                now,
                idle,
                input,
                cursor_moved,
                watching: screen_kept_on(),
                locked: session_locked(),
                date: &date,
                minute,
            });
            if let Some(busy) = fx.busy {
                host.emit(Event::ActivityChanged(busy));
            }
            if let Some(reminder) = fx.reminder {
                host.emit(Event::Reminder(reminder));
            }
            if now.saturating_sub(last_save) >= SAVE_EVERY_MS {
                last_save = now;
                activity.flush();
            }
        }
    });
}

/// (ms since the last input, its tick). A new tick means new input.
#[cfg(windows)]
fn last_input() -> Option<(u64, u32)> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    let mut info = LASTINPUTINFO {
        cbSize: u32::try_from(std::mem::size_of::<LASTINPUTINFO>()).ok()?,
        dwTime: 0,
    };
    // SAFETY: GetLastInputInfo only writes to the local `info`, whose cbSize is right.
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    // SAFETY: GetTickCount has no arguments. The 32-bit clock wraps after 49 days, hence the wrapping subtraction.
    let now = unsafe { GetTickCount() };
    Some((u64::from(now.wrapping_sub(info.dwTime)), info.dwTime))
}

#[cfg(not(windows))]
fn last_input() -> Option<(u64, u32)> {
    None
}

/// Ms since the last key or mouse input in any app; `None` if it cannot be read.
pub fn idle_ms() -> Option<u64> {
    last_input().map(|(idle, _)| idle)
}

/// An app asks Windows to keep the screen on, as video players, browsers playing a video and calls do. Music alone does not.
#[cfg(windows)]
fn screen_kept_on() -> bool {
    use windows_sys::Win32::System::Power::{CallNtPowerInformation, ES_DISPLAY_REQUIRED, SystemExecutionState};

    let mut state = 0u32;
    // SAFETY: SystemExecutionState takes no input and writes one u32, the local `state`.
    let status = unsafe {
        CallNtPowerInformation(
            SystemExecutionState,
            std::ptr::null(),
            0,
            (&raw mut state).cast(),
            size_of::<u32>() as u32,
        )
    };
    status == 0 && state & ES_DISPLAY_REQUIRED != 0
}

#[cfg(not(windows))]
fn screen_kept_on() -> bool {
    false
}

/// The Windows session is locked; `false` if Windows does not tell.
#[cfg(windows)]
pub fn session_locked() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::{
        WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory, WTSINFOEXW,
        WTSQuerySessionInformationW, WTSSessionInfoEx,
    };

    let mut buffer = std::ptr::null_mut();
    let mut bytes = 0;
    // SAFETY: both out arguments are local variables. On success `buffer` is ours to free.
    let ok = unsafe {
        WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &raw mut buffer,
            &raw mut bytes,
        )
    } != 0;
    if !ok || buffer.is_null() {
        return false;
    }
    let locked = bytes as usize >= size_of::<WTSINFOEXW>() && {
        // SAFETY: the buffer holds a whole WTSINFOEXW (checked above); the read does not need it to be aligned.
        let info = unsafe { buffer.cast::<WTSINFOEXW>().read_unaligned() };
        // SAFETY: level 1 is the only member of the union.
        info.Level == 1 && unsafe { info.Data.WTSInfoExLevel1 }.SessionFlags as u32 == WTS_SESSIONSTATE_LOCK
    };
    // SAFETY: the buffer came from WTSQuerySessionInformationW and is not used after this.
    unsafe { WTSFreeMemory(buffer.cast()) };
    locked
}

#[cfg(not(windows))]
pub fn session_locked() -> bool {
    false
}

#[cfg(windows)]
fn cursor_position() -> Option<(i32, i32)> {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: GetCursorPos only writes to the local `point`.
    (unsafe { GetCursorPos(&mut point) } != 0).then_some((point.x, point.y))
}

#[cfg(not(windows))]
fn cursor_position() -> Option<(i32, i32)> {
    None
}

/// (day "2026-10-01", minute of the day) in local time.
#[cfg(windows)]
fn local_time() -> (String, u16) {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: SYSTEMTIME only holds integers, so all zeros is valid; GetLocalTime only writes to this local variable.
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: as above.
    unsafe { GetLocalTime(&mut t) };
    (
        format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay),
        t.wHour * 60 + t.wMinute,
    )
}

#[cfg(not(windows))]
fn local_time() -> (String, u16) {
    ("1970-01-01".to_string(), 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60 * 1000;

    fn config() -> Config {
        Config {
            screen_time: true,
            break_reminder: true,
            break_minutes: 50,
            water_reminder: false,
            water_minutes: 60,
            bedtime_reminder: true,
            bedtime: 23 * 60,
        }
    }

    /// A key or the mouse was used at `now` (ms), at `minute` of the day.
    fn input(now: u64, minute: u16, moved: bool) -> Sample<'static> {
        Sample {
            now,
            idle: 0,
            input: true,
            cursor_moved: moved,
            watching: false,
            locked: false,
            date: "2026-10-01",
            minute,
        }
    }

    #[test]
    fn ngoi_may_la_khoang_giua_hai_lan_input_gan_nhau_vang_thi_khong_tinh() {
        let mut t = Tracker::default();
        t.configure(config());
        t.tick(&input(0, 600, true));
        t.tick(&input(4 * MIN, 604, true));
        // Away for 10 minutes: not counted, the stretch starts again, and it is one break.
        t.tick(&input(14 * MIN, 614, true));
        assert_eq!(t.session_ms(), 0);
        t.tick(&input(15 * MIN, 615, true));
        let day = &t.days()["2026-10-01"];
        assert_eq!(day.active_ms, 5 * MIN);
        assert_eq!(day.longest_ms, 4 * MIN);
        assert_eq!(day.breaks, 1);
        assert_eq!(t.session_ms(), MIN);
    }

    #[test]
    fn vang_du_lau_thi_het_luot_ngoi_lien_ca_khi_chua_quay_lai() {
        let mut t = Tracker::default();
        t.configure(config());
        t.tick(&input(0, 600, true));
        t.tick(&input(3 * MIN, 603, true));
        assert_eq!(t.session_ms(), 3 * MIN);
        t.tick(&Sample {
            idle: 5 * MIN,
            input: false,
            ..input(8 * MIN, 608, false)
        });
        assert_eq!(t.session_ms(), 0);
    }

    #[test]
    fn bat_dem_gio_giua_chung_thi_ngoi_lien_hien_ra_chi_tinh_tu_luc_bat() {
        let mut t = Tracker::default();
        t.configure(Config {
            screen_time: false,
            ..config()
        });
        t.tick(&input(0, 600, true));
        t.tick(&input(3 * MIN, 603, true));
        t.configure(config());
        t.tick(&input(5 * MIN, 605, true));
        assert_eq!(t.days()["2026-10-01"].active_ms, 2 * MIN);
        assert_eq!(t.counted_session_ms(), 2 * MIN);
        // The break reminder also counts the time before it was turned on.
        assert_eq!(t.session_ms(), 5 * MIN);
    }

    #[test]
    fn nhac_nghi_moi_50_phut_ngoi_lien_vang_thi_tinh_lai() {
        let mut t = Tracker::default();
        t.configure(config());
        let mut reminders = Vec::new();
        for m in 0..=101 {
            if let Some(r) = t.tick(&input(m * MIN, 600, true)).reminder {
                reminders.push((m, r));
            }
        }
        assert_eq!(
            reminders,
            vec![
                (50, Reminder::Break { minutes: 50 }),
                (100, Reminder::Break { minutes: 100 })
            ]
        );
        // Back from a break: 50 whole minutes again.
        t.tick(&input(120 * MIN, 600, true));
        assert_eq!(t.tick(&input(121 * MIN, 600, true)).reminder, None);
    }

    #[test]
    fn nhac_uong_nuoc_moi_60_phut_ngoi_may_vang_khong_tinh_lai() {
        let mut t = Tracker::default();
        t.configure(Config {
            break_reminder: false,
            water_reminder: true,
            ..config()
        });
        let mut reminders = Vec::new();
        for m in 0..=40 {
            if let Some(r) = t.tick(&input(m * MIN, 600, true)).reminder {
                reminders.push((m, r));
            }
        }
        // Back after 10 minutes: the time before still counts towards the 60 minutes.
        for m in 50..=80 {
            if let Some(r) = t.tick(&input(m * MIN, 600, true)).reminder {
                reminders.push((m, r));
            }
        }
        assert_eq!(reminders, vec![(70, Reminder::Water)]);
        // Both at once: the break first, water a second later.
        let mut both = Tracker::default();
        both.configure(Config {
            water_reminder: true,
            water_minutes: 50,
            ..config()
        });
        let mut at_50 = Vec::new();
        for m in 0..=50 {
            at_50.extend(both.tick(&input(m * MIN, 600, true)).reminder);
        }
        at_50.extend(both.tick(&input(50 * MIN + 1000, 600, true)).reminder);
        assert_eq!(at_50, vec![Reminder::Break { minutes: 50 }, Reminder::Water]);
    }

    #[test]
    fn tat_dem_gio_thi_khong_luu_gi_nhung_van_nhac_nghi() {
        let mut t = Tracker::default();
        t.configure(Config {
            screen_time: false,
            ..config()
        });
        let mut reminded = false;
        for m in 0..=50 {
            reminded |= t.tick(&input(m * MIN, 600, true)).reminder.is_some();
        }
        assert!(reminded);
        assert!(t.days().is_empty());
        assert!(!t.dirty);
    }

    /// No input at `now`, with the last one `idle` ms ago.
    fn still(now: u64, idle: u64) -> Sample<'static> {
        Sample {
            idle,
            input: false,
            ..input(now, 600, false)
        }
    }

    #[test]
    fn a_video_counts_as_sitting_for_an_hour_at_most() {
        let mut t = Tracker::default();
        t.configure(config());
        t.tick(&input(0, 600, true));
        for m in 1..60 {
            t.tick(&Sample {
                watching: true,
                ..still(m * MIN, m * MIN)
            });
        }
        assert_eq!(t.session_ms(), 59 * MIN);
        for m in 60..=64 {
            t.tick(&Sample {
                watching: true,
                ..still(m * MIN, m * MIN)
            });
        }
        assert_eq!(t.session_ms(), 0);
        assert_eq!(t.days()["2026-10-01"].breaks, 1);
        // The video goes on, but nobody is there.
        t.tick(&Sample {
            watching: true,
            ..still(65 * MIN, 65 * MIN)
        });
        assert_eq!(t.session_ms(), 0);
    }

    #[test]
    fn a_video_that_starts_after_the_user_left_does_not_count() {
        let mut t = Tracker::default();
        t.configure(config());
        t.tick(&input(0, 600, true));
        for m in 6..20 {
            t.tick(&Sample {
                watching: true,
                ..still(m * MIN, m * MIN)
            });
        }
        assert_eq!(t.session_ms(), 0);
        assert!(!t.days().contains_key("2026-10-01"));
    }

    #[test]
    fn locking_for_two_minutes_is_a_break_and_less_is_not() {
        let lock = |now: u64, idle: u64| Sample {
            locked: true,
            ..still(now, idle)
        };
        let mut t = Tracker::default();
        t.configure(config());
        t.tick(&input(0, 600, true));
        t.tick(&input(4 * MIN, 604, true));
        t.tick(&lock(4 * MIN + 1000, 1000));
        t.tick(&lock(5 * MIN, MIN));
        t.tick(&input(5 * MIN + 1000, 605, true));
        assert_eq!(t.session_ms(), 5 * MIN + 1000);
        let rests = t.rests;
        t.tick(&lock(6 * MIN, 1000));
        // Typing the password is not work, and a video behind the lock screen does not count either.
        t.tick(&Sample {
            input: true,
            watching: true,
            ..lock(8 * MIN, 0)
        });
        assert_eq!(t.session_ms(), 0);
        assert_ne!(t.rests, rests);
        assert_eq!(t.days()["2026-10-01"].breaks, 1);
        t.tick(&input(8 * MIN + 1000, 608, true));
        t.tick(&input(9 * MIN, 609, true));
        assert_eq!(t.session_ms(), MIN - 1000);
    }

    /// Prints what Windows says right now: `cargo test -p tinyworld-backend windows_signals -- --ignored --nocapture`, with
    /// and without a video playing.
    #[test]
    #[ignore = "depends on what is running on this computer"]
    fn windows_signals() {
        println!("screen kept on: {}, locked: {}", screen_kept_on(), session_locked());
    }

    #[test]
    fn bedtime_is_said_once() {
        let mut t = Tracker::default();
        let night = Config {
            break_reminder: false,
            ..config()
        };
        t.configure(night);
        assert_eq!(t.tick(&input(0, 22 * 60 + 59, true)).reminder, None);
        assert_eq!(t.tick(&input(MIN, 23 * 60, true)).reminder, Some(Reminder::Bedtime));
        for m in 2..=7 * 60 {
            let minute = ((23 * 60 + m - 1) % (24 * 60)) as u16;
            assert_eq!(t.tick(&input(m * MIN, minute, true)).reminder, None, "minute {minute}");
        }
        // Once again the next day, or at once with a new time.
        let day = 24 * 60 * MIN;
        assert_eq!(
            t.tick(&input(day + MIN, 23 * 60, true)).reminder,
            Some(Reminder::Bedtime)
        );
        t.configure(Config {
            bedtime: 23 * 60 + 5,
            ..night
        });
        assert_eq!(
            t.tick(&input(day + 6 * MIN, 23 * 60 + 5, true)).reminder,
            Some(Reminder::Bedtime)
        );
    }

    #[test]
    fn bedtime_lasts_two_hours() {
        // A nap at 12:30 does not make the whole afternoon late.
        assert!(is_bedtime(12 * 60 + 30, 12 * 60 + 30));
        assert!(is_bedtime(14 * 60 + 29, 12 * 60 + 30));
        assert!(!is_bedtime(14 * 60 + 30, 12 * 60 + 30));
        // Across midnight, and after it.
        assert!(is_bedtime(30, 23 * 60));
        assert!(!is_bedtime(60, 23 * 60));
        assert!(is_bedtime(60, 30));
        assert!(!is_bedtime(23 * 60, 30));
    }

    #[test]
    fn co_input_ma_chuot_dung_yen_la_dang_go_phim() {
        let mut t = Tracker::default();
        t.configure(config());
        assert_eq!(t.tick(&input(0, 600, true)).busy, None);
        assert_eq!(t.tick(&input(1000, 600, false)).busy, Some(true));
        assert_eq!(t.tick(&input(2000, 600, false)).busy, None);
        let quiet = Sample {
            idle: 5000,
            input: false,
            ..input(7000, 600, false)
        };
        assert_eq!(t.tick(&quiet).busy, Some(false));
    }

    #[test]
    fn chi_giu_30_ngay_gan_nhat() {
        let mut t = Tracker::default();
        t.configure(config());
        let dates: Vec<String> = (1..=35)
            .map(|d| format!("2026-{:02}-{:02}", 8 + d / 31, d % 31 + 1))
            .collect();
        for (i, date) in dates.iter().enumerate() {
            let now = i as u64 * 2 * MIN;
            t.tick(&Sample {
                date,
                ..input(now, 600, true)
            });
            t.tick(&Sample {
                date,
                ..input(now + MIN, 600, true)
            });
        }
        assert_eq!(t.days().len(), KEEP_DAYS);
        assert!(!t.days().contains_key(&dates[0]));
    }

    #[test]
    fn ctrl_s_5_lan_trong_10_giay_la_spam() {
        let mut spam = SaveSpam::default();
        assert!(!(0..4).any(|i| spam.press(i * 1000)));
        assert!(spam.press(4000));
        // Starts over after it complained.
        assert!(!spam.press(4500));
        let mut slow = SaveSpam::default();
        assert!(!(0..10).any(|i| slow.press(i * 3000)));
    }

    #[test]
    fn luu_roi_doc_lai_va_xoa_duoc() {
        let dir = std::env::temp_dir().join(format!("tinyworld-activity-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let settings = Settings {
            screen_time: true,
            ..Settings::default()
        };
        let activity = Activity::load(&dir, &settings);
        {
            let mut t = activity.lock();
            t.tick(&input(0, 600, true));
            t.tick(&input(2 * MIN, 602, true));
        }
        activity.flush();
        let again = Activity::load(&dir, &settings);
        assert_eq!(again.lock().days()["2026-10-01"].active_ms, 2 * MIN);
        again.clear().unwrap();
        assert!(Activity::load(&dir, &settings).lock().days().is_empty());
        // A broken file starts over.
        fs::write(dir.join("stats.json"), b"{not json").unwrap();
        assert!(Activity::load(&dir, &settings).lock().days().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
