//! Pets on screen: loading, placing, resizing and applying settings.

use super::{App, Message};
use crate::member::Member;
use crate::sim::pet::{Facing, PetOptions};
use crate::sim::terrain::Bounds;
use crate::window;
use crate::{sprites, view};
use anyhow::Result;
use serde_json::{Value, json};
use tinyworld_assistant::chat;
use tinyworld_backend::settings::Settings;
use tinyworld_backend::{i18n, user_pets};

/// Khoảng cách từ mép phải vùng làm việc tới con đầu tiên lúc xuất hiện lần đầu (CSS pixel).
const SPAWN_MARGIN: f64 = 48.0;
/// Các con xuất hiện lần đầu đứng cách nhau chừng này lần bề ngang pet.
const SPAWN_GAP: f64 = 1.4;
/// Id của pet tạm vẽ bằng code, khi bản build chưa có sprite pack nào.
const PLACEHOLDER_ID: &str = "placeholder";
/// Bản cũ chỉ có một pet, lưu trong world.json với id này: lấy làm chỗ của con đầu tiên.
const LEGACY_ID: &str = "pet-1";

impl App {
    // Nhân vật.

    /// Chỗ đứng cho con mới: từ góc phải dọc theo mặt đất, chỗ đầu tiên không đứng sát con nào.
    fn spawn_x(&self, width: f64) -> f64 {
        let Bounds { left, right, .. } = self.world.bounds();
        let mut x = right - SPAWN_MARGIN - width / 2.0;
        while x >= left + width / 2.0 {
            if self.world.pets.iter().all(|p| (p.x - x).abs() >= width) {
                return x;
            }
            x -= width * SPAWN_GAP;
        }
        right - SPAWN_MARGIN - width / 2.0
    }

    /// Hiện đúng các con trong `packs` (`resolve_packs`), nạp pack mới ngay (lúc mở app).
    pub(super) fn sync_pets(&mut self, packs: &[Option<String>]) -> Result<()> {
        let missing = self.missing_packs(packs, None);
        let prepared = view::prepare_all(&missing, self.size, self.px());
        self.place_pets(packs, missing.into_iter().zip(prepared).collect(), None)
    }

    /// Như `sync_pets` nhưng nạp pack mới ở luồng nền (đổi nhân vật trong Cài đặt): trong lúc chờ các con đang có vẫn
    /// đi lại như thường, nạp xong mới thay (`pets_loaded`). `reload`: pack vừa sửa, con đang dùng nó cũng nạp lại.
    fn sync_pets_later(&mut self, packs: Vec<Option<String>>, reload: Option<String>) -> Result<()> {
        self.loading += 1;
        let missing = self.missing_packs(&packs, reload.as_deref());
        if missing.is_empty() {
            return self.place_pets(&packs, Vec::new(), None);
        }
        let (generation, size, px, tx) = (self.loading, self.size, self.px(), self.tx.clone());
        std::thread::spawn(move || {
            let prepared = view::prepare_all(&missing, size, px);
            let loaded = missing.into_iter().zip(prepared).collect();
            let _ = tx.send(Message::PetsLoaded {
                generation,
                packs,
                loaded,
                reload,
            });
            window::wake();
        });
        Ok(())
    }

    /// Pack mới đã nạp xong (`sync_pets_later`).
    pub(super) fn pets_loaded(
        &mut self,
        generation: u64,
        packs: &[Option<String>],
        loaded: Vec<(Option<String>, view::Prepared)>,
        reload: Option<&str>,
    ) -> Result<()> {
        // Trong lúc chờ đã đổi nhân vật lần nữa: bỏ kết quả của lần cũ.
        if generation != self.loading {
            return Ok(());
        }
        // Trong lúc chờ đã đổi cỡ: con mới hiện ở cỡ cũ rồi đổi cỡ cùng cả nhóm.
        let stale = loaded.iter().any(|(_, prepared)| !prepared.fits(self.size, self.px()));
        self.place_pets(packs, loaded, reload)?;
        if stale {
            self.resize_members();
        }
        Ok(())
    }

    /// Các pack trong `packs` chưa có con nào trên màn hình, và pack `reload` nếu đang có con dùng nó.
    fn missing_packs(&self, packs: &[Option<String>], reload: Option<&str>) -> Vec<Option<String>> {
        let shown = |pack: &Option<String>| self.members.iter().any(|m| &m.pack == pack);
        let stale = |pack: &Option<String>| reload.is_some() && pack.as_deref() == reload;
        packs
            .iter()
            .filter(|pack| !shown(pack) || stale(pack))
            .cloned()
            .collect()
    }

