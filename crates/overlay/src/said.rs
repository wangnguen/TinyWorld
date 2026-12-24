//! What the pets already said today (occasions, the ghost), the last bedtime and the newest version they announced, so
//! that restarting the app does not repeat it. Saved in `said.json` in the data folder; if it is lost, a line is said once
//! more at worst.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::PathBuf;
use tinyworld_backend::activity::BEDTIME_MINUTES;
use tinyworld_backend::storage::write_atomic;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct File {
    /// Day of `keys`, such as "2026-10-01".
    day: String,
    keys: BTreeSet<String>,
    /// Newest version announced (update.rs).
    update_said: Option<String>,
    /// The bedtime (minute of the day) that was last said, and when (ms since 1970).
    bedtime: Option<(u16, i64)>,
}

pub struct Said {
    path: PathBuf,
    file: File,
}

impl Said {
    pub fn load(path: PathBuf) -> Self {
        let file = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Self { path, file }
    }

    pub fn has(&self, day: &str, key: &str) -> bool {
        self.file.day == day && self.file.keys.contains(key)
    }

    pub fn add(&mut self, day: &str, key: &str) {
        if day != self.file.day {
            self.file.day = day.to_owned();
            self.file.keys.clear();
        }
        self.file.keys.insert(key.to_owned());
        self.save();
    }

    pub fn update_said(&self) -> Option<&str> {
        self.file.update_said.as_deref()
    }

    pub fn set_update_said(&mut self, version: &str) {
        self.file.update_said = Some(version.to_owned());
        self.save();
    }

    /// `bedtime` was already said, less than `BEDTIME_MINUTES` before `now` (ms since 1970).
    pub fn bedtime_said(&self, bedtime: u16, now: i64) -> bool {
        let length = i64::from(BEDTIME_MINUTES) * 60_000;
        self.file
            .bedtime
            .is_some_and(|(minute, at)| minute == bedtime && (0..length).contains(&(now - at)))
    }

    pub fn set_bedtime_said(&mut self, bedtime: u16, now: i64) {
        self.file.bedtime = Some((bedtime, now));
        self.save();
    }

    fn save(&self) {
        let result = serde_json::to_vec(&self.file)
            .map_err(|e| e.to_string())
            .and_then(|bytes| write_atomic(&self.path, &bytes).map_err(|e| e.message));
        if let Err(e) = result {
            log!("Không lưu được said.json: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bedtime_is_not_said_again_after_a_restart() {
        let path = std::env::temp_dir().join(format!("tinyworld-said-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let (minute, now) = (60_000, 1_765_000_000_000);
        let mut said = Said::load(path.clone());
        assert!(!said.bedtime_said(1380, now));
        said.set_bedtime_said(1380, now);
        let again = Said::load(path.clone());
        assert!(again.bedtime_said(1380, now + 119 * minute));
        assert!(!again.bedtime_said(1390, now + minute), "another time");
        assert!(!again.bedtime_said(1380, now + 24 * 60 * minute), "the next day");
        let _ = std::fs::remove_file(&path);
    }
}
