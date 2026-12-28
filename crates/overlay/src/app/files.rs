//! Files for a pet: from the boxes that come up while they are held over it to the result. The work itself happens in
//! another process (`tinyworld_backend::files`); what shows is in `file_scene`.

mod scale;

use super::{App, Message};
use crate::drop_target::{self, Aim, DropTarget, Event};
use crate::field;
use crate::file_scene::{
    self, Body, Boxes, CARD, Card, Choice, FileScene, Hit, Part, Row, Sheet, Shelf, Shown, Sign, Size, Slot, Spot,
};
use crate::sim::tuning as t;
use crate::sim::{Point, Rect};
use crate::window;
use anyhow::Result;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use scale::Scale;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tinyworld_backend::files::{
    self, Ask, Clip, Dropped, Frame, Group, Helper, Job, Kind, Look, Order, Reason, Saved, Secret, Start, Told,
    megabytes,
};
use tinyworld_backend::i18n::Lang;

/// A pet stands still and waits as soon as files are this close (CSS pixels).
const NOTICE: f64 = 260.0;
/// The boxes come up one after the other, and go down. The one with the files closes first.
const UP: f64 = 0.2;
const NEXT: f64 = 0.03;
const DOWN: f64 = 0.18;
const CLOSED: f64 = 0.35;
/// The boxes go when nothing was held for this long: the app the files came from may be gone.
const ALONE: Duration = Duration::from_secs(2);
/// The sheet goes by itself after this long without the pointer on it.
const CHOOSE: Duration = Duration::from_secs(30);
/// Whoever let files go this short a time ago still waits for what comes.
const AT_ONCE: Duration = Duration::from_secs(3);
/// Someone may have to look up a password somewhere else.
const LOOK_UP: Duration = Duration::from_secs(180);
/// The sheet is out of the ground by then.
const STANDS: Duration = Duration::from_millis(260);
/// Work shows for this long at least, so that it can be seen, and its result for this long.
const WORK: Duration = Duration::from_millis(1100);
/// Only something to look at before a choice.
const GLANCE: Duration = Duration::from_millis(400);
const RESULT: Duration = Duration::from_secs(12);
const TROUBLE: Duration = Duration::from_secs(8);
/// After work this long (seconds) the user may look elsewhere, so the pet says that it is done.
const LONG_WORK: f64 = 8.0;
/// The taskbar is read while files are held. When its answer takes longer than this the card goes to the ground.
const READING: Duration = Duration::from_millis(600);
/// Presses right after a sheet came belong to what was there before, such as the second of a double click.
const SETTLE: Duration = Duration::from_millis(500);
/// A look at the files that takes longer than this shows on the card, where it can be stopped.
const SLOW: Duration = Duration::from_millis(1200);
/// Within this distance of a handle the pointer takes hold of it, and it stays where it is until it is dragged.
const GRIP: f64 = 11.0;
/// Between two pictures while the bar moves.
pub(super) const PACE: f64 = 1.0 / 20.0;
/// The least that stays of a video (seconds).
const KEEP: f64 = 0.5;
/// Up to this long a video shows tenths of a second.
const SHORT: f64 = 60.0;
/// How often something runs along the bar in a second.
const RUNS: f64 = 0.7;

/// How small a video can get.
const LEVELS: [Job; 5] = [Job::Light, Job::Shrink, Job::Least, Job::Discord, Job::Email];

/// What is below files that are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Below {
    Box(usize),
    Pet,
}

/// Where a pet stands on the ground and how large it is. What is beside it goes when that changes.
#[derive(Debug, Clone, Copy)]
struct Stood {
    x: f64,
    y: f64,
    scale: f64,
}

impl Stood {
    fn is_near(&self, other: &Self) -> bool {
        (self.x - other.x).abs() < 3.0 && (self.y - other.y).abs() < 3.0 && self.scale == other.scale
    }
}

/// A handle that the pointer holds.
#[derive(Debug, Clone, Copy)]
struct Grip {
    /// The beginning of the part of a video that stays, or the only handle.
    first: bool,
    /// From the pointer to what the handle stands for, of the whole line.
    off: f64,
}

/// The boxes around a pet, while files are held over it and until they are back in the ground.
pub(super) struct Offer {
    pub(super) uid: u32,
    files: Dropped,
    slots: Vec<Slot>,
    row: Row,
    /// The picture of the pet, and where it stands.
    body: Rect,
    foot: Point,
    stood: Stood,
    below: Option<Below>,
    began: Instant,
    /// When something was last held.
    seen: Instant,
    /// When they began to go, and which of them got the files.
    shut: Option<(Option<usize>, Instant)>,
    /// That one stays until its sheet of paper comes.
    waits: bool,
}

impl Offer {
    /// What files let go at `point` are for.
    fn below(&self, point: Point) -> Option<Below> {
        if self.shut.is_some() {
            return None;
        }
        // Nobody aims to the pixel with files in hand: what is closest gets them.
        Some(self.row.closest(&self.body, point).map_or(Below::Pet, Below::Box))
    }

    /// How far the box `index` is out of the ground.
    fn up(&self, index: usize) -> f64 {
        let part =
            |since: Instant, wait: f64, time: f64| ((since.elapsed().as_secs_f64() - wait) / time).clamp(0.0, 1.0);
        let up = 1.0 - (1.0 - part(self.began, index as f64 * NEXT, UP)).powi(3);
        match self.shut {
            Some((chosen, _)) if chosen == Some(index) && self.waits => up,
            Some((chosen, since)) => {
                let wait = if chosen == Some(index) { CLOSED } else { 0.0 };
                up * (1.0 - part(since, wait, DOWN).powi(2))
            }
            None => up,
        }
    }

    fn moves(&self) -> bool {
        self.shut.is_some() && !self.waits || self.began.elapsed().as_secs_f64() < UP + 5.0 * NEXT + 0.05
    }

    fn is_gone(&self) -> bool {
        self.shut
            .is_some_and(|(_, since)| !self.waits && since.elapsed().as_secs_f64() > CLOSED + DOWN)
    }

    /// Lets the boxes go down. `chosen` got the files.
    fn shut(&mut self, chosen: Option<usize>) {
        if self.shut.is_none() {
            self.shut = Some((chosen, Instant::now()));
            self.below = None;
        }
    }

    fn stop_waiting(&mut self) {
        if std::mem::take(&mut self.waits)
            && let Some((_, since)) = &mut self.shut
        {
            *since = Instant::now();
        }
    }
}

#[derive(Debug, Clone)]
enum Stage {
    /// All there is to do, on the sheet.
    List,
    /// `part` is what the worker told last, `shown` what the bar shows: it moves on evenly.
    Work {
        job: Job,
        part: Option<f32>,
        shown: f32,
    },
    Plan(Vec<Group>),
    /// How long the video is and what stays of it (seconds).
    Trim {
        seconds: f64,
        from: f64,
        to: f64,
    },
    /// How small these videos can get.
    Sizes(Vec<Clip>),
    /// Any size for a video, and the one that is chosen (bytes).
    Fit {
        clip: Clip,
        scale: Scale,
        bytes: u64,
    },
    /// A picture that can be turned, after this many quarters to the right.
    Turn(u32),
    /// A picture with this many things in it, and a bit for each that stays.
    Things(u32, u32),
    /// A password for `job`.
    Secret {
        job: Job,
        /// For which archive.
        ask: Ask,
        /// Its letters show.
        seen: bool,
        /// The window to type in was opened: when it is gone, Esc closed it.
        open: bool,
        /// Something is typed.
        ready: bool,
    },
    Saved(Job, Saved),
    Failed(Reason),
}

/// One drop, until it is dealt with.
pub(super) struct Errand {
    pub(super) uid: u32,
    /// Tells the messages of its worker from those of an earlier one.
    number: u64,
    files: Dropped,
    helper: Option<Helper>,
    stage: Stage,
    /// When this stage began, or when the pointer was last on what it shows.
    since: Instant,
    /// When this stage began.
    entered: Instant,
    /// When the work began.
    began: Instant,
    /// It is still having a look, and the card says so.
    slow: bool,
    /// The result came before the work was shown for long enough.
    answer: Option<Told>,
    look: Option<Look>,
    /// Where the pet stood, how wide it is, and the side of the sheet.
    foot: Point,
    width: f64,
    stood: Stood,
    right: bool,
    /// The line on the sheet that was chosen: it stays open while there is only something to look at.
    listed: Option<usize>,
    /// The middle of the card, and where it stands once that is known.
    middle: f64,
    spot: Option<Spot>,
    on_ground: bool,
    hot: Option<Hit>,
    grip: Option<Grip>,
    last_draw: Instant,
}

