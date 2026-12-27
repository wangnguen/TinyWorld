//! Reminders (`/hen` in the Tasks tab, the ⏰ button beside the pet): the pet says a line when the time comes. They are
//! kept in `alarms.json` in the data directory. One whose time passed while the app was closed is told at the next start.
//!
//! The time is on the clock of 24 hours (`17:30`, `7:05`) or an amount of time (`15p`, `1h30`, `2 tiếng`, `90 phút`). A
//! time that has passed today is that time tomorrow. The overlay turns `When` into a moment on the clock of the computer
//! (`crates/overlay/src/alarm.rs`).
//!
//! Days beside a clock time (`alarm_days`) make it ring every week: "9:00 T2-T6 họp daily", "mỗi tối 8h uống thuốc".

use crate::alarm_days::{self, Day, Days, Which};
use crate::error::{AppError, AppResult};
use crate::storage::write_atomic;
use crate::text::fold_vi;
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan, Zoned};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// At most this many reminders, with at most this many characters each.
pub const MAX_ALARMS: usize = 50;
const MAX_TEXT: usize = 200;
/// The longest amount of time (a week).
pub const MAX_SECONDS: u64 = 7 * 24 * 3600;

/// The time that was typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// After this many seconds.
    In(u64),
    /// At this time today, or tomorrow when it has passed.
    At { hour: u8, minute: u8 },
    /// At this time so many days from today.
    Ahead { days: u8, hour: u8, minute: u8 },
    /// On these days, every week or once on each of them.
    On { which: Which, on: Repeat },
}

/// A time of the day on some days of the week, on the clock of the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Repeat {
    pub days: Days,
    pub hour: u8,
    pub minute: u8,
}

impl Repeat {
    /// Its time on `date`, when that is one of the days.
    fn on(self, date: Date, now: &Zoned) -> Option<Zoned> {
        let day = u8::try_from(date.weekday().to_monday_zero_offset()).ok()?;
        let time = jiff::civil::Time::new(i8::try_from(self.hour).ok()?, i8::try_from(self.minute).ok()?, 0, 0).ok()?;
        self.days
            .has(day)
            .then(|| date.to_datetime(time).to_zoned(now.time_zone().clone()).ok())?
    }

    /// The next time after `now` (Unix ms).
    pub fn after(self, now: &Zoned) -> Option<i64> {
        self.times(Which::Every, now).first().copied()
    }

    /// The times that `which` means, one for each day, seen from `now` (Unix ms). Those that have passed are left out.
    pub fn times(self, which: Which, now: &Zoned) -> Vec<i64> {
        let today = now.date();
        // Counted from Monday.
        let weekday = i64::from(today.weekday().to_monday_zero_offset());
        let (first, last) = match which {
            // Also this day of next week: today's time may have passed.
            Which::Every | Which::Soonest => (0, 7),
            // On a Saturday or a Sunday, "cuối tuần tới" is the one after this.
            Which::AfterToday if self.days == Days::WEEKEND && weekday < 5 => (0, 6 - weekday),
            Which::AfterToday if self.days != Days::WEEKEND => (1, 7),
            Which::ThisWeek => (0, 6 - weekday),
            Which::AfterToday | Which::NextWeek => (7 - weekday, 13 - weekday),
        };
        let mut found: Vec<Zoned> = Vec::new();
        for n in first..=last {
            let at = (today.checked_add(n.days()).ok())
                .and_then(|date| self.on(date, now))
                .filter(|at| at > now);
            if let Some(at) = at
                && found.iter().all(|other| other.weekday() != at.weekday())
            {
                found.push(at);
            }
        }
        found.iter().map(|at| at.timestamp().as_millisecond()).collect()
    }

    /// Today's time, once it has come (Unix ms).
    fn today(self, now: &Zoned) -> Option<i64> {
        let at = self.on(now.date(), now).filter(|at| at <= now)?;
        Some(at.timestamp().as_millisecond())
    }
}

/// What `/hen` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlarmCommand {
    /// A new reminder. Without `text` the pet only says that it is time.
    Add { when: When, text: String },
    /// "17h30 họp" can mean 17:30 or 17 hours 30 minutes from now, so the pet asks which one.
    Ask { hour: u8, minute: u8, text: String },
    /// Show the reminders that wait (`/hen` alone).
    List,
    /// Cancel the one with this id, or all of them (`None`).
    Cancel(Option<String>),
    /// No time in it: the pet explains how to write one.
    Help,
}

/// A reminder that waits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Alarm {
    pub id: String,
    /// When it rings (Unix ms).
    pub at: i64,
    #[serde(default)]
    pub text: String,
    pub created: i64,
    /// Rings again on these days; `at` is then the next time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    /// Day of `at` when it repeats. The clock time counts on that day, also after a trip to another time zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<Date>,
}

impl Alarm {
    /// Puts `at` on the day and the clock time of a repeating reminder. Whether that changed something.
    fn settle(&mut self, now: &Zoned) -> bool {
        let Some(repeat) = self.repeat else {
            return false;
        };
        let day_of = |at: i64| {
            Some(
                Timestamp::from_millisecond(at)
                    .ok()?
                    .to_zoned(now.time_zone().clone())
                    .date(),
            )
        };
        // It never waits longer than a week. If it does, the clock of the computer was wrong at the last ring.
        let far = now.date().checked_add(8.days()).ok();
        let day = (self.day.or_else(|| day_of(self.at)))
            .filter(|day| far.is_none_or(|far| *day <= far))
            .or_else(|| day_of(repeat.after(now)?));
        let at = (day.and_then(|day| repeat.on(day, now))).map_or(self.at, |at| at.timestamp().as_millisecond());
        let changed = (at, day) != (self.at, self.day);
        (self.at, self.day) = (at, day);
        changed
    }
}

