//! Mouse input: what is under the cursor, clicks, drags and click-through.

use super::{App, Cursor};
use crate::clock::now_ms;
use crate::interaction;
use crate::pond;
use crate::sim::Point;
use crate::stickies;
use crate::window::{self, Button, Input, Look};
use anyhow::Result;
use std::time::Instant;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

impl App {
    pub(super) fn positions(&self) -> Vec<(u32, Point)> {
        self.world
            .pets
            .iter()
            .map(|p| (p.uid(), Point { x: p.x, y: p.y }))
            .collect()
    }

    // Chuột.

    /// The front pet with a part of its picture below `point`. The open card of the strip lies in front of them all.
    pub(super) fn pick(&self, point: Point) -> Option<u32> {
        if self.vitals_panel.on_card(point) {
            return None;
        }
        self.members
            .iter()
            .filter(|m| m.view.hit_test(point))
            .max_by_key(|m| self.depths.get(&m.uid).copied().unwrap_or(0))
            .map(|m| m.uid)
    }

    /// Con trỏ nằm trên phần có hình của một con (và không giữ Ctrl), hoặc đang kéo: overlay nhận chuột. Trả về con trỏ có
    /// nằm trên pet không.
    pub(super) fn refresh_click_through(&mut self) -> bool {
        let over = !self.paused
            && self
                .cursor
                .is_some_and(|c| !c.pass_through && self.pick(Point { x: c.x, y: c.y }).is_some());
        // Nút cạnh pet cũng nhận chuột (khoảng trống giữa các nút thì vẫn đi xuyên).
        let button = !self.paused
            && self.actions.shown()
            && self
                .cursor
                .is_some_and(|c| !c.pass_through && self.actions.hit(Point { x: c.x, y: c.y }).is_some());
        if !over {
            self.hover_since = None;
        }
        let pond = !self.paused
            && self.cursor.is_some_and(|c| {
                !c.pass_through && self.world.session.as_ref().is_some_and(|s| pond::hit(s, c.x, c.y))
            });
        let sticky_hit = self
            .cursor
            .filter(|c| !self.paused && !c.pass_through)
            .and_then(|c| self.stickies.hit(Point { x: c.x, y: c.y }));
        let sticky = !self.paused && (self.sticky_press.is_some() || sticky_hit.is_some());
        // Bảng điều khiển nhạc nhận chuột cả bảng (bấm vào chỗ trống không lọt xuống cửa sổ phía sau), cả lúc đang kéo.
        let panel = !self.paused && (self.music_drag.is_some() || self.over_music_panel());
        // The corners always let the mouse through; only their buttons take it.
        let corner = !self.paused && (self.over_music_button() || self.over_study_button());
        let vitals = !self.paused && (self.vitals_press.is_some() || self.over_vitals());
        // The sheet and the card of the files a pet got, and the room around a pet for files that are held over it.
        // The card works while the pets are paused too: so does what it stands for.
        let free = self.cursor.filter(|c| !c.pass_through);
        let files = self.holds_slide() || free.is_some_and(|c| self.hit_files(Point { x: c.x, y: c.y }).is_some());
        let aim = self.aim_files();
        let aimed = aim.is_some();
        crate::drop_target::aim(aim);
        let enabled =
            !over && !button && !pond && !sticky && !panel && !corner && !vitals && !files && !aimed && !self.held;
        if enabled != self.click_through {
            self.click_through = enabled;
            window::set_click_through(self.hwnd, enabled);
        }
        let over_link = !self.hidden
            && !over
            && !button
            && !self.held
            && self.sticky_press.as_ref().is_none_or(|press| !press.moved)
            && matches!(sticky_hit, Some((_, stickies::Part::Link(_, _))));
        let look = if over_link || (corner && !panel && !self.held) || (files && self.files_clickable()) {
            Look::Hand
        } else if vitals && !panel && !self.held {
            self.vitals_look()
        } else {
            Look::Arrow
        };
        window::set_look(self.hwnd, look);
        // Lăn chuột trên tờ dán: cuộn tờ, kể cả khi Windows tắt "Scroll inactive windows".
        // Trên bảng điều khiển nhạc: lăn chuột chỉnh âm lượng.
        window::set_wheel_hook(!self.hidden && (sticky_hit.is_some() && self.sticky_press.is_none() || panel));
        over
    }