fn name(path: &Path) -> String {
    (path.file_name().unwrap_or(path.as_os_str()).to_string_lossy()).into_owned()
}

/// Only shows something to choose from; the originals and the disk stay as they are.
fn only_looks(job: Job) -> bool {
    matches!(job, Job::Plan | Job::Film | Job::Sizes | Job::Turns)
}

fn ask_secret(job: Job, ask: Ask) -> Stage {
    Stage::Secret {
        job,
        ask,
        seen: false,
        open: false,
        ready: false,
    }
}

impl Errand {
    fn enter(&mut self, stage: Stage) {
        self.stage = stage;
        self.since = Instant::now();
        self.entered = self.since;
        self.slow = false;
        self.hot = None;
    }

    /// New files may take the place of these.
    fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Saved(..) | Stage::Failed(_))
    }

    /// The bar moves.
    pub(super) fn works(&self) -> bool {
        matches!(self.stage, Stage::Work { .. })
    }

    /// The sheet is open, or about to.
    fn asks(&self) -> bool {
        match self.stage {
            Stage::List
            | Stage::Plan(_)
            | Stage::Trim { .. }
            | Stage::Sizes(_)
            | Stage::Fit { .. }
            | Stage::Turn(_)
            | Stage::Things(..)
            | Stage::Secret { .. } => true,
            Stage::Work { job, .. } => only_looks(job) && !self.slow,
            Stage::Saved(..) | Stage::Failed(_) => false,
        }
    }
}

impl App {
    /// Takes files or not, as chosen in Settings.
    pub(super) fn set_file_drop(&mut self, on: bool) {
        if on == self.drop_target.is_some() {
            return;
        }
        self.drop_target = if on {
            DropTarget::register(self.hwnd)
                .inspect_err(|e| log!("Pets cannot take files: {e:#}"))
                .ok()
        } else {
            None
        };
    }

    /// The pet that files held by the pointer are over, and what it would do with them there. Called whenever the pointer
    /// moves.
    pub(super) fn aim_files(&self) -> Option<Aim> {
        let cursor = self.cursor.filter(|c| drop_target::may_hold(c.pressed))?;
        if self.drop_target.is_none() || self.held || self.paused || self.hidden {
            return None;
        }
        let point = Point {
            x: cursor.x,
            y: cursor.y,
        };
        let aim = |pet: Option<u32>, text: String| Aim {
            pet,
            text,
            foreign: self.world.lang.t("files.saveFirst"),
        };
        if let Some(offer) = self.offer.as_ref().filter(|offer| offer.shut.is_none()) {
            let text = match offer.below(point) {
                Some(Below::Box(i)) => self.slot_label(&offer.files, offer.slots[i]),
                Some(Below::Pet) => self.world.lang.t("files.choose"),
                None => String::new(),
            };
            return file_scene::inside(&offer.row.zone(&offer.body), point).then(|| aim(Some(offer.uid), text));
        }
        let near = |body: &Rect| file_scene::inside(&file_scene::grown(body, file_scene::REACH), point);
        if self.is_busy() {
            // Let go beside it they would end up in whatever is behind it.
            let over = self
                .members
                .iter()
                .any(|m| m.view.body().is_some_and(|body| near(&body)));
            return (over && drop_target::is_dragging()).then(|| aim(None, self.world.lang.t("files.busy")));
        }
        let middle = |body: &Rect| (body.x + body.width / 2.0 - point.x).hypot(body.y + body.height / 2.0 - point.y);
        let pet = (self.members.iter())
            .filter(|m| (self.world.index_of(m.uid)).is_some_and(|i| self.world.pets[i].can_take_files()))
            .filter_map(|m| Some((m.uid, m.view.body().filter(near)?)))
            .min_by(|(_, a), (_, b)| middle(a).total_cmp(&middle(b)))
            .map(|(uid, _)| uid);
        let Some(pet) = pet else {
            // One that fishes, climbs or falls says so, or nobody would know why nothing happens.
            let over = self
                .members
                .iter()
                .any(|m| m.view.body().is_some_and(|body| near(&body)));
            return (over && drop_target::is_dragging()).then(|| aim(None, self.world.lang.t("files.later")));
        };
        // Any button may be down for any reason. Without a picture at the pointer only the pet itself counts.
        let held = self.pick(point) == Some(pet) || drop_target::is_dragging();
        held.then(|| aim(Some(pet), self.world.lang.t("files.choose")))
    }

    /// Pets that files come closer to stand still, so that they are where the hand goes.
    fn notice_files(&mut self) {
        let Some(cursor) = self.cursor.filter(|c| c.pressed) else {
            return;
        };
        if self.drop_target.is_none() || self.held || self.paused || self.hidden || self.offer.is_some() {
            return;
        }
        let point = Point {
            x: cursor.x,
            y: cursor.y,
        };
        let near = |body: &Rect| file_scene::inside(&file_scene::grown(body, NOTICE), point);
        let pets: Vec<u32> = (self.members.iter())
            .filter(|m| m.view.body().is_some_and(|body| near(&body)))
            .map(|m| m.uid)
            .collect();
        if pets.is_empty() || !drop_target::is_dragging() {
            return;
        }
        for uid in pets {
            if let Some(i) = self.world.index_of(uid) {
                self.world.pet(i).wait_for_files();
            }
        }
    }

    /// There is work that new files have to wait for.
    fn is_busy(&self) -> bool {
        self.errand.as_ref().is_some_and(|errand| !errand.is_over())
    }

    /// Where the pet `uid` stands now, with its picture.
    fn stood(&mut self, uid: u32) -> Option<(Stood, Rect)> {
        let i = self.world.index_of(uid)?;
        let body = self.members.iter().find(|m| m.uid == uid)?.view.body()?;
        // Not where it is in the middle of a hop.
        let (x, y) = (self.world.pets[i].x, self.world.pet(i).ground_y());
        let scale = self.settings.get().size;
        Some((Stood { x, y, scale }, body))
    }

    pub(super) fn file_drag(&mut self, event: Event) -> Result<()> {
        match event {
            Event::Over { pet, paths } => self.offer_boxes(pet, paths)?,
            Event::Away => self.shut_boxes(None),
            Event::Drop { pet, paths, at } => {
                let (x, y) = self.overlay.to_local(f64::from(at.0), f64::from(at.1));
                self.take_files(pet, paths, Point { x, y })?;
            }
        }
        // The pointer may rest now, and nothing is held any more.
        self.refresh_click_through();
        self.redraw_soon();
        Ok(())
    }

    /// Files came near the pet `uid`: it stops, and the boxes come up beside it.
    fn offer_boxes(&mut self, uid: u32, paths: Vec<PathBuf>) -> Result<()> {
        self.shut_boxes(None);
        self.offer = None;
        let Some(i) = self.world.index_of(uid) else {
            return Ok(());
        };
        let Some((stood, body)) = self.stood(uid) else {
            return Ok(());
        };
        let foot = Point {
            x: body.x + body.width / 2.0,
            y: stood.y,
        };
        // A result on the ground lies where the boxes come up.
        let on_ground = |errand: &Errand| errand.spot.is_none_or(|spot| spot.shelf.is_none());
        if self.errand.as_ref().is_some_and(on_ground) {
            self.drop_errand();
        }
        self.hide_actions();
        // Before the pet stops for them: without the scene there is nobody to let it go on.
        if self.file_scene.is_none() {
            self.file_scene = Some(FileScene::new(&self.gfx)?);
        }
        self.world.pet(i).take_files();
        let files = Dropped::new(paths, &self.data_dir);
        // Some apps only tell which files they are once they are let go: then there are no boxes, only the pet.
        let mut slots = Vec::new();
        if !files.paths.is_empty() {
            let (jobs, more) = files.first_jobs();
            slots.extend(jobs.into_iter().map(Slot::Do));
            slots.extend(more.then_some(Slot::More));
        }
        let row = Row::new(foot, (body.width, body.height), slots.len(), &self.world.bounds());
        if row.lefts.len() < slots.len() {
            // The last one leads to all the others.
            slots.truncate(row.lefts.len());
            slots.pop();
            slots.extend((!row.lefts.is_empty()).then_some(Slot::More));
        }
        let now = Instant::now();
        self.offer = Some(Offer {
            uid,
            files,
            slots,
            row,
            body,
            foot,
            stood,
            below: None,
            began: now,
            seen: now,
            shut: None,
            waits: false,
        });
        // For the room on the taskbar.
        self.watch_vitals();
        Ok(())
    }

