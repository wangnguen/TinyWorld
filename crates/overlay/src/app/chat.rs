//! Chat window, Settings window and the buttons beside a pet.

use super::App;
use crate::actions::Action;
use crate::ipc;
use crate::sim::pet::PetState;
use crate::sim::{Point, lines, tuning as t};
use crate::sprites;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tinyworld_assistant::assistant::SysAction;
use tinyworld_assistant::chat::{self, ChatTarget, PetBox};
use tinyworld_backend::i18n;

/// Đã bật chat mà con trỏ dừng trên một con chừng này thì dựng sẵn khung chat; con trỏ rời pet chừng này mà không mở
/// thì thôi.
const CHAT_HOVER: Duration = Duration::from_millis(250);
const CHAT_COOL: Duration = Duration::from_secs(15);
/// Con trỏ dừng trên pet chừng này thì hiện hàng nút cạnh pet (`PetActions`).
const ACTIONS_HOVER: Duration = Duration::from_millis(450);
/// Con trỏ rời cả pet lẫn hàng nút chừng này thì ẩn hàng nút (đi ngang khoảng trống giữa hai bên không bị ẩn).
const ACTIONS_LINGER: Duration = Duration::from_millis(400);

impl App {
    /// Đóng khung chat (hay tắt chat trong Cài đặt) thì con đang chat lại đi lại.
    pub(super) fn chat_closed(&mut self) {
        self.chat.set_target(None);
        self.stop_listening();
        self.wake();
    }

    pub(super) fn stop_listening(&mut self) {
        if let Some(i) = self.listening.take().and_then(|uid| self.world.index_of(uid)) {
            self.world.pets[i].stop_listening();
        }
    }

    /// Mở cửa sổ chat cạnh con `uid` (chuột phải, nút chat cạnh pet); chưa bật chat thì con đó nhắc bật trong Cài đặt.
    /// `true` nếu đã mở.
    pub(super) fn chat_with(&mut self, uid: u32) -> bool {
        let Some(member) = self.members.iter().find(|m| m.uid == uid) else {
            return false;
        };
        let Some(i) = self.world.index_of(uid) else {
            return false;
        };
        if !self.chat_on {
            let line = lines::chat_off_line(self.world.lang);
            self.world.pets[i].say(line, t::SPEECH_TIME);
            self.wake();
            return false;
        }
        let Some(rect) = member.view.bounds() else {
            return false;
        };
        let name = member
            .pack
            .as_deref()
            .and_then(sprites::pack)
            .map_or("Pet".to_owned(), |p| {
                p.manifest.name.split(" — ").next().unwrap_or("Pet").to_owned()
            });
        let target = ChatTarget {
            pet: self.world.pets[i].id.clone(),
            name,
        };
        let pet = PetBox {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        };
        let side = match self.open_chat(target, pet) {
            Ok(side) => side,
            Err(e) => {
                log!("Không mở được cửa sổ chat: {}", e.message);
                return false;
            }
        };
        if self.listening != Some(uid) {
            self.stop_listening();
        }
        self.listening = Some(uid);
        self.world.pet(i).listen(if side == 1 { 1 } else { -1 });
        self.wake();
        true
    }

    /// Mở khung chat với `target` cạnh `pet` (khung của pet, CSS pixel của overlay). Đang mở thì đổi sang pet đó, dời
    /// tới cạnh nó. Trả về phía của cửa sổ so với pet (-1 bên trái, 1 bên phải) để pet quay mặt về phía đó.
    fn open_chat(&mut self, target: ChatTarget, pet: PetBox) -> tinyworld_backend::error::AppResult<i8> {
        let settings = self.settings.get();
        if !settings.chat && !settings.assistant {
            return Err(chat::chat_off());
        }
        let target = chat::checked_target(target)?;
        self.chat.set_target(Some(target.clone()));
        let geometry = self.overlay.geometry();
        let side = chat::side_of(&geometry.screen, pet, chat::WIDTH);
        let message = json!({
            "open": "chat",
            "target": target,
            "title": chat::title(&target.name),
            "screen": geometry.screen,
            "origin": [geometry.window.x, geometry.window.y],
            "pet": pet,
            "side": side,
        });
        self.ipc.open(message);
        Ok(side)
    }

    /// Hides the chat window once a task is done.
    pub(crate) fn close_chat(&self) {
        self.ipc.send(json!({ "close": ipc::CHAT }));
    }

    pub(super) fn open_settings(&mut self) {
        self.ipc.open(json!({ "open": ipc::SETTINGS }));
    }

