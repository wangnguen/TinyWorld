//! Music corner, its panel and the playlist.

use super::{App, Message, TaskRun};
use crate::corner_button;
use crate::music_corner;
use crate::music_list::{self, Run as MusicRun};
use crate::music_panel::{self, MusicPanel, Part as MusicPart};
use crate::sim::music::{self, Props};
use crate::sim::{Point, tuning as t};
use crate::window;
use std::time::{Duration, Instant};
use tinyworld_assistant::assistant::MusicCommand;
use tinyworld_backend::media::{self, Control, NowPlaying};

/// Góc nhạc bước theo thời gian thật mỗi lượt; lâu quá (máy ngủ dậy) thì chỉ tính chừng này.
const MUSIC_STEP_MAX: Duration = Duration::from_secs(1);
/// Pet ngồi nghe nhún theo nhạc chừng này nhịp mỗi giây, cao tối đa chừng này px (pet 100%).
const MUSIC_BOB_HZ: f64 = 1.7;
const MUSIC_BOB_MAX: f64 = 2.0;
/// Rê chuột vào góc nhạc thì góc còn rõ chừng này.
const MUSIC_HOVER_ALPHA: f64 = 0.2;
/// The panel closes by itself once the cursor has been away from it and its button for this long.
const MUSIC_PANEL_LINGER: Duration = Duration::from_secs(3);
/// While the panel is open and the volume of the app is unknown, ask for it again this often.
const MUSIC_VOLUME_RETRY: Duration = Duration::from_secs(1);
/// Lúc chuyển bài Windows báo "không phát gì" một hai giây: bảng điều khiển giữ bài vừa rồi chừng này, không nháy tắt.
const MUSIC_GAP: Duration = Duration::from_secs(3);
/// Mở bài của danh sách nhạc xong, tên bài mới Windows báo trong chừng này là tên của bài đó.
const MUSIC_EXPECT: Duration = Duration::from_secs(30);

/// Moves `hover` (0 to 1) on by one frame and returns how clear a corner is: 1, down to
/// `least` under the cursor.
pub(super) fn hover_fade(hover: &mut f32, inside: bool, least: f64) -> f64 {
    *hover += ((if inside { 1.0 } else { 0.0 }) - *hover) * 0.3;
    1.0 - f64::from(*hover) * (1.0 - least)
}

impl App {
    /// Góc nghe nhạc (`sim::music`) bước theo thời gian thật, cả lúc vòng vẽ đang dừng (cả nhóm ngủ).
    pub(super) fn step_music(&mut self, now: Instant) {
        let dt = now
            .saturating_duration_since(self.music_at)
            .min(MUSIC_STEP_MAX)
            .as_secs_f64();
        self.music_at = now;
        let playing = self.now_playing.as_ref().is_some_and(|n| n.playing);
        self.music.step(dt, playing, self.ambience.music_show());
        if self.music.is_open() != self.world.music_open {
            self.world.set_music(self.music.is_open());
            // Góc vừa mở mà cả nhóm đang ngủ (vòng vẽ dừng): chạy lại để gọi một con ra nghe.
            self.wake();
        }
        // Chỉ đo độ to lúc góc đang hiện.
        let app = self
            .now_playing
            .as_ref()
            .filter(|_| self.music.visible())
            .map(|n| n.app.as_str());
        self.meter.watch(app);
    }

    /// Góc nhạc để vẽ khung này (`None`: đã ẩn hẳn).
    pub(super) fn music_view(&mut self, now: f64) -> Option<music_corner::View> {
        if !self.music.visible() {
            self.music_level = 0.0;
            self.rhythm = music::Rhythm::default();
            return None;
        }
        // Độ to lên ngay, xuống từ từ: nốt nhạc, màng loa không giật theo từng mẫu.
        let playing = self.now_playing.as_ref().is_some_and(|n| n.playing);
        let peak = if playing { self.meter.level() } else { 0.0 };
        let effects = self.ambience.music_effects();
        self.rhythm.update(now, peak, playing, effects.speed.factor());
        self.music_level = peak.max(self.music_level * 0.88);
        let (area, pet_width) = self.music_area();
        let unix = media::unix_ms() / 1000;
        Some(music_corner::View {
            area,
            fade: self.music.fade * self.music_hover_fade(),
            props: Props::pick(self.world.music_seed),
            effect: self.music_effect.unwrap_or_else(|| music::effect_at(unix)),
            playing,
            effects,
            rhythm: self.rhythm,
            level: self.music_level,
            now,
            pet_width,
        })
    }