    /// The boxes go back into the ground, and the pet goes on with what it did.
    pub(super) fn shut_boxes(&mut self, chosen: Option<usize>) {
        if let Some(offer) = self.offer.as_mut().filter(|offer| offer.shut.is_none()) {
            offer.shut(chosen);
            let uid = offer.uid;
            self.free_pet(uid);
        }
    }

    fn free_pet(&mut self, uid: u32) {
        if let Some(i) = self.world.index_of(uid) {
            self.world.pet(i).let_files_go();
        }
    }

    /// `paths` were let go over the pet `uid` or one of its boxes.
    fn take_files(&mut self, uid: u32, paths: Vec<PathBuf>, at: Point) -> Result<()> {
        let ready = (self.offer.as_ref()).is_some_and(|offer| offer.uid == uid && offer.shut.is_none());
        if !ready {
            self.offer_boxes(uid, paths.clone())?;
        }
        // Nobody can have chosen a box that is not up yet: these get the list.
        let up = self
            .offer
            .as_ref()
            .is_some_and(|offer| offer.began.elapsed().as_secs_f64() >= UP);
        let Some(offer) = &mut self.offer else {
            return Ok(());
        };
        let below = match offer.below(at) {
            Some(Below::Box(_)) if !up => Some(Below::Pet),
            below => below,
        };
        let (chosen, slot) = match below {
            Some(Below::Box(i)) => (Some(i), offer.slots[i]),
            Some(Below::Pet) => (None, Slot::More),
            None => {
                self.shut_boxes(None);
                return Ok(());
            }
        };
        let files = if offer.files.paths == paths {
            offer.files.clone()
        } else {
            Dropped::new(paths, &self.data_dir)
        };
        let (foot, width, stood) = (offer.foot, offer.body.width, offer.stood);
        let middle = chosen.map_or(foot.x, |i| offer.row.middle(i));
        let right = chosen.map_or(
            offer.row.lefts.len() < 2 || foot.x < self.world.bounds().right / 2.0,
            |_| middle > foot.x,
        );
        self.drop_errand();
        self.errands += 1;
        let number = self.errands;
        let start = Start {
            paths: files.paths.clone(),
            data_dir: self.data_dir.clone(),
            lang: self.world.lang,
            picture: file_scene::picture_side(self.px()),
            stamp: self.settings.get().stamp,
        };
        let tx = self.tx.clone();
        let helper = Helper::start(start, move |told| {
            let _ = tx.send(Message::Files(number, told));
            window::wake();
        });
        if let Some(scene) = &mut self.file_scene {
            scene.set_picture(None);
        }
        let now = Instant::now();
        self.errand = Some(Errand {
            uid,
            number,
            files,
            helper: Some(helper),
            stage: Stage::List,
            since: now,
            entered: now,
            began: now,
            slow: false,
            answer: None,
            look: None,
            foot,
            width,
            stood,
            right,
            listed: None,
            middle,
            spot: None,
            on_ground: false,
            hot: None,
            grip: None,
            last_draw: now,
        });
        self.shut_boxes(chosen);
        if let Slot::Do(job) = slot {
            self.start_job(job.into());
            if only_looks(job)
                && let Some(offer) = &mut self.offer
            {
                offer.waits = true;
            }
        }
        // It stays beside its sheet.
        if self.errand.as_ref().is_some_and(Errand::asks)
            && let Some(i) = self.world.index_of(uid)
        {
            self.world.pet(i).take_files();
        }
        self.redraw_soon();
        Ok(())
    }

    /// Whatever the errand is at, it ends now: work stops and leaves nothing behind.
    fn drop_errand(&mut self) {
        if let Some(offer) = &mut self.offer {
            offer.stop_waiting();
        }
        if let Some(errand) = self.errand.take() {
            if errand.grip.is_some() {
                window::capture(self.hwnd, false);
            }
            if errand.asks() {
                self.free_pet(errand.uid);
            }
            self.redraw_soon();
        }
    }

    /// Nobody answers what the sheet asks. What the user wants done is known already when only parts of it are open.
    fn leave_errand(&mut self) {
        match self.errand.as_ref().map(|errand| &errand.stage) {
            Some(&Stage::Things(_, keep)) if keep > 0 => self.keep_things(keep),
            Some(Stage::Secret { job: Job::Unpack, .. }) => self.skip_archive(),
            _ => self.drop_errand(),
        }
    }

    /// The archive that was asked about stays closed, and the card says so in the end. Others may still open.
    fn skip_archive(&mut self) {
        if self.errand.as_ref().is_some_and(|errand| errand.files.paths.len() > 1) {
            self.start_job(Job::Unpack.into());
        } else {
            self.answered(Told::Failed(Reason::Locked));
        }
    }

    /// Lets the worker save the picture with those things in it whose bit is set.
    fn keep_things(&mut self, keep: u32) {
        self.start_job(Order {
            parts: Some(keep),
            ..Job::Cutout.into()
        });
    }

    /// The password is typed.
    pub(super) fn send_secret(&mut self, text: String) {
        let Some(&Stage::Secret { job, .. }) = self.errand.as_ref().map(|errand| &errand.stage) else {
            return;
        };
        if let Some(secret) = Secret::new(text) {
            self.secret_input.close();
            self.start_job(Order {
                secret: Some(secret),
                ..job.into()
            });
        }
    }

    /// Keeps the window for a password where its sheet is. `false`: the user closed it.
    fn hold_secret(&mut self) -> bool {
        let Some(&Stage::Secret { job, open, .. }) = self.errand.as_ref().map(|errand| &errand.stage) else {
            self.secret_input.close();
            return true;
        };
        if open && !self.secret_input.is_open() {
            return false;
        }
        let stands = self
            .errand
            .as_ref()
            .is_some_and(|errand| errand.entered.elapsed() >= STANDS);
        let Some((_, sheet)) = self.sheet().filter(|_| open || stands) else {
            return true;
        };
        let (window, px) = (self.overlay.geometry().window, self.px());
        let line = file_scene::secret_line(&sheet, field::LINE);
        let area = Rect {
            x: line.x + f64::from(window.x) / px,
            y: line.y + f64::from(window.y) / px,
            ..line
        };
        let hint = |in_front: bool| match job {
            _ if !in_front => self.world.lang.t("files.secret.hintClick"),
            Job::Guard => self.world.lang.t("files.secret.hintNew"),
            _ => self.world.lang.t("files.secret.hint"),
        };
        if open {
            let hint = hint(self.secret_input.in_front());
            self.secret_input.set_hint(&hint);
            self.secret_input.place(area, px);
        } else {
            let hint = hint(true);
            // Later the user may be typing somewhere else again.
            let now = (self.errand.as_ref()).is_some_and(|errand| errand.began.elapsed() < AT_ONCE);
            if let Err(e) = self.secret_input.show(self.hwnd, area, px, &hint, true, now) {
                log!("Files, no field for the password: {e:#}");
                return false;
            }
        }
        let typed = !self.secret_input.is_empty();
        let mut changed = false;
        if let Some(Stage::Secret { open, ready, .. }) = self.errand.as_mut().map(|errand| &mut errand.stage) {
            *open = true;
            changed = std::mem::replace(ready, typed) != typed;
        }
        if changed {
            self.redraw_soon();
        }
        true
    }

    /// The overlay moved, hides or shows again: what stands beside a pet goes, and the card finds a new place.
    pub(super) fn files_moved(&mut self) {
        self.shut_boxes(None);
        if self.errand.as_ref().is_some_and(Errand::asks) {
            self.leave_errand();
        }
        if let Some(errand) = &mut self.errand {
            (errand.spot, errand.on_ground, errand.since) = (None, false, Instant::now());
        }
        if let Err(e) = self.place_files().and_then(|()| self.gfx.commit()) {
            log!("Could not draw the files: {e:#}");
        }
    }

