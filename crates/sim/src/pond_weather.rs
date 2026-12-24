//! Weather of the fishing pond. It belongs to the pond and ignores the real weather of the chosen city. The pond's own
//! day and night (`fishing::pond_light`) split every hour into the stretches of `BOUNDS`: night 0–10, day 10–25, night
//! 25–40, day 40–50 and night 50–60 minutes. Each stretch is calm or has one kind of weather, picked by a fixed hash of
//! the date and hour: every PC gets the same schedule at any time and Settings can show it ahead.
//!
//! A stretch is calm in `CALM` percent of the cases, has ordinary weather in 56 and a magic one in 14.
//!
//! Every kind of weather causes one color variant of the fish (`fishing::weather_variant`). The six magic kinds
//! (rainbow, meteor shower, aurora, purple mist, bubbles, golden rain) are also mutations of the pond
//! (`Weather::mutation`): the water changes color and magic fish show up. Only one kind runs at a time, so there is never
//! a sun next to shooting stars or a rainbow at night.

use super::Sky;
use super::mutation::Mutation;
use serde::{Deserialize, Serialize};

/// Mốc (phút trong giờ) của các quãng: đêm, ngày, đêm, ngày, đêm.
pub const BOUNDS: [u32; 6] = [0, 10, 25, 40, 50, 60];
/// Percentage of the stretches without any weather.
const CALM: u32 = 30;
/// Salt of the hash. Another number gives another schedule.
const SALT: u64 = 0x7ea7_4e12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weather {
    /// Nắng, chỉ ban ngày.
    Sunny,
    Cloudy,
    Rain,
    /// Đêm trời quang, chỉ ban đêm: cá ánh trăng.
    Clear,
    Snow,
    /// Giông: cá sấm sét.
    Storm,
    Fog,
    /// Nắng nóng, chỉ ban ngày.
    Heat,
    /// Gió mạnh.
    Wind,
    /// Cầu vồng bắc qua ao, chỉ ban ngày.
    Rainbow,
    /// Mưa sao băng, chỉ ban đêm.
    Meteor,
    /// Cực quang, chỉ ban đêm.
    Aurora,
    /// Sương tím phủ mặt ao.
    Mist,
    /// Bong bóng nổi lên khắp ao.
    Bubbles,
    /// Mưa vàng.
    Gold,
}

impl Weather {
    pub const ALL: [Self; 15] = [
        Self::Sunny,
        Self::Cloudy,
        Self::Rain,
        Self::Clear,
        Self::Snow,
        Self::Storm,
        Self::Fog,
        Self::Heat,
        Self::Wind,
        Self::Rainbow,
        Self::Meteor,
        Self::Aurora,
        Self::Mist,
        Self::Bubbles,
        Self::Gold,
    ];
    /// Kinds of the pond's day and night. How often each one comes: `day_share`, `night_share`.
    pub const DAY: [Self; 12] = [
        Self::Sunny,
        Self::Cloudy,
        Self::Rain,
        Self::Heat,
        Self::Snow,
        Self::Storm,
        Self::Fog,
        Self::Wind,
        Self::Rainbow,
        Self::Mist,
        Self::Bubbles,
        Self::Gold,
    ];
    pub const NIGHT: [Self; 12] = [
        Self::Cloudy,
        Self::Rain,
        Self::Clear,
        Self::Snow,
        Self::Storm,
        Self::Fog,
        Self::Wind,
        Self::Meteor,
        Self::Aurora,
        Self::Mist,
        Self::Bubbles,
        Self::Gold,
    ];

    /// Percentage of the day stretches with this weather, 0 for the kinds that only come at night.
    fn day_share(self) -> u32 {
        match self {
            Self::Sunny => 13,
            Self::Cloudy => 10,
            Self::Rain => 8,
            Self::Heat => 7,
            Self::Wind => 6,
            Self::Fog => 5,
            Self::Snow => 4,
            Self::Storm => 3,
            Self::Mist | Self::Rainbow => 5,
            Self::Bubbles | Self::Gold => 2,
            Self::Clear | Self::Meteor | Self::Aurora => 0,
        }
    }

    /// Percentage of the night stretches with this weather, 0 for the kinds that only come by day.
    fn night_share(self) -> u32 {
        match self {
            Self::Clear => 13,
            Self::Cloudy => 10,
            Self::Rain => 8,
            Self::Fog | Self::Wind => 7,
            Self::Snow => 6,
            Self::Storm => 5,
            Self::Meteor | Self::Aurora => 4,
            Self::Mist | Self::Bubbles | Self::Gold => 2,
            Self::Sunny | Self::Heat | Self::Rainbow => 0,
        }
    }

    /// Tên như trong file chữ ("storm").
    pub fn key(self) -> &'static str {
        match self {
            Self::Sunny => "sunny",
            Self::Cloudy => "cloudy",
            Self::Rain => "rain",
            Self::Clear => "clear",
            Self::Snow => "snow",
            Self::Storm => "storm",
            Self::Fog => "fog",
            Self::Heat => "heat",
            Self::Wind => "wind",
            Self::Rainbow => "rainbow",
            Self::Meteor => "meteor",
            Self::Aurora => "aurora",
            Self::Mist => "mist",
            Self::Bubbles => "bubbles",
            Self::Gold => "gold",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|w| w.key() == key)
    }

    /// Đột biến của ao mà kiểu kỳ ảo này gây ra; thời tiết thường thì không có.
    pub fn mutation(self) -> Option<Mutation> {
        match self {
            Self::Rainbow => Some(Mutation::Rainbow),
            Self::Meteor => Some(Mutation::Meteor),
            Self::Aurora => Some(Mutation::Aurora),
            Self::Mist => Some(Mutation::Mist),
            Self::Bubbles => Some(Mutation::Bubbles),
            Self::Gold => Some(Mutation::Gold),
            _ => None,
        }
    }

    /// Trời cho hiệu ứng thời tiết quanh pet đang câu (`Ambience::place`): nắng nóng, cầu vồng, mưa vàng là trời nắng;
    /// gió mạnh, bong bóng là trời nhiều mây; sao băng, cực quang là trời quang; sương tím là sương mù.
    pub fn sky(self) -> Sky {
        match self {
            Self::Sunny | Self::Heat | Self::Rainbow | Self::Gold => Sky::Sunny,
            Self::Cloudy | Self::Wind | Self::Bubbles => Sky::Cloudy,
            Self::Rain => Sky::Rain,
            Self::Clear | Self::Meteor | Self::Aurora => Sky::Clear,
            Self::Snow => Sky::Snow,
            Self::Storm => Sky::Storm,
            Self::Fog | Self::Mist => Sky::Fog,
        }
    }
}

