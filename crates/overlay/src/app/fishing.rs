//! Fishing corner, the shop and the fish book.

use super::{App, LookShown};
use crate::pond;
use crate::random::random;
use crate::sim::fishing::{self, FishEvent, Session};
use crate::sim::lines::CatchText;
use crate::sim::pond_weather;
use crate::sim::world::FishCall;
use crate::sim::{Point, lines, tuning as t};
use crate::tackle;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// Xem thử kiểu cần, kiểu hồ trong cửa hàng chừng này lâu.
const LOOK_PREVIEW: Duration = Duration::from_secs(40);

impl App {
    /// Chuyện trong buổi câu từ bước mô phỏng vừa rồi: pet nói (ra ao, cá cắn, khoe cá, xổng, bị làm cá sợ), ghi sổ cá.
    pub(super) fn fish_events(&mut self) {
        let lang = self.world.lang;
        let pick = |lines: Vec<String>| -> Option<String> {
            let i = (random() * lines.len() as f64) as usize;
            lines.get(i.min(lines.len().saturating_sub(1))).cloned()
        };
        for event in std::mem::take(&mut self.world.fish_events) {
            // Dấu cá cắn cần để giật cần, lỗi lưu cá cũng phải báo ngay cả khi Im lặng.
            let mut important = matches!(event, FishEvent::Bite { .. });
            // First catch of a species: the card carries a badge.
            let mut new = false;
            let (uid, text, seconds) = match event {
                FishEvent::Start { called: true, .. } => continue,
                FishEvent::Start { uid, called: false } => {
                    if let (Some(i), Some(text)) = (self.world.index_of(uid), pick(lines::fishing_lines(lang, "start")))
                    {
                        self.world.chat(i, &text);
                    }
                    continue;
                }
                FishEvent::Bite { uid, big } => (uid, if big { "!!" } else { "!" }.to_owned(), fishing::BITE_WINDOW),
                FishEvent::Fight { uid, auto } => {
                    let kind = if auto { "fightAuto" } else { "fight" };
                    (
                        uid,
                        pick(lines::fishing_lines(lang, kind)).unwrap_or_default(),
                        t::SPEECH_TIME,
                    )
                }
                FishEvent::Snapped { uid } => (
                    uid,
                    pick(lines::fishing_lines(lang, "snapped")).unwrap_or_default(),
                    t::SPEECH_TIME,
                ),
                // Cá bốc lúc đang xem thử đột biến (`Catch::practice`): thả lại ao, không vào giỏ hay sổ cá, để xem thử
                // không thành cách câu cá hiếm. Xem thử thời tiết không đổi cá nên không tính.
                FishEvent::Caught { uid, catch } if catch.practice => {
                    let species = &fishing::TABLE.fish[catch.species];
                    let line = CatchText {
                        id: &species.id,
                        size: catch.size,
                        variant: catch.variant.map(fishing::Variant::key),
                        record: false,
                    };
                    let mut text = lines::catch_line(lang, &line, (random() * 3.0) as usize);
                    if let Some(release) = pick(lines::fishing_lines(lang, "practice")) {
                        text = lines::join(&text, &release);
                    }
                    (uid, text, t::SPEECH_TIME + 1.5)
                }
                FishEvent::Caught { uid, catch } => {
                    let species = &fishing::TABLE.fish[catch.species];
                    let now = jiff::Zoned::now();
                    let pond = self.ambience.wall();
                    let moment = tackle::Moment {
                        epoch: now.timestamp().as_millisecond(),
                        date: now.date(),
                        pond,
                        // The schedule itself: a preview of the weather from Settings finishes no quest.
                        weather: pond_weather::at(
                            i32::from(pond.year()),
                            pond.month() as u32,
                            pond.day() as u32,
                            pond.hour() as u32,
                            pond.minute() as u32,
                        ),
                    };
                    let mut text = match self.tackle.keep(&species.id, &catch, &moment) {
                        Ok(Some(tackle::Landed { added, coins })) => {
                            self.ipc.event(
                                tinyworld_backend::events::TACKLE_CHANGED,
                                self.tackle(),
                                Some("settings"),
                            );
                            self.ipc.event(
                                tinyworld_backend::events::FISHBOOK_CHANGED,
                                self.tackle.fishbook(),
                                Some("settings"),
                            );
                            new = added.first && catch.size.is_some();
                            let line = CatchText {
                                id: &species.id,
                                size: catch.size,
                                variant: catch.variant.map(fishing::Variant::key),
                                record: catch.record && added.bigger,
                            };
                            let mut text = lines::catch_line(lang, &line, (random() * 3.0) as usize);
                            if let Some(quest) = pick(lines::fishing_lines(lang, "quest")).filter(|_| coins > 0) {
                                text = lines::join(&text, &quest.replace("{coins}", &coins.to_string()));
                            }
                            text
                        }
                        Ok(None) => String::new(),
                        Err(e) => {
                            important = true;
                            e.message
                        }
                    };
                    if self.tackle.full() {
                        self.world.basket_full = true;
                        // Lượt cuối vẫn vẽ cá lên bờ. Buổi câu kết thúc khi hết pha Show.
                        if let Some(session) = &mut self.world.session {
                            session.finish_catch();
                        }
                        if let Some(full) = pick(lines::fishing_lines(lang, "full")) {
                            text = lines::join(&text, &full);
                        }
                    }
                    (uid, text, t::SPEECH_TIME + 1.5)
                }
                FishEvent::Missed { uid } => (
                    uid,
                    pick(lines::fishing_lines(lang, "missed")).unwrap_or_default(),
                    t::SPEECH_TIME,
                ),
                FishEvent::Shoo { uid } => (
                    uid,
                    pick(lines::fishing_lines(lang, "shoo")).unwrap_or_default(),
                    t::SPEECH_TIME,
                ),
                FishEvent::End { .. } => continue,
            };
            if let Some(i) = self.world.index_of(uid).filter(|_| !text.is_empty()) {
                if !important && self.world.quiet {
                    continue;
                }
                let pet = &mut self.world.pets[i];
                pet.say(text, seconds);
                if let Some(speech) = pet.speech.as_mut().filter(|_| new) {
                    speech.badge = Some(lang.t("pet.fishing.card.new"));
                }
            }
        }
    }

