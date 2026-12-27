//! Reminders of `/hen` (kept in `tinyworld_backend::alarms`): the moment of a typed time on the clock of the computer, the
//! words for it, and a thread that hands the due ones to the main loop every second.

use jiff::{Timestamp, ToSpan, Zoned};
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::Duration;
use tinyworld_backend::alarm_days::Which;
use tinyworld_backend::alarms::{Alarm, AlarmsStore, When};
use tinyworld_backend::i18n::Lang;

/// Later than this many ms (the app was closed at the time) the pet also says for when it was set.
pub const LATE_MS: i64 = 60_000;

/// When it rings (Unix ms), seen from `now`: more than once for several days. A clock time that has passed today, or is
/// just now, is tomorrow. Empty when a day was said and it has passed.
pub fn due_at(when: When, now: &Zoned) -> Vec<i64> {
    let at = |days: i64, hour: u8, minute: u8| {
        let date = now.date().checked_add(days.days()).ok()?;
        let time = date.at(hour as i8, minute as i8, 0, 0);
        let at = time.to_zoned(now.time_zone().clone()).ok()?.timestamp();
        (at > now.timestamp()).then(|| at.as_millisecond())
    };
    let one = match when {
        When::In(seconds) => i64::try_from(seconds)
            .ok()
            .map(|seconds| now.timestamp().as_millisecond() + seconds * 1000),
        When::At { hour, minute } => at(0, hour, minute).or_else(|| at(1, hour, minute)),
        When::Ahead { days, hour, minute } => at(days.into(), hour, minute),
        // It repeats from the first one on.
        When::On {
            which: Which::Every,
            on,
        } => on.after(now),
        When::On { which, on } => return on.times(which, now),
    };
    one.into_iter().collect()
}

/// The clock time of `at` ("17:30"), with "mai" on the day after `now` and later than that the day ("17:30 T6", with the
/// date from a week on).
pub fn clock_label(at: i64, now: &Zoned, lang: Lang) -> String {
    let Ok(stamp) = Timestamp::from_millisecond(at) else {
        return String::new();
    };
    let zoned = stamp.to_zoned(now.time_zone().clone());
    let clock = format!("{:02}:{:02}", zoned.hour(), zoned.minute());
    let days = now.date().until(zoned.date()).map_or(0, |span| span.get_days());
    match days {
        ..=0 => clock,
        1 => lang.tf("assistant.replies.alarmTomorrow", &[("clock", &clock)]),
        2..=6 => lang.tf(
            "assistant.replies.alarmDay",
            &[("clock", &clock), ("day", &day_name(&zoned, lang))],
        ),
        _ => date_label(&zoned, lang),
    }
}

fn day_name(at: &Zoned, lang: Lang) -> String {
    let names = lang.list("calendar.shortWeekdays");
    (names.get(at.weekday().to_sunday_zero_offset() as usize))
        .map(ToString::to_string)
        .unwrap_or_default()
}

/// "09:00 T4 16/12"
fn date_label(at: &Zoned, lang: Lang) -> String {
    let two = |n: i8| format!("{n:02}");
    lang.tf(
        "assistant.replies.alarmDate",
        &[
            ("clock", &format!("{:02}:{:02}", at.hour(), at.minute())),
            ("day", &day_name(at, lang)),
            ("dd", &two(at.day())),
            ("mm", &two(at.month())),
        ],
    )
}

