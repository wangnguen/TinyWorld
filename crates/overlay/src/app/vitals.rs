//! The strip with the load of the computer and the limits of Claude Code, Codex and Antigravity: when it is read, drawn,
//! opened and dragged. What it says and the drawing are in `crate::vitals_panel`.

use super::App;
use crate::sim::Point;
use crate::stickies::DRAG_SLOP;
use crate::vitals_panel::{Facts, LONG_REST, Look, Part, REST, SHORT_REST, Shelf};
use crate::window::{self, Button, Look as Pointer};
use anyhow::Result;
use std::time::Instant;
use tinyworld_backend::ai_limits::{self, Limits, Tool};
use tinyworld_backend::settings::{Settings, VitalsItem, VitalsPlace};
use tinyworld_backend::taskbar::{self, Taskbar};
use tinyworld_backend::vitals::{self, Vitals};
use tinyworld_backend::work::Brief;

/// The last readings and the threads that send them.
pub(super) struct Readings {
    vitals: Option<Vitals>,
    limits: Option<Vec<Limits>>,
    /// The open tasks of the work site, `None` while they are not read.
    tasks: Option<Vec<Brief>>,
    vitals_watch: vitals::Watch,
    limits_watch: ai_limits::Watch,
    /// `None` until the first reading, `Some(None)` where the strip cannot stand on the taskbar.
    taskbar: Option<Option<Taskbar>>,
    shelf: Option<Shelf>,
    taskbar_watch: taskbar::Watch,
    /// What the threads were told last: the screen to read for, the tools to ask, and the screen with the taskbar.
    watching: (Option<String>, Vec<Tool>, Option<String>),
}

impl Readings {
    pub(super) fn new(
        vitals_watch: vitals::Watch,
        limits_watch: ai_limits::Watch,
        taskbar_watch: taskbar::Watch,
    ) -> Self {
        Self {
            vitals: None,
            limits: None,
            tasks: None,
            vitals_watch,
            limits_watch,
            taskbar: None,
            shelf: None,
            taskbar_watch,
            watching: (None, Vec::new(), None),
        }
    }

    /// The taskbar with its free room. `None`: not read yet, `Some(None)`: there is none to stand on.
    pub(super) fn shelf(&self) -> Option<Option<&Shelf>> {
        self.taskbar
            .as_ref()
            .map(|taskbar| taskbar.as_ref().and(self.shelf.as_ref()))
    }
}

/// What the strip shows. The tasks stay when the user turns off everything else.
fn look(settings: Settings) -> Look {
    let mut items = settings.vitals_items;
    items.retain(|item| settings.vitals || *item == VitalsItem::Work);
    Look {
        items,
        layout: settings.vitals_layout,
        place: settings.vitals_place,
        back: settings.vitals_back,
    }
}

fn item_of(tool: Tool) -> VitalsItem {
    match tool {
        Tool::Claude => VitalsItem::Claude,
        Tool::Codex => VitalsItem::Codex,
        Tool::Antigravity => VitalsItem::Antigravity,
    }
}

/// The mouse button is down on the strip or its card.
pub(super) struct VitalsPress {
    start: Point,
    origin: Point,
    /// On the taskbar only the strip itself can be dragged: pulling at the card would lift it onto the screen.
    fixed: bool,
    moved: bool,
}

impl App {
    fn vitals_on(&self) -> bool {
        !self.hidden && !look(self.settings.get()).items.is_empty()
    }

