//! Monitors, visibility, windows to stand on and graphics recovery.

use super::{App, bounds_of};
use crate::actions::PetActions;
use crate::corner_button::CornerButton;
use crate::gfx::Gfx;
use crate::ghost::Ghost;
use crate::member::Member;
use crate::music_corner::MusicCorner;
use crate::music_panel::MusicPanel;
use crate::pond::Pond;
use crate::sim::{Point, Rect};
use crate::study_corner::StudyCorner;
use crate::tag::TemperatureTag;
use crate::window;
use crate::{screens, view};
use anyhow::Result;
use std::time::{Duration, Instant};
use tinyworld_backend::geometry::{Geometry, ScreenChange};
use tinyworld_backend::window_list::{self, WindowList};

/// Hai lần cho overlay sang màn hình khác cách nhau ít nhất chừng này.
const MOVE_INTERVAL: Duration = Duration::from_millis(200);

impl App {
    /// Màn hình overlay đang phủ có app toàn màn hình thì ẩn overlay, hết thì hiện lại. Màn hình bên cạnh có thì pet
    /// không đi hay bay sang đó (mép màn hình thành tường).
    pub(super) fn apply_fullscreen(&mut self) {
        let geometry = self.overlay.geometry();
        let busy = self.fullscreen.contains(&geometry.display);
        if busy != self.overlay.is_auto_hidden() {
            self.overlay.set_auto_hidden(busy);
            self.apply_visibility();
        }
        let neighbors = self.neighbors(&geometry);
        if neighbors != self.world.neighbors {
            self.world.set_neighbors(neighbors);
        }
    }

    /// Các màn hình bên cạnh pet đi sang được: bỏ màn hình đang có app toàn màn hình.
    pub(super) fn neighbors(&self, geometry: &Geometry) -> Vec<Rect> {
        if self.fullscreen.is_empty() {
            return self.current.neighbors.clone();
        }
        let blocked: Vec<Rect> = (screens::displays().iter())
            .filter(|d| self.fullscreen.contains(&d.name))
            .map(|d| geometry.rect_to_local(d.work_area))
            .collect();
        let same = |a: &Rect, b: &Rect| {
            (a.x - b.x).abs() < 0.5
                && (a.y - b.y).abs() < 0.5
                && (a.width - b.width).abs() < 0.5
                && (a.height - b.height).abs() < 0.5
        };
        (self.current.neighbors.iter())
            .filter(|n| !blocked.iter().any(|b| same(b, n)))
            .copied()
            .collect()
    }

    /// Overlay ẩn (tray, app fullscreen) thì dừng hẳn, pet đứng nguyên chỗ cũ; hiện lại thì chạy tiếp.
    pub(super) fn apply_visibility(&mut self) {
        let visible = self.overlay.is_visible();
        window::set_visible(self.hwnd, visible);
        self.hidden = !visible;
        self.tray.set_hidden(self.overlay.is_user_hidden());
        self.update_shortcut();
        self.watch_vitals();
        self.files_moved();
        if self.hidden {
            // Ẩn thì vòng lặp dừng: gỡ hook lăn chuột ngay, kẻo nó nuốt lăn chuột của cả máy tới lúc hiện lại.
            window::set_wheel_hook(false);
            self.cancel_interaction();
        } else {
            // Lúc ẩn luồng theo dõi cửa sổ gỡ hook; hiện lại thì đánh thức để nó gắn lại và đọc ngay.
            window_list::refresh();
            self.wake();
        }
    }

    // Màn hình và cửa sổ.

    /// Cửa sổ mở, đóng, di chuyển: dựng lại địa hình.
    pub(super) fn apply_windows(&mut self, list: &WindowList) {
        self.world.set_windows(list.windows.clone(), &list.closed);
        // Taskbar tự ẩn trồi lên hoặc thụt xuống: pet đứng lên mép trên của nó, hoặc rơi xuống lại đáy màn hình.
        let floor_moved = list.taskbar_top != self.taskbar_top;
        if floor_moved {
            self.taskbar_top = list.taskbar_top;
            let bounds = bounds_of(&self.current, self.taskbar_top);
            let neighbors = self.neighbors(&self.overlay.geometry());
            self.world.set_screen(bounds, neighbors, None);
        }
        // Cả nhóm ngủ trên taskbar không bị cửa sổ ảnh hưởng: không chạy lại vòng lặp, mặt đất đổi thì chỉ vẽ lại.
        if self.world.resting() {
            if floor_moved {
                self.redraw_logged();
            }
            return;
        }
        // Tạm dừng thì không có vòng lặp, pet đứng trên cửa sổ vẫn phải đi theo.
        if self.paused {
            self.redraw_logged();
        } else {
            self.wake();
        }
    }

    /// Màn hình đổi độ phân giải, DPI, taskbar, hoặc màn hình khác được cắm/rút: đặt lại overlay trên màn hình đang ở.
    /// Màn hình đó bị rút ra thì sang màn hình chính.
    pub(super) fn refit(&mut self) -> Result<()> {
        let all = screens::displays();
        let current = self.overlay.geometry();
        let (cx, cy) = current.window.center();
        let target = all
            .iter()
            .find(|d| !d.name.is_empty() && d.name == current.display)
            .or_else(|| all.iter().find(|d| d.monitor.contains(cx, cy)))
            .or_else(|| all.first());
        let Some(target) = target else {
            return Ok(());
        };
        let next = Geometry::new(target, &all);
        if next == current {
            return Ok(());
        }
        self.apply_geometry(&current, next)
    }