/// Text after `/hen`: the time, then what to say. "huỷ …" cancels.
pub fn parse_command(arg: &str) -> AlarmCommand {
    let arg = arg.trim();
    if arg.is_empty() {
        return AlarmCommand::List;
    }
    let (head, rest) = arg
        .split_once(char::is_whitespace)
        .map_or((arg, ""), |(h, r)| (h, r.trim()));
    if matches!(fold_vi(head).as_str(), "huy" | "xoa" | "bo" | "cancel" | "delete") {
        let target = rest.trim_start_matches('#').trim();
        let all = matches!(fold_vi(target).as_str(), "" | "het" | "tat ca" | "all");
        return AlarmCommand::Cancel((!all).then(|| target.to_owned()));
    }
    if let Some(command) = at_time(arg) {
        return command;
    }
    match amount(arg) {
        Some((seconds, text)) => AlarmCommand::Add {
            when: When::In(seconds),
            text: clip(
                alarm_days::without_mark(from_now(text).unwrap_or(text)).trim(),
                MAX_TEXT,
            ),
        },
        None => AlarmCommand::Help,
    }
}

/// A reminder at a clock time, with its day before or after it: "17:30 họp", "9h các ngày thứ 2–6 họp", "mỗi ngày 7:00
/// uống thuốc", "8h tối thứ 6 xem phim", "sáng mai 9h họp". `None`: no clock time, or an amount of time.
fn at_time(arg: &str) -> Option<AlarmCommand> {
    let (time, day, part, text) = if let Some(read) = alarm_days::read(arg) {
        // A day without a time.
        let Some(time) = time_of_day(after_at(read.rest)) else {
            return Some(AlarmCommand::Help);
        };
        let (part, text) =
            alarm_days::read_part(time.rest).map_or((read.part, time.rest), |(part, rest)| (Some(part), rest));
        (time, Some(read.day), part, text)
    } else {
        let time = time_of_day(arg)?;
        let part = alarm_days::read_part(time.rest);
        // "9h sáng, thứ 2 họp"
        let day = alarm_days::read(time.rest)
            .or_else(|| alarm_days::read(part?.1.strip_prefix(',').unwrap_or(part?.1).trim_start()));
        match (day, part) {
            (Some(read), part) => (
                time,
                Some(read.day),
                read.part.or(part.map(|(part, _)| part)),
                read.rest,
            ),
            (None, Some((part, rest))) => (time, None, Some(part), rest),
            (None, None) => (time, None, None, time.rest),
        }
    };
    let (hour, minute) = (part.map_or(time.hour, |part| part.hour(time.hour)), time.minute);
    let when = match day {
        Some(Day::Week(days, which)) => {
            let on = Repeat { days, hour, minute };
            When::On { which, on }
        }
        Some(Day::Ahead(days)) => When::Ahead { days, hour, minute },
        None if part.is_some() || time.written == Written::Clock || (hour, minute) == (0, 0) => {
            When::At { hour, minute }
        }
        None if time.written == Written::Either => {
            let text = clip(text.trim(), MAX_TEXT);
            return Some(AlarmCommand::Ask { hour, minute, text });
        }
        None => return None,
    };
    let text = clip(alarm_days::without_mark(text).trim(), MAX_TEXT);
    Some(AlarmCommand::Add { when, text })
}

/// `text` without a mark and "lúc", "vào lúc" or "at" before a time.
fn after_at(text: &str) -> &str {
    let mut text = alarm_days::without_mark(text);
    loop {
        let (word, rest) = split_word(text);
        if !matches!(fold_vi(word).as_str(), "luc" | "vao" | "at") {
            return text;
        }
        text = rest;
    }
}

/// The first word and the text after it.
fn split_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    text.split_once(char::is_whitespace)
        .map_or((text, ""), |(word, rest)| (word, rest.trim_start()))
}

/// The number at the start of `word`, as it is written, and the rest.
fn split_number(word: &str) -> (&str, &str) {
    word.split_at(word.find(|c: char| !c.is_ascii_digit()).unwrap_or(word.len()))
}

/// Text after a leading "nữa" ("1h30 nữa họp"), which makes the time a duration. Not "nửa" (half), which folds the same.
fn from_now(text: &str) -> Option<&str> {
    let (word, rest) = split_word(text);
    matches!(word.to_lowercase().as_str(), "nữa" | "nua").then_some(rest)
}

/// "rưỡi": half an hour in "9h rưỡi", 90 minutes in "1 tiếng rưỡi".
fn is_half(word: &str) -> bool {
    matches!(word.trim_end_matches(',').to_lowercase().as_str(), "rưỡi" | "ruoi")
}

const fn is_minutes(seconds: Option<u64>) -> bool {
    matches!(seconds, Some(60))
}

/// How a time is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    /// `17:30`, `5 pm`
    Clock,
    /// `17h30`, `17 giờ`: also 17 hours 30 minutes from now.
    Either,
    /// `17 giờ 30 phút`: a clock time only beside a day.
    Amount,
}

#[derive(Debug, Clone, Copy)]
struct Time<'a> {
    hour: u8,
    minute: u8,
    written: Written,
    rest: &'a str,
}

/// `hour` on the clock of 24 hours when `mark` is "am" or "pm".
fn half_day(hour: u8, mark: &str) -> Option<u8> {
    match (fold_vi(mark).as_str(), hour) {
        ("am" | "a.m", 12) => Some(0),
        ("pm" | "p.m", 1..=11) => Some(hour + 12),
        ("am" | "a.m" | "pm" | "p.m", _) => Some(hour),
        _ => None,
    }
}

