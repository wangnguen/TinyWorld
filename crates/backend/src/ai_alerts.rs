//! When a pet tells about the limits of Claude Code and Codex: once when one is almost used up, and once when that one
//! starts again. What was told is kept in `ai-limits.json`, so that restarting the app does not repeat it.

use crate::ai_limits::{Limits, State, Tool, Window};
use crate::storage::write_atomic;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const FILE: &str = "ai-limits.json";
/// Percent that are left when a limit counts as almost used up, and as started again. In between nothing is told.
const LOW: f64 = 10.0;
const FULL: f64 = 50.0;
/// Seconds after which it is no news any more that a limit has started again.
const FRESH: i64 = 60 * 60;

#[derive(Debug, Clone, PartialEq)]
pub enum Alert {
    Low(Tool, Window),
    Again(Tool, Window),
}

#[derive(Default)]
pub struct Alerts {
    path: PathBuf,
    /// The limits that were told to be low, with the time at which they start again.
    low: BTreeMap<String, Option<i64>>,
}

impl Alerts {
    pub fn load(path: PathBuf) -> Self {
        let low = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self { path, low }
    }

    /// What to tell after `limits` were read at `now` (Unix seconds).
    pub fn read(&mut self, limits: &[Limits], now: i64) -> Vec<Alert> {
        let mut alerts = Vec::new();
        let mut changed = false;
        for limits in limits {
            let State::Ready { windows, .. } = &limits.state else {
                continue;
            };
            for window in windows {
                // Read before the limit started again.
                if window.resets.is_some_and(|at| at <= now) {
                    continue;
                }
                let model = window.model.as_deref().unwrap_or_default();
                let key = format!("{}:{}:{model}", limits.tool.id(), window.minutes);
                let told = self.low.get(&key).copied();
                // The limit that was told has started again meanwhile, whether or not the new one is low as well.
                let over = told.flatten().is_some_and(|at| at <= now);
                if window.left <= LOW && (told.is_none() || over) {
                    self.low.insert(key, window.resets);
                    alerts.push(Alert::Low(limits.tool, window.clone()));
                    changed = true;
                } else if window.left >= FULL && told.is_some() {
                    self.low.remove(&key);
                    if told.flatten().is_none_or(|at| now - at < FRESH) {
                        alerts.push(Alert::Again(limits.tool, window.clone()));
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.save();
        }
        alerts
    }

    fn save(&self) {
        let result = serde_json::to_vec(&self.low)
            .map_err(|e| e.to_string())
            .and_then(|bytes| write_atomic(&self.path, &bytes).map_err(|e| e.message));
        if let Err(e) = result {
            log!("Could not save {FILE}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_limits::SESSION_MINUTES;

    const NOW: i64 = 1_800_000_000;
    const HOUR: i64 = 3600;

    fn limits(left: f64, resets: i64) -> Vec<Limits> {
        let windows = vec![Window {
            minutes: SESSION_MINUTES,
            model: None,
            left,
            resets: Some(resets),
        }];
        vec![Limits {
            tool: Tool::Claude,
            state: State::Ready { windows, at: NOW },
            busy: false,
        }]
    }

    /// `true` for each limit that is low, `false` for each that started again.
    fn told(alerts: &mut Alerts, left: f64, resets: i64, now: i64) -> Vec<bool> {
        (alerts.read(&limits(left, resets), now).iter())
            .map(|alert| matches!(alert, Alert::Low(..)))
            .collect()
    }

    fn fresh(name: &str) -> Alerts {
        let path = std::env::temp_dir().join(format!("tinyworld-alerts-{}-{name}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Alerts::load(path)
    }

    #[test]
    fn a_low_limit_is_told_once_and_again_when_it_is_back() {
        let mut alerts = fresh("once");
        let end = NOW + HOUR;
        assert!(told(&mut alerts, 60.0, end, NOW).is_empty());
        assert_eq!(told(&mut alerts, 9.0, end, NOW), [true]);
        assert!(told(&mut alerts, 4.0, end + 40, NOW + 300).is_empty());
        // Restarted.
        let mut alerts = Alerts::load(alerts.path.clone());
        assert!(told(&mut alerts, 3.0, end, NOW + 600).is_empty());
        assert_eq!(told(&mut alerts, 100.0, end + 5 * HOUR, end + 60), [false]);
        assert!(told(&mut alerts, 98.0, end + 5 * HOUR, end + 400).is_empty());
        let _ = std::fs::remove_file(&alerts.path);
    }

    #[test]
    fn old_news_is_not_told() {
        let mut alerts = fresh("old");
        let end = NOW + HOUR;
        assert_eq!(told(&mut alerts, 5.0, end, NOW), [true]);
        assert!(
            told(&mut alerts, 5.0, end, end + 10).is_empty(),
            "a reading from before it started again"
        );
        assert!(told(&mut alerts, 100.0, end + 9 * HOUR, end + 8 * HOUR).is_empty());
        // Low again in the next one.
        assert_eq!(told(&mut alerts, 5.0, end + 9 * HOUR, end + 8 * HOUR), [true]);
        let _ = std::fs::remove_file(&alerts.path);
    }

    #[test]
    fn a_limit_that_is_low_twice_in_a_row_is_told_twice() {
        let mut alerts = fresh("twice");
        let end = NOW + HOUR;
        assert_eq!(told(&mut alerts, 5.0, end, NOW), [true]);
        assert_eq!(told(&mut alerts, 8.0, end + 5 * HOUR, end + 4 * HOUR), [true]);
        let _ = std::fs::remove_file(&alerts.path);
    }
    #[test]
    fn nothing_is_told_without_numbers() {
        let mut alerts = fresh("silent");
        assert_eq!(told(&mut alerts, 5.0, NOW + HOUR, NOW), [true]);
        let states = [
            State::Waiting,
            State::SignedOut,
            State::SigningIn,
            State::NoPlan,
            State::Failed,
        ];
        for state in states {
            let limits = [Tool::Claude, Tool::Codex].map(|tool| Limits {
                tool,
                state: state.clone(),
                busy: false,
            });
            assert!(alerts.read(&limits, NOW + 2 * HOUR).is_empty(), "{state:?}");
        }
        assert!(alerts.read(&[], NOW).is_empty(), "neither tool is installed");
        assert_eq!(alerts.low.len(), 1, "a break in the readings forgets nothing");
        let _ = std::fs::remove_file(&alerts.path);
    }
}