    /// Bỏ các con không còn trong `packs` (và con dùng pack `reload` vừa sửa) rồi thêm các con đã nạp (`loaded`): pack
    /// mới nạp xong rồi mới bỏ con cũ, để lúc đổi nhân vật không có lúc trống; con mới đứng đúng chỗ con vừa bị bỏ.
    fn place_pets(
        &mut self,
        packs: &[Option<String>],
        loaded: Vec<(Option<String>, view::Prepared)>,
        reload: Option<&str>,
    ) -> Result<()> {
        let mut spots = Vec::new();
        let mut i = 0;
        while i < self.members.len() {
            let pack = &self.members[i].pack;
            if packs.contains(pack) && (reload.is_none() || pack.as_deref() != reload) {
                i += 1;
                continue;
            }
            let member = self.members.remove(i);
            spots.push(self.remove_member(member));
        }
        for (pack, prepared) in loaded {
            let spot = if spots.is_empty() { None } else { Some(spots.remove(0)) };
            self.add_member(pack, prepared, spot)?;
        }
        self.redraw()?;
        self.wake();
        Ok(())
    }

    fn add_member(
        &mut self,
        pack: Option<String>,
        prepared: view::Prepared,
        spot: Option<(f64, Facing)>,
    ) -> Result<()> {
        let mut member = Member::new(&self.gfx, pack.clone(), prepared)?;
        let view = &member.view;
        let x = spot.map_or_else(|| self.spawn_x(view.width), |(x, _)| x);
        let id = pack.clone().unwrap_or_else(|| PLACEHOLDER_ID.to_owned());
        let i = self.world.spawn(PetOptions {
            id: id.clone(),
            x,
            width: view.width,
            height: view.height,
            reach: Some(view.reach),
        });
        if let Some((_, facing)) = spot {
            self.world.pets[i].facing = facing;
        }
        // Mở app: con nào đã lưu thì về chỗ cũ (đang ngủ thì ngủ tiếp). Bản cũ chỉ có một pet: chỗ của nó là chỗ của
        // con đầu tiên.
        let previous = self
            .restoring
            .get(&id)
            .or_else(|| {
                if self.members.is_empty() {
                    self.restoring.get(LEGACY_ID)
                } else {
                    None
                }
            })
            .cloned();
        if let Some(previous) = previous {
            self.world.pet(i).restore(&previous);
        }
        member.uid = self.world.pets[i].uid();
        self.ambience.adopt(&mut member);
        self.depth += 1;
        self.depths.insert(member.uid, self.depth);
        self.members.push(member);
        Ok(())
    }

    /// Bỏ một con (đổi nhân vật trong Settings); trả về chỗ của nó để con mới đứng vào.
    fn remove_member(&mut self, member: Member) -> (f64, Facing) {
        if self.interaction.held() == Some(member.uid) {
            self.cancel_interaction();
        }
        member.destroy(&self.gfx);
        self.depths.remove(&member.uid);
        if self.listening == Some(member.uid) {
            self.listening = None;
        }
        let spot = self
            .world
            .index_of(member.uid)
            .map(|i| (self.world.pets[i].x, self.world.pets[i].facing))
            .unwrap_or((0.0, 1));
        let id = self.world.index_of(member.uid).map(|i| self.world.pets[i].id.clone());
        if let Some(id) = id {
            self.world.remove(&id);
        }
        spot
    }

    /// Lưu cài đặt rồi áp dụng ngay (`set_settings` của Cài đặt). Đổi thành phố thì thời tiết cũ không còn đúng; đổi
    /// ngôn ngữ thì đổi luôn chữ trong menu khay và tiêu đề khung chat.
    pub fn set_settings(&mut self, settings: Settings) -> tinyworld_backend::error::AppResult<Settings> {
        let before = self.settings.get();
        self.switch_ai_hooks(before.ai_news, settings.ai_news)?;
        let settings = self.settings.set(settings)?;
        if !settings.ai_limit_news {
            self.ambience.drop_ai_limits();
        }
        self.activity.configure(&settings);
        if settings.lang != before.lang {
            i18n::set(settings.lang);
            self.tray.set_lang(settings.lang);
            if let Some(target) = self.chat.target() {
                self.ipc.send(json!({ "title": chat::title(&target.name) }));
            }
        }
        // Tắt cả chat lẫn giao việc thì đóng luôn cửa sổ chat đang mở.
        if !settings.chat && !settings.assistant {
            self.ipc.send(json!({ "close": "chat" }));
        }
        self.ipc
            .event(tinyworld_backend::events::SETTINGS_CHANGED, json!(settings), None);
        if settings.city != before.city {
            let report = self.weather.current(settings.city.as_ref());
            self.ipc
                .event(tinyworld_backend::events::WEATHER_CHANGED, json!(report), None);
            self.weather.city_changed();
            self.apply_settings(&settings);
            self.with_ambience(|ambience, ctx| ambience.set_report(ctx, report));
        } else {
            self.apply_settings(&settings);
        }
        self.flush_ambience();
        Ok(settings)
    }