/// The clock time at the start of `arg`. `None` for "tiếng", "nữa" and other amounts of time.
fn time_of_day(arg: &str) -> Option<Time<'_>> {
    let (first, rest) = split_word(arg);
    let (digits, tail) = split_number(first.trim_end_matches(','));
    let hour = digits.parse::<u8>().ok().filter(|&h| h < 24)?;
    if let Some(tail) = tail.strip_prefix(':') {
        let (digits, mark) = split_number(tail);
        let minute = (digits.len() == 2)
            .then(|| digits.parse::<u8>().ok())?
            .filter(|&m| m < 60)?;
        // "5:30pm", "5:30 pm"
        let (word, after) = split_word(rest);
        let (hour, rest) = match half_day(hour, word) {
            _ if !mark.is_empty() => (half_day(hour, mark)?, rest),
            Some(hour) => (hour, after),
            None => (hour, rest),
        };
        let written = Written::Clock;
        return Some(Time {
            hour,
            minute,
            written,
            rest,
        });
    }
    let tail = fold_vi(tail);
    let (unit, joined) = tail.split_at(tail.find(|c: char| c.is_ascii_digit()).unwrap_or(tail.len()));
    let (unit, rest) = if unit.is_empty() {
        let (word, rest) = split_word(rest);
        (fold_vi(word), rest)
    } else {
        (unit.to_owned(), rest)
    };
    if let Some(hour) = half_day(hour, &unit).filter(|_| joined.is_empty()) {
        let (minute, written) = (0, Written::Clock);
        return Some(Time {
            hour,
            minute,
            written,
            rest,
        });
    }
    if !matches!(unit.as_str(), "h" | "g" | "gio") {
        return None;
    }
    // The minutes: "17h30", "17h 30", "17h30p", "17 giờ 30 phút", "9h rưỡi".
    let (next, after) = split_word(rest);
    let next = if joined.is_empty() {
        fold_vi(next)
    } else {
        joined.to_owned()
    };
    let after = if joined.is_empty() { after } else { rest };
    let (digits, unit) = split_number(&next);
    let (word, later) = split_word(after);
    let (minute, written, rest) = if joined.is_empty() && is_half(split_word(rest).0) {
        ("30", Written::Either, after)
    } else if digits.is_empty() {
        ("0", Written::Either, rest)
    } else if is_minutes(unit_seconds(unit)) {
        (digits, Written::Amount, after)
    } else if unit.is_empty() && is_minutes(unit_seconds(&fold_vi(word))) {
        (digits, Written::Amount, later)
    } else if unit.is_empty() && digits.len() == 2 {
        (digits, Written::Either, after)
    } else if joined.is_empty() {
        ("0", Written::Either, rest)
    } else {
        return None;
    };
    let minute = minute.parse::<u8>().ok().filter(|&m| m < 60)?;
    from_now(rest).is_none().then_some(Time {
        hour,
        minute,
        written,
        rest,
    })
}

/// The seconds of the amount of time at the start of `arg` and the text after it: `15p`, `1h30`, `1h30p`, `2g`, `45s`, `15`
/// (minutes), `15 phút`, `2 tiếng rưỡi`, `1 giờ 30 phút`.
fn amount(arg: &str) -> Option<(u64, &str)> {
    let (first, rest) = split_word(arg);
    let (seconds, scale, rest) = match first.parse::<u64>() {
        // A number, then the unit as the next word: "15 phút uống nước".
        Ok(number) => {
            let (unit, after) = split_word(rest);
            match unit_seconds(&fold_vi(unit)) {
                Some(scale) => (number.checked_mul(scale)?, scale, after),
                None => (number.checked_mul(60)?, 1, rest),
            }
        }
        Err(_) => {
            let unit = fold_vi(first.trim_start_matches(|c: char| c.is_ascii_digit()));
            (duration_seconds(first)?, unit_seconds(&unit).unwrap_or(1), rest)
        }
    };
    let (more, rest) = smaller(rest, scale);
    let seconds = seconds.checked_add(more)?;
    (1..=MAX_SECONDS).contains(&seconds).then_some((seconds, rest))
}

/// What goes on after an amount whose unit has `scale` seconds: "30 phút" after "1 giờ", "rưỡi" after "2 tiếng".
fn smaller(text: &str, scale: u64) -> (u64, &str) {
    let (first, after) = split_word(text);
    if scale > 1 && is_half(first) {
        return (scale / 2, after);
    }
    let folded = fold_vi(first);
    let (digits, unit) = split_number(&folded);
    let (word, later) = split_word(after);
    let (unit, after) = if unit.is_empty() {
        (unit_seconds(&fold_vi(word)), later)
    } else {
        (unit_seconds(unit), after)
    };
    match (digits.parse::<u64>(), unit) {
        (Ok(number), Some(unit)) if number.saturating_mul(unit) < scale => {
            let (more, rest) = smaller(after, unit);
            (number * unit + more, rest)
        }
        _ => (0, text),
    }
}

/// An amount of time in one word: `1h30`, `1h30p`, `2g15`, `15p`, `90m`, `45s`. A last number without a unit is minutes
/// after hours (`1h30`).
fn duration_seconds(token: &str) -> Option<u64> {
    let folded = fold_vi(token);
    let mut total = 0u64;
    let mut number = String::new();
    let mut unit = String::new();
    let mut last_scale = None;
    let mut flush = |number: &mut String, unit: &mut String, last_scale: &mut Option<u64>| -> Option<()> {
        if number.is_empty() {
            return unit.is_empty().then_some(());
        }
        let n: u64 = number.parse().ok()?;
        let scale = if unit.is_empty() {
            // "1h30" has minutes after the hour, "2p30" seconds after the minutes.
            match *last_scale {
                Some(3600) => 60,
                Some(60) => 1,
                _ => return None,
            }
        } else {
            unit_seconds(unit)?
        };
        total += n.checked_mul(scale)?;
        *last_scale = Some(scale);
        number.clear();
        unit.clear();
        Some(())
    };
    for c in folded.chars() {
        if c.is_ascii_digit() {
            if !unit.is_empty() {
                flush(&mut number, &mut unit, &mut last_scale)?;
            }
            number.push(c);
        } else if c.is_ascii_alphabetic() {
            if number.is_empty() {
                return None;
            }
            unit.push(c);
        } else {
            return None;
        }
    }
    flush(&mut number, &mut unit, &mut last_scale)?;
    (last_scale.is_some() && total > 0).then_some(total)
}

/// Seconds of a unit, written without accents.
fn unit_seconds(unit: &str) -> Option<u64> {
    match unit {
        "ngay" | "day" | "days" => Some(24 * 3600),
        "h" | "g" | "gio" | "tieng" | "hr" | "hrs" | "hour" | "hours" => Some(3600),
        "p" | "ph" | "phut" | "m" | "min" | "mins" | "minute" | "minutes" => Some(60),
        "s" | "giay" | "sec" | "secs" | "second" | "seconds" => Some(1),
        _ => None,
    }
}

