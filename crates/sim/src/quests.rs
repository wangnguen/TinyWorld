//! Daily fishing quests: three per day, one of each `Level`, picked by a fixed hash of the date. Every PC gets the same
//! ones and nothing has to be stored except how far the player is. Weather quests only ask for weather that the pond
//! really gets often enough that day (`pond_weather::stretches`), so every quest can be finished.

use super::fishing::{Catch, NIGHT_LIGHT, TABLE, Tier, pond_light};
use super::pond_weather::{Weather, stretches};
use serde::Serialize;

/// Quests per day.
pub const COUNT: usize = 3;
/// Hours in which a weather quest must be possible: most people are at the PC then.
const AWAKE: std::ops::Range<u32> = 8..23;
/// Times the weather of a quest has to come within `AWAKE`.
const LEAST_STRETCHES: usize = 4;
/// Salt of the hash. Another number gives other quests.
const SALT: u64 = 0x51_4e57_f15b;

/// What a catch has to be.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase", tag = "kind")]
pub enum Goal {
    /// Any fish. Junk never counts, for no quest.
    Any,
    /// While it is day at the pond.
    Day,
    Night,
    /// In this weather of the pond.
    Weather {
        weather: Weather,
    },
    /// Rare or better.
    Rare,
    /// Any color variant.
    Variant,
    /// At least this long (cm).
    Size {
        size: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Quest {
    #[serde(flatten)]
    pub goal: Goal,
    /// Fish needed.
    pub need: u32,
    /// Coins for finishing it.
    pub reward: u64,
}

impl Goal {
    /// Whether `catch` counts, made in `minute` of the hour with this weather of the pond.
    pub fn takes(self, catch: &Catch, minute: f64, weather: Option<Weather>) -> bool {
        let species = &TABLE.fish[catch.species];
        if species.tier == Tier::Junk || catch.practice {
            return false;
        }
        match self {
            Self::Any => true,
            Self::Day => pond_light(minute) >= NIGHT_LIGHT,
            Self::Night => pond_light(minute) < NIGHT_LIGHT,
            Self::Weather { weather: wanted } => weather == Some(wanted),
            Self::Rare => species.tier != Tier::Common,
            Self::Variant => catch.variant.is_some(),
            Self::Size { size } => catch.size.is_some_and(|cm| cm >= f64::from(size)),
        }
    }
}

/// The quests of `year-month-day`, the easiest first.
pub fn of_day(year: i32, month: u32, day: u32) -> [Quest; COUNT] {
    let seed = (i64::from(year) * 13 + i64::from(month)) * 32 + i64::from(day);
    let mut state = seed as u64 ^ SALT;
    let mut next = |below: usize| {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % below as u64) as usize
    };
    let quest = |goal, need, reward| Quest { goal, need, reward };
    let easy = [
        quest(Goal::Any, 8, 40),
        quest(Goal::Any, 10, 50),
        quest(Goal::Day, 5, 40),
        quest(Goal::Night, 6, 40),
    ];
    let hard = [
        quest(Goal::Rare, 4, 100),
        quest(Goal::Rare, 5, 120),
        quest(Goal::Variant, 2, 120),
        quest(Goal::Size { size: 40 }, 3, 100),
        quest(Goal::Size { size: 80 }, 1, 120),
    ];
    let weathers = common_weathers(year, month, day);
    let middle = match weathers.len() {
        // Never seen in practice, but a quest that cannot be finished would be worse than a plain one.
        0 => quest(Goal::Any, 12, 70),
        n => quest(
            Goal::Weather {
                weather: weathers[next(n)],
            },
            3,
            80,
        ),
    };
    [easy[next(easy.len())], middle, hard[next(hard.len())]]
}

/// The kinds of weather that come at least `LEAST_STRETCHES` times during `AWAKE` that day.
fn common_weathers(year: i32, month: u32, day: u32) -> Vec<Weather> {
    let seen: Vec<Weather> = AWAKE
        .flat_map(|hour| stretches(year, month, day, hour))
        .filter_map(|s| s.weather)
        .collect();
    Weather::ALL
        .into_iter()
        .filter(|w| seen.iter().filter(|s| *s == w).count() >= LEAST_STRETCHES)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fishing::Variant;
    use std::collections::HashSet;

    fn catch(tier: Tier, size: Option<f64>, variant: Option<Variant>) -> Catch {
        Catch {
            species: TABLE.fish.iter().position(|f| f.tier == tier).unwrap(),
            size,
            variant,
            record: false,
            practice: false,
        }
    }

    #[test]
    fn a_year_of_quests_is_fixed_varied_and_possible() {
        let mut goals = HashSet::new();
        for month in 1..=12 {
            for day in 1..=28 {
                let quests = of_day(2027, month, day);
                assert_eq!(quests, of_day(2027, month, day));
                for q in quests {
                    assert!(q.need > 0 && q.reward > 0);
                    goals.insert(serde_json::to_string(&q.goal).unwrap());
                }
                let Goal::Weather { weather } = quests[1].goal else {
                    panic!("no common weather on {month}-{day}");
                };
                assert!(common_weathers(2027, month, day).contains(&weather));
                assert!(quests[0].reward < quests[1].reward && quests[1].reward < quests[2].reward);
            }
        }
        assert!(goals.len() >= 12, "{goals:?}");
        assert_ne!(of_day(2027, 1, 1), of_day(2027, 1, 2));
    }

    #[test]
    fn every_goal_takes_only_its_fish() {
        let (night, day) = (5.0, 15.0);
        let small = catch(Tier::Common, Some(12.0), None);
        let big = catch(Tier::Epic, Some(80.0), Some(Variant::Gold));
        let rain = Goal::Weather { weather: Weather::Rain };
        assert!(Goal::Any.takes(&small, day, None));
        assert!(Goal::Day.takes(&small, day, None) && !Goal::Day.takes(&small, night, None));
        assert!(Goal::Night.takes(&small, night, None) && !Goal::Night.takes(&small, day, None));
        assert!(rain.takes(&small, day, Some(Weather::Rain)));
        assert!(!rain.takes(&small, day, Some(Weather::Snow)) && !rain.takes(&small, day, None));
        assert!(Goal::Rare.takes(&big, day, None) && !Goal::Rare.takes(&small, day, None));
        assert!(Goal::Variant.takes(&big, day, None) && !Goal::Variant.takes(&small, day, None));
        let long = Goal::Size { size: 80 };
        assert!(long.takes(&big, day, None) && !long.takes(&small, day, None));
    }

    #[test]
    fn junk_and_practice_catches_never_count() {
        assert!(!Goal::Any.takes(&catch(Tier::Junk, None, None), 15.0, None));
        let practice = Catch {
            practice: true,
            ..catch(Tier::Rare, Some(90.0), None)
        };
        assert!(!Goal::Any.takes(&practice, 15.0, None));
    }

    #[test]
    fn settings_reads_a_flat_object() {
        let quest = Quest {
            goal: Goal::Weather { weather: Weather::Rain },
            need: 3,
            reward: 80,
        };
        let json = serde_json::to_value(quest).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "weather", "weather": "rain", "need": 3, "reward": 80 })
        );
    }
}