    /// Chỗ góc nhạc và bề ngang pet đang (hay sẽ) ngồi nghe.
    pub(super) fn music_area(&self) -> (music::Area, f64) {
        let listener = self.world.listener().and_then(|uid| self.world.index_of(uid));
        let pet_width = listener.map_or(60.0 * self.size, |i| self.world.pets[i].width);
        (self.world.music_layout(pet_width), pet_width)
    }

    /// How clear the corner is, 1 or less: the mouse goes through the room, so it fades under the cursor to show the window
    /// behind. On a button or the panel it stays as it is.
    fn music_hover_fade(&mut self) -> f64 {
        let inside = self.cursor.map(|c| Point { x: c.x, y: c.y }).is_some_and(|point| {
            self.over_music_corner(point)
                && !self.music_button.hit(point)
                && !self.music_exit.hit(point)
                && !self.music_panel.contains(point)
        });
        hover_fade(&mut self.music_hover, inside, MUSIC_HOVER_ALPHA)
    }

    /// `point` nằm trong khung góc nhạc (cả phần trên mái, chỗ nốt nhạc bay).
    pub(super) fn over_music_corner(&self, point: Point) -> bool {
        let (area, _) = self.music_area();
        let top = area.floor - music_corner::ABOVE * area.scale;
        point.x >= area.left && point.x <= area.right && point.y >= top && point.y <= area.floor
    }

    /// The cursor is on a button of the room (the overlay takes the mouse there).
    pub(super) fn over_music_button(&self) -> bool {
        self.cursor.filter(|c| !c.pass_through).is_some_and(|c| {
            let point = Point { x: c.x, y: c.y };
            self.music_button.hit(point) || self.music_exit.hit(point)
        })
    }

    /// Center of the music button on the room, `None` while there is nothing to control.
    pub(super) fn music_button_at(&self) -> Option<Point> {
        let usable = !self.hidden && self.music.is_open() && self.panel_playing().is_some();
        usable.then(|| {
            let (area, _) = self.music_area();
            corner_button::spot(&area, music_corner::roof(&area))
        })
    }

    /// Center of the cross that leaves the corner. It shows while the cursor is over the room,
    /// even with nothing to control, and stays out of the way otherwise. The open panel has its own.
    pub(super) fn music_exit_at(&self) -> Option<Point> {
        let over_room = self
            .cursor
            .filter(|c| !c.pass_through)
            .map(|c| Point { x: c.x, y: c.y })
            .is_some_and(|point| {
                self.over_music_corner(point) || self.music_button.hit(point) || self.music_exit.hit(point)
            });
        let shown = over_room && !self.hidden && !self.paused && !self.music_panel_on && self.music.is_open();
        shown.then(|| {
            let (area, _) = self.music_area();
            corner_button::exit_spot(&area, music_corner::roof(&area))
        })
    }

    /// Leaves the corner. The music goes on.
    pub(super) fn exit_music(&mut self) {
        self.music.dismiss();
        self.close_music_panel();
        self.step_music(Instant::now());
    }

    /// Opens or closes the panel (the music button). Opening reads the volume of the app again.
    pub(super) fn toggle_music_panel(&mut self) {
        self.music_panel_left = None;
        if self.music_panel_on {
            self.close_music_panel();
            return;
        }
        self.music_panel_on = true;
        if let Some(now) = &self.now_playing {
            self.music_remote.read_volume(&now.app);
        }
        self.redraw_soon();
    }

    fn close_music_panel(&mut self) {
        self.music_panel_on = false;
        self.music_panel_left = None;
        self.music_drag = None;
        self.music_seek = None;
        self.music_input.close();
        self.redraw_soon();
    }

    /// Bài đang phát như bảng điều khiển hiện (`None`: không có gì để điều khiển).
    pub(super) fn music_state(&self) -> Option<music_panel::State> {
        let now = self.panel_playing()?;
        let seekable = now.can_seek && now.duration > 0.0;
        let volume = self
            .music_volume
            .as_ref()
            .filter(|(app, _)| *app == now.app)
            .and_then(|(_, v)| *v);
        Some(music_panel::State {
            title: now.title.clone(),
            playing: now.playing,
            duration: now.duration,
            position: self.music_seek.unwrap_or_else(|| now.position_at(media::unix_ms())),
            can_seek: now.can_seek,
            can_play: !now.elsewhere,
            // App không cho chuyển bài thì `media::control` tua thay (`media::next_plan`).
            can_prev: now.can_prev || seekable,
            can_next: now.can_next || seekable,
            volume,
        })
    }

