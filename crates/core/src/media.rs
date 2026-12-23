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
        }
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