    /// The room on the taskbar is of interest.
    pub(super) fn files_want_taskbar(&self) -> bool {
        self.offer.is_some() || self.errand.is_some()
    }

    /// The pet with the boxes or the sheet beside it.
    pub(super) fn files_pet(&self) -> Option<u32> {
        let asks = self.errand.as_ref().filter(|errand| errand.asks());
        asks.map(|errand| errand.uid)
            .or(self.offer.as_ref().map(|offer| offer.uid))
    }

    /// Something from the worker of the errand `number`.
    pub(super) fn files_told(&mut self, number: u64, told: Told) {
        let Some(errand) = self.errand.as_mut().filter(|errand| errand.number == number) else {
            return;
        };
        match told {
            Told::Look(look) => errand.look = Some(look),
            Told::Picture(frame) => {
                if let Some(scene) = &mut self.file_scene {
                    scene.set_picture(pixels(&frame));
                }
            }
            Told::Done(done) => {
                if let Stage::Work { part, .. } = &mut errand.stage {
                    *part = Some(done);
                }
            }
            Told::Writing(_) | Told::Note(_) => {}
            // A worker that is let go before it has a result still tells that it failed.
            _ if errand.helper.is_none() => return,
            _ => errand.answer = Some(told),
        }
        self.redraw_soon();
    }

    /// Moves everything on: what is below the pointer, results that may show now, and what has shown for long enough.
    pub(super) fn step_files(&mut self, now: Instant) {
        self.advance_files(now);
        // Nothing else is drawn while the pets are paused, but work goes on and a sheet goes away.
        if self.paused
            && !self.hidden
            && self.file_scene.is_some()
            && let Err(e) = self.place_files().and_then(|()| self.gfx.commit())
        {
            log!("Could not draw the files: {e:#}");
        }
    }

    fn advance_files(&mut self, now: Instant) {
        self.notice_files();
        if self.offer.is_none() && self.errand.is_none() {
            self.secret_input.close();
            // The sheet of the last errand may still be on its way down.
            if self.file_scene.as_ref().is_some_and(|scene| !scene.moves())
                && let Some(scene) = self.file_scene.take()
            {
                scene.destroy(&self.gfx);
                self.watch_vitals();
                self.redraw_soon();
            }
            return;
        }
        self.step_offer(now);
        self.step_errand(now);
        if !self.hold_secret() {
            self.leave_errand();
        }
    }

    fn step_offer(&mut self, now: Instant) {
        let cursor = self.cursor;
        let stood = (self.offer.as_ref().map(|offer| offer.uid)).and_then(|uid| self.stood(uid));
        let Some(offer) = &mut self.offer else {
            return;
        };
        if offer.is_gone() || self.world.index_of(offer.uid).is_none() {
            self.offer = None;
            return self.redraw_soon();
        }
        if offer.shut.is_some() {
            return;
        }
        if stood.is_some_and(|(stood, _)| !stood.is_near(&offer.stood)) {
            return self.shut_boxes(None);
        }
        if cursor.is_some_and(|c| c.pressed) {
            offer.seen = now;
        }
        let below = cursor.and_then(|c| offer.below(Point { x: c.x, y: c.y }));
        let changed = std::mem::replace(&mut offer.below, below) != below;
        if now - offer.seen > ALONE {
            self.shut_boxes(None);
        }
        if changed {
            self.redraw_soon();
        }
    }

    fn step_errand(&mut self, now: Instant) {
        let cursor = (self.cursor.filter(|c| !c.pass_through)).map(|c| Point { x: c.x, y: c.y });
        // A pointer with files has nothing to press here.
        let brings = self.offer.as_ref().is_some_and(|offer| offer.shut.is_none());
        let hot = cursor.filter(|_| !brings).and_then(|point| self.hit_files(point));
        let asks = (self.errand.as_ref().filter(|errand| errand.asks())).map(|errand| (errand.uid, errand.stood));
        if let Some((uid, stood)) = asks {
            let stays = self.stood(uid).is_some_and(|(now, _)| now.is_near(&stood));
            if !stays || self.paused {
                // Its sheet would stand beside nothing, or take no press.
                return self.leave_errand();
            }
        }
        let Some(errand) = &mut self.errand else {
            return;
        };
        if errand.works() && errand.asks() && errand.began.elapsed() >= SLOW && errand.answer.is_none() {
            (errand.slow, errand.since) = (true, now);
            if let Some(offer) = &mut self.offer {
                offer.stop_waiting();
            }
            let uid = errand.uid;
            self.free_pet(uid);
            return self.redraw_soon();
        }
        let hot_before = std::mem::replace(&mut errand.hot, hot);
        let idle = !errand.works();
        if (hot.is_some() || self.hidden || self.secret_input.in_front()) && idle {
            // Somebody is about to use it, or nobody sees it.
            errand.since = now;
        }
        let shown = now - errand.since;
        let answer_after = match errand.stage {
            Stage::Work { job, .. } if only_looks(job) && !errand.slow => GLANCE,
            // Nothing was done yet.
            Stage::Work { .. } if matches!(errand.answer, Some(Told::Secret(_))) => GLANCE,
            Stage::Work { .. } => WORK,
            _ => Duration::ZERO,
        };
        let over = match errand.stage {
            Stage::Work { .. } => false,
            Stage::List
            | Stage::Plan(_)
            | Stage::Trim { .. }
            | Stage::Sizes(_)
            | Stage::Fit { .. }
            | Stage::Turn(_)
            | Stage::Things(..) => shown >= CHOOSE,
            Stage::Secret { .. } => shown >= LOOK_UP,
            Stage::Saved(..) => shown >= RESULT,
            Stage::Failed(_) => shown >= TROUBLE,
        };
        // A sheet only comes up once the pets go on.
        let waits = self.paused && errand.slow;
        let answer = if shown >= answer_after && !waits {
            errand.answer.take()
        } else {
            None
        };
        if hot != hot_before {
            self.redraw_soon();
        }
        if let Some(told) = answer {
            self.answered(told);
        } else if over {
            self.leave_errand();
        }
    }

    fn answered(&mut self, told: Told) {
        let asks_next = matches!(told, Told::Plan(_) | Told::Film(..) | Told::Clips(_) | Told::Large(_));
        if asks_next && !self.wait_beside() {
            return self.drop_errand();
        }
        if matches!(told, Told::Parts(_)) && (self.paused || self.hidden || !self.wait_beside()) {
            // Nobody can be asked.
            return self.keep_things(u32::MAX);
        }
        if matches!(told, Told::Secret(_)) && (self.paused || self.hidden || !self.wait_beside()) {
            return self.skip_archive();
        }
        let Some(errand) = &mut self.errand else {
            return;
        };
        if errand.grip.take().is_some() {
            window::capture(self.hwnd, false);
        }
        let job = match errand.stage {
            Stage::Work { job, .. } => job,
            _ => Job::Plan,
        };
        let asked = errand.asks();
        let (uid, long) = (errand.uid, errand.began.elapsed().as_secs_f64() >= LONG_WORK && !asked);
        let well = match told {
            Told::Plan(groups) => {
                errand.enter(Stage::Plan(groups));
                None
            }
            Told::Film(seconds, frames) => {
                if let Some(scene) = &mut self.file_scene {
                    scene.set_film(frames.iter().filter_map(pixels));
                }
                errand.enter(Stage::Trim {
                    seconds,
                    from: 0.0,
                    to: seconds,
                });
                None
            }
            Told::Clips(clips) => {
                errand.enter(Stage::Sizes(clips));
                None
            }
            Told::Large(frame) => {
                if let (Some(scene), Some(picture)) = (&mut self.file_scene, pixels(&frame)) {
                    scene.set_film((0..4).map(|turns| file_scene::turned(&picture, turns)));
                }
                errand.enter(Stage::Turn(0));
                None
            }
            Told::Parts(parts) => {
                if let Some(scene) = &mut self.file_scene {
                    scene.set_film(parts.iter().filter_map(pixels));
                }
                let count = parts.len() as u32;
                errand.enter(Stage::Things(count, (1 << count) - 1));
                None
            }
            Told::Secret(ask) => {
                errand.enter(ask_secret(job, ask));
                None
            }
            Told::Saved(saved) => {
                errand.enter(Stage::Saved(job, saved));
                Some(true)
            }
            Told::Failed(reason) => {
                errand.enter(Stage::Failed(reason));
                Some(false)
            }
            _ => return,
        };
        if let Some(offer) = &mut self.offer {
            offer.stop_waiting();
        }
        if let Some(well) = well {
            if let Some(errand) = &mut self.errand {
                errand.helper = None;
            }
            if asked {
                self.free_pet(uid);
            }
            if let Some(i) = self.world.index_of(uid) {
                self.world.pet(i).tell_of_files(well);
                let pet = &mut self.world.pets[i];
                if long && !self.world.quiet && pet.speech.is_none() {
                    let key = if well { "files.told.well" } else { "files.told.badly" };
                    pet.say(self.world.lang.t(key), t::SPEECH_TIME);
                }
            }
        }
        self.redraw_soon();
    }