    /// Reads only what the strip shows, and nothing for it while it is off or the overlay is hidden. The limits are also
    /// read for the pets that tell about them.
    pub(super) fn watch_vitals(&mut self) {
        let (on, look) = (self.vitals_on(), look(self.settings.get()));
        if !on {
            // The card must not be open when the strip comes back.
            self.vitals_peek = Default::default();
            self.vitals_panel.peek(false, false, None);
        }
        let geometry = self.overlay.geometry();
        let screen = (on && look.machine()).then(|| geometry.display.clone());
        // While the strip is dragged it can also be dropped there.
        let on_taskbar = on && (look.place == VitalsPlace::Taskbar || self.vitals_press.is_some());
        // The work on files shows there too.
        let on_taskbar = on_taskbar || !self.hidden && self.files_want_taskbar();
        let taskbar = on_taskbar.then(|| geometry.display.clone());
        let tools: Vec<Tool> = Tool::ALL
            .into_iter()
            .map(|tool| (item_of(tool), tool))
            .filter(|(item, _)| on && look.items.contains(item) || self.settings.get().ai_limit_news)
            .map(|(_, tool)| tool)
            .collect();
        if screen != self.readings.watching.0 {
            // The numbers from before the pause are old.
            self.readings.vitals = None;
            self.readings.vitals_watch.set(screen.clone());
        }
        if tools != self.readings.watching.1 {
            if let Some(limits) = &mut self.readings.limits {
                limits.retain(|limits| tools.contains(&limits.tool));
            }
            self.readings.limits_watch.set(tools.clone());
        }
        if taskbar != self.readings.watching.2 {
            self.readings.taskbar = None;
            self.readings.taskbar_watch.set(taskbar.clone());
        }
        self.readings.watching = (screen, tools, taskbar);
        // The overlay may have moved.
        self.find_shelf();
        self.draw_vitals_logged();
    }

    fn find_shelf(&mut self) {
        let geometry = self.overlay.geometry();
        let taskbar = self.readings.taskbar.as_ref().and_then(Option::as_ref);
        self.readings.shelf = taskbar.map(|taskbar| Shelf::new(taskbar, &geometry));
    }

    pub(super) fn taskbar_read(&mut self, taskbar: Option<Taskbar>) -> Result<()> {
        if self.readings.watching.2.is_some() {
            self.readings.taskbar = Some(taskbar);
            self.find_shelf();
            if self.files_want_taskbar() {
                self.redraw_soon();
            }
        }
        self.draw_vitals()
    }

    pub(super) fn vitals_read(&mut self, vitals: Vitals) -> Result<()> {
        // One more can be on its way after the thread was told to stop.
        if self.readings.watching.0.is_some() {
            self.readings.vitals = Some(vitals);
        }
        self.draw_vitals()
    }

    pub(super) fn limits_read(&mut self, limits: Vec<Limits>) -> Result<()> {
        self.ai_limits_told(&limits);
        self.readings.limits = Some(limits);
        self.draw_vitals()
    }

    /// The tasks of the work site changed, or what the user did with them.
    pub(super) fn count_tasks(&mut self) {
        self.readings.tasks = self.work.brief();
        self.draw_vitals_logged();
    }

    /// The button beside a pet and the tray menu show and hide the strip, except for the tasks.
    pub(super) fn toggle_vitals(&mut self) {
        let mut settings = self.settings.get();
        settings.vitals = !settings.vitals;
        self.save_vitals(settings);
    }

    fn save_vitals(&mut self, settings: Settings) {
        if let Err(e) = self.set_settings(settings) {
            log!("Could not save the settings: {}", e.message);
        }
    }

    /// Puts the strip and its card in place. Returns whether the screen has to change.
    pub(super) fn place_vitals(&mut self) -> Result<bool> {
        let look = look(self.settings.get());
        // Not in a corner first when the taskbar may have room.
        let known = look.place != VitalsPlace::Taskbar || self.readings.taskbar.is_some();
        // With only the tasks on the strip there is nothing to show while the work site is off.
        let bare = look.items == [VitalsItem::Work] && !self.work.ready();
        // The tools may only be asked for `ai_limits_told`.
        let limits: Option<Vec<Limits>> = self.readings.limits.as_ref().map(|limits| {
            (limits.iter())
                .filter(|limits| look.items.contains(&item_of(limits.tool)))
                .cloned()
                .collect()
        });
        let facts = (self.vitals_on() && known && !bare).then(|| Facts {
            lang: self.world.lang,
            look: &look,
            shelf: self.readings.shelf.as_ref(),
            vitals: self.readings.vitals.as_ref(),
            limits: limits.as_deref(),
            tasks: self.readings.tasks.as_deref().filter(|_| look.tasks()),
            now: jiff::Timestamp::now().as_second(),
        });
        let (bounds, px) = (self.world.bounds(), self.px());
        self.vitals_panel.place(&self.gfx, facts.as_ref(), &bounds, px)
    }