    /// Pet bị kéo hoặc đi ra khỏi overlay tới `point` (CSS pixel của overlay): điểm đó nằm trên màn hình khác thì
    /// overlay sang màn hình đó.
    pub(super) fn move_overlay(&mut self, point: Point) -> Result<()> {
        let now = Instant::now();
        if self.last_move.is_some_and(|last| now - last < MOVE_INTERVAL) {
            return Ok(());
        }
        self.last_move = Some(now);
        let current = self.overlay.geometry();
        let (px, py) = current.to_physical(point.x, point.y);
        let all = screens::displays();
        let Some(target) = all.iter().find(|d| d.monitor.contains(px, py)) else {
            return Ok(());
        };
        // Không kéo hay ném pet sang màn hình đang có app toàn màn hình: overlay sang đó sẽ bị ẩn, pet biến mất.
        if self.fullscreen.contains(&target.name) {
            return Ok(());
        }
        let (cx, cy) = current.window.center();
        if target.monitor.contains(cx, cy) {
            return Ok(());
        }
        let next = Geometry::new(target, &all);
        self.apply_geometry(&current, next)
    }

    /// Đổi chỗ overlay, đổi toạ độ pet và cửa sổ sang overlay mới, rồi đọc lại danh sách cửa sổ theo toạ độ mới.
    fn apply_geometry(&mut self, current: &Geometry, next: Geometry) -> Result<()> {
        let _moving = self.overlay.moving();
        if next.window != current.window {
            window::place(self.hwnd, next.window);
        }
        let change = ScreenChange {
            remap: current.remap_to(&next),
            screen: next.screen.clone(),
        };
        self.overlay.set_geometry(next);
        window_list::refresh();
        drop(_moving);
        self.screen_changed(change)
    }

    /// Overlay sang màn hình khác (pet bị kéo, ném, tự đi sang), hoặc màn hình đổi độ phân giải, DPI, taskbar.
    fn screen_changed(&mut self, change: ScreenChange) -> Result<()> {
        // Mép trên taskbar tự ẩn tính theo overlay cũ: bỏ, danh sách cửa sổ tới ngay sau đó sẽ báo lại.
        self.current = change.screen;
        self.taskbar_top = None;
        let bounds = bounds_of(&self.current, None);
        let neighbors = self.neighbors(&self.overlay.geometry());
        self.world.set_screen(bounds, neighbors, Some(change.remap));
        // Sang màn hình đang có app toàn màn hình (màn hình chính bị rút, overlay về màn hình đó) thì ẩn ngay.
        self.apply_fullscreen();
        self.watch_vitals();
        self.files_moved();
        // Đang giữ chuột thì `Interaction` đang nằm ngoài `self` (`input`): đổi toạ độ sau.
        self.remaps.push(change.remap);
        let px = self.px();
        for member in &mut self.members {
            member.view.set_px(&self.gfx, px)?;
        }
        self.redraw()?;
        if !self.paused {
            self.wake();
        }
        Ok(())
    }

    /// Mất thiết bị GPU (driver cập nhật hay khởi động lại): tạo thiết bị mới và vẽ lại mọi con ở đúng chỗ cũ. Mô
    /// phỏng không đổi gì.
    pub(super) fn recreate_graphics(&mut self) -> Result<()> {
        // The old visuals leave the tree before they are dropped: the whole old device stays while one hangs there.
        let old: Vec<(Option<String>, u32)> = (self.members.drain(..))
            .map(|m| {
                m.destroy(&self.gfx);
                (m.pack.clone(), m.uid)
            })
            .collect();
        self.vitals_panel.release();
        self.release_files();
        self.gfx.release();
        let old_gfx = std::mem::replace(&mut self.gfx, Gfx::new(self.hwnd)?);
        // The new pond keeps the rod and the pond in use, or in preview.
        let mut pond = Pond::new(self.gfx.layer(None)?)?;
        (pond.rod, pond.style, pond.force_night) = (self.pond.rod, self.pond.style, self.pond.force_night);
        self.pond = pond;
        // The corners lie between the pond and the pets, like in `App::new`; their buttons and the panel come back on top.
        self.music_corner = MusicCorner::new(self.gfx.layer(None)?)?;
        self.study_corner = StudyCorner::new(self.gfx.layer(None)?)?;
        self.music_button = CornerButton::note(&self.gfx)?;
        self.music_exit = CornerButton::exit(&self.gfx)?;
        self.study_stop = CornerButton::exit(&self.gfx)?;
        self.study_skip = CornerButton::skip(&self.gfx)?;
        self.music_panel = MusicPanel::new(&self.gfx)?;
        let ghost = Ghost::new(self.gfx.layer(None)?)?;
        let tag = TemperatureTag::new(self.gfx.layer(None)?)?;
        // The buttons beside a pet were on the old device too; `redraw` shows them again if they were open.
        self.actions = PetActions::new(&self.gfx)?;
        // The notes lie below the pets, so they come first.
        self.stickies.rebuild(&self.gfx)?;
        self.sync_stickies();
        self.vitals_panel.rebuild(&self.gfx)?;
        let packs: Vec<Option<String>> = old.iter().map(|(pack, _)| pack.clone()).collect();
        let prepared = view::prepare_all(&packs, self.size, self.px());
        for ((pack, uid), prepared) in old.into_iter().zip(prepared) {
            let mut member = Member::new(&self.gfx, pack, prepared)?;
            member.uid = uid;
            self.ambience.adopt(&mut member);
            self.members.push(member);
        }
        self.with_ambience(|ambience, ctx| ambience.rebuild(ctx, ghost, tag));
        self.rebuild_files()?;
        // Everything drawn on the old device is gone by now, but it only lets go of the memory (some 25 MB for each time)
        // with one more commit. On a lost device that fails, and there is nothing left to free.
        let _ = old_gfx.commit();
        drop(old_gfx);
        self.last_error = None;
        self.redraw()?;
        self.wake();
        Ok(())
    }
}