    /// The sheet comes up again after a slow look or after work: beside where the pet is by now. `false` without one.
    fn wait_beside(&mut self) -> bool {
        let Some(uid) = self
            .errand
            .as_ref()
            .filter(|errand| !errand.asks())
            .map(|errand| errand.uid)
        else {
            return true;
        };
        let (Some(i), Some((stood, body))) = (self.world.index_of(uid), self.stood(uid)) else {
            return false;
        };
        self.world.pet(i).take_files();
        if let Some(errand) = &mut self.errand {
            let x = body.x + body.width / 2.0;
            (errand.foot, errand.width, errand.stood) = (Point { x, y: stood.y }, body.width, stood);
            (errand.spot, errand.on_ground, errand.listed) = (None, false, None);
        }
        true
    }

    fn start_job(&mut self, order: Order) {
        let job = order.job;
        if job == Job::Stamp && !self.has_stamp() {
            self.drop_errand();
            return self.open_settings_at("files");
        }
        let Some(errand) = &mut self.errand else {
            return;
        };
        if job == Job::Guard && order.secret.is_none() {
            errand.enter(ask_secret(job, Ask::default()));
            return self.redraw_soon();
        }
        let Some(helper) = &errand.helper else {
            return;
        };
        helper.order(order);
        let asked = errand.asks();
        errand.enter(Stage::Work {
            job,
            part: None,
            shown: 0.0,
        });
        errand.began = Instant::now();
        if asked && !errand.asks() {
            let uid = errand.uid;
            self.free_pet(uid);
        }
        self.redraw_soon();
    }

    pub(super) fn hit_files(&self, point: Point) -> Option<Hit> {
        let errand = self.errand.as_ref()?;
        if let Some((sheet, area)) = self.sheet() {
            let hit = sheet.hit(&area, point);
            if matches!(sheet.body, Body::Things(..)) && hit == Some(Hit::Paper) {
                let thing = self.file_scene.as_ref().and_then(|scene| scene.thing_at(&area, point));
                return thing.map(Hit::Thing).or(hit);
            }
            return hit;
        }
        let area = errand.spot.filter(|_| !errand.asks())?.area;
        if self.words(errand).card()?.cross && file_scene::on_cross(&area, point) {
            return Some(Hit::Cross);
        }
        file_scene::inside(&area, point).then_some(Hit::Card)
    }

    /// The left button went down. `false`: not on anything of the errand.
    pub(super) fn press_files(&mut self, point: Point) -> bool {
        let Some(hit) = self.hit_files(point) else {
            return false;
        };
        let row = self.row(hit);
        let handle = self.handle(point);
        let Some(errand) = &mut self.errand else {
            return false;
        };
        if errand.asks() && errand.entered.elapsed() < SETTLE {
            return true;
        }
        match (hit, &errand.stage) {
            (Hit::Row(_), Stage::Sizes(clips)) if row == Some(Job::Fit) => {
                if let Some((clip, scale)) = clips.first().and_then(|clip| Some((*clip, Scale::of(clip)?))) {
                    let bytes = scale.start();
                    errand.enter(Stage::Fit { clip, scale, bytes });
                }
            }
            (Hit::Row(i), Stage::List | Stage::Sizes(_)) => {
                if let Some(job) = row {
                    errand.listed = Some(i);
                    self.start_job(job.into());
                }
            }
            (Hit::Go, Stage::Plan(_)) => self.start_job(Job::Tidy.into()),
            (Hit::Go, &Stage::Trim { seconds, from, to }) if to - from < seconds => self.start_job(Order {
                part: Some((from, to)),
                ..Job::Trim.into()
            }),
            (Hit::Go, &Stage::Fit { bytes, .. }) => self.start_job(Order {
                bytes: Some(bytes),
                ..Job::Fit.into()
            }),
            (Hit::Go, &Stage::Turn(turns)) if turns > 0 => self.start_job(Order {
                turns: Some(turns),
                ..Job::Rotate.into()
            }),
            (Hit::Turn(right), &Stage::Turn(turns)) => {
                errand.stage = Stage::Turn((turns + if right { 1 } else { 3 }) % 4);
                errand.since = Instant::now();
            }
            (Hit::Go, &Stage::Things(_, keep)) if keep > 0 => self.keep_things(keep),
            (Hit::Thing(i), &Stage::Things(count, keep)) => {
                errand.stage = Stage::Things(count, keep ^ (1 << i));
                errand.since = Instant::now();
            }
            (Hit::Eye, &Stage::Secret { seen, .. }) => {
                self.secret_input.set_seen(!seen);
                if let Stage::Secret { seen, .. } = &mut errand.stage {
                    *seen = !*seen;
                }
            }
            (Hit::Go, Stage::Secret { ready: true, .. }) => {
                let text = self.secret_input.text();
                self.send_secret(text);
            }
            (Hit::Leave, Stage::Secret { .. }) => self.leave_errand(),
            (Hit::Slide, _) if handle.is_some() => {
                errand.grip = handle;
                window::capture(self.hwnd, true);
                self.drag_slide(point);
            }
            (Hit::Leave | Hit::Cross, _) => self.drop_errand(),
            (Hit::Card, Stage::Saved(_, saved)) => {
                files::reveal(&saved.path);
                self.drop_errand();
            }
            _ => {}
        }
        self.redraw_soon();
        true
    }

    fn has_stamp(&self) -> bool {
        !self.settings.get().stamp.trim().is_empty()
    }

    /// The job of a line on the sheet, unless it would change nothing.
    fn row(&self, hit: Hit) -> Option<Job> {
        let Hit::Row(i) = hit else {
            return None;
        };
        let part = self.words(self.errand.as_ref()?).rows()?.into_iter().nth(i)?;
        match part.slot {
            Slot::Do(job) if !part.idle => Some(job),
            _ => None,
        }
    }

    /// The handle that a press at `point` takes hold of. Beside all of them the closest one comes there.
    fn handle(&self, point: Point) -> Option<Grip> {
        let at = self.along(point)?.clamp(0.0, 1.0);
        let (first, place) = match self.errand.as_ref()?.stage {
            Stage::Fit { scale, bytes, .. } => (true, scale.place(bytes)),
            Stage::Trim { seconds, from, to } => {
                let (from, to) = (from / seconds, to / seconds);
                // Where both are the same, the one that can go there.
                let first = (at - from).abs() < (at - to).abs() || at < from;
                (first, if first { from } else { to })
            }
            _ => return None,
        };
        let line = file_scene::line_width(&self.sheet()?.1);
        let close = ((place - at) * line).abs() <= GRIP;
        let off = if close { place - at } else { 0.0 };
        Some(Grip { first, off })
    }

    fn along(&self, point: Point) -> Option<f64> {
        Some(file_scene::along(&self.sheet()?.1, point))
    }

    /// The pointer holds an end of the part of a video that stays, or the size it should get.
    pub(super) fn holds_slide(&self) -> bool {
        self.errand.as_ref().is_some_and(|errand| errand.grip.is_some())
    }

