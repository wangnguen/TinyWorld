//! What is playing on the computer and how to skip tracks. `tinyworld-backend` reads it from Windows.

use serde::Serialize;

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
    /// The sound comes from another tab of the same browser than the one Windows controls: only the title and the volume
    /// of the browser are known, and no command reaches that tab.
    pub elsewhere: bool,
}

/// A media session Windows lists, as `best` compares them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Candidate {
    pub playing: bool,
    /// Sound came out of the app a moment ago.
    pub heard: bool,
    /// It has a length and can be seeked: a song or a video rather than a call or a live page.
    pub track: bool,
    /// The app followed until now.
    pub followed: bool,
    /// The session Windows picks for the media keys.
    pub current: bool,
}

/// The session to follow. What can be heard wins over a page that only says it is playing. The app followed until now
/// stays when it is paused or when a clip starts beside it, so the panel does not jump to something else.
pub fn best(candidates: &[Candidate]) -> Option<usize> {
    let rank = |c: &Candidate| (c.playing && c.heard, c.track, c.followed, c.playing, c.current);
    // The first of equals.
    (0..candidates.len()).rev().max_by_key(|&i| rank(&candidates[i]))
}

/// What Chromium browsers add to the name of a tab that makes sound (English, Vietnamese).
const TAB_SOUND: [&str; 4] = [
    " - Audio playing",
    " - Phát âm thanh",
    " - Video playing in picture-in-picture mode",
    " - Đang phát video ở chế độ hình trong hình",
];

/// Title of the tab that makes sound when it is not the one Windows reports (`reported`). Chromium reports the tab that
/// took the sound last, even once it is paused and an older tab goes on playing.
pub fn other_sounding_tab(tabs: &[String], reported: &str) -> Option<String> {
    let reported = reported.trim().to_lowercase();
    let sounding: Vec<&str> = tabs
        .iter()
        .filter_map(|tab| TAB_SOUND.iter().find_map(|mark| tab.find(mark)).map(|end| &tab[..end]))
        .collect();
    // The reported tab keeps its mark for a second or two after a pause.
    if !reported.is_empty() && sounding.iter().any(|tab| tab.to_lowercase().contains(&reported)) {
        return None;
    }
    sounding.into_iter().map(tab_song).find(|title| !title.is_empty())
}

/// "(3) Song - YouTube" is "Song".
fn tab_song(tab: &str) -> String {
    let tab = tab.trim();
    let tab = tab
        .strip_prefix('(')
        .and_then(|rest| rest.split_once(") "))
        .filter(|(count, _)| count.chars().all(|c| c.is_ascii_digit() || c == '+'))
        .map_or(tab, |(_, rest)| rest);
    tab.strip_suffix(" - YouTube").unwrap_or(tab).trim().to_owned()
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

#[cfg(test)]
mod tests {
    use super::*;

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
            elsewhere: false,
        }
    }

    #[test]
    fn follows_the_app_that_is_heard() {
        let music = Candidate {
            playing: true,
            heard: true,
            track: true,
            ..Candidate::default()
        };
        let silent = Candidate {
            heard: false,
            current: true,
            ..music
        };
        assert_eq!(best(&[silent, music]), Some(1), "a silent page loses to the music");
        let followed = Candidate {
            followed: true,
            ..music
        };
        let clip = Candidate { current: true, ..music };
        assert_eq!(
            best(&[clip, followed]),
            Some(1),
            "a clip in another app does not take over"
        );
        let paused = Candidate {
            playing: false,
            heard: false,
            ..followed
        };
        assert_eq!(best(&[silent, paused]), Some(1), "a paused song stays, so it can go on");
        assert_eq!(best(&[clip, paused]), Some(0), "unless something else is heard");
        let call = Candidate {
            track: false,
            ..followed
        };
        assert_eq!(best(&[call, music]), Some(1), "a song wins over a call");
        assert_eq!(best(&[music, music]), Some(0));
        assert_eq!(best(&[]), None);
    }

    #[test]
    fn finds_the_tab_that_sounds_instead_of_the_reported_one() {
        let tabs = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        let two = tabs(&["(3) Older - YouTube - Audio playing", "Clip - YouTube"]);
        assert_eq!(other_sounding_tab(&two, "Clip").as_deref(), Some("Older"));
        assert_eq!(other_sounding_tab(&two, "Older"), None);
        let vi = tabs(&["Bài (Live) - Phát âm thanh - Mức sử dụng bộ nhớ - 200 MB"]);
        assert_eq!(other_sounding_tab(&vi, "Clip").as_deref(), Some("Bài (Live)"));
        let lingering = tabs(&["Clip - YouTube - Audio playing", "Older - Audio playing"]);
        assert_eq!(other_sounding_tab(&lingering, "Clip"), None);
        assert_eq!(other_sounding_tab(&tabs(&["Clip", "News"]), "Clip"), None);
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
}