    fn apply_settings(&mut self, next: &Settings) {
        self.world.lang = next.lang;
        self.world.speed = next.speed;
        self.fps = next.fps;
        if next.hide_from_share != window::is_unseen() {
            window::set_unseen(self.hwnd, next.hide_from_share);
        }
        self.set_file_drop(next.file_drop);
        self.stickies.set_through(next.notes_through);
        // Khung chat có tab Trò chuyện (chat) và tab Giao việc (assistant): còn một trong hai là còn mở được.
        self.chat_on = next.chat || next.assistant;
        if next.assistant {
            self.apps.warm();
        }
        if !self.chat_on {
            self.chat_closed();
        }
        self.update_shortcut();
        self.tray.set_vitals(next.vitals);
        self.watch_vitals();
        let next_settings = next.clone();
        self.with_ambience(|ambience, ctx| ambience.set_settings(ctx, next_settings));
        if next.size != self.size {
            self.size = next.size;
            self.resize_members();
        }
        if let Err(e) = self.sync_pets_later(sprites::resolve_packs(&next.pets), None) {
            log!("Không đổi được nhân vật: {e}");
        }
    }

    /// Vừa lưu hay xoá một pet nhập (danh sách pack đã đọc lại): pet vừa sửa đang hiện thì nạp lại, Cài đặt đọc lại
    /// danh sách.
    pub(super) fn user_pets_changed(&mut self, reload: Option<&str>) {
        if let Some(id) = reload {
            let packs = sprites::resolve_packs(&self.settings.get().pets);
            if self.members.iter().any(|m| m.pack.as_deref() == Some(id))
                && let Err(e) = self.sync_pets_later(packs, Some(id.to_owned()))
            {
                log!("Không nạp lại được pet {id}: {e}");
            }
        }
        self.ipc
            .event(tinyworld_backend::events::USER_PETS_CHANGED, Value::Null, None);
    }

    /// Xoá pet nhập `id` (command `delete_user_pet`): bỏ khỏi các nhân vật đang chọn (hết con thì về pack mặc định).
    pub(crate) fn delete_user_pet(&mut self, id: &str) -> tinyworld_backend::error::AppResult<()> {
        user_pets::delete(&self.data_dir, id)?;
        sprites::reload();
        let mut settings = self.settings.get();
        if settings.pets.iter().any(|pet| pet == id) {
            settings.pets.retain(|pet| pet != id);
            self.set_settings(settings)?;
        } else if self.members.iter().any(|m| m.pack.as_deref() == Some(id)) {
            // Con đang hiện mà không có trong cài đặt (không xảy ra, trừ khi file cài đặt bị sửa tay): vẫn bỏ nó đi.
            let packs = sprites::resolve_packs(&settings.pets);
            if let Err(e) = self.sync_pets_later(packs, None) {
                log!("Không đổi được nhân vật: {e}");
            }
        }
        self.user_pets_changed(None);
        Ok(())
    }

    /// Đổi cỡ cả nhóm theo `self.size`. Nạp lại và thu nhỏ frame ở luồng nền (bản debug mất cả giây mỗi con), xong mới
    /// đổi cỡ trên màn hình (`resized`); trong lúc chờ các con vẫn đi lại ở cỡ cũ.
    fn resize_members(&mut self) {
        self.resizing += 1;
        let generation = self.resizing;
        let (uids, ids): (Vec<u32>, Vec<Option<String>>) =
            self.members.iter().map(|m| (m.uid, m.view.sprite.id.clone())).unzip();
        let (size, px, tx) = (self.size, self.px(), self.tx.clone());
        std::thread::spawn(move || {
            let views = uids.into_iter().zip(view::prepare_all(&ids, size, px)).collect();
            let _ = tx.send(Message::Resized { generation, views });
            window::wake();
        });
    }

    /// Frame cho cỡ mới đã làm xong (`resize_members`): đổi cỡ từng con trên màn hình và trong mô phỏng.
    pub(super) fn resized(&mut self, generation: u64, views: Vec<(u32, view::Prepared)>) -> Result<()> {
        // Trong lúc chờ đã đổi cỡ lần nữa: bỏ kết quả của lần cũ.
        if generation != self.resizing {
            return Ok(());
        }
        for (uid, prepared) in views {
            let Some(member) = self.members.iter_mut().find(|m| m.uid == uid) else {
                continue;
            };
            member.view.apply(&self.gfx, prepared)?;
            if let Some(i) = self.world.index_of(uid) {
                let view = &member.view;
                self.world.pet(i).resize(view.width, view.height, Some(view.reach));
            }
        }
        // Góc câu to nhỏ theo cỡ pet; pet đã đổi cỡ xong mới dời ao cho khớp chỗ ngồi.
        self.world.set_pond_scale(self.size);
        self.redraw()?;
        self.wake();
        Ok(())
    }
}
