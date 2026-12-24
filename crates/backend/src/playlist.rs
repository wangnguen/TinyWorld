//! Danh sách nhạc của góc nghe nhạc: các bài YouTube người dùng dán vào Giao việc hoặc thẻ danh sách, lưu ở
//! `playlist.json`. Phát cả danh sách bằng một tab `watch_videos?video_ids=…` (YouTube dựng playlist tạm nên nút bài
//! trước, bài sau dùng được). Tên bài lấy từ oEmbed của YouTube (không cần khoá), khớp với bài đang phát theo tên.
//!
//! Không đọc được hàng đợi của YouTube: nhảy tới một bài trong tab đang phát thì bấm "bài sau" liên tiếp (`plan_jump`),
//! xa quá hay bài không có trong tab đó thì mở tab mới bắt đầu từ bài ấy.

use crate::error::{AppError, AppResult};
use crate::i18n;
use crate::media::NowPlaying;
use crate::storage::write_atomic;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// `watch_videos` nhận tối đa chừng này bài.
pub const MAX_TRACKS: usize = 50;
/// Nhảy xa hơn chừng này bài thì mở tab mới thay vì bấm "bài sau" từng bài (mỗi bài mất một hai giây).
pub const MAX_JUMP: usize = 10;
const TITLE_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_TITLE: usize = 200;

/// Một bài trong danh sách.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Track {
    /// Mã video YouTube (11 ký tự).
    pub id: String,
    /// Tên bài như YouTube báo; chưa lấy được thì rỗng (`label`).
    #[serde(default)]
    pub title: String,
}

impl Track {
    /// Tên để hiện: tên bài, chưa có thì link ngắn.
    pub fn label(&self) -> String {
        if self.title.is_empty() {
            format!("youtu.be/{}", self.id)
        } else {
            self.title.clone()
        }
    }
}

/// Kho danh sách nhạc: đọc lúc mở app, ghi file mỗi lần đổi. Nhớ thêm thứ tự bài của tab đang phát (`session`).
pub struct Playlist {
    path: Option<PathBuf>,
    /// Không đọc được file cũ mà cũng không cất nó sang bên được: không ghi, kẻo đè mất danh sách cũ.
    locked: bool,
    tracks: Mutex<Vec<Track>>,
    /// Mã các bài theo thứ tự trong tab `watch_videos` mở gần nhất.
    session: Mutex<Vec<String>>,
}