    /// Draws the strip by itself: the pets may be asleep, and their loop need not run for it.
    pub(super) fn draw_vitals(&mut self) -> Result<()> {
        if self.place_vitals()? {
            self.gfx.commit()?;
        }
        Ok(())
    }

    fn draw_vitals_logged(&mut self) {
        if let Err(e) = self.draw_vitals() {
            log!("Could not draw the strip with the load of the computer: {e:#}");
        }
    }

    /// Where the pointer is, unless it lets clicks through or a pet stands in front.
    fn vitals_pointer(&self) -> Option<Point> {
        let cursor = self
            .cursor
            .filter(|c| !c.pass_through && !self.paused && !self.hidden)?;
        let point = Point {
            x: cursor.x,
            y: cursor.y,
        };
        self.pick(point).is_none().then_some(point)
    }

    /// The strip or its open card takes the mouse. Something that is dragged over the strip goes on to what lies below.
    pub(super) fn over_vitals(&self) -> bool {
        let busy = self.vitals_peek.lets_through() || self.cursor.is_some_and(|c| c.pressed);
        self.vitals_pointer().is_some_and(|point| {
            let bare = self.vitals_panel.on_strip(point) && !self.vitals_panel.on_shelf();
            self.vitals_panel.contains(point) && !(bare && busy)
        })
    }

    /// What the pointer should look like there.
    pub(super) fn vitals_look(&self) -> Pointer {
        match self.vitals_press.as_ref() {
            Some(press) if press.moved && !press.fixed => Pointer::Move,
            None if self.vitals_part().is_some() => Pointer::Hand,
            None if !self.vitals_panel.on_shelf()
                && self
                    .vitals_pointer()
                    .is_some_and(|point| self.vitals_panel.on_strip(point)) =>
            {
                Pointer::Move
            }
            _ => Pointer::Arrow,
        }
    }

    /// What a click would do there.
    pub(super) fn vitals_part(&self) -> Option<Part> {
        self.vitals_panel.part(self.vitals_pointer()?)
    }

    /// Opens the card while the pointer rests on the strip, runs the long titles on it, and closes it once the pointer has
    /// left.
    pub(super) fn update_vitals(&mut self) -> Result<()> {
        if !self.vitals_on() {
            return Ok(());
        }
        let point = self.vitals_pointer();
        let part = self.vitals_part();
        let on_shelf = self.vitals_panel.on_shelf();
        let over = point.is_some_and(|point| self.vitals_panel.on_strip(point));
        // No card in the way while the strip is dragged.
        let strip = (over && self.vitals_press.is_none()).then_some(()).map(|_| match part {
            Some(Part::SignIn(_)) => SHORT_REST,
            _ if on_shelf => REST,
            _ => LONG_REST,
        });
        let inside = self.vitals_press.is_some() || point.is_some_and(|point| self.vitals_panel.contains(point));
        let (now, pressed) = (Instant::now(), self.cursor.is_some_and(|c| c.pressed));
        let open = self.vitals_peek.update(strip, inside, pressed && !on_shelf, now);
        let hot = part.filter(|_| self.vitals_press.as_ref().is_none_or(|press| !press.moved));
        self.vitals_panel.stay_above(now);
        let over = (over && !self.vitals_peek.lets_through()) || self.vitals_press.is_some();
        let turned = self.vitals_panel.turn(point, now);
        if self.vitals_panel.peek(open, over, hot) || turned {
            self.draw_vitals()?;
            self.refresh_click_through();
        } else if self.vitals_panel.run(now)? {
            self.gfx.commit()?;
        }
        Ok(())
    }

