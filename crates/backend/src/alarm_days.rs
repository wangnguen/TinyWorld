//! The days of the week in a reminder: "9h các ngày thứ 2–6 họp", "7:00 mỗi ngày uống thuốc", "17:00 every Fri report".
//! Both languages are always understood. Words that could just as well be the text of the reminder stay text, so accents
//! count wherever they are typed.

use crate::i18n::Lang;
use crate::text::fold_vi;
use serde::{Deserialize, Serialize};

/// Days of the week, one bit each from Monday on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "u8")]
pub struct Days(u8);

impl From<u8> for Days {
    fn from(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }
}

impl Days {
    pub const NONE: Days = Days(0);
    pub const ALL: Days = Days(0b111_1111);
    const WEEKDAYS: Days = Days(0b001_1111);
    pub const WEEKEND: Days = Days(0b110_0000);

    /// `day` counts from Monday, 0 to 6.
    pub fn has(self, day: u8) -> bool {
        day < 7 && self.0 & (1 << day) != 0
    }

    fn with(self, day: u8) -> Self {
        Self::from(self.0 | 1 << day)
    }

    pub fn single(self) -> bool {
        self.0.count_ones() == 1
    }

    fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// `from` to `to`, over the weekend when `to` comes first ("T7-T2").
    fn with_range(mut self, from: u8, to: u8) -> Self {
        let mut day = from;
        while day != to {
            self = self.with(day);
            day = (day + 1) % 7;
        }
        self.with(to)
    }

    /// How a reminder that rings every week on these days is called: "mỗi ngày", "T2–T6", "T2, T4", "T6 hằng tuần".
    /// `read` understands each of them. `daysLabel` in the reminder form writes the same.
    pub fn label(self, lang: Lang) -> String {
        if self == Self::ALL {
            return lang.t("assistant.replies.alarmEveryDay");
        }
        let names = lang.list("calendar.shortWeekdays");
        // The names start on Sunday.
        let name = |day: u8| names.get((usize::from(day) + 1) % 7).cloned().unwrap_or_default();
        let mut parts = Vec::new();
        let mut day = 0;
        while day < 7 {
            let Some(first) = (day..7).find(|&d| self.has(d)) else {
                break;
            };
            let last = (first..7).take_while(|&d| self.has(d)).last().unwrap_or(first);
            if last - first >= 2 {
                parts.push(format!("{}–{}", name(first), name(last)));
            } else {
                parts.extend((first..=last).map(name));
            }
            day = last + 1;
        }
        let days = parts.join(", ");
        if self.0.count_ones() == 1 {
            lang.tf("assistant.replies.alarmEveryWeek", &[("day", &days)])
        } else {
            days
        }
    }
}

/// Part of the day, which tells what a time of twelve hours means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Morning,
    Noon,
    Afternoon,
    Evening,
    Night,
}

impl Part {
    /// `hour` on the clock of 24 hours: "8h tối" is 20:00.
    pub fn hour(self, hour: u8) -> u8 {
        match (self, hour) {
            (Part::Noon, 1..=2) | (Part::Afternoon | Part::Evening, 1..=11) | (Part::Night, 6..=11) => hour + 12,
            (Part::Morning | Part::Evening | Part::Night, 12) => 0,
            _ => hour,
        }
    }
}

/// Which one of the days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    Every,
    /// "thứ 6", "thứ 6 này": the next one, also today.
    Soonest,
    /// "thứ 6 tới", "next Friday"
    AfterToday,
    /// "cuối tuần này", "thứ 6 tuần này"
    ThisWeek,
    /// "thứ 6 tuần sau"
    NextWeek,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    Week(Days, Which),
    /// "hôm nay" is 0, "mai" is 1.
    Ahead(u8),
}

/// The day read at the start of a text.
#[derive(Debug, PartialEq, Eq)]
pub struct Read<'a> {
    pub day: Day,
    /// "mỗi tối", "sáng thứ 2", "tối nay".
    pub part: Option<Part>,
    /// What follows the day.
    pub rest: &'a str,
}