    /// Fishing in the tray and `/fish`: calls a pet to the pond or back (`World::request_fishing`), and that pet says so.
    /// `false` when none of them goes.
    pub(super) fn toggle_fishing(&mut self) -> bool {
        let mut call = self.world.request_fishing();
        // A pet in a chat is only called when no other can go. It stops listening then; the chat stays open.
        if matches!(call, FishCall::Nobody | FishCall::Studying(_)) && self.listening.is_some() {
            self.stop_listening();
            call = self.world.request_fishing();
        }
        let (i, kind) = match call {
            FishCall::Going(i) => (i, "start"),
            FishCall::Stopped(i) => (i, "stop"),
            FishCall::Off(i) => (i, "off"),
            FishCall::Full(i) => (i, "full"),
            FishCall::Studying(i) => {
                self.say_focus("busy", &[], Some(self.world.pets[i].uid()));
                return false;
            }
            FishCall::Nobody => {
                // None can go (dragged, flying): the first pet says so.
                let lines = lines::fishing_lines(self.world.lang, "busy");
                if let (Some(pet), Some(text)) = (
                    self.world.pets.first_mut(),
                    lines.get((random() * lines.len() as f64) as usize % lines.len().max(1)),
                ) {
                    pet.say(text.clone(), t::SPEECH_TIME);
                    self.wake();
                }
                return false;
            }
        };
        let lines = lines::fishing_lines(self.world.lang, kind);
        if let Some(text) = lines.get((random() * lines.len() as f64) as usize % lines.len().max(1)) {
            self.world.pets[i].say(text.clone(), t::SPEECH_TIME);
        }
        self.sync_tray_fishing();
        self.wake();
        true
    }

