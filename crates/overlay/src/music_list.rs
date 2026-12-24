//! Mở link từ Giao việc và phát bài từ thẻ danh sách. Việc chờ mạng hoặc app phát nhạc chạy ở luồng nền.

use std::sync::{Arc, Mutex};
use tinyworld_assistant::assistant::{CommandOutcome, MusicCommand};
use tinyworld_backend::i18n::Lang;
use tinyworld_backend::media::{self, Control, NowPlaying};
use tinyworld_backend::playlist::{self, Jump, Playlist};
use tinyworld_backend::shell::shell_open;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};

/// Việc chạy ở luồng nền, xong thì trả câu trả lời.
pub type Job = Box<dyn FnOnce() -> CommandOutcome + Send>;

pub enum Run {
    Now(CommandOutcome),
    Later(Job),
}

/// Việc của một lệnh nhạc và có gọi góc nhạc ra không (mở nhạc mới).
pub struct Planned {
    pub run: Run,
    pub summon: bool,
    /// Mã bài sắp phát: bài này chưa có tên (oEmbed không báo tên của vài video phát trực tiếp) thì lấy tên bài Windows
    /// báo kế tiếp.
    pub expect: Option<String>,
}

impl Planned {
    fn expecting(mut self, id: &str) -> Self {
        self.expect = Some(id.to_owned());
        self
    }
}

fn now(outcome: CommandOutcome) -> Planned {
    Planned {
        run: Run::Now(outcome),
        summon: false,
        expect: None,
    }
}

fn later(summon: bool, job: impl FnOnce() -> CommandOutcome + Send + 'static) -> Planned {
    Planned {
        run: Run::Later(Box::new(job)),
        summon,
        expect: None,
    }
}

/// Câu trả lời mà khung chat không lưu vào hàng Gần đây (xem danh sách, báo lỗi).
fn once(reply: String) -> CommandOutcome {
    CommandOutcome {
        failed: true,
        ..CommandOutcome::done(reply)
    }
}

/// Mở `url` bằng Windows Shell (luồng hiện tại, cần COM đơn luồng).
fn open(url: &str) -> bool {
    // SAFETY: khởi tạo COM cho luồng đang chạy, không truyền con trỏ nào.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    shell_open(url)
}

/// Dừng bài đang phát (sắp mở tab mới phát bài khác).
fn pause(playing: Option<&NowPlaying>) {
    // A song in a tab Windows does not control cannot be paused; the command would start the other tab.
    if let Some(now) = playing.filter(|n| n.playing && !n.elsewhere) {
        let _ = media::control(Some(&now.app), Control::PlayPause);
    }
}

/// Mở tab phát danh sách từ bài thứ `start`, nhớ thứ tự bài của tab.
fn open_list(list: &Playlist, tracks: &[playlist::Track], start: usize, playing: Option<&NowPlaying>) -> bool {
    if start >= tracks.len() {
        return false;
    }
    let session = playlist::session_from(tracks, start);
    pause(playing);
    let opened = open(&playlist::play_url(&session));
    if opened {
        list.set_session(session);
    }
    opened
}

/// Việc cho lệnh `command`. `playing`: bài đang phát (Windows báo).
pub fn plan(command: MusicCommand, list: &Arc<Playlist>, playing: Option<&NowPlaying>, lang: Lang) -> Planned {
    let list = list.clone();
    let playing = playing.cloned();
    match command {
        MusicCommand::Open(id) => {
            let expect = id.clone();
            later(true, move || {
                pause(playing.as_ref());
                if !open(&playlist::watch_url(&id)) {
                    return once(lang.tf("assistant.replies.openFailed", &[("name", &"YouTube")]));
                }
                list.set_session(vec![id.clone()]);
                // Thêm ngay (chưa có tên) rồi mới hỏi oEmbed: Windows báo tên bài trước khi oEmbed trả lời thì
                // `learn_title` vẫn ghi được tên cho bài.
                let key = match list.add(&id, "") {
                    Ok((_, true)) => "assistant.replies.musicOpened",
                    Ok((_, false)) => "assistant.replies.musicOpenedKnown",
                    // Đầy: vẫn mở, chỉ không thêm được.
                    Err(e) => return CommandOutcome::done(e.message),
                };
                if let Some(title) = playlist::fetch_title(&id) {
                    let _ = list.set_title(&id, &title);
                }
                let track = list.list().into_iter().find(|t| t.id == id);
                let label = track
                    .unwrap_or(playlist::Track {
                        id,
                        title: String::new(),
                    })
                    .label();
                CommandOutcome::done(lang.tf(key, &[("title", &label)]))
            })
            .expecting(&expect)
        }
        MusicCommand::OpenLink { url, site } => later(true, move || {
            pause(playing.as_ref());
            if open(&url) {
                CommandOutcome::done(lang.tf("assistant.replies.musicLinkOpened", &[("site", &site)]))
            } else {
                once(lang.tf("assistant.replies.openFailed", &[("name", &site)]))
            }
        }),
    }
}