/// When reminders that were set together ring, for the replies: "09:00 T2–T6" when it repeats, otherwise like
/// `clock_label`, or with their dates when there are several.
pub fn when_label(alarms: &[Alarm], now: &Zoned, lang: Lang) -> String {
    match alarms {
        [Alarm { repeat: Some(on), .. }] => format!("{:02}:{:02} {}", on.hour, on.minute, on.days.label(lang)),
        [alarm] => clock_label(alarm.at, now, lang),
        _ => (alarms.iter())
            .filter_map(|alarm| Timestamp::from_millisecond(alarm.at).ok())
            .map(|at| date_label(&at.to_zoned(now.time_zone().clone()), lang))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// How long until it rings: "còn 5 phút", "còn 1 giờ 20 phút", "còn 3 ngày 4 giờ", "sắp tới".
pub fn left_label(ms: i64, lang: Lang) -> String {
    let minutes = (ms.max(0) + 59_999) / 60_000;
    let (hours, minutes) = (minutes / 60, minutes % 60);
    if hours >= 48 {
        return match (hours / 24, hours % 24) {
            (d, 0) => lang.tf("assistant.replies.alarmLeftDays", &[("d", &d)]),
            (d, h) => lang.tf("assistant.replies.alarmLeftDaysHours", &[("d", &d), ("h", &h)]),
        };
    }
    match (hours, minutes) {
        (0, 0) => lang.t("assistant.replies.alarmLeftSoon"),
        (0, m) => lang.tf("assistant.replies.alarmLeftMinutes", &[("m", &m)]),
        (h, 0) => lang.tf("assistant.replies.alarmLeftHours", &[("h", &h)]),
        (h, m) => lang.tf("assistant.replies.alarmLeftBoth", &[("h", &h), ("m", &m)]),
    }
}

/// A duration for the question about "17h30": "Sau 17 giờ 30 phút".
pub fn after_label(hour: u8, minute: u8, lang: Lang) -> String {
    match (hour, minute) {
        (0, m) => lang.tf("assistant.replies.alarmAskMinutes", &[("m", &m)]),
        (h, 0) => lang.tf("assistant.replies.alarmAskHours", &[("h", &h)]),
        (h, m) => lang.tf("assistant.replies.alarmAskBoth", &[("h", &h), ("m", &m)]),
    }
}

/// What the pet says when the time of `alarm` has come.
pub fn due_line(alarm: &Alarm, now: &Zoned, lang: Lang) -> String {
    let late = now.timestamp().as_millisecond() - alarm.at > LATE_MS;
    let text = alarm.text.trim();
    match (late, text.is_empty()) {
        (false, false) => lang.tf("assistant.replies.alarmDue", &[("text", &text)]),
        (false, true) => lang.t("assistant.replies.alarmDueBare"),
        (true, empty) => {
            let clock = Timestamp::from_millisecond(alarm.at)
                .map(|t| {
                    let z = t.to_zoned(now.time_zone().clone());
                    format!("{:02}:{:02}", z.hour(), z.minute())
                })
                .unwrap_or_default();
            if empty {
                lang.tf("assistant.replies.alarmDueLateBare", &[("clock", &clock)])
            } else {
                lang.tf("assistant.replies.alarmDueLate", &[("clock", &clock), ("text", &text)])
            }
        }
    }
}

/// Takes the due reminders every second, sends `make(them)` to the main loop and wakes it.
pub fn watch<M: Send + 'static>(store: Arc<AlarmsStore>, tx: Sender<M>, make: fn(Vec<Alarm>) -> M) {
    std::thread::spawn(move || {
        loop {
            let due = store.take_due(&Zoned::now());
            if !due.is_empty() {
                if tx.send(make(due)).is_err() {
                    break;
                }
                crate::window::wake();
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tinyworld_backend::alarms::Repeat;

    fn at(text: &str) -> Zoned {
        format!("{text}[Asia/Ho_Chi_Minh]").parse().unwrap()
    }

    fn clock(ms: i64, now: &Zoned) -> String {
        clock_label(ms, now, Lang::En)
    }

    #[test]
    fn clock_later_today_or_tomorrow() {
        let now = at("2026-12-09T10:15:00");
        let today = due_at(When::At { hour: 17, minute: 30 }, &now)[0];
        assert_eq!(clock(today, &now), "17:30");
        let tomorrow = due_at(When::At { hour: 7, minute: 0 }, &now)[0];
        assert!(clock(tomorrow, &now).starts_with("07:00") && clock(tomorrow, &now) != "07:00");
        // This very minute is tomorrow, not at once.
        let same = due_at(When::At { hour: 10, minute: 15 }, &now)[0];
        assert_eq!(same - now.timestamp().as_millisecond(), 24 * 3600 * 1000);
        let ahead = |days, hour| due_at(When::Ahead { days, hour, minute: 0 }, &now);
        assert_eq!(clock(ahead(0, 17)[0], &now), "17:00");
        assert!(ahead(0, 9).is_empty());
        assert_eq!(ahead(1, 9), due_at(When::At { hour: 9, minute: 0 }, &now));
    }

    #[test]
    fn durations_add_to_now() {
        let now = at("2026-12-09T23:50:00");
        let due = due_at(When::In(15 * 60), &now)[0];
        assert_eq!(due - now.timestamp().as_millisecond(), 15 * 60 * 1000);
        assert_ne!(clock(due, &now), "00:05");
        assert!(clock(due, &now).starts_with("00:05"));
    }

    #[test]
    fn later_days_have_a_name() {
        // A Wednesday.
        let now = at("2026-12-09T10:15:00");
        let label = |text: &str, lang| clock_label(at(text).timestamp().as_millisecond(), &now, lang);
        assert_eq!(label("2026-12-10T09:00:00", Lang::Vi), "09:00 mai");
        assert_eq!(label("2026-12-11T09:00:00", Lang::Vi), "09:00 T6");
        assert_eq!(label("2026-12-13T09:00:00", Lang::En), "09:00 Sun");
        assert_eq!(label("2026-12-16T09:00:00", Lang::Vi), "09:00 T4 16/12");
        assert_eq!(label("2026-12-16T09:00:00", Lang::En), "09:00 Wed 12/16");
        let on = Repeat {
            days: 0b001_1111.into(),
            hour: 9,
            minute: 0,
        };
        let friday = When::On {
            which: Which::Soonest,
            on: Repeat {
                days: 0b001_0000.into(),
                ..on
            },
        };
        assert_eq!(clock_label(due_at(friday, &now)[0], &now, Lang::Vi), "09:00 T6");
        let next_friday = When::On {
            which: Which::NextWeek,
            on: Repeat {
                days: 0b001_0000.into(),
                ..on
            },
        };
        assert_eq!(
            clock_label(due_at(next_friday, &now)[0], &now, Lang::Vi),
            "09:00 T6 18/12"
        );
        let alarm = Alarm {
            id: "a".into(),
            at: on.after(&now).unwrap(),
            text: String::new(),
            created: 0,
            repeat: Some(on),
            day: None,
        };
        assert_eq!(clock_label(alarm.at, &now, Lang::Vi), "09:00 mai");
        assert_eq!(when_label(std::slice::from_ref(&alarm), &now, Lang::Vi), "09:00 T2–T6");
        let weekend = When::On {
            which: Which::ThisWeek,
            on: Repeat {
                days: 0b110_0000.into(),
                ..on
            },
        };
        let both: Vec<Alarm> = (due_at(weekend, &now).into_iter())
            .map(|at| Alarm {
                at,
                repeat: None,
                ..alarm.clone()
            })
            .collect();
        assert_eq!(when_label(&both, &now, Lang::Vi), "09:00 T7 12/12, 09:00 CN 13/12");
        assert_eq!(when_label(&both[..1], &now, Lang::Vi), "09:00 T7");
    }

    #[test]
    fn time_left() {
        assert_eq!(left_label(76 * 3_600_000, Lang::Vi), "còn 3 ngày 4 giờ");
        assert_eq!(left_label(72 * 3_600_000, Lang::En), "in 3 days");
        assert_eq!(left_label(47 * 3_600_000, Lang::Vi), "còn 47 giờ");
        assert_eq!(left_label(0, Lang::Vi), Lang::Vi.t("assistant.replies.alarmLeftSoon"));
        assert!(left_label(30_000, Lang::En).contains('1'));
        assert!(left_label(90 * 60_000, Lang::En).contains("1") && left_label(90 * 60_000, Lang::En).contains("30"));
        assert!(!left_label(120 * 60_000, Lang::En).contains("0 min"));
    }

    #[test]
    fn late_alarms_say_the_clock() {
        let now = at("2026-12-09T10:15:00");
        let ms = now.timestamp().as_millisecond();
        let alarm = |at: i64, text: &str| Alarm {
            id: "a".into(),
            at,
            text: text.into(),
            created: 0,
            repeat: None,
            day: None,
        };
        assert!(!due_line(&alarm(ms - 1000, "họp"), &now, Lang::En).contains("10:"));
        assert!(due_line(&alarm(ms - 3_600_000, "họp"), &now, Lang::En).contains("09:15"));
    }
}
