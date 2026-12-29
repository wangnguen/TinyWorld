//! Notes pinned to the desktop.

use super::{App, StickyPress};
use crate::ipc;
use crate::sim::Point;
use crate::stickies;
use crate::window;
use serde_json::{Value, json};
use tinyworld_backend::i18n;

impl App {
    // Ghi chú dán trên màn hình.

    /// Vẽ lại các tờ dán theo bộ ghi chú đang lưu (thêm, bỏ, chữ đổi).
    pub(super) fn sync_stickies(&mut self) {
        let mut state = self.notes.get();
        super::work::add_sheets(&mut state, self.work.pinned());
        if let Err(e) = self.stickies.sync(&self.gfx, &state, &self.world.bounds()) {
            log!("Không vẽ được ghi chú dán: {e:#}");
        }
        self.redraw_soon();
    }

    /// Bấm xuống tờ dán `id` ở phần `part`: giữ chuột, đưa tờ lên trên.
    pub(super) fn press_sticky(&mut self, id: String, part: stickies::Part, point: Point) {
        let Some(origin) = self.stickies.at(&id) else {
            return;
        };
        if let Err(e) = self.stickies.raise(&id) {
            log!("Không đưa được ghi chú dán lên trên: {e:#}");
        }
        window::capture(self.hwnd, true);
        self.sticky_press = Some(StickyPress {
            id,
            part,
            start: point,
            origin,
            moved: false,
        });
        self.refresh_click_through();
        self.redraw_soon();
    }

    /// Đang giữ chuột trên tờ dán: đi quá `stickies::DRAG_SLOP` thì kéo tờ theo.
    pub(super) fn drag_sticky(&mut self, point: Point) {
        let Some(press) = self.sticky_press.as_mut() else {
            return;
        };
        let (dx, dy) = (point.x - press.start.x, point.y - press.start.y);
        if !press.moved && dx.hypot(dy) < stickies::DRAG_SLOP {
            return;
        }
        press.moved = true;
        let at = Point {
            x: press.origin.x + dx,
            y: press.origin.y + dy,
        };
        let id = press.id.clone();
        self.stickies.move_to(&id, at, &self.world.bounds());
        self.redraw_soon();
    }

    /// Thả chuột trên tờ dán (`done`; `false` là bị cửa sổ khác lấy chuột): kéo thì lưu chỗ mới, không thì bấm ô tích,
    /// nút ×, hay mở cửa sổ Ghi chú ở ghi chú đó.
    pub(super) fn release_sticky(&mut self, done: bool) {
        let Some(press) = self.sticky_press.take() else {
            return;
        };
        window::capture(self.hwnd, false);
        if press.moved {
            self.stickies.remember(&press.id);
        } else if done {
            if let Some(task) = stickies::work_of(&press.id) {
                match press.part {
                    stickies::Part::Close => match self.work.pin(task, false) {
                        Ok(()) => self.work_changed(),
                        Err(e) => log!("Could not take a task off the screen: {}", e.code),
                    },
                    stickies::Part::Eye => self.stickies.toggle_through(&press.id),
                    stickies::Part::Link(row, link) => {
                        let opened =
                            (self.stickies.link(&press.id, row, link)).map(tinyworld_backend::shell::open_link);
                        if let Some(Err(e)) = opened {
                            log!("Could not open a link of a task: {}", e.code);
                        }
                    }
                    _ => self.open_work(Some(task)),
                }
                self.refresh_click_through();
                self.redraw_soon();
                return;
            }
            let changed = match press.part {
                stickies::Part::Close => self.notes.patch(&press.id, |note| note.sticky = false),
                // Hỏi ngay trên tờ giấy (bấm lần đầu thành "Xoá?"), không mở hộp thoại: hộp thoại chặn vòng lặp này, pet
                // đứng hình và cửa sổ Ghi chú/Chat phải chờ.
                stickies::Part::Delete => {
                    if self.stickies.confirm_delete(&press.id) {
                        self.remove_note(&press.id).map(|()| None)
                    } else {
                        Ok(None)
                    }
                }
                stickies::Part::Eye => {
                    self.stickies.toggle_through(&press.id);
                    Ok(None)
                }
                stickies::Part::Check(line) => self.notes.patch(&press.id, |note| {
                    note.text = tinyworld_backend::notes::toggle_check(&note.text, line)
                }),
                stickies::Part::Link(row, link) => {
                    if let Some(url) = self.stickies.link(&press.id, row, link) {
                        tinyworld_backend::shell::open_link(url).map(|()| None)
                    } else {
                        Ok(None)
                    }
                }
                stickies::Part::Body => {
                    self.notes_focus = Some(press.id.clone());
                    self.open_notes();
                    self.ipc
                        .event(tinyworld_backend::events::NOTES_FOCUS, Value::Null, Some(ipc::NOTES));
                    Ok(None)
                }
            };
            match changed {
                Ok(Some(state)) => {
                    self.ipc
                        .event(tinyworld_backend::events::NOTES_CHANGED, json!(state), Some(ipc::NOTES));
                    self.sync_stickies();
                }
                Ok(None) => {}
                Err(e) => log!("Không lưu được ghi chú: {}", e.message),
            }
        }
        self.refresh_click_through();
        self.redraw_soon();
    }

    pub(crate) fn remove_note(&mut self, id: &str) -> tinyworld_backend::error::AppResult<()> {
        self.notes.remove(id)?;
        if self.notes_focus.as_deref() == Some(id) {
            self.notes_focus = None;
        }
        self.ipc
            .event(tinyworld_backend::events::NOTE_REMOVED, json!(id), Some(ipc::NOTES));
        self.sync_stickies();
        Ok(())
    }

    /// Ghi chú cửa sổ Ghi chú cần mở (bấm vào tờ dán), lấy một lần.
    pub(crate) fn take_notes_focus(&mut self) -> Option<String> {
        self.notes_focus.take()
    }

    /// Mở cửa sổ Ghi chú.
    pub(crate) fn open_notes(&mut self) {
        self.ipc
            .open(json!({ "open": ipc::NOTES, "title": i18n::t("notes.title") }));
    }
}