pub fn play(index: usize, list: &Arc<Playlist>, playing: Option<&NowPlaying>, lang: Lang) -> Planned {
    let list = list.clone();
    let playing = playing.cloned();
    let tracks = list.list();
    let Some(target) = tracks.get(index).cloned() else {
        return now(once(lang.tf("assistant.replies.musicMissing", &[("n", &(index + 1))])));
    };
    let current = playing
        .as_ref()
        .filter(|n| !n.elsewhere)
        .and_then(|n| playlist::find(&tracks, &n.title))
        .map(|i| tracks[i].id.clone());
    let jump = playlist::plan_jump(&list.session(), current.as_deref(), &target.id);
    let title = target.label();
    let opened = move |list: &Playlist, tracks: &[playlist::Track], playing: Option<&NowPlaying>, title: &str| {
        if open_list(list, tracks, index, playing) {
            CommandOutcome::done(lang.tf("assistant.replies.musicPlaying", &[("title", &title)]))
        } else {
            once(lang.tf("assistant.replies.openFailed", &[("name", &"YouTube")]))
        }
    };
    match (jump, playing) {
        // Bài đang phát (đã có tên, `find` khớp theo tên): tua về đầu, đang dừng thì phát tiếp. Không tua được thì phát
        // từ chỗ đang dừng.
        (Jump::Here, Some(now)) => later(false, move || {
            let app = Some(now.app.as_str());
            let _ = media::control(app, Control::Seek(0.0));
            if !now.playing && media::control(app, Control::PlayPause).is_err() {
                return once(lang.tf("assistant.replies.musicPlayFailed", &[("title", &title)]));
            }
            CommandOutcome::done(lang.tf("assistant.replies.musicPlaying", &[("title", &title)]))
        }),
        // Không đặt `expect`: bấm "bài sau" lần đầu thì tên đổi sang bài ở giữa. Tới nơi thì biết tên bài luôn ở đây.
        (Jump::Forward(steps), Some(now)) => later(false, move || {
            let app = now.app.clone();
            let mut last = now;
            let mut moved = true;
            for _ in 0..steps {
                match media::control(Some(&app), Control::Next) {
                    // Hết giờ chờ mà tên bài chưa đổi thì `control` vẫn trả `Ok`: coi như không chuyển được.
                    Ok(next) if next.title != last.title => last = next,
                    _ => {
                        moved = false;
                        break;
                    }
                }
            }
            let arrived = moved
                && (target.title.is_empty() || playlist::find(std::slice::from_ref(&target), &last.title).is_some());
            if !arrived {
                // Chuyển lỗi giữa chừng hay tab không theo thứ tự đã nhớ: mở tab mới từ bài đó.
                return opened(&list, &tracks, Some(&last), &title);
            }
            let mut title = title;
            if target.title.is_empty() {
                let _ = list.set_title(&target.id, &last.title);
                title = last.title.trim().to_owned();
            }
            CommandOutcome::done(lang.tf("assistant.replies.musicSkipped", &[("title", &title)]))
        }),
        (_, playing) => {
            let id = target.id.clone();
            later(true, move || opened(&list, &tracks, playing.as_ref(), &title)).expecting(&id)
        }
    }
}

/// Tự phát tiếp (`playlist::ending`, `playlist::auto_start`): dừng bài sắp hết `playing`, mở tab phát danh sách từ bài
/// thứ `start`. `None` nếu danh sách không còn bài đó.
pub fn auto_continue(start: usize, list: &Arc<Playlist>, playing: Option<&NowPlaying>, lang: Lang) -> Option<Planned> {
    let list = list.clone();
    let playing = playing.cloned();
    let tracks = list.list();
    let target = tracks.get(start)?.clone();
    let title = target.label();
    let planned = later(true, move || {
        if open_list(&list, &tracks, start, playing.as_ref()) {
            CommandOutcome::done(lang.tf("assistant.replies.musicAutoNext", &[("title", &title)]))
        } else {
            once(lang.tf("assistant.replies.openFailed", &[("name", &"YouTube")]))
        }
    });
    Some(planned.expecting(&target.id))
}

/// Các mã đang chờ lấy tên. Khi thêm liên tiếp, worker nhận cả những bài đến sau.
static PENDING: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn fill_titles(list: &Arc<Playlist>, done: impl Fn() + Send + 'static) {
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let running = !pending.is_empty();
    for id in list.untitled() {
        if !pending.contains(&id) {
            pending.push(id);
        }
    }
    if running || pending.is_empty() {
        return;
    }
    let list = list.clone();
    let mut id = pending[0].clone();
    std::thread::spawn(move || {
        loop {
            if let Some(title) = playlist::fetch_title(&id) {
                let _ = list.set_title(&id, &title);
                done();
            }
            let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            pending.remove(0);
            let Some(next) = pending.first() else { break };
            id = next.clone();
        }
    });
}