    /// Mục câu cá trong khay theo đúng lúc này: Thôi câu cá khi có pet đang câu hay đang đi ra ao.
    pub(super) fn sync_tray_fishing(&mut self) {
        let fishing = self.world.fisher().is_some();
        if fishing != self.tray_fishing {
            self.tray_fishing = fishing;
            self.tray.set_fishing(fishing);
        }
    }

    /// Giỏ cá, xu, đồ đã mua cho Cài đặt (command `tackle`), kèm món đang xem thử (`preview`).
    pub(crate) fn tackle(&self) -> Value {
        let mut state = self.tackle.json(self.ambience.wall().date());
        state["preview"] = json!(self.look_shown);
        state
    }

    pub(crate) fn sell_fish(&mut self, keys: &[u64]) -> tinyworld_backend::error::AppResult<Value> {
        self.tackle.sell(keys)?;
        self.world.basket_full = self.tackle.full();
        let state = self.tackle();
        self.ipc.event(
            tinyworld_backend::events::TACKLE_CHANGED,
            state.clone(),
            Some("settings"),
        );
        Ok(state)
    }

    /// Mua (`buy`) hoặc dùng món đã có: kiểu cần, kiểu hồ. Ao đang hiện thì đổi ngay.
    pub(crate) fn set_look(
        &mut self,
        kind: tackle::Kind,
        id: &str,
        buy: bool,
    ) -> tinyworld_backend::error::AppResult<Value> {
        let result = if buy {
            self.tackle.buy(kind, id)
        } else {
            self.tackle.equip(kind, id)
        };
        result.map_err(|r| tinyworld_backend::error::AppError::bad_request(tinyworld_backend::i18n::t(r.key())))?;
        self.look_preview = None;
        self.look_restore = false;
        self.look_shown = LookShown::default();
        self.apply_look();
        self.praise_look(kind, id);
        let state = self.tackle();
        self.ipc.event(
            tinyworld_backend::events::TACKLE_CHANGED,
            state.clone(),
            Some("settings"),
        );
        Ok(state)
    }

    /// Vừa mua, vừa đổi kiểu cần, kiểu hồ: con đang câu khen một câu; chưa ai câu thì gọi một con ra ao thử, con đó
    /// khen (tắt câu cá hay giỏ đầy thì nó chỉ khen tại chỗ).
    fn praise_look(&mut self, kind: tackle::Kind, id: &str) {
        let lang = self.world.lang;
        let (table, lines) = match kind {
            tackle::Kind::Rod => ("rods", "newRod"),
            tackle::Kind::Pond => ("pondStyles", "newPond"),
        };
        let fisher = self.world.fisher().and_then(|uid| self.world.index_of(uid));
        let i = match fisher {
            Some(i) => i,
            None => match self.world.call_fishing() {
                FishCall::Going(i)
                | FishCall::Off(i)
                | FishCall::Full(i)
                | FishCall::Stopped(i)
                | FishCall::Studying(i) => i,
                FishCall::Nobody => return,
            },
        };
        let lines = lines::fishing_lines(lang, lines);
        let Some(line) = lines.get((random() * lines.len() as f64) as usize % lines.len().max(1)) else {
            return;
        };
        let name = lang.t(&format!("fish.{table}.{id}.name"));
        self.world.pets[i].say(line.replace("{name}", &name), t::SPEECH_TIME);
        self.sync_tray_fishing();
        self.wake();
    }