    pub(super) fn drag_slide(&mut self, point: Point) {
        let Some(part) = self.along(point) else {
            return;
        };
        let Some((errand, grip)) = self
            .errand
            .as_mut()
            .and_then(|errand| errand.grip.map(|grip| (errand, grip)))
        else {
            return;
        };
        let part = (part + grip.off).clamp(0.0, 1.0);
        if let Stage::Fit { scale, bytes, .. } = &mut errand.stage {
            *bytes = scale.bytes(part);
            errand.since = Instant::now();
            return self.redraw_soon();
        }
        if let Stage::Trim { seconds, from, to } = &mut errand.stage {
            let (at, keep) = (part * *seconds, KEEP.min(*seconds));
            if grip.first {
                *from = at.min(*to - keep).max(0.0);
            } else {
                *to = at.max(*from + keep).min(*seconds);
            }
            errand.since = Instant::now();
            self.redraw_soon();
        }
    }

    pub(super) fn release_slide(&mut self) {
        if let Some(errand) = &mut self.errand {
            errand.grip = None;
        }
        window::capture(self.hwnd, false);
    }

    /// A press somewhere else closes the sheet, like a menu. One that came up after work may only be in the way of it.
    pub(super) fn press_beside_files(&mut self, point: Point) {
        // Whoever looks up a password clicks elsewhere too.
        let open = (self.errand.as_ref())
            .is_some_and(|errand| errand.asks() && !errand.works() && !matches!(errand.stage, Stage::Secret { .. }));
        if open && self.hit_files(point).is_none() && self.pick(point).is_none() {
            self.leave_errand();
        }
    }

    /// The pointer is over something of the errand that takes a click.
    pub(super) fn files_clickable(&self) -> bool {
        self.errand
            .as_ref()
            .is_some_and(|errand| match (errand.hot, &errand.stage) {
                (Some(hit @ Hit::Row(_)), Stage::List | Stage::Sizes(_)) => self.row(hit).is_some(),
                (Some(Hit::Go | Hit::Leave | Hit::Slide | Hit::Turn(_) | Hit::Thing(_) | Hit::Eye | Hit::Cross), _) => {
                    true
                }
                (Some(Hit::Card), stage) => matches!(stage, Stage::Saved(..)),
                _ => false,
            })
    }

    /// Something is on its way up or down.
    pub(super) fn files_move(&self) -> bool {
        self.offer.as_ref().is_some_and(Offer::moves) || self.file_scene.as_ref().is_some_and(FileScene::moves)
    }

    /// Where the card stands: in the free room of the taskbar closest to where the files went, or on the ground.
    fn find_spot(&mut self) {
        let (bounds, px) = (self.world.bounds(), self.px());
        let shelf = self.readings.shelf();
        let taken = self.vitals_panel.on_taskbar();
        let Some(errand) = self.errand.as_mut().filter(|errand| !errand.asks()) else {
            return;
        };
        if shelf.is_none() && errand.spot.is_none() && errand.since.elapsed() < READING {
            return;
        }
        let there = shelf.flatten().filter(|_| !errand.on_ground).and_then(|shelf| {
            let (area, on_desktop) = shelf.spot(errand.middle, CARD.0, taken, px)?;
            let (id, light) = (shelf.id, shelf.light());
            let shelf = Some(Shelf { id, on_desktop, light });
            Some(Spot { area, shelf })
        });
        let spot = there.unwrap_or_else(|| {
            // It does not jump back when there is room again.
            errand.on_ground = true;
            let area = file_scene::card_on_ground(errand.foot, errand.width, errand.right, &bounds);
            Spot { area, shelf: None }
        });
        errand.middle = spot.area.x + spot.area.width / 2.0;
        errand.spot = Some(spot);
    }

    /// Draws all of it. Called with every picture of the pets, after them.
    pub(super) fn place_files(&mut self) -> Result<()> {
        if self.file_scene.is_none() {
            return Ok(());
        }
        self.find_spot();
        if let Some(errand) = &mut self.errand {
            let now = Instant::now();
            let passed = (now - errand.last_draw).as_secs_f64().min(0.2);
            errand.last_draw = now;
            if let Stage::Work { part, shown, .. } = &mut errand.stage {
                // Done already: the bar runs to its end.
                let target = if matches!(errand.answer, Some(Told::Saved(_))) {
                    1.0
                } else {
                    part.unwrap_or(0.0)
                };
                *shown += (target - *shown).max(0.0) * (1.0 - (-passed * 7.0).exp()) as f32;
            }
        }
        let Some(mut scene) = self.file_scene.take() else {
            return Ok(());
        };
        let parts: Vec<Part>;
        let boxes = match self.offer.as_ref().filter(|_| !self.hidden) {
            Some(offer) => {
                let part = |slot: &Slot| Part {
                    slot: *slot,
                    label: self.slot_label(&offer.files, *slot),
                    note: String::new(),
                    idle: false,
                };
                parts = offer.slots.iter().map(part).collect();
                Some(Boxes {
                    row: &offer.row,
                    parts: &parts,
                    hot: match offer.below {
                        Some(Below::Box(i)) => Some(i),
                        _ => None,
                    },
                    shut: offer.shut.and_then(|(chosen, _)| chosen),
                    up: (0..parts.len()).map(|i| offer.up(i)).collect(),
                })
            }
            None => None,
        };
        let errand = self.errand.as_ref().filter(|_| !self.hidden);
        let shown = Shown {
            boxes,
            sheet: errand.and_then(|_| self.sheet()),
            card: errand.and_then(|errand| self.words(errand).card().zip(errand.spot)),
            hot: errand.and_then(|errand| errand.hot),
        };
        let drawn = scene.place(&self.gfx, shown, self.px());
        self.file_scene = Some(scene);
        drawn
    }

    pub(super) fn release_files(&mut self) {
        if let Some(scene) = &mut self.file_scene {
            scene.release();
        }
    }

    pub(super) fn rebuild_files(&mut self) -> Result<()> {
        if let Some(scene) = self.file_scene.take() {
            self.file_scene = Some(scene.rebuild(&self.gfx)?);
        }
        Ok(())
    }

    fn words<'a>(&self, errand: &'a Errand) -> Words<'a> {
        Words {
            lang: self.world.lang,
            errand,
            stamp: self.has_stamp(),
        }
    }

    fn slot_label(&self, files: &Dropped, slot: Slot) -> String {
        self.world.lang.t(&format!("files.labels.{}", key(files, slot)))
    }

    /// The sheet beside the pet, if there is one.
    fn sheet(&self) -> Option<(Sheet, Rect)> {
        let errand = self.errand.as_ref()?;
        let sheet = self.words(errand).sheet()?;
        let bounds = self.world.bounds();
        let area = file_scene::sheet_at(errand.foot, errand.width, errand.right, sheet.size(), &bounds);
        Some((sheet, area))
    }

    /// What there is, with the middle of everything that can be pressed (CSS pixels of the overlay).
    #[cfg(debug_assertions)]
    pub(super) fn files_state(&self) -> serde_json::Value {
        use serde_json::{Map, Value, json};
        let mut at = Map::new();
        if let Some(offer) = self.offer.as_ref().filter(|offer| offer.shut.is_none()) {
            for (i, slot) in offer.slots.iter().enumerate() {
                let name = match slot {
                    Slot::Do(job) => job.key(),
                    Slot::More => "more",
                };
                at.insert(name.into(), json!([offer.row.middle(i), offer.row.base - 20.0]));
            }
            at.insert(
                "pet".into(),
                json!([offer.foot.x, offer.foot.y - offer.body.height / 2.0]),
            );
        }
        let mut area = Value::Null;
        if let Some((sheet, rect)) = self.sheet() {
            let x = rect.x + rect.width / 2.0;
            let rows = errand_rows(self);
            let mut y = rect.y;
            while y < rect.y + rect.height {
                let name = |hit| match hit {
                    Hit::Row(i) => rows.get(i).copied(),
                    _ => None,
                };
                if let Some(name) = sheet.hit(&rect, Point { x, y }).and_then(name) {
                    at.insert(name.into(), json!([x, y]));
                }
                y += 10.0;
            }
            for (name, part) in [("go", 0.25), ("leave", 0.75)] {
                at.insert(
                    name.into(),
                    json!([rect.x + rect.width * part, rect.y + rect.height - 20.0]),
                );
            }
            for (name, part) in [("left", 0.125), ("right", 0.875)] {
                at.insert(name.into(), json!([rect.x + rect.width * part, rect.y + 121.0]));
            }
            if let (Body::Things(..), Some(scene)) = (&sheet.body, &self.file_scene) {
                let place = |i: usize| Point {
                    x: rect.x + 14.0 + 4.0 * (i % 58) as f64,
                    y: rect.y + 60.0 + 4.0 * (i / 58) as f64,
                };
                for point in (0..58 * 31).map(place) {
                    if let Some(i) = scene.thing_at(&rect, point) {
                        at.insert(format!("thing{i}"), json!([point.x, point.y]));
                    }
                }
            }
            let eye = [rect.x + rect.width - 28.0, rect.y + 73.0];
            at.insert("eye".into(), json!(eye));
            at.insert("strip".into(), json!([rect.x + 18.0, rect.y + 80.0, rect.width - 36.0]));
            area = json!([rect.x, rect.y, rect.width, rect.height]);
        }
        let errand = self.errand.as_ref();
        let card = errand.and_then(|errand| self.words(errand).card().zip(errand.spot));
        if let Some((_, spot)) = &card {
            let y = spot.area.y + spot.area.height / 2.0;
            at.insert("card".into(), json!([spot.area.x + 60.0, y]));
            at.insert("cross".into(), json!([spot.area.x + spot.area.width - 16.0, y]));
        }
        json!({
            "stage": errand.map(|errand| format!("{:?}", errand.stage)),
            "boxes": self.offer.as_ref().map(|offer| offer.shut.is_none()),
            "sheet": area,
            "card": card.map(|(card, spot)| json!({
                "title": card.title,
                "text": card.text,
                "area": [spot.area.x, spot.area.y, spot.area.width, spot.area.height],
                "taskbar": spot.shelf.map(|shelf| shelf.id),
            })),
            "scene": self.file_scene.is_some(),
            "at": at,
        })
    }
}