    /// Đọc con trỏ, phím Ctrl, nút chuột (và phím S khi bật "Spam Ctrl+S").
    pub(super) fn poll_cursor(&mut self) -> Result<()> {
        if !self.overlay.is_visible() {
            self.last_cursor = None;
            self.hover_since = None;
            return Ok(());
        }
        let mut point = POINT::default();
        // SAFETY: `point` has room for the answer.
        if unsafe { GetCursorPos(&mut point) }.is_err() {
            return Ok(());
        }
        // SAFETY: takes a plain value and gives back a number.
        let down = |key: u16| unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
        let pass_through = down(VK_CONTROL.0);
        let pressed = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().any(|key| down(key.0));
        if self.activity.save_spam_enabled() {
            let saving = pass_through && down(u16::from(b'S'));
            if saving && !self.saving && self.activity.save_pressed(now_ms() as u64) {
                self.ambience
                    .remind(&mut self.world, tinyworld_backend::activity::Reminder::SaveSpam);
                self.flush_ambience();
            }
            self.saving = saving;
        }
        let raw = (point.x, point.y, pass_through, pressed);
        if self.last_cursor == Some(raw) {
            return Ok(());
        }
        self.last_cursor = Some(raw);
        let (x, y) = self.overlay.to_local(f64::from(point.x), f64::from(point.y));
        let info = Cursor {
            x,
            y,
            pass_through,
            pressed,
        };
        // A click anywhere, not only on a pet, wakes the sleeping pets, except at bedtime.
        let was_pressed = self.cursor.is_some_and(|c| c.pressed);
        if pressed && !was_pressed && !self.paused {
            self.check_bed();
            if self.world.wake_all() {
                self.wake();
            }
            self.press_beside_files(Point { x, y });
        }
        self.cursor = Some(info);
        // Con đứng yên thì quay đầu nhìn theo con trỏ. Con đang ngủ không để ý con trỏ.
        if self.running {
            self.world.move_cursor(x, y);
        }
        // Chỉ tính lúc người dùng đưa chuột vào pet (`prepare_chat`), không tính lúc pet đi tới dưới con trỏ đứng yên.
        if self.refresh_click_through() && !self.held && self.hover_since.is_none() {
            self.hover_since = Some(Instant::now());
        }
        Ok(())
    }

    pub(super) fn input(&mut self, input: Input) -> Result<()> {
        let px = self.px();
        let css = |x: i32, y: i32| Point {
            x: f64::from(x) / px,
            y: f64::from(y) / px,
        };
        let mut interaction = std::mem::take(&mut self.interaction);
        let mut pressed = None;
        match input {
            Input::Down { x, y, time } => {
                let point = css(x, y);
                let sticky = if self.pick(point).is_none() {
                    self.stickies.hit(point)
                } else {
                    None
                };
                if self.hidden || self.press_files(point) || self.paused {
                } else if self.music_panel.shown() && self.music_panel.contains(point) {
                    self.press_music_panel(point);
                } else if self.music_exit.hit(point) {
                    self.exit_music();
                } else if self.study_stop.hit(point) {
                    self.stop_focus();
                } else if self.study_skip.hit(point) {
                    self.skip_rest();
                } else if self.music_button.hit(point) {
                    self.toggle_music_panel();
                } else if let Some(action) = self.actions.shown().then(|| self.actions.hit(point)).flatten() {
                    pressed = Some(action);
                } else if self.pick(point).is_none() && self.vitals_panel.contains(point) {
                    self.press_vitals(point);
                } else if let Some((id, part)) = sticky {
                    self.press_sticky(id, part, point);
                } else if self.pick(point).is_none() && self.on_pond(point) {
                    // Bấm vào ao: thả câu vào đó (trúng bóng cá thì con đó bơi lại), đang kéo co thì kéo.
                    self.world.fish_pond(point.x);
                    self.wake();
                } else {
                    interaction.down(self, point, f64::from(time));
                }
            }
            Input::Move { x, y, .. } if self.music_drag.is_some() => self.drag_music_panel(css(x, y)),
            Input::Up { .. } if self.music_drag.is_some() => self.release_music_panel(true),
            Input::Cancel if self.music_drag.is_some() => self.release_music_panel(false),
            Input::Move { x, y, .. } if self.holds_slide() => self.drag_slide(css(x, y)),
            Input::Up { .. } | Input::Cancel if self.holds_slide() => self.release_slide(),
            Input::Move { x, y, .. } if self.vitals_press.is_some() => self.drag_vitals(css(x, y))?,
            Input::Up { .. } if self.vitals_press.is_some() => self.release_vitals(true),
            Input::Cancel if self.vitals_press.is_some() => self.release_vitals(false),
            Input::Move { x, y, .. } if self.sticky_press.is_some() => self.drag_sticky(css(x, y)),
            Input::Up { .. } if self.sticky_press.is_some() => self.release_sticky(true),
            Input::Cancel if self.sticky_press.is_some() => self.release_sticky(false),
            Input::Move { x, y, time } => interaction.moved(self, css(x, y), f64::from(time)),
            Input::Up { time, .. } => interaction.up(self, f64::from(time)),
            Input::Cancel => interaction.cancel(self),
            Input::Context { x, y } => {
                if !self.pass_below_vitals(css(x, y), || window::click(Button::Right)) {
                    self.context_menu(css(x, y))?;
                }
            }
            Input::Middle { x, y } => {
                self.pass_below_vitals(css(x, y), || window::click(Button::Middle));
            }
            // Lăn chuột trên tờ ghi chú dán: cuộn chữ của tờ đó.
            Input::Wheel { delta } => {
                let point = self
                    .cursor
                    .filter(|c| !c.pass_through)
                    .map(|c| Point { x: c.x, y: c.y });
                if self.over_music_panel() {
                    self.wheel_music_panel(delta);
                } else if point.is_some_and(|point| self.stickies.scroll(point, f64::from(delta))) {
                    self.redraw_soon();
                } else if let Some(point) = point {
                    self.pass_below_vitals(point, || window::turn_wheel(delta));
                }
            }
            Input::Display => self.next_watch = Instant::now(),
            Input::Show => {
                self.overlay.set_user_hidden(false);
                self.apply_visibility();
            }
            Input::QuickKey => self.toggle_tasks(),
        }
        for remap in self.remaps.drain(..) {
            interaction.remap(&remap);
        }
        self.interaction = interaction;
        if let Some(action) = pressed {
            self.run_action(action);
        }
        Ok(())
    }