    /// Bài bảng điều khiển hiện: bài đang phát, hay bài vừa rồi lúc đang chuyển bài (`MUSIC_GAP`).
    pub(super) fn panel_playing(&self) -> Option<&NowPlaying> {
        let last = self
            .music_last
            .as_ref()
            .filter(|(_, at)| at.elapsed() < MUSIC_GAP)
            .map(|(last, _)| last);
        self.now_playing.as_ref().or(last)
    }

    /// Các bài của danh sách nhạc cho thẻ danh sách trên bảng điều khiển, bài đang phát (theo tên) được đánh dấu.
    pub(super) fn music_rows(&self) -> Vec<music_panel::Row> {
        let tracks = self.playlist.list();
        let current = self
            .panel_playing()
            .and_then(|n| tinyworld_backend::playlist::find(&tracks, &n.title));
        (tracks.iter().enumerate())
            .map(|(i, t)| music_panel::Row {
                label: t.label(),
                current: current == Some(i),
            })
            .collect()
    }

    pub(super) fn add_track(&mut self, text: &str) {
        let lang = self.world.lang;
        let Some(id) = tinyworld_backend::playlist::video_id(text) else {
            self.say_and_hop(&lang.t("musicPanel.invalid"));
            return;
        };
        let reply = match self.playlist.add(&id, "") {
            Ok((_, true)) => {
                music_list::fill_titles(&self.playlist, window::wake);
                None
            }
            Ok((i, false)) => Some(lang.tf(
                "assistant.replies.musicAlready",
                &[("title", &self.playlist.list()[i].label())],
            )),
            Err(e) => Some(e.message),
        };
        self.music_input.close();
        if let Some(reply) = reply {
            self.say_and_hop(&reply);
        }
        self.redraw_soon();
    }

    fn play_track(&mut self, index: usize) {
        let planned = music_list::play(index, &self.playlist, self.now_playing.as_ref(), self.world.lang);
        if let TaskRun::Later(job) = self.run_music(planned) {
            self.spawn_music(job, Message::TaskSaid);
        }
    }