/// The names of the lines on the sheet.
#[cfg(debug_assertions)]
fn errand_rows(app: &App) -> Vec<&'static str> {
    let rows = app.errand.as_ref().and_then(|errand| app.words(errand).rows());
    let names = rows.unwrap_or_default().into_iter().map(|part| match part.slot {
        Slot::Do(job) => job.key(),
        Slot::More => "more",
    });
    names.collect()
}

/// `Convert` goes to different formats.
fn key(files: &Dropped, slot: Slot) -> &'static str {
    match slot {
        Slot::More => "more",
        Slot::Do(Job::Convert) if files.kind == Kind::Audio => "toMp3",
        Slot::Do(Job::Convert) if files.to_png => "toPng",
        Slot::Do(Job::Convert) => "toJpg",
        // Among the sizes for a video.
        Slot::Do(Job::Shrink) if files.kind == Kind::Video => "medium",
        Slot::Do(job) => job.key(),
    }
}

fn pixels(frame: &Frame) -> Option<(u32, u32, Vec<u8>)> {
    Some((frame.width, frame.height, STANDARD.decode(&frame.bgra).ok()?))
}

/// `bytes` as Explorer shows them.
fn size(bytes: u64, lang: Lang) -> String {
    let kb = bytes as f64 / 1024.0;
    let (value, unit) = match kb {
        kb if kb < 1000.0 => return format!("{} KB", kb.ceil()),
        kb if kb < 1000.0 * 1024.0 => (kb / 1024.0, "MB"),
        kb => (kb / 1024.0 / 1024.0, "GB"),
    };
    let text = if value < 100.0 {
        format!("{value:.1}")
    } else {
        format!("{value:.0}")
    };
    format!(
        "{} {unit}",
        if lang == Lang::Vi { text.replace('.', ",") } else { text }
    )
}

/// "1:05", with tenths for short videos.
fn clock(seconds: f64, tenths: bool, lang: Lang) -> String {
    if !tenths {
        let s = seconds.round() as u64;
        return if s < 3600 {
            format!("{}:{:02}", s / 60, s % 60)
        } else {
            format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        };
    }
    let text = format!("{seconds:.1}");
    format!("{}s", if lang == Lang::Vi { text.replace('.', ",") } else { text })
}

/// The texts of an errand.
struct Words<'a> {
    lang: Lang,
    errand: &'a Errand,
    /// There are words for `Job::Stamp`.
    stamp: bool,
}