/// The days `text` starts with, or `None` when it starts with something else.
pub fn read(text: &str) -> Option<Read<'_>> {
    let words = Words::of(text);
    if let Some((days, part, end)) = words.ahead() {
        return Some(Read {
            day: Day::Ahead(days),
            part,
            rest: words.after(end),
        });
    }
    let any = |at: usize, names: &[&str]| names.iter().any(|name| words.is(at, name));
    // "tối thứ 6", "sáng các ngày thứ 2–6"
    let mut part = words.part(0);
    let first = usize::from(part.is_some());
    let vietnamese = any(first, &["mỗi", "mọi", "hằng", "hàng"]);
    let english = matches!(words.key(first), "every" | "each");
    let listed = vietnamese || english || words.is(first, "các");
    let mut at = first + usize::from(listed);
    // "mỗi buổi sáng"
    at += usize::from(listed && words.is(at, "buổi") && words.part(at + 1).is_some());
    // "this Friday", "next Monday"
    let near = match words.key(at) {
        "this" => Some(Which::Soonest),
        "next" => Some(Which::AfterToday),
        _ => None,
    };
    // Whether the words name the weekend, as in "cuối tuần sau".
    let mut weekend = false;
    let (mut days, every, mut end) = if words.key(first) == "everyday" {
        (Days::ALL, true, first + 1)
    } else {
        // "mỗi ngày", "every morning"
        let name = if english { "day" } else { "ngày" };
        let day = listed && words.is(at, name);
        let of_day = words.part(at).filter(|_| listed);
        part = of_day.or(part);
        at += usize::from(day || of_day.is_some());
        // "từ thứ 2 đến thứ 6", "vào thứ 6", "on Fridays"
        let lead_english = near.is_some() || matches!(words.key(at), "on" | "from");
        let start = at + usize::from(lead_english || any(at, &["vào", "từ"]));
        if let Some((days, end)) = words.named_set(start, day) {
            weekend = days == Days::WEEKEND;
            (days, true, end)
        } else if let Some(list) = words.list(start, listed || start > at, english || lead_english) {
            (list.days, listed || list.every, list.end)
        } else if (vietnamese || english)
            && (day || of_day.is_some())
            // Goods that arrive tomorrow: "hàng ngày mai về".
            && !(words.is(first, "hàng") && any(at, &["mai", "mốt", "kia", "nay"]))
        {
            (Days::ALL, true, at)
        } else {
            return None;
        }
    };
    // "mỗi ngày trừ chủ nhật"
    if every
        && (words.is(end, "trừ") || words.key(end) == "except")
        && let Some(but) = words.list(end + 1, true, english)
        && days.without(but.days) != Days::NONE
    {
        (days, end) = (days.without(but.days), but.end);
    }
    let mut which = match near {
        Some(Which::Soonest) if weekend => Which::ThisWeek,
        Some(_) if weekend => Which::NextWeek,
        Some(near) => near,
        None if every => Which::Every,
        None => Which::Soonest,
    };
    // "T2, T4 hằng tuần", "thứ 2 này", "thứ 2 tới", "thứ 2 tuần sau"
    if (any(end, &["hằng", "hàng", "mỗi"]) && words.is(end + 1, "tuần"))
        || matches!((words.key(end), words.key(end + 1)), ("every" | "each", "week"))
    {
        (which, end) = (Which::Every, end + 2);
    } else if words.key(end) == "weekly" {
        (which, end) = (Which::Every, end + 1);
    } else if !listed {
        if weekend && words.is(end, "sau") {
            (which, end) = (Which::NextWeek, end + 1);
        } else if weekend && words.is(end, "này") {
            (which, end) = (Which::ThisWeek, end + 1);
        } else if let Some(found) = words.near(end, weekend || days.single()) {
            (which, end) = found;
        }
    }
    Some(Read {
        day: Day::Week(days, which),
        part,
        rest: words.after(end),
    })
}

/// The part of the day after a time, and what follows: "tối uống thuốc" after "8h". Without accents "toi" is as likely
/// "tôi", so it stays text, like an English "night shift".
pub fn read_part(text: &str) -> Option<(Part, &str)> {
    /// "tối đa", "sáng tạo" and "chiều cao" are other words.
    const OTHER: [&str; 11] = [
        "đa", "thiểu", "ưu", "giản", "tạo", "kiến", "cao", "dài", "rộng", "chuộng", "sủa",
    ];
    let words = Words::of(text);
    let part = words.part(0).filter(|_| !words.lower(0).is_ascii())?;
    let other = OTHER.contains(&words.lower(1).as_str());
    (!other).then(|| (part, words.after(1)))
}

/// `text` without the mark that sets it apart from the time and days before it ("T2-T6: họp", "9:00 - họp").
pub fn without_mark(text: &str) -> &str {
    let text = text.trim_start();
    let rest = text.strip_prefix([':', ',', '-', '–', '—']).unwrap_or(text);
    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        rest.trim_start()
    } else {
        text
    }
}

/// No list of days is longer than this many words.
const MAX_WORDS: usize = 48;

struct Words<'a> {
    text: &'a str,
    /// Folded word (or mark) and where it stands in `text`.
    words: Vec<(String, std::ops::Range<usize>)>,
    /// Typed without accents, so "thu 2" can mean "thứ 2".
    plain: bool,
}

struct List {
    days: Days,
    every: bool,
    end: usize,
}

struct Found {
    day: u8,
    end: usize,
    /// "Fridays".
    every: bool,
    style: Style,
    /// Also an ordinary word ("sun", "sat", "thu"), so it needs company to count as a day.
    doubtful: bool,
}