/// Two reminders are the same with the same minute, days and text. Case and extra spaces do not count.
fn same_key(at: i64, text: &str, repeat: Option<Repeat>) -> (i64, String, Option<Repeat>) {
    (
        at.div_euclid(60_000),
        text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase(),
        repeat,
    )
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

/// The reminders: read at the start, written at every change.
pub struct AlarmsStore {
    path: Option<PathBuf>,
    alarms: Mutex<Vec<Alarm>>,
}

impl AlarmsStore {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("alarms.json");
        let mut alarms = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Vec<Alarm>>(&bytes).ok())
            .unwrap_or_default();
        alarms.retain(|a| !a.id.is_empty());
        for alarm in &mut alarms {
            // Without a day or with a time that does not exist it could never ring again.
            alarm.repeat = alarm
                .repeat
                .filter(|r| r.days != Days::NONE && r.hour < 24 && r.minute < 60);
        }
        alarms.truncate(MAX_ALARMS);
        alarms.sort_by_key(|a| a.at);
        // Older versions could save the same one twice.
        let mut seen = std::collections::HashSet::new();
        alarms.retain(|a| seen.insert(same_key(a.at, &a.text, a.repeat)));
        Self {
            path: Some(path),
            alarms: Mutex::new(alarms),
        }
    }

    /// Kept in memory only, for tests.
    pub fn in_memory() -> Self {
        Self {
            path: None,
            alarms: Mutex::new(Vec::new()),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Alarm>> {
        self.alarms.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self, alarms: &[Alarm]) -> AppResult<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let bytes = serde_json::to_vec_pretty(alarms).map_err(|e| AppError::internal(e.to_string()))?;
        write_atomic(path, &bytes)
    }

    /// The reminders that wait, the next one first.
    pub fn list(&self) -> Vec<Alarm> {
        self.lock().clone()
    }

    /// New reminders at `times` (Unix ms), all of them or none when there are too many. Those that are there already are
    /// not added again. Returns them all, and whether one is new. `repeat`: rings again on these days.
    pub fn add(&self, times: &[i64], text: &str, repeat: Option<Repeat>) -> AppResult<(Vec<Alarm>, bool)> {
        let mut alarms = self.lock();
        let text = clip(text.trim(), MAX_TEXT);
        let mut next = alarms.clone();
        let mut set = Vec::new();
        let created = now_ms();
        for &at in times {
            let key = same_key(at, &text, repeat);
            if let Some(same) = next.iter().find(|a| same_key(a.at, &a.text, a.repeat) == key) {
                set.push(same.clone());
                continue;
            }
            let id = (0..)
                .map(|n| format!("{:x}", (created / 1000) % 0x10_0000 + n))
                .find(|id| !next.iter().any(|a| &a.id == id))
                .unwrap_or_default();
            let alarm = Alarm {
                id,
                at,
                text: text.clone(),
                created,
                repeat,
                // Follows from `at` in `take_due`.
                day: None,
            };
            next.push(alarm.clone());
            set.push(alarm);
        }
        let new = next.len() > alarms.len();
        if new {
            if next.len() > MAX_ALARMS {
                return Err(AppError::bad_request(crate::i18n::tf(
                    "errors.alarmsFull",
                    &[("max", &MAX_ALARMS)],
                )));
            }
            next.sort_by_key(|a| a.at);
            self.write(&next)?;
            *alarms = next;
        }
        Ok((set, new))
    }

    /// Cancels the reminder `id`, or all of them (`None`). Returns those that are gone.
    pub fn cancel(&self, id: Option<&str>) -> AppResult<Vec<Alarm>> {
        let mut alarms = self.lock();
        let (gone, kept): (Vec<Alarm>, Vec<Alarm>) = alarms
            .iter()
            .cloned()
            .partition(|a| id.is_none_or(|id| a.id.eq_ignore_ascii_case(id)));
        if !gone.is_empty() {
            self.write(&kept)?;
            *alarms = kept;
        }
        Ok(gone)
    }

    /// Takes out the reminders whose time has come. A repeating one stays for its next day. If the app was closed at its
    /// time, it is due later that day; the days before that are over and say nothing.
    pub fn take_due(&self, now: &Zoned) -> Vec<Alarm> {
        let mut alarms = self.lock();
        let now_ms = now.timestamp().as_millisecond();
        let mut changed = false;
        for alarm in alarms.iter_mut() {
            changed |= alarm.settle(now);
        }
        if !changed && !alarms.first().is_some_and(|a| a.at <= now_ms) {
            return Vec::new();
        }
        let (mut due, mut kept): (Vec<Alarm>, Vec<Alarm>) = alarms.iter().cloned().partition(|a| a.at <= now_ms);
        due.retain_mut(|alarm| {
            let Some(repeat) = alarm.repeat else {
                return true;
            };
            if let Some(at) = repeat.after(now) {
                let mut next = Alarm {
                    at,
                    day: None,
                    ..alarm.clone()
                };
                next.settle(now);
                kept.push(next);
            }
            let today = repeat.today(now);
            alarm.at = today.unwrap_or(alarm.at);
            today.is_some()
        });
        kept.sort_by_key(|a| a.at);
        if let Err(e) = self.write(&kept) {
            log!("Could not save alarms.json: {e}");
        }
        *alarms = kept;
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(ms: i64) -> Zoned {
        jiff::Timestamp::from_millisecond(ms)
            .unwrap()
            .to_zoned(jiff::tz::TimeZone::UTC)
    }

    fn at(text: &str) -> Zoned {
        format!("{text}[Asia/Ho_Chi_Minh]").parse().unwrap()
    }

    fn ms(text: &str) -> i64 {
        at(text).timestamp().as_millisecond()
    }

    fn add(store: &AlarmsStore, at: i64, text: &str, repeat: Option<Repeat>) -> AppResult<(Alarm, bool)> {
        store
            .add(&[at], text, repeat)
            .map(|(alarms, new)| (alarms[0].clone(), new))
    }

    const MON_FRI: u8 = 0b001_1111;

    fn repeat(days: u8, hour: u8, minute: u8) -> Repeat {
        let days = Days::from(days);
        Repeat { days, hour, minute }
    }

    #[test]
    fn days_beside_a_time() {
        let on = |every, on, text: &str| AlarmCommand::Add {
            when: When::On {
                which: if every { Which::Every } else { Which::Soonest },
                on,
            },
            text: text.into(),
        };
        let daily = on(true, repeat(MON_FRI, 9, 0), "họp daily");
        for arg in [
            "9h các ngày thứ 2–6 họp daily",
            "9:00 T2-T6 họp daily",
            "9:00 T2-T6: họp daily",
            "9 giờ thứ 2 đến thứ 6 họp daily",
            "thứ 2-6 9h họp daily",
            "các ngày thứ 2-6 lúc 9:00 họp daily",
        ] {
            assert_eq!(parse_command(arg), daily, "{arg}");
        }
        assert_eq!(parse_command("7h30 mỗi ngày"), on(true, repeat(127, 7, 30), ""));
        assert_eq!(
            parse_command("17:00 thứ 6 nộp báo cáo"),
            on(false, repeat(0b1_0000, 17, 0), "nộp báo cáo")
        );
        assert_eq!(parse_command("mỗi ngày uống thuốc"), AlarmCommand::Help);
        // Set apart by a mark, the day belongs to the text.
        let at = |hour, minute, text: &str| AlarmCommand::Add {
            when: When::At { hour, minute },
            text: text.into(),
        };
        assert_eq!(parse_command("17:30 : thứ 6 nộp bài"), at(17, 30, "thứ 6 nộp bài"));
        assert_eq!(parse_command("9:00 daily standup"), at(9, 0, "daily standup"));
        let after = When::In(900);
        assert_eq!(
            parse_command("15p mỗi ngày một chút"),
            AlarmCommand::Add {
                when: after,
                text: "mỗi ngày một chút".into()
            }
        );
    }

    #[test]
    fn the_part_of_the_day_beside_a_time() {
        let on = |days, hour, minute, text: &str| AlarmCommand::Add {
            when: When::On {
                which: if days == 0b1_0000 { Which::Soonest } else { Which::Every },
                on: repeat(days, hour, minute),
            },
            text: text.into(),
        };
        for (arg, command) in [
            ("mỗi tối 8h uống thuốc", on(127, 20, 0, "uống thuốc")),
            ("8h mỗi tối uống thuốc", on(127, 20, 0, "uống thuốc")),
            ("mỗi ngày 8h tối uống thuốc", on(127, 20, 0, "uống thuốc")),
            ("20:00 mỗi tối uống thuốc", on(127, 20, 0, "uống thuốc")),
            ("every evening 8:30 meds", on(127, 20, 30, "meds")),
            ("9:00 sáng các ngày thứ 2-6 họp", on(MON_FRI, 9, 0, "họp")),
            ("8h tối thứ 6 xem phim", on(0b1_0000, 20, 0, "xem phim")),
            ("chiều thứ 6 3h báo cáo", on(0b1_0000, 15, 0, "báo cáo")),
            ("mỗi ngày 8:00 sáng tạo nội dung", on(127, 8, 0, "sáng tạo nội dung")),
            // Written by the reminder form.
            ("08:00 mỗi ngày: tối uống thuốc", on(127, 8, 0, "tối uống thuốc")),
            ("every day at 8:30 pm meds", on(127, 20, 30, "meds")),
            ("9pm every day meds", on(127, 21, 0, "meds")),
            // A mark or a word between the day and the time.
            ("thứ 6, 17h nộp báo cáo", on(0b1_0000, 17, 0, "nộp báo cáo")),
            ("T2-T6, 9h họp", on(MON_FRI, 9, 0, "họp")),
            ("T2-T6: 9:00 họp", on(MON_FRI, 9, 0, "họp")),
            ("9:00, T2-T6 họp", on(MON_FRI, 9, 0, "họp")),
            ("9h sáng, T2-T6 họp", on(MON_FRI, 9, 0, "họp")),
            ("mỗi ngày vào lúc 8h uống nước", on(127, 8, 0, "uống nước")),
            ("17 giờ 30 phút thứ 6 họp", on(0b1_0000, 17, 30, "họp")),
            ("9h rưỡi T2-T6 họp", on(MON_FRI, 9, 30, "họp")),
        ] {
            assert_eq!(parse_command(arg), command, "{arg}");
        }
    }

    #[test]
    fn a_part_of_the_day_or_a_day_ahead_makes_it_a_clock_time() {
        let add = |when, text: &str| AlarmCommand::Add {
            when,
            text: text.into(),
        };
        let at = |hour, minute, text| add(When::At { hour, minute }, text);
        let ahead = |days, hour, minute, text| add(When::Ahead { days, hour, minute }, text);
        for (arg, command) in [
            ("8:00 tối uống thuốc", at(20, 0, "uống thuốc")),
            ("8h tối uống thuốc", at(20, 0, "uống thuốc")),
            ("8h30 sáng họp", at(8, 30, "họp")),
            ("8:30 pm meds", at(20, 30, "meds")),
            ("5pm tea", at(17, 0, "tea")),
            ("12 am sleep", at(0, 0, "sleep")),
            ("12:15pm lunch", at(12, 15, "lunch")),
            ("8:00 : tối uống thuốc", at(8, 0, "tối uống thuốc")),
            ("9:00 mai họp", ahead(1, 9, 0, "họp")),
            ("9h sáng mai họp", ahead(1, 9, 0, "họp")),
            ("sáng mai 9h họp", ahead(1, 9, 0, "họp")),
            ("8h tối nay xem phim", ahead(0, 20, 0, "xem phim")),
            ("tomorrow night at 8 pm movie", ahead(1, 20, 0, "movie")),
            ("tonight 9:00 movie", ahead(0, 21, 0, "movie")),
            ("9:00 Mai sinh nhật", at(9, 0, "Mai sinh nhật")),
        ] {
            assert_eq!(parse_command(arg), command, "{arg}");
        }
        // Several days, but not every week.
        let on = |which, on, text| add(When::On { which, on }, text);
        let weekend = repeat(0b110_0000, 20, 0);
        assert_eq!(
            parse_command("8h tối cuối tuần này nhậu"),
            on(Which::ThisWeek, weekend, "nhậu")
        );
        assert_eq!(
            parse_command("9h t2,t4 tuần sau họp"),
            on(Which::NextWeek, repeat(0b101, 9, 0), "họp")
        );
    }

    #[test]
    fn which_day_a_reminder_that_rings_once_means() {
        let monday = repeat(1, 9, 0);
        assert_eq!(
            parse_command("9:00 thứ 2 tuần sau họp"),
            AlarmCommand::Add {
                when: When::On {
                    which: Which::NextWeek,
                    on: monday
                },
                text: "họp".into()
            }
        );
        let next = |days, which, now: &str| repeat(days, 9, 0).times(which, &at(now)).first().copied();
        // 2026-12-27 is a Sunday.
        let (monday, after) = ("2026-12-28T08:00:00", Some(ms("2027-01-04T09:00:00")));
        assert_eq!(next(1, Which::Soonest, monday), Some(ms("2026-12-28T09:00:00")));
        assert_eq!(next(1, Which::AfterToday, monday), after);
        assert_eq!(next(1, Which::NextWeek, monday), after);
        assert_eq!(
            next(1, Which::NextWeek, "2026-12-27T12:00:00"),
            Some(ms("2026-12-28T09:00:00"))
        );
        assert_eq!(
            next(0b100_0000, Which::NextWeek, "2026-12-24T08:00:00"),
            Some(ms("2027-01-03T09:00:00"))
        );
        assert_eq!(next(0, Which::NextWeek, monday), None);
        // It was yesterday.
        assert_eq!(next(0b1_0000, Which::ThisWeek, "2026-12-26T08:00:00"), None);
    }

    #[test]
    fn several_days_ring_once_each() {
        let days = |bits, which, now: &str| -> Vec<i8> {
            let now = at(now);
            let day = |ms: i64| {
                Timestamp::from_millisecond(ms)
                    .unwrap()
                    .to_zoned(now.time_zone().clone())
                    .day()
            };
            repeat(bits, 20, 0).times(which, &now).into_iter().map(day).collect()
        };
        // 2026-12-23 is a Wednesday.
        let (weekend, monday_wednesday) = (0b110_0000, 0b101);
        assert_eq!(days(weekend, Which::ThisWeek, "2026-12-23T10:00:00"), [26, 27]);
        assert_eq!(days(weekend, Which::ThisWeek, "2026-12-26T21:00:00"), [27]);
        assert!(days(weekend, Which::ThisWeek, "2026-12-27T21:00:00").is_empty());
        assert_eq!(days(weekend, Which::AfterToday, "2026-12-23T10:00:00"), [26, 27]);
        assert_eq!(days(weekend, Which::AfterToday, "2026-12-27T10:00:00"), [2, 3]);
        assert_eq!(days(weekend, Which::NextWeek, "2026-12-23T10:00:00"), [2, 3]);
        assert_eq!(days(monday_wednesday, Which::NextWeek, "2026-12-23T10:00:00"), [28, 30]);
        assert_eq!(days(monday_wednesday, Which::Soonest, "2026-12-23T21:00:00"), [28, 30]);
        assert_eq!(days(monday_wednesday, Which::Soonest, "2026-12-23T10:00:00"), [23, 28]);
    }

    #[test]
    fn next_day_of_a_repeating_alarm() {
        let next = |days, now: &str| repeat(days, 9, 0).after(&at(now));
        // 2026-12-25 is a Friday.
        assert_eq!(next(MON_FRI, "2026-12-25T08:59:59"), Some(ms("2026-12-25T09:00:00")));
        assert_eq!(next(MON_FRI, "2026-12-25T09:00:00"), Some(ms("2026-12-28T09:00:00")));
        assert_eq!(next(0b1_0000, "2026-12-25T09:00:00"), Some(ms("2027-01-01T09:00:00")));
        assert_eq!(next(127, "2026-12-31T23:00:00"), Some(ms("2027-01-01T09:00:00")));
        assert_eq!(next(0, "2026-12-25T08:00:00"), None);
        // The clock time stays when daylight saving time begins (March 14, 2027 in New York).
        let now: Zoned = "2027-03-13T10:00:00[America/New_York]".parse().unwrap();
        let then: Zoned = "2027-03-14T09:00:00[America/New_York]".parse().unwrap();
        assert_eq!(repeat(127, 9, 0).after(&now), Some(then.timestamp().as_millisecond()));
    }

    #[test]
    fn repeating_alarms_ring_every_day_they_are_set_for() {
        let store = AlarmsStore::in_memory();
        let on = repeat(MON_FRI, 9, 0);
        let first = on.after(&at("2026-12-24T10:00:00")).unwrap();
        let (alarm, _) = add(&store, first, "họp", Some(on)).unwrap();
        assert!(store.take_due(&at("2026-12-25T08:59:59")).is_empty());
        let friday = store.take_due(&at("2026-12-25T09:00:00"));
        assert_eq!(
            friday.iter().map(|a| (&a.id, a.at)).collect::<Vec<_>>(),
            [(&alarm.id, first)]
        );
        assert!(store.take_due(&at("2026-12-25T09:00:01")).is_empty(), "once a day");
        assert!(store.take_due(&at("2026-12-27T12:00:00")).is_empty(), "not on Sunday");
        let monday = store.take_due(&at("2026-12-28T09:00:00"));
        assert_eq!(monday[0].at, ms("2026-12-28T09:00:00"));
        assert_eq!((&monday[0].id, store.list().len()), (&alarm.id, 1));
        // Closed from Tuesday morning until Thursday afternoon: only the one of Thursday is still of use.
        let late = store.take_due(&at("2026-12-31T14:00:00"));
        assert_eq!(
            late.iter().map(|a| a.at).collect::<Vec<_>>(),
            [ms("2026-12-31T09:00:00")]
        );
        // Closed from Friday morning until Monday before nine: Friday is over.
        assert!(store.take_due(&at("2027-01-04T08:00:00")).is_empty());
        assert_eq!(store.list()[0].at, ms("2027-01-04T09:00:00"));
        assert_eq!(store.cancel(Some(&alarm.id)).unwrap().len(), 1);
        assert!(store.take_due(&at("2027-01-05T09:00:00")).is_empty());
    }

    #[test]
    fn repeating_alarms_keep_their_clock_time_in_another_time_zone() {
        let zoned = |text: &str| -> Zoned { text.parse().unwrap() };
        let rings = |due: Vec<Alarm>| due.into_iter().map(|a| a.at).collect::<Vec<_>>();
        let on = repeat(127, 9, 0);
        let set = || {
            let store = AlarmsStore::in_memory();
            let first = on.after(&at("2026-12-24T10:00:00")).unwrap();
            add(&store, first, "", Some(on)).unwrap();
            assert!(store.take_due(&at("2026-12-24T10:00:01")).is_empty());
            store
        };
        // East: nine o'clock comes earlier.
        let store = set();
        assert!(store.take_due(&zoned("2026-12-25T08:59:59[Asia/Tokyo]")).is_empty());
        let nine = zoned("2026-12-25T09:00:00[Asia/Tokyo]");
        assert_eq!(rings(store.take_due(&nine)), [nine.timestamp().as_millisecond()]);
        // West: it comes later, and not twice on one day.
        let store = set();
        let nine = zoned("2026-12-25T09:00:00[Europe/Berlin]");
        assert!(store.take_due(&zoned("2026-12-25T08:59:59[Europe/Berlin]")).is_empty());
        assert_eq!(rings(store.take_due(&nine)), [nine.timestamp().as_millisecond()]);
        assert!(
            store
                .take_due(&zoned("2026-12-25T09:00:00[America/New_York]"))
                .is_empty()
        );
        // The clock is put back a little right after the ring.
        assert!(store.take_due(&zoned("2026-12-25T08:59:59[Europe/Berlin]")).is_empty());
        assert!(store.take_due(&nine).is_empty());
        // The clock was a year ahead at the last ring.
        let store = set();
        assert_eq!(store.take_due(&at("2027-12-25T10:00:00")).len(), 1);
        assert!(store.take_due(&at("2026-12-25T08:59:59")).is_empty());
        let nine = at("2026-12-25T09:00:00");
        assert_eq!(rings(store.take_due(&nine)), [nine.timestamp().as_millisecond()]);
    }

    #[test]
    fn repeating_alarms_are_kept_on_disk() {
        let dir = std::env::temp_dir().join(format!("tinyworld-alarms-repeat-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let on = repeat(MON_FRI, 9, 0);
        let store = AlarmsStore::load(&dir);
        add(&store, 60_000, "họp", Some(on)).unwrap();
        assert!(!add(&store, 60_000, "Họp", Some(on)).unwrap().1);
        assert!(
            add(&store, 60_000, "họp", None).unwrap().1,
            "one that rings once is another one"
        );
        assert_eq!(AlarmsStore::load(&dir).list(), store.list());
        assert!(store.take_due(&at("1970-01-01T07:00:00")).is_empty());
        let saved = AlarmsStore::load(&dir).list();
        assert_eq!(saved, store.list());
        assert!(saved.iter().all(|a| a.day.is_some() == a.repeat.is_some()));
        // Files of older versions have no `repeat`, and a broken one rings once.
        let old = r#"[{"id":"a","at":1,"text":"x","created":0},
            {"id":"b","at":2,"text":"y","created":0,"repeat":{"days":0,"hour":9,"minute":0}},
            {"id":"c","at":3,"text":"z","created":0,"repeat":{"days":1,"hour":25,"minute":0}}]"#;
        std::fs::write(dir.join("alarms.json"), old).unwrap();
        let list = AlarmsStore::load(&dir).list();
        assert_eq!((list.len(), list.iter().any(|a| a.repeat.is_some())), (3, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clock_is_24_hour() {
        let at = |hour, minute, text: &str| AlarmCommand::Add {
            when: When::At { hour, minute },
            text: text.into(),
        };
        assert_eq!(parse_command("17:30 họp"), at(17, 30, "họp"));
        assert_eq!(parse_command("17:30, họp"), at(17, 30, "họp"));
        assert_eq!(parse_command("7:05"), at(7, 5, ""));
        assert_eq!(parse_command("0:00 ngủ"), at(0, 0, "ngủ"));
        for wrong in ["24:00 x", "17:60 x", "17:5 x", "17:300 x", "17:30x x", "25pm x"] {
            assert_eq!(parse_command(wrong), AlarmCommand::Help, "{wrong}");
        }
    }

    #[test]
    fn durations() {
        for (arg, seconds, text) in [
            ("15p uống nước", 15 * 60, "uống nước"),
            ("15ph x", 15 * 60, "x"),
            ("1h30 nghỉ", 90 * 60, "nghỉ"),
            ("1h30p", 90 * 60, ""),
            ("2g", 2 * 3600, ""),
            ("45s", 45, ""),
            ("2p30", 150, ""),
            ("15 phút uống nước", 15 * 60, "uống nước"),
            ("2 tiếng nghỉ", 2 * 3600, "nghỉ"),
            ("10 gọi mẹ", 10 * 60, "gọi mẹ"),
            ("1 giờ 30 phút nghỉ", 90 * 60, "nghỉ"),
            ("2 tiếng 30 phút nghỉ", 150 * 60, "nghỉ"),
            ("1h 30p nghỉ", 90 * 60, "nghỉ"),
            ("1 hour 30 minutes nap", 90 * 60, "nap"),
            ("1 phút 30 giây x", 90, "x"),
            ("2 tiếng rưỡi nghỉ", 150 * 60, "nghỉ"),
            ("2 ngày 3 giờ x", 51 * 3600, "x"),
            ("15 phút 2 tiếng", 15 * 60, "2 tiếng"),
            ("15 phút 5 cái chống đẩy", 15 * 60, "5 cái chống đẩy"),
        ] {
            assert_eq!(amount(arg), Some((seconds, text)), "{arg}");
        }
        for none in ["0p", "p15", "15x", "họp", "200h", "8 ngày", "99999999999999999999h"] {
            assert_eq!(amount(none), None, "{none}");
        }
    }

    #[test]
    fn commands() {
        assert_eq!(parse_command(""), AlarmCommand::List);
        assert_eq!(parse_command("huỷ 1a2b"), AlarmCommand::Cancel(Some("1a2b".into())));
        assert_eq!(parse_command("huy #1a2b"), AlarmCommand::Cancel(Some("1a2b".into())));
        assert_eq!(parse_command("huỷ hết"), AlarmCommand::Cancel(None));
        assert_eq!(parse_command("cancel"), AlarmCommand::Cancel(None));
        assert_eq!(parse_command("họp lúc 5h"), AlarmCommand::Help);
        assert_eq!(
            parse_command("15p  uống nước "),
            AlarmCommand::Add {
                when: When::In(900),
                text: "uống nước".into()
            }
        );
    }

    #[test]
    fn a_time_that_reads_two_ways_is_asked_back() {
        let ask = |hour, minute, text: &str| AlarmCommand::Ask {
            hour,
            minute,
            text: text.into(),
        };
        assert_eq!(parse_command("17h30 họp"), ask(17, 30, "họp"));
        assert_eq!(parse_command("17H30"), ask(17, 30, ""));
        assert_eq!(parse_command("17g họp nhóm"), ask(17, 0, "họp nhóm"));
        assert_eq!(parse_command("9giờ15 họp"), ask(9, 15, "họp"));
        assert_eq!(parse_command("17 giờ họp"), ask(17, 0, "họp"));
        assert_eq!(parse_command("17 giờ 30 họp"), ask(17, 30, "họp"));
        assert_eq!(parse_command("9h rưỡi họp"), ask(9, 30, "họp"));
        assert_eq!(parse_command("17 giờ 5 người họp"), ask(17, 0, "5 người họp"));
        let after = |seconds, text: &str| AlarmCommand::Add {
            when: When::In(seconds),
            text: text.into(),
        };
        // These can only be durations, and the buttons of the question use the first form.
        assert_eq!(parse_command("17h30p họp"), after(63_000, "họp"));
        assert_eq!(parse_command("17h00p họp"), after(61_200, "họp"));
        assert_eq!(parse_command("0h30p"), after(1800, ""));
        assert_eq!(parse_command("1h30 nữa họp"), after(5400, "họp"));
        assert_eq!(parse_command("1 giờ 30 phút nữa họp"), after(5400, "họp"));
        assert_eq!(parse_command("15p nữa uống nước"), after(900, "uống nước"));
        assert_eq!(parse_command("15p nửa quả táo"), after(900, "nửa quả táo"));
        assert_eq!(parse_command("2 tiếng nghỉ"), after(7200, "nghỉ"));
        assert_eq!(parse_command("30h họp"), after(108_000, "họp"));
        assert_eq!(parse_command("1h75 họp"), after(8100, "họp"));
        let midnight = When::At { hour: 0, minute: 0 };
        assert_eq!(
            parse_command("0h ngủ"),
            AlarmCommand::Add {
                when: midnight,
                text: "ngủ".into()
            }
        );
    }

    #[test]
    fn store_takes_due_alarms_in_order() {
        let store = AlarmsStore::in_memory();
        let (late, _) = add(&store, 181_000, "b", None).unwrap();
        let (early, _) = add(&store, 61_000, "a", None).unwrap();
        assert_ne!(late.id, early.id);
        assert_eq!(
            store.list().iter().map(|a| a.text.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert!(store.take_due(&utc(500)).is_empty());
        assert_eq!(store.take_due(&utc(62_000)), vec![early]);
        assert_eq!(store.cancel(Some(&late.id.to_uppercase())).unwrap(), vec![late]);
        assert!(store.list().is_empty());
    }

    #[test]
    fn same_minute_same_text_is_one_alarm() {
        let store = AlarmsStore::in_memory();
        let (first, new) = add(&store, 120_000, "Đi  chơi", None).unwrap();
        assert!(new);
        let (again, new) = add(&store, 150_000, "đi chơi ", None).unwrap();
        assert!(!new, "same minute, same text");
        assert_eq!(again, first);
        assert!(
            add(&store, 150_000, "đi học", None).unwrap().1,
            "same minute, other text"
        );
        assert!(add(&store, 180_000, "đi chơi", None).unwrap().1, "other minute");
        assert_eq!(store.list().len(), 3);
    }

    #[test]
    fn duplicates_saved_by_old_versions_collapse_on_load() {
        let dir = std::env::temp_dir().join(format!("tinyworld-alarms-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let alarm = |id: &str, at: i64, text: &str| Alarm {
            id: id.into(),
            at,
            text: text.into(),
            created: 0,
            repeat: None,
            day: None,
        };
        let saved = vec![
            alarm("a", 60_000, "đi chơi"),
            alarm("b", 90_000, "Đi chơi"),
            alarm("c", 60_000, "đi học"),
        ];
        std::fs::write(dir.join("alarms.json"), serde_json::to_vec(&saved).unwrap()).unwrap();
        let ids: Vec<String> = AlarmsStore::load(&dir).list().into_iter().map(|a| a.id).collect();
        assert_eq!(ids, ["a", "c"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn several_at_once_or_none() {
        let store = AlarmsStore::in_memory();
        add(&store, 60_000, "a", None).unwrap();
        let (set, new) = store.add(&[60_000, 120_000], "a", None).unwrap();
        assert_eq!((set.len(), new, store.list().len()), (2, true, 2));
        assert_ne!(set[0].id, set[1].id);
        assert!(!store.add(&[60_000, 120_000], "a", None).unwrap().1);
        let many: Vec<i64> = (3..=51).map(|n| n * 60_000).collect();
        assert!(store.add(&many, "a", None).is_err());
        assert_eq!(store.list().len(), 2);
        assert!(store.add(&many[1..], "a", None).unwrap().1);
        assert_eq!(store.list().len(), MAX_ALARMS);
    }

    #[test]
    fn cancel_all() {
        let store = AlarmsStore::in_memory();
        add(&store, 1, "a", None).unwrap();
        add(&store, 2, "b", None).unwrap();
        assert_eq!(store.cancel(None).unwrap().len(), 2);
        assert!(store.cancel(Some("x")).unwrap().is_empty());
    }
}