impl Words<'_> {
    fn t(&self, key: &str) -> String {
        self.lang.t(&format!("files.{key}"))
    }

    fn count(&self, key: &str, count: usize) -> String {
        self.lang.tf(&format!("files.{key}"), &[("count", &count)])
    }

    /// The line of a job on the sheet.
    fn part(&self, job: Job) -> Part {
        let missing = job == Job::Stamp && !self.stamp;
        Part {
            slot: Slot::Do(job),
            label: self.t(&format!("labels.{}", key(&self.errand.files, Slot::Do(job)))),
            note: match job {
                Job::Stamp if missing => self.t("notes.noStamp"),
                Job::Seven => self.t("notes.seven"),
                Job::Guard => self.t("notes.guard"),
                _ => String::new(),
            },
            idle: false,
        }
    }

    /// The same for a way to make `clips` smaller.
    fn level(&self, job: Job, clips: &[Clip]) -> Part {
        let limit = job.limit();
        let fits = |clip: &Clip| limit.is_some_and(|limit| clip.bytes <= limit);
        let mut sum = 0;
        let mut side = 0;
        for smaller in clips.iter().filter_map(|clip| clip.smaller(job, limit)) {
            sum += smaller.bytes;
            side = side.max(smaller.side);
        }
        let (note, idle) = match limit {
            _ if clips.iter().all(fits) => (self.t("notes.fits"), true),
            Some(_) if side == 0 => (self.t("notes.long"), true),
            None if side == 0 => (self.t("notes.fits"), true),
            Some(limit) => (format!("≤ {} · {side}p", megabytes(limit, self.lang)), false),
            None => (format!("~ {} · {side}p", size(sum, self.lang)), false),
        };
        Part {
            note,
            idle,
            ..self.part(job)
        }
    }

    /// The lines on the sheet.
    fn rows(&self) -> Option<Vec<Part>> {
        let mut parts: Vec<Part> = match &self.errand.stage {
            Stage::Sizes(clips) => {
                let mut parts: Vec<Part> = LEVELS.iter().map(|job| self.level(*job, clips)).collect();
                // Several videos would hardly want the same size.
                if let ([clip], [_]) = (&clips[..], &self.errand.files.paths[..]) {
                    let idle = Scale::of(clip).is_none();
                    let note = if idle { self.t("notes.fits") } else { String::new() };
                    parts.push(Part {
                        note,
                        idle,
                        ..self.part(Job::Fit)
                    });
                }
                return Some(parts);
            }
            Stage::List | Stage::Work { .. } if self.errand.asks() => {
                self.errand.files.jobs().into_iter().map(|job| self.part(job)).collect()
            }
            _ => return None,
        };
        if self.errand.works() {
            // Still open while it is only having a look.
            parts.get_mut(self.errand.listed?)?.note = "…".into();
        }
        Some(parts)
    }

    /// "20,6 MB · 1080p · 0:21".
    fn clip(&self, clip: &Clip) -> String {
        let length = clock(clip.seconds, false, self.lang);
        format!("{} · {}p · {length}", size(clip.bytes, self.lang), clip.side())
    }

    /// "ảnh.png", or "3 ảnh".
    fn title(&self) -> String {
        let files = &self.errand.files;
        if let [path] = &files.paths[..] {
            return name(path);
        }
        let kind = match files.kind {
            Kind::Picture => "pictures",
            Kind::Video => "videos",
            Kind::Audio => "sounds",
            Kind::Folder => "folders",
            Kind::Pdf | Kind::Archive | Kind::Other => "files",
        };
        self.count(&format!("several.{kind}"), files.paths.len())
    }

    fn size(&self) -> String {
        let Some(look) = &self.errand.look else {
            return String::new();
        };
        let bytes = size(look.bytes, self.lang);
        if self.errand.files.kind == Kind::Folder {
            format!("{} · {bytes}", self.count("several.files", look.files))
        } else {
            bytes
        }
    }

    /// What is on the sheet of paper beside the pet.
    fn sheet(&self) -> Option<Sheet> {
        let (title, text, body) = match &self.errand.stage {
            Stage::Plan(groups) => {
                let count: usize = groups.iter().map(|group| group.count).sum();
                let choice = self.choice("go", true);
                (
                    self.title(),
                    self.count("planned", count),
                    Body::Groups(groups.clone(), choice),
                )
            }
            &Stage::Trim { seconds, from, to } => {
                let clock = |at: f64| clock(at, seconds <= SHORT, self.lang);
                let (start, end, length) = (clock(from), clock(to), clock(to - from));
                let values: [(&str, &dyn std::fmt::Display); 3] = [("from", &start), ("to", &end), ("length", &length)];
                let choice = self.choice("cut", to - from < seconds);
                let body = Body::Film(from / seconds, to / seconds, choice);
                (self.title(), self.lang.tf("files.part", &values), body)
            }
            Stage::Sizes(clips) => {
                let text = match (&clips[..], &self.errand.files.paths[..]) {
                    ([clip], [_]) => self.clip(clip),
                    _ => self.size(),
                };
                (self.title(), text, Body::Sizes(self.rows()?))
            }
            &Stage::Turn(turns) => {
                let way = ["none", "right", "half", "left"][turns as usize % 4];
                let choice = self.choice("save", turns > 0);
                (self.title(), self.t(&format!("turn.{way}")), Body::Turn(turns, choice))
            }
            &Stage::Things(count, keep) => {
                let kept = keep.count_ones() as usize;
                let text = match kept {
                    0 => self.t("things.none"),
                    kept if kept < count as usize => self.count("things.some", kept),
                    _ => self.t("things.all"),
                };
                let choice = self.choice("save", kept > 0);
                (self.title(), text, Body::Things(keep, choice))
            }
            &Stage::Secret {
                job, ask, seen, ready, ..
            } => {
                let (title, text) = match (job, self.errand.files.paths.get(ask.file)) {
                    (Job::Unpack, Some(path)) => (
                        name(path),
                        match ask {
                            Ask { wrong: true, .. } => self.t("secret.wrong"),
                            Ask { more: 0, .. } => self.t("secret.ask"),
                            Ask { more, .. } => self.count("secret.more", more),
                        },
                    ),
                    _ => (self.title(), self.t("secret.new")),
                };
                let (go, leave) = match job {
                    Job::Guard => ("secret.pack", "leave"),
                    _ => ("secret.open", "secret.skip"),
                };
                let choice = Choice {
                    leave: self.t(leave),
                    ..self.choice(go, ready)
                };
                (title, text, Body::Secret(seen, choice))
            }
            Stage::Fit { clip, scale, bytes } => {
                let side = clip.smaller(Job::Fit, Some(*bytes)).map(|smaller| smaller.side);
                let marks = scale.told().into_iter();
                let size = Size {
                    at: scale.place(*bytes),
                    text: format!("≤ {}", megabytes(*bytes, self.lang)),
                    note: side.map_or(String::new(), |side| format!("{side}p")),
                    marks: marks.map(|(at, bytes)| (at, megabytes(bytes, self.lang))).collect(),
                };
                (
                    self.title(),
                    self.clip(clip),
                    Body::Size(size, self.choice("press", true)),
                )
            }
            _ => (self.title(), self.size(), Body::Jobs(self.rows()?)),
        };
        Some(Sheet {
            kind: self.errand.files.kind,
            title,
            text,
            body,
        })
    }

    fn choice(&self, go: &str, ready: bool) -> Choice {
        Choice {
            go: self.t(go),
            ready,
            leave: self.t("leave"),
        }
    }

    /// What the card in the taskbar says.
    fn card(&self) -> Option<Card> {
        let (sign, title, text, cross) = match &self.errand.stage {
            Stage::Work { job, part, shown } if !self.errand.asks() => {
                let known = part.is_some() || (self.errand.answer.is_some() && !only_looks(*job));
                let runs = self.errand.since.elapsed().as_secs_f64() * RUNS % 1.0;
                let title = self.t(&format!("doing.{}", key(&self.errand.files, Slot::Do(*job))));
                if known {
                    (
                        Sign::Part(*shown),
                        title,
                        format!("{:.0}%", shown * 100.0),
                        job.can_stop(),
                    )
                } else {
                    (Sign::Runs(runs as f32), title, String::new(), job.can_stop())
                }
            }
            Stage::Saved(job, saved) => {
                let title = self.t(match job {
                    Job::Undo => "undone",
                    // Whoever gets it has to know.
                    Job::Seven | Job::Guard => "doneSeven",
                    _ => "done",
                });
                (Sign::Check, title, self.result(*job, saved), true)
            }
            Stage::Failed(reason) => {
                let text = self.t(&format!("reasons.{}", reason.key()));
                (Sign::Alert, self.t("failed"), text, true)
            }
            _ => return None,
        };
        Some(Card {
            kind: self.errand.files.kind,
            sign,
            title,
            text,
            cross,
        })
    }

    fn result(&self, job: Job, saved: &Saved) -> String {
        let all = self.errand.files.paths.len();
        // The others make something else of it: how large that is says nothing.
        let shrinks = !matches!(
            job,
            Job::Text
                | Job::Stamp
                | Job::Cutout
                | Job::Convert
                | Job::Rotate
                | Job::Sound
                | Job::Trim
                | Job::Join
                | Job::Unpack
        );
        match job {
            Job::Tidy => self.count("tidied", saved.count),
            Job::Undo => self.count("putBack", saved.count),
            // Some did not work out.
            _ if !matches!(job, Job::Zip | Job::Seven | Job::Guard | Job::ShrinkZip | Job::Join)
                && saved.count < all =>
            {
                self.lang.tf("files.some", &[("count", &saved.count), ("all", &all)])
            }
            _ if shrinks && saved.after < saved.before => {
                format!("{} → {}", size(saved.before, self.lang), size(saved.after, self.lang))
            }
            Job::Unpack if saved.count > 1 => self.count("several.folders", saved.count),
            _ if saved.count > 1 && !matches!(job, Job::Zip | Job::Seven | Job::Guard | Job::ShrinkZip | Job::Join) => {
                self.count("several.files", saved.count)
            }
            _ => (saved.path.file_name().unwrap_or_default().to_string_lossy()).into_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_like_in_explorer() {
        assert_eq!(size(0, Lang::En), "0 KB");
        assert_eq!(size(1, Lang::En), "1 KB");
        assert_eq!(size(4_404_019, Lang::Vi), "4,2 MB");
        assert_eq!(size(4_404_019, Lang::En), "4.2 MB");
        assert_eq!(size(1_288_490_189, Lang::En), "1.2 GB");
        assert_eq!(size(300 << 20, Lang::Vi), "300 MB");
    }

    #[test]
    fn times_are_short() {
        assert_eq!(clock(2.44, true, Lang::Vi), "2,4s");
        assert_eq!(clock(65.4, false, Lang::En), "1:05");
        assert_eq!(clock(3725.0, false, Lang::En), "1:02:05");
    }

    #[test]
    fn every_job_has_its_texts() {
        let jobs = [
            "shrink",
            "sizes",
            "light",
            "medium",
            "least",
            "fit",
            "shrinkZip",
            "discord",
            "email",
            "toMp3",
            "toPng",
            "toJpg",
            "turns",
            "rotate",
            "cutout",
            "text",
            "sound",
            "join",
            "zip",
            "seven",
            "guard",
            "unpack",
            "plan",
            "undo",
            "stamp",
            "film",
        ];
        for lang in [Lang::Vi, Lang::En] {
            for key in jobs.iter().chain(&["more"]) {
                let label = lang.t(&format!("files.labels.{key}"));
                assert!(!label.starts_with("files.") && !label.contains('\n'), "{key}: {label}");
            }
            for key in jobs.iter().chain(&["tidy", "trim"]) {
                assert!(!lang.t(&format!("files.doing.{key}")).starts_with("files."), "{key}");
            }
            for reason in [
                Reason::Read,
                Reason::Write,
                Reason::Full,
                Reason::Codec,
                Reason::NoSound,
                Reason::NoSubject,
                Reason::NoText,
                Reason::Small,
                Reason::Long,
                Reason::Keep,
                Reason::Empty,
                Reason::Locked,
                Reason::Pages,
                Reason::Half,
                Reason::Deep,
                Reason::Hollow,
                Reason::Unsafe,
                Reason::Method,
                Reason::Gone,
                Reason::Unknown,
            ] {
                let key = format!("files.reasons.{}", reason.key());
                assert_ne!(lang.t(&key), key);
            }
        }
    }
}