/// How a day is written. After the first two a number alone can be a day as well.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    /// "thứ 2"
    Long,
    /// "T2", "CN"
    Short,
    English,
}

/// What stands between two days.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Link {
    /// "T2 T4"
    Space,
    /// "T2, T4", "thứ 2 và 4", "T2/T4"
    And,
    /// "T2-T6", "thứ 2 đến thứ 6". More than one in a row only separate: "2-4-6". `loose`: with spaces around it.
    To { loose: bool },
}

impl<'a> Words<'a> {
    fn of(text: &'a str) -> Self {
        let mut words: Vec<(String, std::ops::Range<usize>)> = Vec::new();
        let mut start = None;
        for (i, c) in text.char_indices().chain([(text.len(), ' ')]) {
            if c.is_alphanumeric() {
                start.get_or_insert(i);
                continue;
            }
            if let Some(from) = start.take() {
                words.push((fold_vi(&text[from..i]), from..i));
            }
            if words.len() >= MAX_WORDS {
                break;
            }
            if !c.is_whitespace() {
                let mark = match c {
                    '-' | '–' | '—' => "-",
                    ',' | ';' | '&' | '+' => ",",
                    '/' => "/",
                    '\'' | '’' => "'",
                    ':' => ":",
                    _ => "?",
                };
                words.push((mark.to_owned(), i..i + c.len_utf8()));
            }
        }
        let plain = text.is_ascii();
        Self { text, words, plain }
    }

    fn key(&self, i: usize) -> &str {
        self.words.get(i).map_or("", |(key, _)| key)
    }

    /// Word `i` in lower case, with its accents.
    fn lower(&self, i: usize) -> String {
        self.words
            .get(i)
            .map(|(_, at)| self.text[at.clone()].to_lowercase())
            .unwrap_or_default()
    }

    /// Whether word `i` is `word`. The accents count, since "một", "mốt" and "sáu", "sau" are different words. A text
    /// without any may leave them out.
    fn is(&self, i: usize, word: &str) -> bool {
        self.lower(i) == word || (self.plain && !word.is_ascii() && self.key(i) == fold_vi(word))
    }

    /// No space between word `i` and the next one.
    fn joined(&self, i: usize) -> bool {
        (self.words.get(i).zip(self.words.get(i + 1))).is_some_and(|((_, a), (_, b))| a.end == b.start)
    }