    /// Chạy việc nhạc `job` ở luồng nền, xong thì gửi câu trả lời qua `said`.
    fn spawn_music(&self, job: music_list::Job, said: fn(String) -> Message) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let outcome = job();
            let _ = tx.send(said(outcome.reply));
            window::wake();
        });
    }

    /// Tự phát tiếp (nút trên thẻ danh sách): bài trên trình duyệt sắp hết mà vẫn đang phát thì dừng nó, mở danh sách nhạc
    /// từ bài kế (bài có trong danh sách) hay từ bài đầu. Góc nhạc tắt trong Cài đặt thì thôi (không thấy nút để tắt).
    pub(super) fn check_autoplay(&mut self) {
        if !self.ambience.music_autoplay() || !self.world.music_on {
            return;
        }
        let Some(now) = self.now_playing.as_ref() else { return };
        if self.music_auto_fired.as_deref() == Some(now.title.as_str())
            || !tinyworld_backend::playlist::ending(now, media::unix_ms())
        {
            return;
        }
        let (title, app) = (now.title.clone(), now.app.clone());
        self.music_auto_fired = Some(title.clone());
        // Quảng cáo YouTube cũng báo như một bài: chỉ chuyển khi có tab trình duyệt mang tên bài (đọc tab mất một lúc,
        // làm ở luồng nền).
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if tinyworld_backend::playlist::shown_in_tabs(&media::tab_titles(&app), &title) {
                let _ = tx.send(Message::AutoNext(title));
                window::wake();
            }
        });
    }

    /// Bài `title` sắp hết đúng là video (`check_autoplay`): còn đang phát bài đó thì dừng nó, mở danh sách nhạc.
    pub(super) fn auto_next(&mut self, title: &str) {
        let Some(now) = self.now_playing.clone().filter(|n| n.playing && n.title == title) else {
            return;
        };
        let tracks = self.playlist.list();
        let Some(start) = tinyworld_backend::playlist::auto_start(&tracks, &self.playlist.session(), title) else {
            return;
        };
        let Some(planned) = music_list::auto_continue(start, &self.playlist, Some(&now), self.world.lang) else {
            return;
        };
        if let TaskRun::Later(job) = self.run_music(planned) {
            self.spawn_music(job, Message::EventSaid);
        }
    }

    /// Bật, tắt Tự phát tiếp (lưu vào Cài đặt); pet nói cho biết nút vừa làm gì.
    fn toggle_autoplay(&mut self) {
        let mut settings = self.settings.get();
        settings.music_autoplay = !settings.music_autoplay;
        let lang = self.world.lang;
        let reply = match self.set_settings(settings) {
            Ok(saved) if saved.music_autoplay => lang.t("assistant.replies.musicAutoOn"),
            Ok(_) => lang.t("assistant.replies.musicAutoOff"),
            Err(e) => e.message,
        };
        self.say_and_hop(&reply);
    }

    /// Music panel: opened and closed with the music button. It also closes with the corner, when nothing is left to
    /// control, and `MUSIC_PANEL_LINGER` after the cursor left it.
    pub(super) fn update_music_panel(&mut self, now: Instant) {
        let cursor = self
            .cursor
            .filter(|c| !c.pass_through)
            .map(|c| Point { x: c.x, y: c.y });
        let blocked = self.paused || self.hidden || self.held || !self.overlay.is_visible();
        let available = !blocked && self.music.is_open() && self.panel_playing().is_some();
        if !available || !self.music_input.focused() {
            self.music_input.close();
        }
        if self.music_panel_pin && available && !self.music_panel_on {
            self.toggle_music_panel();
        }
        let in_use = self.music_input.focused()
            || self.music_drag.is_some()
            || self.music_panel_pin
            || cursor.is_some_and(|point| self.music_button.hit(point) || self.music_panel.near(point));
        if self.music_panel_on {
            if !available {
                self.close_music_panel();
            } else if in_use {
                self.music_panel_left = None;
            } else if now - *self.music_panel_left.get_or_insert(now) >= MUSIC_PANEL_LINGER {
                self.close_music_panel();
            }
        }
        let on_button = cursor.is_some_and(|point| self.music_button.hit(point));
        if self.music_button.set_hot(on_button) {
            self.redraw_soon();
        }
        if self
            .music_exit
            .set_hot(cursor.is_some_and(|point| self.music_exit.hit(point)))
        {
            self.redraw_soon();
        }
        let state = self.music_state();
        // The app changed, or it made no sound yet when the panel opened.
        if self.music_panel_on
            && state.as_ref().is_some_and(|s| s.volume.is_none())
            && self.music_volume_asked.is_none_or(|at| now - at >= MUSIC_VOLUME_RETRY)
            && let Some(playing) = &self.now_playing
        {
            self.music_volume_asked = Some(now);
            self.music_remote.read_volume(&playing.app);
        }
        let hot = match self.music_drag {
            Some(part) => Some(part),
            None if self.music_panel.shown() => cursor.and_then(|point| self.music_panel.hit(point, state.as_ref())),
            None => None,
        };
        if self.music_panel.set_hot(hot) {
            self.redraw_soon();
        }
    }

    pub(super) fn music_input_origin(&self) -> Option<Point> {
        let origin = self.music_panel.input_origin()?;
        let window = self.overlay.geometry().window;
        Some(Point {
            x: origin.x + f64::from(window.x) / self.px(),
            y: origin.y + f64::from(window.y) / self.px(),
        })
    }

    /// Bấm xuống trên bảng điều khiển nhạc ở `point`.
    pub(super) fn press_music_panel(&mut self, point: Point) {
        let state = self.music_state();
        let hit = self.music_panel.hit(point, state.as_ref());
        if self.music_input.focused() {
            if self.music_panel.over_list(point) && hit.is_none() {
                return;
            }
            self.music_input.close();
            self.redraw_soon();
            if hit == Some(MusicPart::Add) {
                return;
            }
        }
        match hit {
            Some(MusicPart::Add) => {
                if let Some(origin) = self.music_input_origin()
                    && let Err(e) = self.music_input.show(
                        self.hwnd,
                        music_panel::link_area(origin),
                        self.px(),
                        &self.world.lang.t("musicPanel.paste"),
                        false,
                        false,
                    )
                {
                    log!("Không mở được ô nhập link: {e}");
                }
                self.redraw_soon();
                return;
            }
            Some(MusicPart::Shuffle) => {
                self.world.shuffle_music();
                self.redraw_soon();
                return;
            }
            Some(MusicPart::Close) => {
                self.exit_music();
                return;
            }
            Some(MusicPart::Auto) => {
                self.toggle_autoplay();
                self.redraw_soon();
                return;
            }
            Some(MusicPart::Remove(index)) => {
                if let Err(e) = self.playlist.remove(index) {
                    self.say_and_hop(&e.message);
                }
                self.redraw_soon();
                return;
            }
            _ => {}
        }
        let Some(app) = self.now_playing.as_ref().map(|n| n.app.clone()) else {
            return;
        };
        if self.now_playing.as_ref().is_some_and(|n| n.elsewhere) && self.music_panel.over_transport(point) {
            self.say_and_hop(&self.world.lang.t("musicPanel.otherTab"));
            return;
        }
        match hit {
            Some(MusicPart::Play) => {
                self.music_remote.control(&app, Control::PlayPause);
                // Đổi ngay trên bảng, không chờ app báo lại.
                if let Some(now) = self.now_playing.as_mut() {
                    let unix = media::unix_ms();
                    now.position = now.position_at(unix);
                    now.updated_ms = unix;
                    now.playing = !now.playing;
                }
            }
            Some(MusicPart::Prev) => self.music_remote.control(&app, Control::Prev),
            Some(MusicPart::Next) => self.music_remote.control(&app, Control::Next),
            Some(MusicPart::Seek) => {
                self.music_drag = Some(MusicPart::Seek);
                self.music_drag_song = self.now_playing.as_ref().map(|n| n.title.clone());
                self.drag_music_panel(point);
            }
            Some(MusicPart::Volume) => {
                self.music_drag = Some(MusicPart::Volume);
                self.drag_music_panel(point);
            }
            Some(MusicPart::List) => {
                self.music_panel.toggle_list();
                if self.music_panel.list_open() {
                    music_list::fill_titles(&self.playlist, window::wake);
                }
            }
            Some(MusicPart::Row(index)) => self.play_track(index),
            _ => return,
        }
        self.redraw_soon();
    }

    /// Kéo trên thanh tua (chỉ dời núm, thả ra mới tua) hay thanh âm lượng (đặt luôn).
    pub(super) fn drag_music_panel(&mut self, point: Point) {
        let Some(now) = self.now_playing.as_ref() else { return };
        match self.music_drag {
            Some(MusicPart::Seek) => self.music_seek = self.music_panel.seek_to(point.x, now.duration),
            Some(MusicPart::Volume) => {
                if let Some(level) = self.music_panel.volume_at(point.x) {
                    let app = now.app.clone();
                    self.music_remote.set_volume(&app, level);
                    self.music_volume = Some((app, Some(level)));
                }
            }
            _ => return,
        }
        self.redraw_soon();
    }

    /// Thả chuột sau khi kéo trên bảng; `commit` `false` (bị huỷ) thì không tua.
    pub(super) fn release_music_panel(&mut self, commit: bool) {
        if let (Some(MusicPart::Seek), Some(seconds), true) = (self.music_drag, self.music_seek, commit)
            && let Some(now) = self.now_playing.as_mut()
            // Another song started during the drag: the chosen time was not meant for it.
            && self.music_drag_song.as_ref() == Some(&now.title)
        {
            self.music_remote.control(&now.app, Control::Seek(seconds));
            now.position = seconds;
            now.updated_ms = media::unix_ms();
        }
        self.music_drag = None;
        self.music_seek = None;
        self.redraw_soon();
    }

    /// Lăn chuột trên bảng điều khiển nhạc: chỉnh âm lượng app đang phát.
    pub(super) fn wheel_music_panel(&mut self, delta: i32) {
        let over_list = self
            .cursor
            .is_some_and(|c| self.music_panel.over_list(Point { x: c.x, y: c.y }));
        if over_list {
            if self.music_panel.scroll_list(delta) {
                self.redraw_soon();
            }
            return;
        }
        let Some(app) = self.now_playing.as_ref().map(|n| n.app.clone()) else {
            return;
        };
        let current = self
            .music_volume
            .as_ref()
            .filter(|(a, _)| *a == app)
            .and_then(|(_, v)| *v);
        let Some(level) = current.map(|v| MusicPanel::wheel(v, delta)) else {
            return;
        };
        self.music_remote.set_volume(&app, level);
        self.music_volume = Some((app, Some(level)));
        self.redraw_soon();
    }

    /// Con trỏ đang ở trên bảng điều khiển nhạc (overlay nhận chuột ở đó).
    pub(super) fn over_music_panel(&self) -> bool {
        self.music_panel.shown()
            && self
                .cursor
                .is_some_and(|c| !c.pass_through && self.music_panel.contains(Point { x: c.x, y: c.y }))
    }

    /// Pet ngồi nghe ngồi trên thảm (`music_corner::RUG_LIFT`) và nhún lên 0–`MUSIC_BOB_MAX` px theo nhịp lúc đang phát,
    /// cao thấp theo độ to (px overlay).
    pub(super) fn music_bob(&self, uid: u32, now: f64) -> f64 {
        let seated = self.world.index_of(uid).is_some_and(|i| self.world.pets[i].music);
        if !seated || self.world.listener() != Some(uid) {
            return 0.0;
        }
        let playing = self.now_playing.as_ref().is_some_and(|n| n.playing);
        let amp = if playing {
            (f64::from(self.music_level) * 2.5).min(MUSIC_BOB_MAX)
        } else {
            0.0
        };
        let beat = (now * MUSIC_BOB_HZ * std::f64::consts::TAU).sin().max(0.0);
        // Làm tròn tới điểm ảnh thật: pet 50%, 150% mà dời nửa điểm ảnh thì nhoè.
        let px = self.px();
        (((beat * amp).round() + music_corner::RUG_LIFT) * self.size * px).round() / px
    }

    /// The music button beside pet `uid`: opens the corner and calls this pet over, or leaves the corner when it is open.
    /// With nothing playing, or the corner turned off in Settings, the pet says so.
    pub(super) fn music_for(&mut self, uid: u32) {
        let Some(i) = self.world.index_of(uid) else {
            return;
        };
        if self.world.student() == Some(uid) {
            self.say_focus("busy", &[], Some(uid));
            return;
        }
        if self.music.is_open() {
            self.exit_music();
            self.wake();
            return;
        }
        let lang = self.world.lang;
        let blocked = if !self.world.music_on {
            Some(lang.t("assistant.replies.musicCornerOff"))
        } else if self.panel_playing().is_none() {
            Some(lang.t("assistant.replies.mediaNone"))
        } else {
            None
        };
        if let Some(text) = blocked {
            self.world.pets[i].say(text, t::SPEECH_TIME);
        } else {
            self.music.summon();
            self.step_music(Instant::now());
            self.world.call_music(uid);
        }
        self.wake();
    }

    /// Bài của danh sách vừa mở mà chưa có tên (`music_expect`): tên mới Windows báo là tên của nó.
    pub(super) fn learn_title(&mut self, now: Option<&NowPlaying>) {
        let Some((id, before, at)) = &self.music_expect else {
            return;
        };
        if at.elapsed() > MUSIC_EXPECT {
            self.music_expect = None;
            return;
        }
        let Some(title) = now
            .filter(|n| !n.elsewhere)
            .map(|n| n.title.trim())
            .filter(|t| !t.is_empty() && t != before)
        else {
            return;
        };
        if self.playlist.untitled().contains(id)
            && let Err(e) = self.playlist.set_title(id, title)
        {
            log!("Không lưu được tên bài nhạc: {}", e.message);
        }
        self.music_expect = None;
    }

    /// A music command (`music_list`). When the corner opens by itself, starting new music opens it right away.
    pub(super) fn music_command(&mut self, command: MusicCommand) -> TaskRun {
        let planned = music_list::plan(command, &self.playlist, self.now_playing.as_ref(), self.world.lang);
        self.run_music(planned)
    }

    fn run_music(&mut self, planned: music_list::Planned) -> TaskRun {
        if let Some(id) = planned.expect.clone() {
            let before = self.now_playing.as_ref().map(|n| n.title.clone()).unwrap_or_default();
            self.music_expect = Some((id, before, Instant::now()));
        }
        if planned.summon && self.ambience.music_show() == music::Show::Auto && !self.music.is_open() {
            self.music.summon();
            self.step_music(Instant::now());
        }
        match planned.run {
            MusicRun::Now(outcome) => {
                if !outcome.reply.is_empty() {
                    self.say_and_hop(&outcome.reply);
                }
                TaskRun::Done(outcome)
            }
            MusicRun::Later(job) => TaskRun::Later(job),
        }
    }
}