impl Playlist {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join("playlist.json");
        let read = std::fs::read(&path)
            .map_err(|e| (e.kind(), e.to_string()))
            .and_then(|bytes| {
                serde_json::from_slice::<Vec<Track>>(&bytes)
                    .map_err(|e| (std::io::ErrorKind::InvalidData, e.to_string()))
            });
        let (mut tracks, locked) = match read {
            Ok(tracks) => (tracks, false),
            Err((std::io::ErrorKind::NotFound, _)) => (Vec::new(), false),
            // File hỏng hay đang bị khoá: cất sang bên để lần ghi sau không đè mất, cất không được thì không ghi.
            Err((_, error)) => {
                let aside = data_dir.join("playlist.bad.json");
                let moved = std::fs::rename(&path, &aside);
                log!(
                    "Không đọc được danh sách nhạc ({error}), {}",
                    match &moved {
                        Ok(()) => format!("đã cất sang {}", aside.display()),
                        Err(e) => format!("không cất sang bên được ({e}), tạm không ghi"),
                    }
                );
                (Vec::new(), moved.is_err())
            }
        };
        let mut seen = std::collections::HashSet::new();
        tracks.retain(|t| valid_id(&t.id) && seen.insert(t.id.clone()));
        tracks.truncate(MAX_TRACKS);
        Self {
            path: Some(path),
            locked,
            tracks: Mutex::new(tracks),
            session: Mutex::default(),
        }
    }

    /// Kho chỉ nằm trong bộ nhớ (test).
    pub fn in_memory() -> Self {
        Self {
            path: None,
            locked: false,
            tracks: Mutex::default(),
            session: Mutex::default(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Track>> {
        self.tracks.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn write(&self, tracks: &[Track]) -> AppResult<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if self.locked {
            return Err(AppError::internal(i18n::t("errors.playlistSave")));
        }
        let bytes = serde_json::to_vec_pretty(tracks).map_err(|e| AppError::internal(e.to_string()))?;
        write_atomic(path, &bytes)
    }

    pub fn list(&self) -> Vec<Track> {
        self.lock().clone()
    }

    /// Thêm bài `id` vào cuối. Trả về chỗ của bài và có phải bài mới không (đã có thì giữ chỗ cũ); đầy thì báo lỗi.
    pub fn add(&self, id: &str, title: &str) -> AppResult<(usize, bool)> {
        let mut tracks = self.lock();
        if let Some(i) = tracks.iter().position(|t| t.id == id) {
            return Ok((i, false));
        }
        if tracks.len() >= MAX_TRACKS {
            let max = MAX_TRACKS.to_string();
            return Err(AppError::bad_request(i18n::tf(
                "assistant.replies.musicFull",
                &[("max", &max)],
            )));
        }
        tracks.push(Track {
            id: id.to_owned(),
            title: clip(title),
        });
        if let Err(error) = self.write(&tracks) {
            tracks.pop();
            return Err(error);
        }
        Ok((tracks.len() - 1, true))
    }

    /// Ghi tên bài `id` (lấy được tên sau khi đã thêm).
    pub fn set_title(&self, id: &str, title: &str) -> AppResult<()> {
        let mut tracks = self.lock();
        let Some(track) = tracks.iter_mut().find(|t| t.id == id) else {
            return Ok(());
        };
        if track.title == title || title.is_empty() {
            return Ok(());
        }
        track.title = clip(title);
        self.write(&tracks)
    }

    /// Xoá bài thứ `index` (từ 0); không có thì `None`.
    pub fn remove(&self, index: usize) -> AppResult<Option<Track>> {
        let mut tracks = self.lock();
        if index >= tracks.len() {
            return Ok(None);
        }
        let track = tracks.remove(index);
        if let Err(error) = self.write(&tracks) {
            tracks.insert(index, track);
            return Err(error);
        }
        Ok(Some(track))
    }

    /// Mã các bài chưa có tên (lấy tên lúc thêm bị lỗi mạng).
    pub fn untitled(&self) -> Vec<String> {
        self.lock()
            .iter()
            .filter(|t| t.title.is_empty())
            .map(|t| t.id.clone())
            .collect()
    }

    /// Nhớ thứ tự bài của tab vừa mở (`play_url`).
    pub fn set_session(&self, ids: Vec<String>) {
        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = ids;
    }

    pub fn session(&self) -> Vec<String> {
        self.session.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn clip(text: &str) -> String {
    text.trim().chars().take(MAX_TITLE).collect()
}

/// Mã video YouTube: 11 ký tự chữ, số, `-`, `_`.
pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 11 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Tách `https://host/path?query` thành tên miền (chữ thường, bỏ `www.`, `m.`) và phần sau.
fn split_url(word: &str) -> Option<(String, &str)> {
    let rest = word
        .strip_prefix("https://")
        .or_else(|| word.strip_prefix("http://"))
        .unwrap_or(word);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let host = host
        .strip_prefix("www.")
        .or_else(|| host.strip_prefix("m."))
        .unwrap_or(&host)
        .to_owned();
    (!host.is_empty()).then_some((host, path))
}

/// Mã video của link YouTube `word` (`youtube.com/watch?v=`, `youtu.be/`, `music.youtube.com`, `shorts/`, `live/`,
/// `embed/`).
fn youtube_id(word: &str) -> Option<String> {
    let (host, path) = split_url(word)?;
    let id = match host.as_str() {
        "youtu.be" => path.split(['?', '/', '#', '&']).next()?,
        "youtube.com" | "music.youtube.com" => {
            let (route, query) = path.split_once('?').unwrap_or((path, ""));
            match route.split('/').collect::<Vec<_>>().as_slice() {
                ["watch"] | ["watch", ""] => query.split(['&', '#']).find_map(|pair| pair.strip_prefix("v="))?,
                ["shorts" | "live" | "embed", id, ..] => id,
                _ => return None,
            }
        }
        _ => return None,
    };
    valid_id(id).then(|| id.to_owned())
}

/// Các chữ trong `text` trông như link (bỏ dấu câu dính hai đầu).
fn links(text: &str) -> impl Iterator<Item = &str> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| matches!(c, '<' | '>' | '(' | ')' | '"' | '\'' | ',' | '.')))
        .filter(|w| w.starts_with("http://") || w.starts_with("https://") || w.contains("youtu"))
}

/// Mã video của link YouTube đầu tiên trong `text`.
pub fn video_id(text: &str) -> Option<String> {
    links(text).find_map(youtube_id)
}

/// Trang nghe nhạc khác YouTube: mở link thì gọi góc nhạc, nhưng không vào danh sách.
const MUSIC_HOSTS: [&str; 9] = [
    "soundcloud.com",
    "open.spotify.com",
    "zingmp3.vn",
    "nhaccuatui.com",
    "music.apple.com",
    "mixcloud.com",
    "deezer.com",
    "tidal.com",
    "bandcamp.com",
];

/// Link nhạc (không phải YouTube) đầu tiên trong `text` và tên trang (`soundcloud.com`).
pub fn music_link(text: &str) -> Option<(String, String)> {
    links(text).find_map(|word| {
        if !word.starts_with("http") {
            return None;
        }
        let (host, _) = split_url(word)?;
        let site = MUSIC_HOSTS
            .iter()
            .find(|h| host == **h || host.ends_with(&format!(".{h}")))?;
        Some((word.to_owned(), (*site).to_owned()))
    })
}

/// Từ (đã bỏ dấu) được đi kèm link mà vẫn là lệnh mở nhạc: "mở bài này", "nghe nhạc này giúp mình nha", "play this".
const LINK_WORDS: [&str; 30] = [
    "mo", "bat", "phat", "nghe", "nhac", "bai", "nay", "video", "link", "di", "nha", "nhe", "voi", "giup", "minh",
    "tui", "toi", "cho", "len", "play", "open", "this", "song", "music", "please", "listen", "to", "the", "pet", "oi",
];

/// Dán link (kèm vài chữ như "mở bài này") là lệnh mở nhạc; câu khác kèm link (hỏi video nói gì, nhờ tóm tắt...) thì
/// không.
pub fn only_link(text: &str) -> bool {
    let rest: Vec<&str> = text.split_whitespace().filter(|w| links(w).next().is_none()).collect();
    let rest = crate::text::fold_vi(&rest.join(" "));
    rest.split_whitespace().all(|word| LINK_WORDS.contains(&word))
}

pub fn watch_url(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

/// Thứ tự bài khi phát cả danh sách từ bài thứ `start`: từ bài đó tới cuối rồi vòng lại đầu.
pub fn session_from(tracks: &[Track], start: usize) -> Vec<String> {
    let n = tracks.len();
    (0..n).map(|i| tracks[(start + i) % n].id.clone()).collect()
}

/// Link phát các bài `ids` theo thứ tự trong một tab (YouTube dựng playlist tạm).
pub fn play_url(ids: &[String]) -> String {
    format!("https://www.youtube.com/watch_videos?video_ids={}", ids.join(","))
}

/// Tên gần khớp cần ít nhất chừng này chữ (tên ngắn quá dễ trùng nhầm).
const SIMILAR_MIN_WORDS: usize = 3;

/// Các chữ của tên bài để so: chữ thường, bỏ dấu câu, bỏ đuôi " - YouTube" trình duyệt có khi thêm.
fn title_words(title: &str) -> Vec<String> {
    let text = title.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let text = text.strip_suffix(" - youtube").unwrap_or(&text);
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Hai tên gần khớp: mọi chữ của tên ngắn hơn đều có trong tên dài hơn, tên ngắn không quá ngắn. YouTube hiện tên theo
/// ngôn ngữ trình duyệt (chèn thêm tên dịch: "Chuyện những người yêu xa (Long-distance Relationship) / Vũ."), còn tên lưu
/// lấy từ oEmbed là tên gốc.
fn similar(a: &[String], b: &[String]) -> bool {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    short.len() >= SIMILAR_MIN_WORDS && short.len() * 2 >= long.len() && short.iter().all(|word| long.contains(word))
}

/// Bài trong `tracks` đang phát (theo tên `playing`): khớp đúng tên trước, không có thì tên gần khớp.
pub fn find(tracks: &[Track], playing: &str) -> Option<usize> {
    let key = title_words(playing);
    if key.is_empty() {
        return None;
    }
    let words: Vec<Vec<String>> = tracks.iter().map(|t| title_words(&t.title)).collect();
    (words.iter().position(|w| *w == key)).or_else(|| words.iter().position(|w| similar(w, &key)))
}

/// Tự phát tiếp: bài đang phát còn chừng này giây thì chuyển sang danh sách, kịp dừng nó trước khi YouTube tự phát
/// video gợi ý.
pub const AUTO_LEAD: f64 = 2.0;
/// Bài ngắn hơn chừng này (quảng cáo, short) không tự chuyển.
pub const AUTO_MIN: f64 = 30.0;

/// App là trình duyệt (`NowPlaying::app`): tự phát tiếp chỉ thay cho YouTube trên trình duyệt, app nghe nhạc có hàng đợi
/// riêng. Firefox báo mã app là một chuỗi số cố định (nhưng không đọc được tab của nó nên `shown_in_tabs` chặn lại).
pub fn is_browser(app: &str) -> bool {
    let app = app.to_ascii_lowercase();
    app == "308046b0af4a39cb"
        || [
            "chrome", "msedge", "brave", "firefox", "opera", "coccoc", "vivaldi", "browser",
        ]
        .iter()
        .any(|name| app.contains(name))
}

/// Bài `now` trên trình duyệt sắp hết lúc `now_ms` (còn không quá `AUTO_LEAD` giây) mà vẫn đang phát. Người dùng bấm
/// dừng thì không tính; phát trực tiếp (không có độ dài) hay bài ngắn quá cũng không.
pub fn ending(now: &NowPlaying, now_ms: i64) -> bool {
    now.playing
        && now.duration >= AUTO_MIN
        && is_browser(&now.app)
        && now.duration - now.position_at(now_ms) <= AUTO_LEAD
}

/// Có tab trình duyệt nào (`tabs`: tên tab, `media::tab_titles`) mang tên bài `title` không. Lúc quảng cáo YouTube chạy,
/// Windows báo tên quảng cáo nhưng tab vẫn mang tên video, nên không tab nào khớp: tự phát tiếp bỏ qua quảng cáo.
pub fn shown_in_tabs(tabs: &[String], title: &str) -> bool {
    let fold = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let title = fold(title);
    !title.is_empty() && tabs.iter().any(|tab| fold(tab).contains(&title))
}

/// Bài sắp hết tên `title`: phát tiếp danh sách từ bài nào. Có trong danh sách thì bài kế (bài cuối thì vòng lại đầu),
/// không có thì bài đầu. `None` khi danh sách trống, hay bài đó nằm giữa tab danh sách đang phát (`session`): YouTube tự
/// sang bài kế trong tab đó.
pub fn auto_start(tracks: &[Track], session: &[String], title: &str) -> Option<usize> {
    if tracks.is_empty() {
        return None;
    }
    let Some(i) = find(tracks, title) else {
        return Some(0);
    };
    let at = session.iter().position(|id| *id == tracks[i].id);
    if at.is_some_and(|at| at + 1 < session.len()) {
        return None;
    }
    Some((i + 1) % tracks.len())
}

/// Cách tới bài `target` (mã video).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Jump {
    /// Đang phát đúng bài đó: tua về đầu.
    Here,
    /// Bấm "bài sau" chừng này lần trong tab đang phát.
    Forward(usize),
    /// Mở tab mới bắt đầu từ bài đó.
    Open,
}

/// Tới bài `target` từ bài đang phát `current` (mã video, `None` nếu bài đang phát không thuộc danh sách) trong tab có
/// thứ tự `session`: phía sau và không xa quá `MAX_JUMP` thì bấm "bài sau"; phía trước, xa quá hay không có trong tab
/// đó thì mở tab mới.
pub fn plan_jump(session: &[String], current: Option<&str>, target: &str) -> Jump {
    let at = |id: &str| session.iter().position(|s| s == id);
    match (current.and_then(at), at(target)) {
        (Some(c), Some(t)) if c == t => Jump::Here,
        (Some(c), Some(t)) if t > c && t - c <= MAX_JUMP => Jump::Forward(t - c),
        _ => Jump::Open,
    }
}

/// Tên video `id` qua oEmbed của YouTube (chỉ gửi mã video, không cần khoá), lỗi mạng thì thử lại một lần. Chặn luồng
/// gọi (chạy ở luồng nền).
pub fn fetch_title(id: &str) -> Option<String> {
    let url =
        format!("https://www.youtube.com/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3D{id}");
    let fetch = async {
        let client = reqwest::Client::builder()
            .timeout(TITLE_TIMEOUT)
            .user_agent(concat!("TinyWorld/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| e.to_string())?;
        let mut last = String::new();
        for _ in 0..2 {
            let response = match client
                .get(&url)
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
            {
                Ok(response) => response,
                Err(e) => {
                    last = e.to_string();
                    continue;
                }
            };
            let bytes = response.bytes().await.map_err(|e| e.to_string())?;
            let body: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            return body["title"]
                .as_str()
                .map(clip)
                .filter(|t| !t.is_empty())
                .ok_or_else(|| "không có title".to_owned());
        }
        Err(last)
    };
    let result = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())
        .and_then(|runtime| runtime.block_on(fetch));
    result
        .map_err(|e| log!("Không lấy được tên video {id} qua oEmbed: {e}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, title: &str) -> Track {
        Track {
            id: id.to_owned(),
            title: title.to_owned(),
        }
    }

    /// Cần mạng: `cargo test -p tinyworld-backend lay_ten_video -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn lay_ten_video_qua_oembed() {
        for id in ["jfKfPfyJRdk", "4xDzrJKXOOY"] {
            println!("{id}: {:?}", fetch_title(id));
        }
    }

    #[test]
    fn doc_ma_video_tu_cac_kieu_link() {
        let id = Some("dQw4w9WgXcQ".to_owned());
        assert_eq!(video_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ"), id);
        assert_eq!(video_id("https://youtube.com/watch?list=PL1&v=dQw4w9WgXcQ&t=30s"), id);
        assert_eq!(video_id("https://youtu.be/dQw4w9WgXcQ?si=abc"), id);
        assert_eq!(video_id("https://m.youtube.com/watch?v=dQw4w9WgXcQ"), id);
        assert_eq!(
            video_id("https://music.youtube.com/watch?v=dQw4w9WgXcQ&feature=share"),
            id
        );
        assert_eq!(video_id("https://www.youtube.com/shorts/dQw4w9WgXcQ"), id);
        assert_eq!(video_id("mở bài này (https://youtu.be/dQw4w9WgXcQ)"), id);
        assert_eq!(video_id("youtube.com/watch?v=dQw4w9WgXcQ"), id, "thiếu https vẫn nhận");
        assert_eq!(video_id("https://www.youtube.com/watch?v=ngan"), None);
        assert_eq!(video_id("https://www.youtube.com/@kenh"), None);
        assert_eq!(video_id("https://example.com/watch?v=dQw4w9WgXcQ"), None);
    }

    #[test]
    fn link_nhac_trang_khac_khong_vao_danh_sach() {
        let (url, site) = music_link("nghe https://soundcloud.com/ai/bai-hat nha").unwrap();
        assert_eq!(url, "https://soundcloud.com/ai/bai-hat");
        assert_eq!(site, "soundcloud.com");
        assert_eq!(
            music_link("https://artist.bandcamp.com/track/x").unwrap().1,
            "bandcamp.com"
        );
        assert!(music_link("https://www.youtube.com/watch?v=dQw4w9WgXcQ").is_none());
        assert!(music_link("https://example.com").is_none());
    }

    #[test]
    fn chi_dan_link_hay_kem_vai_chu_moi_la_lenh_mo_nhac() {
        assert!(only_link("https://youtu.be/dQw4w9WgXcQ"));
        assert!(only_link("mở bài này https://youtu.be/dQw4w9WgXcQ"));
        assert!(!only_link("video này nói về gì vậy https://youtu.be/dQw4w9WgXcQ"));
        assert!(!only_link("tóm tắt giúp mình https://youtu.be/dQw4w9WgXcQ?"));
        assert!(only_link(
            "Pet ơi phát bài này giúp mình nha https://youtu.be/dQw4w9WgXcQ"
        ));
    }

    #[test]
    fn them_xoa_bai_khong_trung_khong_qua_gioi_han() {
        let list = Playlist::in_memory();
        assert_eq!(list.add("aaaaaaaaaaa", "A").unwrap(), (0, true));
        assert_eq!(list.add("bbbbbbbbbbb", "").unwrap(), (1, true));
        assert_eq!(
            list.add("aaaaaaaaaaa", "A").unwrap(),
            (0, false),
            "trùng thì giữ chỗ cũ"
        );
        list.set_title("bbbbbbbbbbb", "B").unwrap();
        assert_eq!(list.list()[1].title, "B");
        assert_eq!(list.remove(0).unwrap().map(|t| t.id), Some("aaaaaaaaaaa".to_owned()));
        assert_eq!(list.remove(5).unwrap(), None);
        for i in 0..MAX_TRACKS {
            let _ = list.add(&format!("{i:0>11}"), "");
        }
        assert_eq!(list.list().len(), MAX_TRACKS);
        assert!(list.add("zzzzzzzzzzz", "").is_err(), "đầy thì báo");
    }

    #[test]
    fn file_hong_thi_cat_sang_ben_khong_de_mat() {
        let dir = std::env::temp_dir().join(format!("tinyworld-playlist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("playlist.json");
        std::fs::write(&path, b"[{\"id\": \"aaaaaaaaaaa\"").unwrap();
        let list = Playlist::load(&dir);
        assert!(list.list().is_empty());
        assert_eq!(
            std::fs::read(dir.join("playlist.bad.json")).unwrap(),
            b"[{\"id\": \"aaaaaaaaaaa\""
        );
        list.add("bbbbbbbbbbb", "B").unwrap();
        assert_eq!(Playlist::load(&dir).list(), [track("bbbbbbbbbbb", "B")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn khong_doc_duoc_ma_khong_cat_duoc_thi_khong_ghi() {
        let list = Playlist {
            path: Some(std::env::temp_dir().join("tinyworld-playlist-locked.json")),
            locked: true,
            tracks: Mutex::default(),
            session: Mutex::default(),
        };
        assert!(list.add("aaaaaaaaaaa", "A").is_err());
        assert!(list.list().is_empty(), "ghi lỗi thì bỏ bài vừa thêm");
    }

    #[test]
    fn phat_tu_giua_danh_sach_thi_vong_lai_dau() {
        let tracks = [track("a", ""), track("b", ""), track("c", "")];
        assert_eq!(session_from(&tracks, 1), ["b", "c", "a"]);
        assert_eq!(
            play_url(&session_from(&tracks, 0)),
            "https://www.youtube.com/watch_videos?video_ids=a,b,c"
        );
    }

    #[test]
    fn khop_bai_dang_phat_theo_ten() {
        let tracks = [track("a", "ĐỢI (2023 Remaster) / VŨ."), track("b", "")];
        assert_eq!(find(&tracks, "đợi (2023 remaster)  / vũ. - YouTube"), Some(0));
        assert_eq!(find(&tracks, "Bài khác"), None);
        assert_eq!(find(&tracks, ""), None);
    }

    #[test]
    fn ten_youtube_hien_them_ten_dich_van_khop_bai_trong_danh_sach() {
        // Tên lưu từ oEmbed và tên Brave hiện (giao diện tiếng Anh) lúc thử 2026-12-14.
        let tracks = [
            track("a", "Vũ. - Lạ Lùng (Official MV)"),
            track("b", "Chuyện những người yêu xa / Vũ. (Original)"),
            track(
                "c",
                "Chuyện những người yêu xa (Long-distance Relationship) / Vũ. (Original)",
            ),
        ];
        assert_eq!(
            find(
                &tracks[..2],
                "Chuyện những người yêu xa (Long-distance Relationship) / Vũ. (Original)"
            ),
            Some(1)
        );
        assert_eq!(
            find(
                &tracks,
                "Chuyện những người yêu xa (Long-distance Relationship) / Vũ. (Original)"
            ),
            Some(2),
            "khớp đúng tên trước"
        );
        assert_eq!(
            find(&tracks, "Vũ. - Bước Qua Nhau (Official MV)"),
            None,
            "cùng ca sĩ khác bài"
        );
        assert_eq!(find(&tracks[..1], "Vũ. Lạ Lùng"), Some(0), "bỏ phần (Official MV)");
        assert_eq!(find(&tracks[..1], "Lạ Lùng"), None, "tên ngắn quá");
        assert_eq!(
            find(
                &[track("d", "Official Video")],
                "Rick Astley - Never Gonna Give You Up (Official Video)"
            ),
            None,
            "tên ngắn quá so với tên kia"
        );
    }

    fn playing(app: &str, duration: f64, position: f64) -> NowPlaying {
        NowPlaying {
            app: app.to_owned(),
            title: "A".to_owned(),
            artist: String::new(),
            playing: true,
            duration,
            position,
            updated_ms: 1_000_000,
            rate: 1.0,
            can_next: true,
            can_prev: false,
            can_seek: true,
            elsewhere: false,
        }
    }

    #[test]
    fn bai_tren_trinh_duyet_sap_het_ma_dang_phat_moi_tu_chuyen() {
        let at = 1_000_000;
        assert!(ending(&playing("MSEdge", 200.0, 198.5), at));
        assert!(
            ending(&playing("Chrome", 200.0, 190.0), at + 8_500),
            "tính cả thời gian trôi từ lần báo cuối"
        );
        assert!(!ending(&playing("Chrome", 200.0, 190.0), at), "còn xa");
        let mut paused = playing("Chrome", 200.0, 199.0);
        paused.playing = false;
        assert!(!ending(&paused, at), "người dùng bấm dừng");
        assert!(
            !ending(&playing("Spotify.exe", 200.0, 199.0), at),
            "app nghe nhạc có hàng đợi riêng"
        );
        assert!(!ending(&playing("Chrome", 15.0, 14.0), at), "quảng cáo, short");
        assert!(!ending(&playing("Chrome", 0.0, 0.0), at), "phát trực tiếp");
        assert!(is_browser("brave.exe") && is_browser("308046B0AF4A39CB"));
    }

    #[test]
    fn quang_cao_khong_trung_ten_tab_nao_thi_bo_qua() {
        // Tên tab đọc được trên Edge, Brave lúc thử (2026-12-14).
        let tabs = [
            "Luis Fonsi - Despacito ft. Daddy Yankee - YouTube - Mức sử dụng bộ nhớ - 413 MB".to_owned(),
            "(2) Queen – Bohemian Rhapsody (Official Video Remastered) - YouTube - Phát âm thanh".to_owned(),
        ];
        assert!(shown_in_tabs(&tabs, "Luis Fonsi - Despacito ft. Daddy Yankee"));
        assert!(shown_in_tabs(
            &tabs,
            "queen – bohemian  rhapsody (official video remastered)"
        ));
        assert!(!shown_in_tabs(
            &tabs,
            "68.000 GIẢI THƯỞNG TỔNG GIÁ TRỊ ĐẾN 3 TỶ ĐỒNG KHI MUA COMFORT TẾT"
        ));
        assert!(!shown_in_tabs(&tabs, ""));
        assert!(
            !shown_in_tabs(&[], "Luis Fonsi - Despacito ft. Daddy Yankee"),
            "không đọc được tab thì không chuyển"
        );
    }

    #[test]
    fn het_bai_ngoai_thi_phat_tu_dau_bai_trong_danh_sach_thi_phat_bai_ke() {
        let tracks = [track("a", "A"), track("b", "B"), track("c", "C")];
        let ids = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(auto_start(&tracks, &[], "Bài ngoài"), Some(0));
        assert_eq!(auto_start(&tracks, &[], "B"), Some(2));
        assert_eq!(auto_start(&tracks, &[], "C"), Some(0), "bài cuối thì vòng lại đầu");
        assert_eq!(auto_start(&[], &[], "A"), None);
        let session = ids(&["b", "c", "a"]);
        assert_eq!(
            auto_start(&tracks, &session, "B"),
            None,
            "giữa tab danh sách: YouTube tự sang bài kế"
        );
        assert_eq!(
            auto_start(&tracks, &session, "A"),
            Some(1),
            "hết tab thì mở lại từ bài đầu của tab"
        );
        assert_eq!(auto_start(&tracks, &ids(&["b"]), "B"), Some(2), "tab mở một bài");
    }

    #[test]
    fn nhay_bai_gan_phia_sau_thi_bam_bai_sau_con_lai_mo_tab_moi() {
        let session: Vec<String> = (0..15).map(|i| format!("v{i}")).collect();
        assert_eq!(plan_jump(&session, Some("v2"), "v2"), Jump::Here);
        assert_eq!(plan_jump(&session, Some("v2"), "v7"), Jump::Forward(5));
        assert_eq!(plan_jump(&session, Some("v2"), "v13"), Jump::Open, "xa quá");
        assert_eq!(plan_jump(&session, Some("v7"), "v2"), Jump::Open, "bài phía trước");
        assert_eq!(
            plan_jump(&session, None, "v2"),
            Jump::Open,
            "bài đang phát không thuộc danh sách"
        );
        assert_eq!(
            plan_jump(&session, Some("v2"), "khac"),
            Jump::Open,
            "bài mới thêm, chưa có trong tab"
        );
    }
}