    /// Opens Settings on `tab`. A new window cannot hear events yet, so the tab waits in `settings_tab` and the event only
    /// tells an open page to fetch it.
    pub(super) fn open_settings_at(&mut self, tab: &'static str) {
        self.settings_tab = Some(tab);
        self.open_settings();
        self.ipc.event(
            tinyworld_backend::events::SETTINGS_TAB,
            Value::Null,
            Some(ipc::SETTINGS),
        );
    }

    pub(crate) fn take_settings_tab(&mut self) -> Option<&'static str> {
        self.settings_tab.take()
    }

    /// Mở cửa sổ Nhập pet (nút trong Cài đặt); `pet`: mở thẳng màn sửa pet nhập đó. Cửa sổ mới mở hỏi lại bằng command
    /// `import_target`, cửa sổ đang mở nhận event `import-target`.
    pub(crate) fn open_import(&mut self, pet: Option<String>) {
        self.import_target = pet.clone();
        self.ipc
            .open(json!({ "open": ipc::IMPORT, "pet": pet, "title": i18n::t("importer.title") }));
    }

    pub(crate) fn import_target(&self) -> Option<String> {
        self.import_target.clone()
    }

    /// Đã bật chat mà con trỏ dừng trên một con chừng `CHAT_HOVER`: dựng sẵn khung chat (ẩn) để click chuột phải là hiện
    /// ngay. Con trỏ rời pet `CHAT_COOL` mà không mở thì thôi.
    pub(super) fn prepare_chat(&mut self, now: Instant) {
        // Đang chat thì khung chat đã có sẵn.
        let hovering = self.chat_on
            && self.listening.is_none()
            && !self.held
            && self.hover_since.is_some_and(|since| now - since >= CHAT_HOVER);
        if hovering {
            if self.chat_warm_until.is_none() {
                self.ipc.warm(ipc::CHAT);
            }
            self.chat_warm_until = Some(now + CHAT_COOL);
        } else if self.chat_warm_until.is_some_and(|until| now >= until) {
            self.chat_warm_until = None;
            self.ipc.cool(ipc::CHAT);
        }
    }

    /// Hàng nút cạnh pet: con trỏ dừng trên một con `ACTIONS_HOVER` thì hiện (con đó đứng yên chờ), rời cả con đó lẫn
    /// hàng nút `ACTIONS_LINGER` thì ẩn. Không hiện khi đang kéo pet, giữ Ctrl, tạm dừng, hay con đó đang ngủ, đang bay,
    /// đang câu cá, đang chạy đi mở app.
    pub(super) fn update_actions(&mut self, now: Instant) {
        let cursor = self
            .cursor
            .filter(|c| !c.pass_through)
            .map(|c| Point { x: c.x, y: c.y });
        let blocked = self.paused || self.hidden || self.held || self.offer.is_some() || !self.overlay.is_visible();
        let under = cursor.and_then(|point| self.pick(point));
        match self.actions_pet {
            Some(uid) => {
                let near = cursor.is_some_and(|point| self.actions.near(point));
                let alive = self.world.index_of(uid).is_some();
                if !blocked && alive && (under == Some(uid) || near) {
                    self.actions_left = None;
                } else {
                    let left = *self.actions_left.get_or_insert(now);
                    if blocked || !alive || now - left >= ACTIONS_LINGER {
                        self.hide_actions();
                    }
                }
            }
            None => {
                let hovered = self.hover_since.is_some_and(|since| now - since >= ACTIONS_HOVER);
                if let (false, true, Some(uid)) = (blocked, hovered, under) {
                    self.show_actions(uid);
                }
            }
        }
        let hot = if self.actions.shown() {
            cursor.and_then(|point| self.actions.hit(point))
        } else {
            None
        };
        if self.actions.set_hot(hot) {
            self.redraw_soon();
        }
        // Something else is being dragged over the sheets, or a pet stands in front.
        let free = !blocked && !self.cursor.is_some_and(|c| c.pressed) && under.is_none();
        let used = self.sticky_press.is_some();
        if self.stickies.follow(cursor.filter(|_| free), used, now) {
            self.refresh_click_through();
            self.redraw_soon();
        }
        let sticky_hot = match (&self.sticky_press, blocked) {
            (Some(press), _) => (!press.moved).then(|| (press.id.clone(), press.part)),
            (None, true) => None,
            (None, false) => cursor
                .filter(|&point| self.pick(point).is_none())
                .and_then(|point| self.stickies.hit(point)),
        };
        if self.stickies.set_hot(sticky_hot) {
            self.redraw_soon();
        }
    }

    /// Hiện hàng nút cạnh con `uid` nếu con đó đang rảnh (đứng, đi, chạy, đậu trên mép cửa sổ), và giữ nó đứng yên.
    fn show_actions(&mut self, uid: u32) {
        let Some(i) = self.world.index_of(uid) else {
            return;
        };
        let pet = &self.world.pets[i];
        let free = matches!(
            pet.state(),
            PetState::Idle | PetState::Walk | PetState::Run | PetState::Perch
        );
        if !free || pet.files || self.world.fisher() == Some(uid) || self.world.on_icon_task(uid) {
            return;
        }
        // The listener sits right under the open music panel: no buttons on top of it.
        if pet.music && self.music_panel_on {
            return;
        }
        self.actions_pet = Some(uid);
        self.actions_left = None;
        // Con đang chat thì vốn đứng yên cạnh khung chat: không đụng tới.
        self.actions_hold = pet.listening.is_none();
        if self.actions_hold {
            let facing = pet.facing;
            self.world.pet(i).listen(facing);
        }
        self.redraw_soon();
    }

    pub(super) fn hide_actions(&mut self) {
        let Some(uid) = self.actions_pet.take() else {
            return;
        };
        self.actions_left = None;
        // Vừa bấm nút chat thì con đó đang chat (`listening`): để nó đứng yên cạnh khung chat.
        if std::mem::take(&mut self.actions_hold)
            && self.listening != Some(uid)
            && let Some(i) = self.world.index_of(uid)
        {
            self.world.pets[i].stop_listening();
        }
        self.redraw_soon();
    }

    /// Bấm một nút cạnh pet.
    pub(super) fn run_action(&mut self, action: Action) {
        let Some(uid) = self.actions_pet else {
            return;
        };
        match action {
            Action::Chat => {
                self.chat_with(uid);
            }
            Action::Notes => self.open_notes(),
            Action::Music => self.music_for(uid),
            Action::Focus => self.open_settings_at("focus"),
            Action::Vitals => self.toggle_vitals(),
            Action::Screenshot => {
                // Hide the buttons first so they do not end up in the picture.
                self.hide_actions();
                self.run_system(SysAction::Screenshot);
            }
            Action::Remind => {
                self.tasks_with(uid, "/hen ");
            }
        }
        self.hide_actions();
    }

    /// Opens the Tasks tab beside the pet `uid` with `text` in the box. A new window cannot hear events yet, so the text
    /// waits in `chat_prefill` and the event only tells an open page to fetch it.
    fn tasks_with(&mut self, uid: u32, text: &str) {
        if self.chat_with(uid) {
            self.chat_prefill = Some(json!({ "mode": "tasks", "text": text }));
            self.ipc
                .event(tinyworld_backend::events::CHAT_PREFILL, Value::Null, Some(ipc::CHAT));
        }
    }

    /// The shortcut was pressed: opens the Tasks box beside a pet, or closes it when it is the window in use.
    pub(super) fn toggle_tasks(&mut self) {
        if self.chat.target().is_some() && self.ipc.in_front() {
            self.close_chat();
        } else if let Some(uid) = self.pet_to_ask() {
            self.tasks_with(uid, "");
        }
    }

    /// The pet already chatting, otherwise the closest free one to the cursor, otherwise the closest one.
    fn pet_to_ask(&self) -> Option<u32> {
        if self.listening.is_some_and(|uid| self.world.index_of(uid).is_some()) {
            return self.listening;
        }
        let from = self.cursor.as_ref().map(|c| c.x);
        let rank = |uid: u32, x: f64, music: bool| {
            let busy = music || self.world.fisher() == Some(uid) || self.world.on_icon_task(uid);
            (busy, from.map_or(0.0, |from| (x - from).abs()))
        };
        (self.world.pets.iter())
            .map(|pet| (pet.uid(), rank(pet.uid(), pet.x, pet.music)))
            .min_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)))
            .map(|(uid, _)| uid)
    }

    /// Listens for the shortcut chosen in Settings. While a fullscreen app hides the pets the keys belong to that app.
    pub(super) fn update_shortcut(&mut self) {
        let settings = self.settings.get();
        let wanted = settings.assistant && !self.overlay.is_auto_hidden();
        self.shortcut.set(settings.quick_key.filter(|_| wanted));
    }

    /// The user is pressing a new shortcut in Settings, or has finished.
    pub(crate) fn pause_shortcut(&mut self, paused: bool) {
        self.shortcut.pause(paused);
    }

    /// Another app already uses the chosen shortcut.
    pub(crate) fn shortcut_taken(&self) -> bool {
        self.shortcut.taken()
    }

    pub(crate) fn chat_target(&self) -> Option<ChatTarget> {
        self.chat.target()
    }

    /// Chữ gõ sẵn cho khung chat, lấy một lần.
    pub(crate) fn take_chat_prefill(&mut self) -> Option<Value> {
        self.chat_prefill.take()
    }
}