    /// Click chuột phải vào pet: mở cửa sổ chat cạnh con đó; chưa bật chat thì con đó nhắc bật trong Cài đặt.
    pub(super) fn context_menu(&mut self, point: Point) -> Result<()> {
        if self.paused {
            return Ok(());
        }
        let Some(uid) = self.pick(point) else {
            return Ok(());
        };
        self.chat_with(uid);
        Ok(())
    }

    pub(super) fn cancel_interaction(&mut self) {
        let mut interaction = std::mem::take(&mut self.interaction);
        interaction.cancel(self);
        self.interaction = interaction;
    }
}

impl interaction::Host for App {
    fn pick(&self, point: Point) -> Option<u32> {
        App::pick(self, point)
    }

    fn foot(&self, pet: u32) -> Option<Point> {
        let member = self.members.iter().find(|m| m.uid == pet)?;
        member.view.foot.or_else(|| {
            self.world.index_of(pet).map(|i| Point {
                x: self.world.pets[i].x,
                y: self.world.pets[i].y,
            })
        })
    }

    fn grab_pointer(&mut self, pet: u32) {
        if let Some(member) = self.members.iter().find(|m| m.uid == pet) {
            if let Err(e) = member.raise(&self.gfx) {
                log!("Không đưa được pet lên trên: {e}");
            }
            self.depth += 1;
            self.depths.insert(pet, self.depth);
        }
        window::capture(self.hwnd, true);
    }

    fn release_pointer(&mut self) {
        window::capture(self.hwnd, false);
    }

    fn hold(&mut self, held: bool) {
        self.held = held;
        self.refresh_click_through();
    }

    fn activity(&mut self) {
        self.wake();
    }

    fn grab(&mut self, pet: u32) {
        if let Some(i) = self.world.index_of(pet) {
            self.world.pet(i).grab();
        }
    }

    fn drag_to(&mut self, pet: u32, x: f64, y: f64) {
        if let Some(i) = self.world.index_of(pet) {
            self.world.pet(i).drag_to(x, y);
        }
    }

    fn release(&mut self, pet: u32, vx: f64, vy: f64) {
        if let Some(i) = self.world.index_of(pet) {
            self.world.pet(i).release(vx, vy);
        }
    }

    fn poke(&mut self, pet: u32) {
        if self.open_ai_door(pet) {
            return;
        }
        if let Some(i) = self.world.index_of(pet) {
            // Con đang câu: cá đang cắn thì giật cần, cá đang bơi lại thì làm cá sợ.
            if !self.world.fish_click(i) {
                self.world.pet(i).poke();
            }
        }
    }

    fn drag_outside(&mut self, point: Point) {
        if let Err(e) = self.move_overlay(point) {
            log!("Không đưa được overlay sang màn hình khác: {e}");
        }
    }

    fn inside(&self, point: Point) -> bool {
        let window = self.overlay.geometry().window;
        let px = self.px();
        point.x >= 0.0
            && point.y >= 0.0
            && point.x < f64::from(window.width) / px
            && point.y < f64::from(window.height) / px
    }

    fn double_click(&mut self, pet: u32) {
        // Bấm đúp: nói giờ, ngày, âm lịch, thời tiết. Con đang câu thì không: bấm liên tục để giật cần, kéo co.
        if self.world.fisher() == Some(pet) {
            return;
        }
        if let Some(i) = self.world.index_of(pet) {
            self.ambience.tell_time(&mut self.world, i);
            self.wake();
        }
    }
}