    /// Xem thử một kiểu cần, kiểu hồ (chưa mua cũng được) trong `LOOK_PREVIEW` giây, chỉ để ngắm: đang có pet câu thì
    /// đổi hình ao đó; chưa thì hiện ao ở góc câu, không pet, không cá. `id` là món đang dùng thì thôi xem thử loại đó.
    pub(crate) fn preview_look(&mut self, kind: tackle::Kind, id: &str) -> tinyworld_backend::error::AppResult<()> {
        use tinyworld_backend::error::AppError;
        let unknown = || AppError::bad_request(tinyworld_backend::i18n::t("errors.shopUnknown"));
        let stop = match kind {
            tackle::Kind::Rod => id == self.tackle.rod().key(),
            tackle::Kind::Pond => id == self.tackle.pond().key(),
        };
        if stop {
            match kind {
                tackle::Kind::Rod => self.look_shown.rod = None,
                tackle::Kind::Pond => self.look_shown.pond = None,
            }
            if self.look_shown.rod.is_none() && self.look_shown.pond.is_none() {
                self.look_preview = None;
                self.look_restore = true;
            } else {
                // Loại kia vẫn đang xem thử: chỉ loại này về đồ đang dùng.
                match kind {
                    tackle::Kind::Rod => self.pond.rod = self.tackle.rod(),
                    tackle::Kind::Pond => self.pond.style = self.tackle.pond(),
                }
            }
        } else {
            tinyworld_backend::preview::ready(&self.overlay)?;
            match kind {
                tackle::Kind::Rod => {
                    self.pond.rod = pond::Rod::from_key(id).ok_or_else(unknown)?;
                    self.look_shown.rod = Some(id.to_owned());
                }
                tackle::Kind::Pond => {
                    self.pond.style = pond::Style::from_key(id).ok_or_else(unknown)?;
                    self.look_shown.pond = Some(id.to_owned());
                }
            }
            self.look_preview = Some(Instant::now() + LOOK_PREVIEW);
            self.look_restore = false;
        }
        self.ipc.event(
            tinyworld_backend::events::TACKLE_CHANGED,
            self.tackle(),
            Some("settings"),
        );
        self.wake();
        Ok(())
    }

    /// Ao để ngắm: hiện dần, mờ dần. Có pet ra câu thì nhường chỗ cho ao thật (ao thật hiện tiếp từ độ hiện đang có).
    /// Xem thử đột biến vẫn có ao để ngắm lúc giỏ đầy hay chưa có pet nào ra ao được.
    pub(super) fn step_showcase(&mut self, dt: f64) {
        let mutation_preview = self.ambience.previewing_mutation();
        let watching = self.look_preview.is_some() || mutation_preview;
        if let Some(real) = self.world.session.as_mut().filter(|s| s.phase != fishing::Phase::End) {
            if let Some(showcase) = self.showcase.take() {
                real.fade = real.fade.max(showcase.fade);
            }
        } else {
            if watching && self.showcase.is_none() {
                let width = self.world.pets.first().map_or(64.0, |p| p.width);
                let (spot, pond) = self.world.fish_layout(width);
                self.showcase = Some(Session::showcase(spot, pond));
            }
            if let Some(showcase) = &mut self.showcase {
                if watching {
                    showcase.resume_showcase();
                } else {
                    showcase.stop();
                }
                // Ao để ngắm không có cá nên không bốc số gì.
                let mut rng = crate::sim::rng::Rng::new(1);
                showcase.step(dt, &mut rng, &fishing::Env::default(), &mut Vec::new());
                if showcase.done() {
                    self.showcase = None;
                }
            }
        }
        if self.look_restore && (self.showcase.is_none() || mutation_preview) {
            self.look_restore = false;
            self.apply_look();
        }
    }

    /// Ao vẽ theo đồ đang dùng; cá riêng của kiểu hồ đang dùng mới ra (`fishing::Cond::pond`).
    fn apply_look(&mut self) {
        self.pond.rod = self.tackle.rod();
        self.pond.style = self.tackle.pond();
        let pond = Some(self.pond.style.key());
        if self.world.fish_env.pond != pond {
            self.world.fish_env.pond = pond;
            if let Some(session) = &mut self.world.session {
                session.change_pond(&mut self.world.rng, &self.world.fish_env);
            }
        }
        self.wake();
    }

    /// Sổ cá cho Cài đặt (command `fishbook`).
    pub(crate) fn fishbook(&self) -> Value {
        self.tackle.fishbook()
    }

    /// `point` nằm trên mặt ao đang câu.
    pub(super) fn on_pond(&self, point: Point) -> bool {
        self.world
            .session
            .as_ref()
            .is_some_and(|s| pond::hit(s, point.x, point.y))
    }
}