/// One stretch: its weather (`None`: calm) and the minutes of the hour where it starts and ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stretch {
    pub weather: Option<Weather>,
    pub start: u32,
    pub end: u32,
}

/// Các quãng thời tiết trong giờ `hour` ngày `year-month-day` (giờ địa phương), theo thứ tự thời gian.
pub fn stretches(year: i32, month: u32, day: u32, hour: u32) -> [Stretch; 5] {
    std::array::from_fn(|i| {
        let seed =
            (((i64::from(year) * 13 + i64::from(month)) * 32 + i64::from(day)) * 24 + i64::from(hour)) * 8 + i as i64;
        let mut state = seed as u64 ^ SALT;
        let mut next = || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        };
        // Even stretches are night.
        let share = if i % 2 == 0 {
            Weather::night_share
        } else {
            Weather::day_share
        };
        Stretch {
            weather: pick((next() * 100.0) as u32, share),
            start: BOUNDS[i],
            end: BOUNDS[i + 1],
        }
    })
}

/// Weather for a `roll` of 0–99 when each kind takes `share` percent; the first `CALM` rolls are calm.
fn pick(roll: u32, share: fn(Weather) -> u32) -> Option<Weather> {
    let mut left = roll.checked_sub(CALM)?;
    for weather in Weather::ALL {
        match left.checked_sub(share(weather)) {
            Some(rest) => left = rest,
            None => return Some(weather),
        }
    }
    None
}

/// Weather of the pond at `hour:minute` on `year-month-day`; `None` is calm.
pub fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Option<Weather> {
    let list = stretches(year, month, day, hour);
    list.iter().find(|s| minute < s.end).unwrap_or(&list[4]).weather
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fishing::{NIGHT_LIGHT, pond_light};
    use std::collections::HashMap;

    #[test]
    fn shares_add_up() {
        for (kinds, share) in [
            (Weather::DAY, Weather::day_share as fn(Weather) -> u32),
            (Weather::NIGHT, Weather::night_share),
        ] {
            let sum = |magic: bool| -> u32 {
                (Weather::ALL.into_iter())
                    .filter(|w| w.mutation().is_some() == magic)
                    .map(share)
                    .sum()
            };
            assert_eq!((CALM, sum(false), sum(true)), (30, 56, 14));
            assert!(Weather::ALL.into_iter().all(|w| kinds.contains(&w) == (share(w) > 0)));
            assert_eq!(pick(0, share), None);
            assert_eq!(pick(CALM - 1, share), None);
            assert!((CALM..100).all(|roll| pick(roll, share).is_some()));
        }
    }

    #[test]
    fn schedule_is_fixed_and_follows_the_shares() {
        assert_eq!(stretches(2026, 12, 6, 20), stretches(2026, 12, 6, 20));
        let mut seen: HashMap<(bool, Option<Weather>), usize> = HashMap::new();
        for day in 1..=28 {
            for month in 1..=12 {
                for hour in 0..24 {
                    for (i, s) in stretches(2026, month, day, hour).iter().enumerate() {
                        let night = pond_light(f64::from(s.start) + 1.0) < NIGHT_LIGHT;
                        assert_eq!(night, i % 2 == 0, "{s:?}");
                        *seen.entry((night, s.weather)).or_default() += 1;
                    }
                }
            }
        }
        for night in [false, true] {
            let total: usize = seen
                .iter()
                .filter(|((n, _), _)| *n == night)
                .map(|(_, count)| count)
                .sum();
            let share = |w: Option<Weather>| 100.0 * *seen.get(&(night, w)).unwrap_or(&0) as f64 / total as f64;
            assert!((share(None) - f64::from(CALM)).abs() < 1.5, "calm {}", share(None));
            for w in Weather::ALL {
                let wanted = if night { w.night_share() } else { w.day_share() };
                assert!(
                    (share(Some(w)) - f64::from(wanted)).abs() < 1.0,
                    "{w:?} {}",
                    share(Some(w))
                );
                assert_eq!(wanted == 0, share(Some(w)) == 0.0, "{w:?}");
            }
        }
    }

    #[test]
    fn ten_doc_lai_duoc() {
        for w in Weather::ALL {
            assert_eq!(Weather::from_key(w.key()), Some(w));
            assert_eq!(serde_json::to_string(&w).unwrap(), format!("\"{}\"", w.key()));
        }
    }

    #[test]
    fn dung_quang_theo_phut() {
        let list = stretches(2026, 3, 4, 9);
        assert_eq!(at(2026, 3, 4, 9, 0), list[0].weather);
        assert_eq!(at(2026, 3, 4, 9, 24), list[1].weather);
        assert_eq!(at(2026, 3, 4, 9, 25), list[2].weather);
        assert_eq!(at(2026, 3, 4, 9, 59), list[4].weather);
    }
}