    pub(super) fn press_vitals(&mut self, point: Point) {
        // The window on the taskbar already holds the mouse.
        if !self.vitals_panel.on_shelf() || !self.vitals_panel.on_strip(point) {
            window::capture(self.hwnd, true);
        }
        self.vitals_press = Some(VitalsPress {
            start: point,
            origin: self.vitals_panel.at(),
            fixed: self.vitals_panel.on_shelf() && !self.vitals_panel.on_strip(point),
            moved: false,
        });
        self.watch_vitals();
        self.refresh_click_through();
    }

    /// On the screen a plain click, the other buttons and the wheel are for what lies below the strip: does `again` what
    /// the user did, and lets the mouse through until it has left. Returns whether `point` is on such a strip.
    pub(super) fn pass_below_vitals(&mut self, point: Point, again: impl FnOnce()) -> bool {
        let bare = self.vitals_panel.on_strip(point) && !self.vitals_panel.on_shelf() && self.pick(point).is_none();
        if bare {
            self.vitals_peek.let_through();
            self.refresh_click_through();
            again();
        }
        bare
    }

    pub(super) fn drag_vitals(&mut self, point: Point) -> Result<()> {
        let Some(press) = self.vitals_press.as_mut() else {
            return Ok(());
        };
        let (dx, dy) = (point.x - press.start.x, point.y - press.start.y);
        if !press.moved && dx.hypot(dy) < DRAG_SLOP {
            return Ok(());
        }
        let at = Point {
            x: press.origin.x + dx,
            y: press.origin.y + dy,
        };
        let begins = !std::mem::replace(&mut press.moved, true);
        if press.fixed {
            return Ok(());
        }
        if begins {
            // The details would come along and cover the place the strip goes to. They open again once the pointer has left
            // the strip and comes back.
            self.vitals_peek.close();
            self.vitals_panel.peek(false, true, None);
        }
        let (bounds, shelf) = (self.world.bounds(), self.readings.shelf.as_ref());
        self.vitals_panel.drag(at, point, &bounds, shelf);
        self.draw_vitals()
    }

    /// The button was let go (`done`), or another window took the mouse.
    pub(super) fn release_vitals(&mut self, done: bool) {
        let Some(press) = self.vitals_press.take() else {
            return;
        };
        window::capture(self.hwnd, false);
        if let Some(vitals_place) = self.vitals_panel.let_go() {
            let settings = Settings {
                vitals_place,
                ..self.settings.get()
            };
            self.save_vitals(settings);
            self.vitals_peek.close();
        } else if done && !press.moved {
            match self.vitals_panel.part(press.start) {
                Some(Part::Close) => self.vitals_peek.close(),
                Some(Part::Settings) => self.open_settings_at("vitals"),
                Some(Part::SignIn(tool)) => self.readings.limits_watch.sign_in(tool),
                Some(Part::Refresh) if self.vitals_panel.on_tasks() => self.work.read_soon(),
                Some(Part::Refresh) => self.readings.limits_watch.refresh(),
                Some(Part::Work(task)) => {
                    self.vitals_peek.close();
                    self.open_work(task);
                }
                // On the taskbar a click does nothing: the card opens under a pointer that rests on the strip.
                None if !self.vitals_panel.on_strip(press.start) || self.vitals_panel.on_shelf() => {}
                None => _ = self.pass_below_vitals(press.start, || window::click(Button::Left)),
            }
        }
        // No longer for the drag alone.
        self.watch_vitals();
        self.refresh_click_through();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use VitalsItem::{Claude, Cpu, Work};

    #[test]
    fn the_tasks_stay_when_the_rest_is_turned_off() {
        let shown = |vitals, items: &[VitalsItem]| {
            look(Settings {
                vitals,
                vitals_items: items.to_vec(),
                ..Settings::default()
            })
            .items
        };
        assert_eq!(shown(true, &[Cpu, Claude, Work]), [Cpu, Claude, Work]);
        assert_eq!(shown(false, &[Cpu, Claude, Work]), [Work]);
        assert!(shown(false, &[Cpu, Claude]).is_empty());
    }
}
