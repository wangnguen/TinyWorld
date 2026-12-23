//! Previews requested from Settings.

use super::App;
use crate::clock::now_ms;
use crate::sim::mutation::Mutation;
use serde_json::Value;

impl App {
    pub(crate) fn preview_state(&self) -> tinyworld_backend::preview::PreviewState {
        self.preview.get()
    }

    /// Mục Xem thử trong Cài đặt: cả nhóm dậy để thấy hiệu ứng. Thôi xem thử thì lúc nào cũng được.
    pub(crate) fn preview_weather(
        &mut self,
        preview: tinyworld_backend::preview::WeatherPreview,
    ) -> tinyworld_backend::error::AppResult<()> {
        preview.check()?;
        if !preview.is_stop() {
            tinyworld_backend::preview::ready(&self.overlay)?;
            self.world.wake_all();
        }
        self.with_ambience(|ambience, ctx| ambience.preview_weather(ctx, preview));
        self.flush_ambience();
        self.wake();
        Ok(())
    }

    pub(crate) fn preview_ghost(&mut self) -> tinyworld_backend::error::AppResult<()> {
        tinyworld_backend::preview::ready(&self.overlay)?;
        self.world.wake_all();
        let ms = now_ms();
        if let Err(e) = self.with_ambience(|ambience, ctx| ambience.preview_ghost(ctx, ms)) {
            log!("Không cho con ma bay được: {e}");
        }
        self.flush_ambience();
        self.wake();
        Ok(())
    }

    /// Xem thử đột biến `key` ("mist"...) ở ao. Gọi pet ra câu nếu được; `None` thì về lịch thật.
    /// Đang tắt câu cá thì báo lỗi (bật lên mới thấy ao).
    pub(crate) fn preview_mutation(&mut self, key: Option<String>) -> tinyworld_backend::error::AppResult<()> {
        use tinyworld_backend::error::AppError;
        let mutation = match key.as_deref() {
            Some(key) => Some(Mutation::from_key(key).ok_or_else(|| AppError::bad_request(format!("mutation {key}")))?),
            None => None,
        };
        if mutation.is_some() {
            tinyworld_backend::preview::ready(&self.overlay)?;
            if !self.world.fishing {
                return Err(AppError::bad_request(tinyworld_backend::i18n::t(
                    "errors.previewFishingOff",
                )));
            }
            self.world.call_fishing();
        }
        self.with_ambience(|ambience, ctx| ambience.preview_mutation(ctx, mutation));
        self.flush_ambience();
        self.wake();
        Ok(())
    }

    /// Lịch đột biến của ao cho tab Sổ cá (command `pond_schedule`): đang diễn ra và sắp tới trong một ngày.
    pub(crate) fn pond_schedule(&self) -> Value {
        self.ambience.mutation_schedule(24)
    }
}