    /// The text from word `i` on.
    fn after(&self, i: usize) -> &'a str {
        let from = i
            .checked_sub(1)
            .and_then(|last| self.words.get(last))
            .map_or(0, |(_, at)| at.end);
        self.text[from..].trim_start()
    }

    fn part(&self, i: usize) -> Option<Part> {
        const NAMES: [(Part, &str, &[&str]); 5] = [
            (Part::Morning, "sáng", &["morning", "mornings"]),
            (Part::Noon, "trưa", &["noon"]),
            (Part::Afternoon, "chiều", &["afternoon", "afternoons"]),
            (Part::Evening, "tối", &["evening", "evenings"]),
            (Part::Night, "đêm", &["night", "nights"]),
        ];
        (NAMES.iter())
            .find(|(_, vietnamese, english)| self.is(i, vietnamese) || english.contains(&self.key(i)))
            .map(|(part, ..)| *part)
    }

    /// "hôm nay", "tối nay", "mai", "sáng mai", "ngày kia", "tomorrow morning": how many days ahead, the part of the day
    /// and the word after it.
    fn ahead(&self) -> Option<(u8, Option<Part>, usize)> {
        let part = self.part(0);
        let at = usize::from(part.is_some());
        let day = self.is(at, "ngày");
        let then = at + usize::from(day);
        // Mai is also a name.
        let written = self.words.get(then).map_or("", |(_, at)| &self.text[at.clone()]);
        let mai = self.is(then, "mai") && (day || part.is_some() || written == "mai");
        Some(match self.key(then) {
            _ if self.is(then, "hôm") && self.key(then + 1) == "nay" => (0, part, then + 2),
            _ if self.is(then, "nay") && part.is_some() => (0, part, then + 1),
            _ if mai => (1, part, then + 1),
            // Without its accent it is as likely "một".
            _ if self.lower(then) == "mốt" || day && self.is(then, "kia") => (2, part, then + 1),
            "this" if self.part(then + 1).is_some() => (0, self.part(then + 1), then + 2),
            "today" => (0, part, then + 1),
            "tonight" => (0, Some(Part::Evening), then + 1),
            "tomorrow" => {
                let later = self.part(then + 1);
                (1, later.or(part), then + 1 + usize::from(later.is_some()))
            }
            _ => return None,
        })
    }

    /// What tells which of the days is meant after them: "này", "tới", "tuần sau", "next week", and the word after it.
    /// `one`: there is only one day, so "tới" can belong to it.
    fn near(&self, at: usize, one: bool) -> Option<(Which, usize)> {
        const PLACES: [&str; 8] = ["nhà", "trường", "lớp", "chỗ", "công", "cơ", "quán", "bệnh"];
        let week = self.is(at, "tuần");
        if week && (self.is(at + 1, "tới") || self.is(at + 1, "sau")) {
            return Some((Which::NextWeek, at + 2));
        }
        if week && self.is(at + 1, "này") {
            return Some((Which::ThisWeek, at + 2));
        }
        match (self.key(at), self.key(at + 1)) {
            ("next", "week") => return Some((Which::NextWeek, at + 2)),
            ("this", "week") => return Some((Which::ThisWeek, at + 2)),
            _ => {}
        }
        if self.is(at, "này") {
            return Some((Which::Soonest, at + 1));
        }
        // Not "thứ 6 tới trường".
        let place = PLACES.iter().any(|place| self.is(at + 1, place));
        (one && self.is(at, "tới") && !place).then_some((Which::AfterToday, at + 1))
    }

    /// "ngày thường", "các ngày trong tuần", "weekdays", "mỗi cuối tuần". `day`: "ngày" was just read.
    fn named_set(&self, at: usize, day: bool) -> Option<(Days, usize)> {
        let two = |a: &str, b: &str| self.is(at, a) && self.is(at + 1, b);
        // Not "mỗi ngày thường xuyên uống nước".
        let common = |at: usize| self.is(at, "thường") && !self.is(at + 1, "xuyên");
        Some(match self.key(at) {
            _ if day && common(at) => (Days::WEEKDAYS, at + 1),
            _ if day && two("trong", "tuần") => (Days::WEEKDAYS, at + 2),
            // Alone it is as likely the text: "cuối tuần đi chơi".
            _ if two("cuối", "tuần") && (at > 0 || self.is(2, "sau") || self.near(2, true).is_some()) => {
                (Days::WEEKEND, at + 2)
            }
            _ if self.is(at, "ngày") && common(at + 1) => (Days::WEEKDAYS, at + 2),
            "weekdays" => (Days::WEEKDAYS, at + 1),
            "weekday" if at > 0 => (Days::WEEKDAYS, at + 1),
            "weekends" => (Days::WEEKEND, at + 1),
            "weekend" if at > 0 => (Days::WEEKEND, at + 1),
            _ => return None,
        })
    }

    /// `english`: the days are written in English, where "Thu 7" is not "thứ 7".
    fn day(&self, i: usize, english: bool) -> Option<Found> {
        const NUMBERS: [&[&str]; 6] = [
            &["2", "hai"],
            &["3", "ba"],
            &["4", "tư", "bốn"],
            &["5", "năm"],
            &["6", "sáu"],
            &["7", "bảy"],
        ];
        let vietnamese = |day: u8, end: usize, style: Style| Found {
            day,
            end,
            every: false,
            style,
            doubtful: false,
        };
        // "thu" without accents is also "to collect", "thứ" never is.
        if (self.lower(i) == "thứ" || !english && self.is(i, "thứ"))
            && let Some(day) = (0u8..)
                .zip(NUMBERS)
                .find_map(|(day, names)| names.iter().any(|name| self.is(i + 1, name)).then_some(day))
        {
            return Some(vietnamese(day, i + 2, Style::Long));
        }
        let key = self.key(i);
        if let Some(n @ b'2'..=b'7') = key.strip_prefix('t').filter(|n| n.len() == 1).map(|n| n.as_bytes()[0]) {
            return Some(vietnamese(n - b'2', i + 1, Style::Short));
        }
        if key == "cn" {
            return Some(vietnamese(6, i + 1, Style::Short));
        }
        if self.is(i, "chủ") && self.is(i + 1, "nhật") {
            return Some(vietnamese(6, i + 2, Style::Long));
        }
        // "Friday's report"
        if self.key(i + 1) == "'" && self.joined(i) {
            return None;
        }
        let day = |day: u8, every: bool, doubtful: bool| Found {
            day,
            end: i + 1,
            every,
            style: Style::English,
            doubtful,
        };
        const NAMES: [(&str, &[&str]); 7] = [
            ("monday", &["mon"]),
            ("tuesday", &["tue", "tues"]),
            ("wednesday", &["wed"]),
            ("thursday", &["thu", "thur", "thurs"]),
            ("friday", &["fri"]),
            ("saturday", &["sat"]),
            ("sunday", &["sun"]),
        ];
        (0u8..).zip(NAMES).find_map(|(n, (name, short))| match key {
            _ if key == name => Some(day(n, false, false)),
            _ if key.strip_suffix('s') == Some(name) => Some(day(n, true, false)),
            _ if short.contains(&key) => Some(day(n, false, matches!(key, "thu" | "sat" | "sun"))),
            _ => None,
        })
    }

    /// A number alone as a day after `last`: the 4 of "thứ 2, 4". Days are listed in their order, and the number is
    /// neither a time nor an amount of something.
    fn number(&self, i: usize, last: u8) -> Option<Found> {
        const PEOPLE: [(&str, &str); 8] = [
            ("anh", "em"),
            ("chị", "em"),
            ("anh", "chị"),
            ("ông", "bà"),
            ("cô", "chú"),
            ("vợ", "chồng"),
            ("mẹ", "con"),
            ("bố", "con"),
        ];
        const TIMES: [&str; 4] = ["giờ", "tiếng", "phút", "người"];
        // Without accents some are other words: "hop" is "họp" as well as "hộp".
        const COUNTED: [&str; 29] = [
            "bạn", "đứa", "viên", "ly", "cốc", "hộp", "gói", "chai", "tô", "bát", "món", "quả", "trái", "cái", "con",
            "vé", "lần", "bài", "cuốn", "quyển", "suất", "chỗ", "ngày", "tháng", "nghìn", "ngàn", "triệu", "lít", "km",
        ];
        let day = match self.key(i).as_bytes() {
            [n @ b'2'..=b'7'] => n - b'2',
            _ => return None,
        };
        let timed = self.key(i + 1) == ":" && self.joined(i)
            || matches!(self.key(i + 1), "h" | "p" | "am" | "pm" | "%")
            || TIMES.iter().any(|unit| self.is(i + 1, unit))
            || COUNTED.contains(&self.lower(i + 1).as_str())
            || PEOPLE.contains(&(self.lower(i + 1).as_str(), self.lower(i + 2).as_str()));
        (day > last && !timed).then_some(Found {
            day,
            end: i + 1,
            every: false,
            style: Style::Short,
            doubtful: false,
        })
    }

    /// What links a day that ends before word `at` to the next one, and where that one begins.
    fn link(&self, at: usize) -> (Link, usize) {
        let mut then = at;
        while matches!(self.key(then), "," | "/" | "and") || self.is(then, "và") {
            then += 1;
        }
        if then > at {
            return (Link::And, then);
        }
        if self.key(at) == "-" {
            let loose = at == 0 || !self.joined(at - 1) || !self.joined(at);
            return (Link::To { loose }, at + 1);
        }
        let word = matches!(self.key(at), "to" | "through" | "thru") || self.is(at, "đến") || self.is(at, "tới");
        if word {
            // "toi" can also be "tối" or "tôi": only a whole day after it tells.
            let loose = self.lower(at) == "toi";
            return (Link::To { loose }, at + 1);
        }
        (Link::Space, at)
    }

    /// "thứ 2, 4 và 6", "T2-T6", "Mon, Wed–Fri", "thứ 2-4-6". `sure`: a word before it already says that days follow.
    fn list(&self, at: usize, sure: bool, english: bool) -> Option<List> {
        let first = self.day(at, english)?;
        let english = english || first.style == Style::English;
        let mut days = vec![first.day];
        let mut links = Vec::new();
        let (mut every, mut end) = (first.every, first.end);
        loop {
            let last = days[days.len() - 1];
            let (link, then) = self.link(end);
            let numbers = match link {
                _ if first.style == Style::English => false,
                Link::And => true,
                Link::To { loose } => !loose || first.style == Style::Long && self.key(end) == "-",
                // "thứ 2 4 6", but not "thứ 2 4 người họp".
                Link::Space => {
                    links.last() == Some(&Link::Space)
                        || (self.number(then, last)).is_some_and(|next| self.number(then + 1, next.day).is_some())
                }
            };
            let next = (self.day(then, english))
                .filter(|day| link != Link::Space || !day.doubtful)
                .or_else(|| self.number(then, last).filter(|_| numbers));
            let Some(next) = next else { break };
            links.push(link);
            days.push(next.day);
            every |= next.every;
            end = next.end;
        }
        if days.len() == 1 && first.doubtful && !sure {
            return None;
        }
        let to = |i: usize| matches!(links.get(i), Some(Link::To { .. }));
        let mut set = Days::NONE;
        for (i, &day) in days.iter().enumerate() {
            // Two in a row are no range.
            let range = to(i) && !to(i + 1) && !(i > 0 && to(i - 1));
            set = if range {
                set.with_range(day, days[i + 1])
            } else {
                set.with(day)
            };
        }
        every |= set.0.count_ones() > 1;
        Some(List { days: set, every, end })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON_FRI: u8 = 0b001_1111;

    #[track_caller]
    fn reads(text: &str, bits: u8, every: bool, rest: &str) {
        let read = read(text).unwrap_or_else(|| panic!("no days in {text}"));
        let Day::Week(days, which) = read.day else {
            panic!("{text}: {:?}", read.day)
        };
        assert_eq!(
            (days, which == Which::Every, read.rest),
            (Days(bits), every, rest),
            "{text}"
        );
    }

    #[test]
    fn vietnamese_days() {
        for text in [
            "các ngày thứ 2–6 họp daily",
            "thứ 2-6 họp daily",
            "T2-T6 họp daily",
            "t2-6 họp daily",
            "từ thứ 2 đến thứ 6 họp daily",
            "thứ hai tới thứ sáu họp daily",
            "ngày thường họp daily",
            "các ngày trong tuần họp daily",
            "mỗi ngày thứ 2, 3, 4, 5 và 6 họp daily",
        ] {
            reads(text, MON_FRI, true, "họp daily");
        }
        reads("thu 2-6 hop", MON_FRI, true, "hop");
        reads("mỗi ngày uống thuốc", 127, true, "uống thuốc");
        reads("hằng ngày uống 2 viên", 127, true, "uống 2 viên");
        reads("mỗi ngày 2 viên thuốc", 127, true, "2 viên thuốc");
        reads("mỗi sáng tập", 127, true, "tập");
        reads("mỗi tối thứ 7 xem phim", 0b010_0000, true, "xem phim");
        reads("t2 t4 t6 chạy bộ", 0b001_0101, true, "chạy bộ");
        reads("thứ 2, 4, 6 chạy bộ", 0b001_0101, true, "chạy bộ");
        reads("T7, CN dọn nhà", 0b110_0000, true, "dọn nhà");
        reads("mỗi cuối tuần dọn nhà", 0b110_0000, true, "dọn nhà");
        reads("t7-t2 trực", 0b110_0001, true, "trực");
        reads("thứ 6 hằng tuần báo cáo", 0b001_0000, true, "báo cáo");
        reads("chủ nhật hàng tuần gọi mẹ", 0b100_0000, true, "gọi mẹ");
        reads("mỗi thứ 6 báo cáo", 0b001_0000, true, "báo cáo");
    }

    #[test]
    fn one_day_alone_is_only_the_next_one() {
        reads("thứ 6 nộp báo cáo", 0b001_0000, false, "nộp báo cáo");
        reads("thứ 2 tới họp", 0b000_0001, false, "họp");
        reads("chủ nhật này đi chơi", 0b100_0000, false, "đi chơi");
        reads("thứ 2 tối họp", 0b000_0001, false, "tối họp");
        reads("Friday report", 0b001_0000, false, "report");
    }

    #[test]
    fn english_days() {
        reads("Mon-Fri standup", MON_FRI, true, "standup");
        reads("weekdays standup", MON_FRI, true, "standup");
        reads("every weekday standup", MON_FRI, true, "standup");
        reads("monday to friday standup", MON_FRI, true, "standup");
        reads("Mon, Wed, and Fri gym", 0b001_0101, true, "gym");
        reads("every day vitamins", 127, true, "vitamins");
        reads("everyday vitamins", 127, true, "vitamins");
        reads("every morning run", 127, true, "run");
        reads("on Fridays report", 0b001_0000, true, "report");
        reads("Sat, Sun clean", 0b110_0000, true, "clean");
        reads("Thu–Sat shift", 0b011_1000, true, "shift");
        reads("every Sun call mom", 0b100_0000, true, "call mom");
        reads("friday weekly report", 0b001_0000, true, "report");
    }

    #[test]
    fn other_words_stay_text() {
        for text in [
            "",
            "họp",
            "daily standup",
            "thu 2 triệu tiền nhà",
            "thư 2 trang",
            "sun cream",
            "sat down",
            "thu tiền",
            "hàng ngày mai về",
            "mới dậy",
            "mới sáng đã gọi",
            "hang day",
            "các bạn họp",
            "từ từ",
            "on time",
            "cuối tuần đi chơi",
            "- thứ 6 họp",
            ": thứ 6 họp",
            "every other day",
            "chú Nhật qua nhà",
            "Friday's report",
            "chiều hàng về",
            "t8 trống",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn every_label_is_understood_again() {
        for lang in [Lang::Vi, Lang::En] {
            for bits in 1..=127 {
                let label = Days(bits).label(lang);
                reads(&label, bits, true, "");
                reads(&format!("{label} họp daily"), bits, true, "họp daily");
                // What the reminder form writes, whatever the note is.
                for note in [
                    "T7 đi chơi",
                    "7 pm dinner",
                    "một viên",
                    "trong tuần này",
                    "hằng tuần",
                    "trừ CN",
                    "- 6 viên",
                ] {
                    reads(&format!("{label}: {note}"), bits, true, &format!(": {note}"));
                }
            }
        }
        let label = |bits: u8| (Days(bits).label(Lang::Vi), Days(bits).label(Lang::En));
        // The same examples are in reminder.test.ts.
        assert_eq!(label(127), ("mỗi ngày".into(), "every day".into()));
        assert_eq!(label(MON_FRI), ("T2–T6".into(), "Mon–Fri".into()));
        assert_eq!(label(0b110_0000), ("T7, CN".into(), "Sat, Sun".into()));
        assert_eq!(label(0b101_0111), ("T2–T4, T6, CN".into(), "Mon–Wed, Fri, Sun".into()));
        assert_eq!(label(0b001_0000), ("T6 hằng tuần".into(), "every Fri".into()));
    }

    #[test]
    fn accents_tell_words_apart() {
        reads("mỗi ngày một viên thuốc", 127, true, "một viên thuốc");
        reads("moi ngay mot vien thuoc", 127, true, "mot vien thuoc");
        reads("mỗi ngày thường xuyên uống nước", 127, true, "thường xuyên uống nước");
        reads("hằng ngày mai mối", 127, true, "mai mối");
        reads("thứ 6, ba mẹ về", 0b001_0000, false, ", ba mẹ về");
        reads("thứ 2, sau giờ làm đi gym", 0b000_0001, false, ", sau giờ làm đi gym");
        reads("thứ 2, bay ra Hà Nội", 0b000_0001, false, ", bay ra Hà Nội");
        reads("thứ 2, từ nay ăn kiêng", 0b000_0001, false, ", từ nay ăn kiêng");
        reads("thứ 3, tư vấn khách", 0b000_0010, false, ", tư vấn khách");
        reads("thứ 2 tối 3 người đi ăn", 0b000_0001, false, "tối 3 người đi ăn");
        reads("thu 2 toi 3 nguoi di an", 0b000_0001, false, "3 nguoi di an");
        reads("thu 2 toi thu 6 hop", MON_FRI, true, "hop");
    }

    #[test]
    fn a_number_after_the_days_is_a_day_only_in_a_list() {
        reads("thứ 7, 5 bạn qua nhà", 0b010_0000, false, ", 5 bạn qua nhà");
        reads("T6 - 2 viên thuốc", 0b001_0000, false, "- 2 viên thuốc");
        reads("T2 - 4 viên thuốc", 0b000_0001, false, "- 4 viên thuốc");
        reads("thứ 2 4 người họp", 0b000_0001, false, "4 người họp");
        reads("T2, 3 người họp", 0b000_0001, false, ", 3 người họp");
        reads("thứ 3, 5 vé xem phim", 0b000_0010, false, ", 5 vé xem phim");
        reads("thứ 2, 5 anh em đi nhậu", 0b000_0001, false, ", 5 anh em đi nhậu");
        reads("thứ 7, 3 mẹ con đi chơi", 0b010_0000, false, ", 3 mẹ con đi chơi");
        reads("thứ 2, 4 học tiếng Anh", 0b000_0101, true, "học tiếng Anh");
        reads("thứ 2, 4 anh văn", 0b000_0101, true, "anh văn");
        reads("thứ 2 tới 5 người họp", 0b000_0001, false, "5 người họp");
        reads("thứ 2, 5 giờ họp", 0b000_0001, false, ", 5 giờ họp");
        reads("thứ 2, 4 5:30 họp", 0b000_0101, true, "5:30 họp");
        reads("every Thu 2 emails", 0b000_1000, true, "2 emails");
        reads("Tue, Thu 7 pm dinner", 0b000_1010, true, "7 pm dinner");
        reads("thứ 2 - 6 họp", MON_FRI, true, "họp");
    }

    #[test]
    fn lists_are_written_in_many_ways() {
        for text in [
            "thứ 2-4-6 học",
            "T2-T4-T6 học",
            "thứ 2 - 4 - 6 học",
            "T2/T4/T6 học",
            "thứ 2/4/6 học",
            "thứ 2 4 6 học",
            "thứ 2, 4, 6 học",
            "thứ 2, thứ 4 và thứ 6 học",
            "thứ hai, thứ tư, thứ sáu học",
            "Mon/Wed/Fri học",
            "Mon-Wed-Fri học",
        ] {
            reads(text, 0b001_0101, true, "học");
        }
        reads("thứ 3-5-7 học", 0b010_1010, true, "học");
        reads("T2-T4, T6-CN trực", 0b111_0111, true, "trực");
        reads("mỗi ngày trừ chủ nhật tập", 0b011_1111, true, "tập");
        reads("every day except Sat, Sun run", MON_FRI, true, "run");
    }

    #[test]
    fn the_part_of_the_day_sets_the_hour() {
        let part = |text: &str| read(text).and_then(|read| read.part);
        assert_eq!(part("mỗi tối uống thuốc"), Some(Part::Evening));
        assert_eq!(part("sáng các ngày thứ 2-6 họp"), Some(Part::Morning));
        assert_eq!(part("chiều thứ 6 báo cáo"), Some(Part::Afternoon));
        assert_eq!(part("every night meds"), Some(Part::Night));
        assert_eq!(part("mỗi buổi sáng tập"), Some(Part::Morning));
        assert_eq!(part("mỗi ngày họp"), None);
        reads("sáng các ngày thứ 2-6 họp", MON_FRI, true, "họp");
        let hours = |part: Part| [1, 2, 5, 8, 11, 12, 20].map(|hour| part.hour(hour));
        assert_eq!(hours(Part::Morning), [1, 2, 5, 8, 11, 0, 20]);
        assert_eq!(hours(Part::Noon), [13, 14, 5, 8, 11, 12, 20]);
        assert_eq!(hours(Part::Afternoon), [13, 14, 17, 20, 23, 12, 20]);
        assert_eq!(hours(Part::Evening), [13, 14, 17, 20, 23, 0, 20]);
        assert_eq!(hours(Part::Night), [1, 2, 5, 20, 23, 0, 20]);
        assert_eq!(read_part("tối uống thuốc"), Some((Part::Evening, "uống thuốc")));
        assert_eq!(read_part("toi di hoc"), None);
        assert_eq!(read_part("tới nhà Nam"), None);
        assert_eq!(read_part("sáng tạo nội dung"), None);
        assert_eq!(read_part("night shift"), None);
    }

    #[test]
    fn which_of_the_days() {
        for (text, bits, which, rest) in [
            ("thứ 2 họp", 1, Which::Soonest, "họp"),
            ("thứ 2 này họp", 1, Which::Soonest, "họp"),
            ("thứ 2 tuần này họp", 1, Which::ThisWeek, "họp"),
            ("thứ 2 tới họp", 1, Which::AfterToday, "họp"),
            (
                "thứ 6 tới trường đón con",
                0b1_0000,
                Which::Soonest,
                "tới trường đón con",
            ),
            ("thứ 2 tuần sau họp", 1, Which::NextWeek, "họp"),
            ("thứ 2 tuần báo", 1, Which::Soonest, "tuần báo"),
            ("Monday next week report", 1, Which::NextWeek, "report"),
            ("next Monday report", 1, Which::AfterToday, "report"),
            ("this Fri report", 0b1_0000, Which::Soonest, "report"),
            ("t2,t4 tuần sau họp", 0b101, Which::NextWeek, "họp"),
            ("T2, T4 tới nhà Nam", 0b101, Which::Every, "tới nhà Nam"),
            ("tối cuối tuần này nhậu", 0b110_0000, Which::ThisWeek, "nhậu"),
            ("tối cuối tuần tới nhậu", 0b110_0000, Which::AfterToday, "nhậu"),
            ("cuối tuần này dọn nhà", 0b110_0000, Which::ThisWeek, "dọn nhà"),
            ("cuối tuần sau dọn nhà", 0b110_0000, Which::NextWeek, "dọn nhà"),
            ("tối cuối tuần sau nhậu", 0b110_0000, Which::NextWeek, "nhậu"),
            ("this weekend party", 0b110_0000, Which::ThisWeek, "party"),
            ("next weekend party", 0b110_0000, Which::NextWeek, "party"),
        ] {
            let read = read(text).unwrap_or_else(|| panic!("no days in {text}"));
            assert_eq!((read.day, read.rest), (Day::Week(Days(bits), which), rest), "{text}");
        }
        assert_eq!(read("next week review"), None);
    }

    #[test]
    fn days_ahead() {
        for (text, days, part, rest) in [
            ("hôm nay họp", 0, None, "họp"),
            ("tối nay họp", 0, Some(Part::Evening), "họp"),
            ("chiều hôm nay họp", 0, Some(Part::Afternoon), "họp"),
            ("mai họp", 1, None, "họp"),
            ("sáng mai họp", 1, Some(Part::Morning), "họp"),
            ("ngay mai hop", 1, None, "hop"),
            ("mốt họp", 2, None, "họp"),
            ("ngày kia họp", 2, None, "họp"),
            ("today call", 0, None, "call"),
            ("tonight movie", 0, Some(Part::Evening), "movie"),
            ("this afternoon call", 0, Some(Part::Afternoon), "call"),
            ("tomorrow call", 1, None, "call"),
            ("tomorrow morning call", 1, Some(Part::Morning), "call"),
        ] {
            let day = Day::Ahead(days);
            assert_eq!(read(text), Some(Read { day, part, rest }), "{text}");
        }
        for text in [
            "Mai sinh nhật",
            "mot vien thuoc",
            "nay mai",
            "kia là",
            "mái nhà",
            "this book",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn marks_before_the_text_go() {
        assert_eq!(without_mark(": họp"), "họp");
        assert_eq!(without_mark(" - họp"), "họp");
        assert_eq!(without_mark("-5 độ"), "-5 độ");
        assert_eq!(without_mark(":) cười"), ":) cười");
        assert_eq!(without_mark(":"), "");
        assert_eq!(without_mark("họp"), "họp");
    }
}
