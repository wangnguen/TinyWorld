//! The tasks of the user on an OpenProject server, for the Work page of the Notes window. Off until the user gives an
//! address and a token. The tasks are only read. What is sent is what the user does with one of them: a comment, with
//! pictures or without, and another status.
//!
//! What is read belongs to somebody's work, so it stays on this computer, unless the user asks for it on their phone
//! (`phone`). It is kept in `work.bin`, encrypted for the
//! Windows account together with the address and the notes of the user on the tasks, and the token is in the Credential
//! Manager of Windows. Neither goes into a backup, an export or the log.

mod paper;
mod phone;
mod print;
mod replies;
mod telegram;
mod text;
mod tracker;
mod vault;

use crate::error::{AppError, AppResult};
use crate::events::{Event, Host};
use crate::i18n;
use crate::storage::{unfinished, write_atomic};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::runtime::Handle;
use tokio::sync::Notify;
use tracker::Tracker;
use vault::Login;

pub const FILE: &str = "work.bin";
/// A file that could not be opened, such as one from another Windows account, is put aside and not lost.
const BROKEN: &str = "work.broken.bin";
/// Minutes between two readings.
const MINUTES: (u16, u16) = (1, 240);
/// The longest text in front of a number that is copied.
const PREFIX_MAX: usize = 20;
/// The longest note on a task, like the other notes.
const NOTE_MAX: usize = crate::notes::MAX_TEXT;
/// The largest picture in a comment, like one in a note.
const PICTURE_MAX: usize = crate::notes::MAX_IMAGE_BYTES;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// Closed tasks with a note of the user that are kept, the latest first.
const DONE_MAX: usize = 100;
/// The token that op-workflow, an earlier tool for the same kind of server, saved on this computer.
const EARLIER: &str = "openproject.op-workflow";

/// The name of a priority or a status, with the color it has on the server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    /// `#rrggbb`.
    pub color: Option<String>,
}

/// An issue elsewhere that a task links to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Issue {
    pub url: String,
    pub number: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Comment {
    pub id: u64,
    /// When it was written, as the server tells it (`2027-01-05T02:00:00Z`).
    pub at: String,
    /// Markdown.
    pub text: String,
    /// Written by the user and not by somebody else. Who that is, is not kept.
    pub mine: bool,
    /// Where it stands on the page with the activity of the task, as in `…/activity#comment-80`. Empty until the server told.
    pub anchor: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub project: String,
    pub status: Label,
    pub priority: Label,
    /// The higher, the more urgent; 0 when the priority is not known.
    pub urgency: u32,
    /// Markdown.
    pub text: String,
    /// The oldest first.
    pub comments: Vec<Comment>,
    /// The issues that the text and the comments link to.
    pub issues: Vec<Issue>,
    /// Changes on the server with every edit and comment. Empty when the comments could not be read.
    pub updated: String,
    /// The user made the last change, and need not hear about it.
    pub by_me: bool,
    /// Goes up with most changes on the server, which only takes a change of what is there now.
    pub version: u64,
}

impl Task {
    fn find_issues(&mut self) {
        let texts = std::iter::once(&self.text).chain(self.comments.iter().map(|comment| &comment.text));
        let mut found: Vec<Issue> = Vec::new();
        for issue in texts.flat_map(|text| text::issues(text)) {
            if !found.contains(&issue) {
                found.push(issue);
            }
        }
        self.issues = found;
    }

    /// The number of the latest comment of others, 0 without any.
    fn newest(&self) -> u64 {
        let others = self.comments.iter().filter(|comment| !comment.mine);
        others.map(|comment| comment.id).max().unwrap_or(0)
    }

    /// Whether others wrote something since the task was as `before`. One of the user may be `before` already
    /// (`Work::reply`) while an earlier one of others is not.
    fn has_more_than(&self, before: &Self) -> bool {
        let known = |id: u64| before.comments.iter().any(|comment| comment.id == id);
        self.comments.iter().any(|comment| !comment.mine && !known(comment.id))
    }

    /// How many comments of others came after the comment `seen`.
    fn unread(&self, seen: u64) -> usize {
        let unread = |comment: &&Comment| !comment.mine && comment.id > seen;
        self.comments.iter().filter(unread).count()
    }
}

/// A status that a task can get, matches `WorkStatus` in packages/core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Choice {
    pub id: u64,
    #[serde(flatten)]
    pub label: Label,
    /// A task with it is not open any more.
    pub closed: bool,
}

/// What the user chose in Settings, matches `WorkOptions` in packages/core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    /// The server is read and the Work page is there.
    pub on: bool,
    pub minutes: u16,
    /// What a pet tells about.
    pub tell_tasks: bool,
    pub tell_comments: bool,
    pub tell_status: bool,
    /// Stands in front of the number of a task that is copied.
    pub prefix: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            on: false,
            minutes: 5,
            tell_tasks: true,
            tell_comments: true,
            tell_status: true,
            prefix: String::new(),
        }
    }
}

/// What the user did with a task here; the server knows nothing of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Own {
    note: String,
    /// The latest comment the user has seen.
    seen: u64,
    /// The task came after the others and was not opened yet.
    fresh: bool,
    /// On the screen as a sheet of paper.
    pinned: bool,
}

/// What is kept in `work.bin`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    options: Options,
    /// The address of the server; empty until the user connects.
    address: String,
    /// The user on the server that the token belongs to.
    me: u64,
    /// When the tasks were read (seconds since 1970).
    read_at: Option<u64>,
    /// The most urgent first.
    tasks: Vec<Task>,
    /// Tasks that are closed or somebody else's now, but have a note of the user.
    done: Vec<Task>,
    own: BTreeMap<u64, Own>,
    phone: phone::Phone,
}

/// What a pet can tell after a reading. Only numbers: others may see what a pet says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum News {
    /// A task that was not there before.
    Task(u64),
    /// Comments of others that the user has not seen, and how many.
    Comments(u64, usize),
    Status(u64),
}

impl News {
    /// The task it is about.
    pub fn task(self) -> u64 {
        let (Self::Task(id) | Self::Comments(id, _) | Self::Status(id)) = self;
        id
    }
}

/// A task as the Notes window and the sheet on the screen show it, matches `WorkTask` in packages/core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub task: Task,
    /// Its page on the server.
    pub url: String,
    pub note: String,
    /// The latest comment the user has seen; later ones are new.
    pub seen: u64,
    pub unread: usize,
    pub fresh: bool,
    pub pinned: bool,
}

/// A task in one line, for the strip on the taskbar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brief {
    pub id: u64,
    pub title: String,
    pub priority: Label,
    pub status: Label,
    /// The numbers of the issues it links to.
    pub issues: Vec<u64>,
    pub unread: usize,
    pub fresh: bool,
}

/// Everything the windows show, matches `WorkState` in packages/core.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    options: Options,
    /// Empty until the user connects.
    address: String,
    read_at: Option<u64>,
    /// Why the last reading failed.
    problem: Option<AppError>,
    /// The token of `EARLIER` can be used to connect.
    spare: bool,
    tasks: Vec<Shown>,
    done: Vec<Shown>,
    phone: phone::View,
}

impl Saved {
    fn shown(&self, task: &Task) -> Shown {
        let own = self.own.get(&task.id).cloned().unwrap_or_default();
        Shown {
            url: format!("{}/work_packages/{}", self.address, task.id),
            unread: task.unread(own.seen),
            seen: own.seen,
            note: own.note,
            fresh: own.fresh,
            pinned: own.pinned,
            task: task.clone(),
        }
    }

    /// After `tasks` were read at `now`, and what is new in them. The first reading is no news.
    fn after(&self, mut tasks: Vec<Task>, now: u64) -> (Self, Vec<News>) {
        sort(&mut tasks);
        let first = self.read_at.is_none();
        let mut own = self.own.clone();
        let mut news = Vec::new();
        for task in &tasks {
            let mine = own.entry(task.id).or_insert_with(|| Own {
                seen: task.newest(),
                ..Own::default()
            });
            match self.tasks.iter().find(|known| known.id == task.id) {
                None if first => {}
                None => {
                    mine.fresh = true;
                    news.push(News::Task(task.id));
                }
                Some(known) if task.has_more_than(known) => {
                    news.push(News::Comments(task.id, task.unread(mine.seen).max(1)));
                }
                Some(known) if known.status.name != task.status.name && !task.by_me => {
                    news.push(News::Status(task.id));
                }
                Some(_) => {}
            }
        }
        let open = |id: u64| tasks.iter().any(|task| task.id == id);
        let noted = |id: u64| own.get(&id).is_some_and(|own| !own.note.trim().is_empty());
        let gone = self.tasks.iter().chain(&self.done);
        let mut done: Vec<Task> = gone.filter(|task| !open(task.id) && noted(task.id)).cloned().collect();
        done.truncate(DONE_MAX);
        own.retain(|id, own| {
            let open = open(*id);
            if !open {
                (own.pinned, own.fresh) = (false, false);
            }
            open || done.iter().any(|task| task.id == *id)
        });
        let next = Self {
            read_at: Some(now),
            tasks,
            done,
            own,
            ..self.clone()
        };
        (next, news)
    }
}

pub struct Work {
    path: PathBuf,
    /// The name of the token in the Credential Manager.
    target: String,
    saved: Mutex<Saved>,
    /// Why the last reading failed.
    problem: Mutex<Option<AppError>>,
    /// One reading at a time.
    reading: tokio::sync::Mutex<()>,
    /// Read now, or look at the options again.
    wake: Notify,
    /// How many times everything was deleted here: a connection that was asked for before is not wanted any more.
    forgotten: AtomicU64,
    /// How many times something was sent: a reading that began before does not know it.
    sent: AtomicU64,
    /// The last answer, when nobody knows whether it arrived.
    unsure: Mutex<Option<Unsure>>,
    /// Where Telegram is.
    telegram: String,
    live: Mutex<phone::Live>,
    /// How many times the server was asked for the tasks, whether it answered or not.
    readings: tokio::sync::watch::Sender<u64>,
    /// There is something to tell the phone, or another bot.
    phone_wake: Notify,
}

#[derive(PartialEq, Eq)]
struct Unsure {
    account: (String, u64),
    task: u64,
    text: String,
    /// The latest comment that was there before it.
    after: u64,
}

impl Work {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(FILE);
        // The development build has a folder of its own, and so a token of its own.
        let owner = data_dir.file_name().unwrap_or_default().to_string_lossy();
        Self {
            target: format!("{owner}/work"),
            saved: Mutex::new(open(&path)),
            problem: Mutex::default(),
            reading: tokio::sync::Mutex::default(),
            wake: Notify::new(),
            forgotten: AtomicU64::new(0),
            sent: AtomicU64::new(0),
            unsure: Mutex::default(),
            telegram: telegram::SERVER.to_owned(),
            live: Mutex::default(),
            readings: tokio::sync::watch::Sender::default(),
            phone_wake: Notify::new(),
            path,
        }
    }

    pub fn view(&self) -> View {
        let saved = self.lock().clone();
        View {
            options: saved.options.clone(),
            read_at: saved.read_at,
            problem: self.problem.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            spare: saved.address.is_empty() && earlier().is_some(),
            tasks: saved.tasks.iter().map(|task| saved.shown(task)).collect(),
            done: saved.done.iter().map(|task| saved.shown(task)).collect(),
            phone: self.phone_view(&saved),
            address: saved.address,
        }
    }

    /// The tasks that are on the screen as sheets of paper.
    pub fn pinned(&self) -> Vec<Shown> {
        let saved = self.lock();
        if !saved.options.on {
            return Vec::new();
        }
        let pinned = |task: &&Task| saved.own.get(&task.id).is_some_and(|own| own.pinned);
        saved
            .tasks
            .iter()
            .filter(pinned)
            .map(|task| saved.shown(task))
            .collect()
    }

    /// All open tasks, the most urgent first. `None` while they are not read.
    pub fn brief(&self) -> Option<Vec<Brief>> {
        let saved = self.lock();
        let ready = saved.options.on && saved.read_at.is_some();
        let brief = |task: &Task| {
            let own = saved.own.get(&task.id).cloned().unwrap_or_default();
            Brief {
                id: task.id,
                title: task.title.clone(),
                priority: task.priority.clone(),
                status: task.status.clone(),
                issues: task.issues.iter().map(|issue| issue.number).collect(),
                unread: task.unread(own.seen),
                fresh: own.fresh,
            }
        };
        ready.then(|| saved.tasks.iter().map(brief).collect())
    }

    /// The user turned this on and connected.
    pub fn ready(&self) -> bool {
        self.pause().is_some()
    }

    pub fn set_options(&self, options: Options) -> AppResult<()> {
        let mut saved = self.lock();
        let options = Options {
            minutes: options.minutes.clamp(MINUTES.0, MINUTES.1),
            prefix: (options.prefix.trim().chars())
                .filter(|c| !c.is_control())
                .take(PREFIX_MAX)
                .collect(),
            ..options
        };
        if saved.options != options {
            let next = Saved {
                options,
                ..saved.clone()
            };
            self.put(&mut saved, next)?;
            self.wake.notify_one();
            self.phone_wake.notify_one();
        }
        Ok(())
    }

    /// Keeps the `note` of the user on the task `id`. A closed task is only kept for its note, and goes with it.
    pub fn set_note(&self, id: u64, note: &str) -> AppResult<()> {
        let note: String = note.chars().take(NOTE_MAX).collect();
        self.change(id, |saved, own| {
            if note.trim().is_empty() && saved.done.iter().any(|task| task.id == id) {
                saved.done.retain(|task| task.id != id);
                None
            } else {
                Some(Own { note, ..own })
            }
        })
    }

    pub fn pin(&self, id: u64, pinned: bool) -> AppResult<()> {
        self.change(id, |_, own| Some(Own { pinned, ..own }))
    }

    /// The user looks at the task `id`: nothing in it is new any more.
    pub fn see(&self, id: u64) -> AppResult<()> {
        self.change(id, |saved, own| {
            let newest = saved.tasks.iter().find(|task| task.id == id).map_or(0, Task::newest);
            Some(Own {
                fresh: false,
                seen: own.seen.max(newest),
                ..own
            })
        })
    }

    /// Changes what is kept for the task `id`, or drops it when `change` returns `None`.
    fn change(&self, id: u64, change: impl FnOnce(&mut Saved, Own) -> Option<Own>) -> AppResult<()> {
        let mut saved = self.lock();
        let mut next = saved.clone();
        // The task was closed meanwhile.
        let Some(own) = next.own.remove(&id) else {
            return Ok(());
        };
        if let Some(own) = change(&mut next, own) {
            next.own.insert(id, own);
        }
        if next != *saved {
            self.put(&mut saved, next)?;
        }
        Ok(())
    }

    /// Sends `text` to the server as a comment of the user on the open task `id`, where everybody in the project sees it.
    /// The same text again, after nobody knew whether it arrived, is only sent when it is not there.
    pub async fn reply(&self, id: u64, text: &str) -> AppResult<()> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > NOTE_MAX {
            return Err(AppError::bad_request(i18n::t("errors.workText")));
        }
        let (tracker, account) = self.server_of(id)?;
        let newest = |comments: &[Comment]| comments.iter().map(|comment| comment.id).max().unwrap_or(0);
        let mut after = (self.lock().tasks.iter())
            .find(|task| task.id == id)
            .map_or(0, |task| newest(&task.comments));
        let earlier = self
            .unsure()
            .take_if(|last| (&last.account, last.task, last.text.as_str()) == (&account, id, text));
        let sent = match earlier {
            Some(last) => {
                after = last.after;
                match tracker.comments(id, account.1).await {
                    Ok((comments, _)) => {
                        let told = tracker.told(text);
                        let same = |comment: &Comment| comment.mine && comment.id > after && comment.text == told;
                        match comments.into_iter().find(same) {
                            Some(comment) => Ok(Some(comment)),
                            None => tracker.comment(id, account.1, text).await,
                        }
                    }
                    // Still nobody knows.
                    Err(e) => {
                        *self.unsure() = Some(last);
                        return Err(e);
                    }
                }
            }
            None => tracker.comment(id, account.1, text).await,
        };
        if sent.as_ref().is_err_and(|e| e.code == tracker::UNSURE) {
            *self.unsure() = Some(Unsure {
                account: account.clone(),
                task: id,
                text: text.to_owned(),
                after,
            });
        }
        self.was_sent();
        let Some(comment) = sent? else {
            return Ok(());
        };
        self.amend(&account, id, |task| {
            if task.comments.iter().all(|known| known.id != comment.id) {
                task.comments.push(comment);
            }
        })
    }

    /// Adds the picture `png` to the open task `id` on the server, for a comment that comes next. Returns its path there.
    pub async fn picture(&self, id: u64, png: &[u8]) -> AppResult<String> {
        if !png.starts_with(PNG) || png.len() > PICTURE_MAX {
            return Err(AppError::bad_request(i18n::t("errors.noteImage")));
        }
        self.server_of(id)?.0.picture(id, png).await
    }

    /// Asks the server what the status of the open task `id` can be changed to.
    pub async fn statuses(&self, id: u64) -> AppResult<Vec<Choice>> {
        let (tracker, _) = self.server_of(id)?;
        let (version, _) = self.now(id)?;
        tracker.statuses(id, version).await
    }

    /// Gives the open task `id` the status `status` on the server, unless it has another one by now than `seen`, the one
    /// that the user saw.
    pub async fn set_status(&self, id: u64, seen: &str, status: u64) -> AppResult<()> {
        let (tracker, account) = self.server_of(id)?;
        let (version, now) = self.now(id)?;
        if now != seen {
            return Err(tracker::changed());
        }
        let mut sent = tracker.set_status(id, version, status).await;
        if sent.as_ref().is_err_and(|e| e.code == tracker::CHANGED) {
            // The server did nothing. It also counts a comment as a change, which is no reason to give up.
            sent = match tracker.now(id).await {
                Ok((version, now)) if now == seen => tracker.set_status(id, version, status).await,
                Ok(_) => sent,
                Err(e) => Err(e),
            };
        }
        self.was_sent();
        match sent? {
            Some((label, version)) => self.amend(&account, id, |task| (task.status, task.version) = (label, version)),
            None => Ok(()),
        }
    }

    /// The version and the status of the open task `id` when it was read last.
    fn now(&self, id: u64) -> AppResult<(u64, String)> {
        let saved = self.lock();
        let task = saved.tasks.iter().find(|task| task.id == id).ok_or_else(gone)?;
        Ok((task.version, task.status.name.clone()))
    }

    /// Something was sent, or may have arrived although there was an error: reads the server again.
    fn was_sent(&self) {
        self.sent.fetch_add(1, Ordering::Relaxed);
        self.wake.notify_one();
    }

    /// The server with the open task `id`, and the account there: its address and the user.
    fn server_of(&self, id: u64) -> AppResult<(Tracker, (String, u64))> {
        let account = {
            let saved = self.lock();
            if !saved.options.on || !saved.tasks.iter().any(|task| task.id == id) {
                return Err(gone());
            }
            (saved.address.clone(), saved.me)
        };
        Ok((Tracker::new(&account.0, &self.token(&account.0)?)?, account))
    }

    /// Changes what is kept of the open task `id`, unless the user connected to another `account` meanwhile.
    fn amend(&self, account: &(String, u64), id: u64, change: impl FnOnce(&mut Task)) -> AppResult<()> {
        let mut saved = self.lock();
        let mut next = saved.clone();
        if (&next.address, next.me) != (&account.0, account.1) {
            return Ok(());
        }
        if let Some(task) = next.tasks.iter_mut().find(|task| task.id == id) {
            change(task);
        }
        if next != *saved {
            self.put(&mut saved, next)?;
        }
        Ok(())
    }

    /// Reads the server now instead of at the next turn.
    pub fn read_soon(&self) {
        self.wake.notify_one();
    }

    /// Checks the address and the token with the server and keeps both. Without a `token` the one that is kept for that
    /// address is used, or before the first connection the one of `EARLIER`.
    pub async fn connect(&self, address: &str, token: Option<&str>) -> AppResult<()> {
        let address = tracker::address(address)?;
        let forgotten = self.forgotten.load(Ordering::Relaxed);
        let token = match token.map(str::trim).filter(|token| !token.is_empty()) {
            Some(token) => token.to_owned(),
            None => {
                let spare = self.lock().address.is_empty().then(earlier).flatten();
                self.token(&address).or_else(|e| spare.ok_or(e))?
            }
        };
        let tracker = Tracker::new(&address, &token)?;
        tracker.check().await?;
        let me = tracker.me().await?;
        let _reading = self.reading.lock().await;
        let mut saved = self.lock();
        if self.forgotten.load(Ordering::Relaxed) != forgotten {
            return Ok(());
        }
        let login = Login {
            user: address.clone(),
            token,
        };
        vault::save_login(&self.target, &login)?;
        if (&saved.address, saved.me) != (&address, me) {
            // Somebody else's tasks are of no use any more.
            let next = Saved {
                address,
                me,
                options: saved.options.clone(),
                phone: saved.phone.clone(),
                ..Saved::default()
            };
            self.put(&mut saved, next)?;
        }
        self.set_problem(None);
        self.wake.notify_one();
        Ok(())
    }

    /// Reads the tasks from the server and returns what a pet should tell. When that fails, the tasks that were read
    /// before stay.
    async fn read(&self) -> AppResult<Vec<News>> {
        let _reading = self.reading.lock().await;
        let sent = self.sent.load(Ordering::Relaxed);
        let before = self.lock().clone();
        let tracker = Tracker::new(&before.address, &self.token(&before.address)?)?;
        let tasks = tracker.tasks(before.me, &before.tasks).await?;
        let mut saved = self.lock();
        // It would take away again what the user sent meanwhile. The next reading follows at once (`was_sent`).
        if self.sent.load(Ordering::Relaxed) != sent {
            return Ok(Vec::new());
        }
        // Disconnected or turned off meanwhile.
        if (&saved.address, saved.me) != (&before.address, before.me) || !saved.options.on {
            return Ok(Vec::new());
        }
        let (mut next, mut news) = saved.after(tasks, now());
        let read_at = next.read_at;
        next.read_at = saved.read_at;
        // The time alone is not worth writing the file.
        let changed = next != *saved || saved.read_at.is_none();
        next.read_at = read_at;
        if changed {
            self.put(&mut saved, next)?;
        } else {
            *saved = next;
        }
        let options = &saved.options;
        news.retain(|news| match news {
            News::Task(_) => options.tell_tasks,
            News::Comments(..) => options.tell_comments,
            News::Status(_) => options.tell_status,
        });
        Ok(news)
    }

    /// How long to wait for the next reading; `None` while there is nothing to read.
    fn pause(&self) -> Option<Duration> {
        let saved = self.lock();
        let ready = saved.options.on && !saved.address.is_empty();
        ready.then(|| Duration::from_secs(u64::from(saved.options.minutes) * 60))
    }

    fn set_problem(&self, problem: Option<AppError>) {
        *self.problem.lock().unwrap_or_else(|e| e.into_inner()) = problem;
    }

    /// Deletes the token and everything that was read or written here.
    pub fn forget(&self) -> AppResult<()> {
        let mut saved = self.lock();
        self.forgotten.fetch_add(1, Ordering::Relaxed);
        *self.unsure() = None;
        vault::forget_login(&self.target)?;
        self.forget_phone_secrets()?;
        // The last one is there when the computer went off while the file was written.
        for path in [&self.path, &self.path.with_file_name(BROKEN), &unfinished(&self.path)] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        *saved = Saved::default();
        self.set_problem(None);
        Ok(())
    }

    /// The token that was given for `address`; it is never sent to another one.
    fn token(&self, address: &str) -> AppResult<String> {
        vault::login(&self.target)?
            .filter(|login| login.user == address)
            .map(|login| login.token)
            .ok_or_else(tracker::bad_token)
    }

    fn put(&self, saved: &mut Saved, next: Saved) -> AppResult<()> {
        write_atomic(&self.path, &vault::lock(&serde_json::to_vec(&next)?)?)?;
        *saved = next;
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, Saved> {
        self.saved.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn unsure(&self) -> MutexGuard<'_, Option<Unsure>> {
        self.unsure.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Reads the server again and again on `runtime` as long as the app runs, and tells `host` after each time.
pub fn spawn(runtime: &Handle, work: Arc<Work>, host: Arc<dyn Host>) {
    runtime.spawn(phone::run(work.clone(), host.clone()));
    runtime.spawn(async move {
        let mut failing = "";
        loop {
            let Some(pause) = work.pause() else {
                work.wake.notified().await;
                continue;
            };
            let news = match work.read().await {
                Ok(news) => {
                    failing = "";
                    work.set_problem(None);
                    news
                }
                Err(e) => {
                    // Outside of the network of the company it fails all day: once in the log is enough.
                    if failing != e.code {
                        log!("Could not read the work site: {}", e.code);
                        failing = e.code;
                    }
                    work.set_problem(Some(e));
                    Vec::new()
                }
            };
            work.readings.send_modify(|count| *count += 1);
            work.tell_phone(&news, phone::is_away());
            host.emit(Event::Work(news));
            tokio::select! {
                () = tokio::time::sleep(pause) => {}
                () = work.wake.notified() => {}
            }
        }
    });
}

/// The task was closed meanwhile, or is somebody else's now.
fn gone() -> AppError {
    AppError::bad_request(i18n::t("errors.workGone"))
}

/// The token of `EARLIER`. Tests must not find the one on the computer they run on.
fn earlier() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    Some(vault::login(EARLIER).ok()??.token)
}

fn open(path: &Path) -> Saved {
    let locked = match read_patiently(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Saved::default(),
        locked => locked.map_err(AppError::from),
    };
    let opened = locked.and_then(|locked| Ok(serde_json::from_slice(&vault::unlock(&locked)?)?));
    opened.unwrap_or_else(|_| {
        log!("Could not open {FILE}, it is kept as {BROKEN}");
        if let Err(e) = std::fs::rename(path, path.with_file_name(BROKEN)) {
            log!("Could not put {FILE} aside: {e}");
        }
        Saved::default()
    })
}

/// A virus scanner can hold a file for a moment. What is there must not be taken for nothing, and written over.
fn read_patiently(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match std::fs::read(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < 20 => tries += 1,
            read => return read,
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn sort(tasks: &mut [Task]) {
    tasks.sort_by_key(|task| Reverse((task.urgency, task.id)));
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::tracker::BAD_TOKEN;
    use super::tracker::tests::{activities, list, package, serve};
    use super::*;
    use serde_json::{Value, json};
    use std::fs;
    use std::sync::mpsc;

    /// A data folder that goes away with the token in it.
    pub struct Folder(pub PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("tinyworld-work-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        /// Turned on, but not connected yet.
        pub fn work(&self) -> Work {
            let work = Work::load(&self.0);
            work.set_options(ON).unwrap();
            work
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = Work::load(&self.0).forget();
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const ON: Options = Options {
        on: true,
        minutes: 5,
        tell_tasks: true,
        tell_comments: true,
        tell_status: true,
        prefix: String::new(),
    };

    /// A server with one task, whose number can be changed, for user `me`.
    pub fn server(me: u64) -> (String, Arc<AtomicU64>) {
        let number = Arc::new(AtomicU64::new(1));
        let now = number.clone();
        let (address, _) = serve(move |path, token| {
            if token != "Bearer good" {
                return (401, "{}".into());
            }
            let body = match path.split('?').next().unwrap() {
                "/api/v3/users/me" => format!(r#"{{"id":{me}}}"#),
                "/api/v3/priorities" | "/api/v3/statuses" => list(&[], 0),
                "/api/v3/work_packages" => list(&[package(now.load(Ordering::Relaxed), "High", "a")], 1),
                _ => activities(),
            };
            (200, body)
        });
        (address, number)
    }

    fn task(id: u64, urgency: u32) -> Task {
        Task {
            id,
            title: String::new(),
            project: String::new(),
            status: Label::default(),
            priority: Label::default(),
            urgency,
            text: String::new(),
            comments: Vec::new(),
            issues: Vec::new(),
            updated: String::new(),
            by_me: false,
            version: 0,
        }
    }

    fn comment(id: u64, mine: bool) -> Comment {
        Comment {
            id,
            at: String::new(),
            text: "text".into(),
            mine,
            anchor: String::new(),
        }
    }

    #[tokio::test]
    async fn tasks_stay_after_a_restart_but_nobody_else_can_read_them() {
        let dir = Folder::new("restart");
        let (address, number) = server(7);
        let work = dir.work();
        assert!(work.pause().is_none(), "nothing to ask yet");
        assert_eq!(work.connect(&address, Some("bad")).await.unwrap_err().code, BAD_TOKEN);
        assert!(work.view().address.is_empty());
        work.connect(&format!("{address}/projects/a"), Some("good"))
            .await
            .unwrap();
        assert_eq!(work.pause(), Some(Duration::from_secs(300)));
        assert!(work.read().await.unwrap().is_empty(), "the first reading is no news");
        work.set_note(1, "ghi chú riêng").unwrap();
        let shown = work.view().tasks[0].clone();
        assert_eq!(shown.url, format!("{address}/work_packages/1"));
        assert_eq!((shown.unread, shown.fresh, shown.seen), (0, false, 4));

        let file = fs::read(dir.0.join(FILE)).unwrap();
        for secret in ["Task 1", "127.0.0.1", "good", "fixed", "ghi chú"] {
            assert!(
                !file.windows(secret.len()).any(|part| part == secret.as_bytes()),
                "{secret}"
            );
        }
        let again = Work::load(&dir.0);
        assert_eq!(*again.lock(), *work.lock());
        number.store(2, Ordering::Relaxed);
        assert_eq!(again.read().await.unwrap(), [News::Task(2)], "the token is still there");
        let view = again.view();
        assert_eq!((view.tasks[0].task.id, view.tasks[0].fresh), (2, true));
        assert_eq!((view.done[0].task.id, view.done[0].note.as_str()), (1, "ghi chú riêng"));

        again.forget().unwrap();
        assert_eq!(*again.lock(), Saved::default());
        assert!(!dir.0.join(FILE).exists());
        assert_eq!(again.connect(&address, None).await.unwrap_err().code, BAD_TOKEN);
    }

    #[tokio::test]
    async fn an_answer_stands_in_the_task_at_once_and_hides_nothing_of_others() {
        let dir = Folder::new("reply");
        let more = Arc::new(AtomicU64::new(0));
        let written = more.clone();
        let (address, asked) = serve(move |path, _| {
            let by = |id: u64, user: u64| {
                format!(
                    r#"{{"id":{id},"createdAt":"","comment":{{"raw":"c{id}"}},"_links":{{"user":{{"href":"/api/v3/users/{user}"}}}}}}"#
                )
            };
            let written = written.load(Ordering::Relaxed);
            let body = match path.split('?').next().unwrap() {
                path if path.starts_with("POST") => return (201, by(6, 7)),
                "/api/v3/users/me" => r#"{"id":7}"#.into(),
                "/api/v3/priorities" | "/api/v3/statuses" => list(&[], 0),
                "/api/v3/work_packages" => list(&[package(1, "High", &written.to_string())], 1),
                _ if written == 0 => list(&[serde_json::from_str(&by(4, 9)).unwrap()], 1),
                _ => list(
                    &[by(4, 9), by(5, 9), by(6, 7)].map(|one| serde_json::from_str(&one).unwrap()),
                    3,
                ),
            };
            (200, body)
        });
        let work = dir.work();
        work.connect(&address, Some("good")).await.unwrap();
        assert!(work.brief().is_none(), "nothing was read yet");
        work.read().await.unwrap();
        for (id, text) in [(1, " \n "), (2, "no such task")] {
            assert!(work.reply(id, text).await.is_err());
        }
        assert!(!asked.lock().unwrap().iter().any(|path| path.starts_with("POST")));
        work.reply(1, " xong ").await.unwrap();
        assert!(
            asked
                .lock()
                .unwrap()
                .last()
                .unwrap()
                .ends_with(r#"{"comment":{"raw":"xong"}}"#)
        );
        let comments = |work: &Work| -> Vec<_> {
            let task = work.view().tasks[0].task.clone();
            task.comments.iter().map(|comment| (comment.id, comment.mine)).collect()
        };
        assert_eq!(comments(&work), [(4, false), (6, true)]);
        work.see(1).unwrap();

        // Somebody else wrote just before the user did.
        more.store(1, Ordering::Relaxed);
        assert_eq!(work.read().await.unwrap(), [News::Comments(1, 1)]);
        assert_eq!(comments(&work), [(4, false), (5, false), (6, true)]);
        let brief = work.brief().unwrap();
        assert_eq!((brief[0].id, brief[0].unread, brief[0].fresh), (1, 1, false));
        assert_eq!(brief[0].issues, [88]);
        work.set_options(Options { on: false, ..ON }).unwrap();
        assert!(work.brief().is_none() && work.reply(1, "off").await.is_err());
    }

    #[tokio::test]
    async fn an_answer_that_arrived_after_all_is_not_sent_twice() {
        let dir = Folder::new("unsure");
        // 0: nothing arrives. 1: it arrives, but the answer to it gets lost.
        let kind = Arc::new(AtomicU64::new(0));
        let written = Arc::new(Mutex::new(Vec::<Value>::new()));
        let (now, comments) = (kind.clone(), written.clone());
        let (address, asked) = serve(move |path, _| match path.split('?').next().unwrap() {
            path if path.starts_with("POST") => {
                if now.load(Ordering::Relaxed) == 1 {
                    let mut comments = comments.lock().unwrap();
                    let id = 10 + comments.len();
                    comments.push(json!({
                        "id": id, "createdAt": "", "comment": {"raw": "Xong  \nrồi"},
                        "_links": {"user": {"href": "/api/v3/users/7"}},
                    }));
                }
                (504, String::new())
            }
            "/api/v3/users/me" => (200, r#"{"id":7}"#.into()),
            "/api/v3/priorities" | "/api/v3/statuses" => (200, list(&[], 0)),
            "/api/v3/work_packages" => (200, list(&[package(1, "High", "a")], 1)),
            _ => (200, list(&comments.lock().unwrap(), 0)),
        });
        let work = dir.work();
        work.connect(&address, Some("good")).await.unwrap();
        work.read().await.unwrap();
        let sent = || {
            asked
                .lock()
                .unwrap()
                .iter()
                .filter(|path| path.starts_with("POST"))
                .count()
        };
        let text = "Xong  \nrồi";
        assert_eq!(work.reply(1, text).await.unwrap_err().code, tracker::UNSURE);
        // Not there: sent again. This time it arrives.
        kind.store(1, Ordering::Relaxed);
        assert_eq!(work.reply(1, text).await.unwrap_err().code, tracker::UNSURE);
        assert_eq!(sent(), 2);
        work.reply(1, text).await.unwrap();
        assert_eq!(
            (sent(), work.view().tasks[0].task.comments.len()),
            (2, 1),
            "it was there"
        );
        // The user may well say the same once more.
        assert_eq!(work.reply(1, text).await.unwrap_err().code, tracker::UNSURE);
        assert_eq!(sent(), 3);
    }

    #[tokio::test]
    async fn an_address_without_openproject_never_sees_the_token() {
        let dir = Folder::new("elsewhere");
        let (address, asked) = serve(|_, _| (200, "<html>".into()));
        let work = dir.work();
        let other = format!("{address}/other");
        assert_eq!(
            work.connect(&other, Some("good")).await.unwrap_err().code,
            tracker::BAD_ADDRESS
        );
        assert_eq!(
            *asked.lock().unwrap(),
            ["/other/api/v3"],
            "asked once, without the token"
        );
        assert!(work.view().address.is_empty() && work.token(&other).is_err());
    }

    #[tokio::test]
    async fn everything_deleted_while_connecting_stays_deleted() {
        let dir = Folder::new("forgotten");
        let (ask, asked) = mpsc::channel();
        let (go, wait) = mpsc::channel::<()>();
        let wait = Mutex::new(wait);
        let (address, _) = serve(move |_, _| {
            ask.send(()).unwrap();
            wait.lock().unwrap().recv().unwrap();
            (200, r#"{"id":7}"#.into())
        });
        let work = Arc::new(dir.work());
        let (other, to) = (work.clone(), address.clone());
        let connecting = tokio::spawn(async move { other.connect(&to, Some("good")).await });
        tokio::task::spawn_blocking(move || asked.recv().unwrap())
            .await
            .unwrap();
        fs::write(unfinished(&work.path), "half").unwrap();
        work.forget().unwrap();
        assert!(!unfinished(&work.path).exists());
        go.send(()).unwrap();
        connecting.await.unwrap().unwrap();
        assert!(work.view().address.is_empty() && work.token(&address).is_err());
    }

    /// A server with task 1, its version and its status. A change needs the right version. The list of tasks waits while
    /// somebody else holds `Task1::slow`.
    #[derive(Default)]
    struct Task1 {
        now: Mutex<(u64, &'static str)>,
        slow: tokio::sync::Mutex<()>,
    }

    fn server_of_one(one: &Arc<Task1>) -> (String, Arc<Mutex<Vec<String>>>) {
        let one = one.clone();
        serve(move |path, _| {
            let mut now = one.now.lock().unwrap();
            if path.starts_with("PATCH") {
                if !path.contains(&format!(r#""lockVersion":{}}}"#, now.0)) {
                    return (409, "{}".into());
                }
                *now = (now.0 + 1, "In review");
            }
            let mut task = package(1, "High", "same");
            task["lockVersion"] = now.0.into();
            task["_links"]["status"]["title"] = now.1.into();
            drop(now);
            let body = match path.split('?').next().unwrap() {
                "/api/v3/users/me" => r#"{"id":7}"#.into(),
                "/api/v3/priorities" | "/api/v3/statuses" => list(&[], 0),
                "/api/v3/work_packages" => {
                    let _wait = one.slow.blocking_lock();
                    list(&[task], 1)
                }
                path if path.ends_with("activities") => activities(),
                _ => task.to_string(),
            };
            (200, body)
        })
    }

    #[tokio::test]
    async fn a_new_status_shows_at_once_and_is_no_news() {
        let dir = Folder::new("status");
        let one = Arc::new(Task1::default());
        *one.now.lock().unwrap() = (1, "New");
        let (address, asked) = server_of_one(&one);
        let work = dir.work();
        work.connect(&address, Some("good")).await.unwrap();
        work.read().await.unwrap();
        let status = || work.view().tasks[0].task.status.name.clone();
        assert_eq!(status(), "New");
        assert!(work.set_status(2, "New", 5).await.is_err() && work.statuses(2).await.is_err());
        assert!(work.picture(1, b"GIF89a").await.is_err());
        let refused = work.set_status(1, "Open", 5).await.unwrap_err();
        assert_eq!(refused.code, tracker::CHANGED, "not what the user saw");
        assert!(
            !asked.lock().unwrap().iter().any(|path| !path.starts_with('/')),
            "nothing was sent"
        );

        // Somebody wrote a comment meanwhile.
        one.now.lock().unwrap().0 = 5;
        work.set_status(1, "New", 5).await.unwrap();
        assert_eq!((status().as_str(), work.now(1).unwrap().0), ("In review", 6));
        assert!(work.read().await.unwrap().is_empty(), "the user knows");

        // Somebody gave it another status meanwhile.
        *one.now.lock().unwrap() = (8, "Closed");
        let refused = work.set_status(1, "In review", 5).await.unwrap_err();
        assert_eq!(refused.code, tracker::CHANGED);
        assert_eq!(*one.now.lock().unwrap(), (8, "Closed"), "it stays");
    }

    #[tokio::test]
    async fn a_status_neither_waits_for_a_reading_nor_is_lost_in_it() {
        let dir = Folder::new("meanwhile");
        let one = Arc::new(Task1::default());
        *one.now.lock().unwrap() = (1, "New");
        let (address, asked) = server_of_one(&one);
        let work = Arc::new(dir.work());
        work.connect(&address, Some("good")).await.unwrap();
        work.read().await.unwrap();
        asked.lock().unwrap().clear();

        let slow = one.slow.lock().await;
        let other = work.clone();
        let reading = tokio::spawn(async move { other.read().await });
        while !asked
            .lock()
            .unwrap()
            .iter()
            .any(|path| path.starts_with("/api/v3/work_packages?"))
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        // The answer to the reading is ready, with the old status.
        tokio::time::sleep(Duration::from_millis(50)).await;
        work.set_status(1, "New", 5).await.unwrap();
        assert!(!reading.is_finished());
        drop(slow);
        assert!(reading.await.unwrap().unwrap().is_empty());
        assert_eq!(work.now(1).unwrap(), (2, "In review".into()));
        tokio::time::timeout(Duration::from_secs(1), work.wake.notified())
            .await
            .expect("it is read again at once");
    }

    #[tokio::test]
    async fn a_token_never_goes_to_another_address() {
        let dir = Folder::new("address");
        let (first, _) = server(7);
        let (second, _) = server(8);
        let work = dir.work();
        work.connect(&first, Some("good")).await.unwrap();
        work.read().await.unwrap();
        assert_eq!(work.connect(&second, None).await.unwrap_err().code, BAD_TOKEN);
        assert_eq!(work.view().address, first);
        work.connect(&first, None).await.unwrap();
        assert_eq!(work.view().tasks.len(), 1, "the same user keeps the tasks");
        work.connect(&second, Some("good")).await.unwrap();
        let view = work.view();
        assert_eq!((view.address, view.tasks.len(), view.options), (second, 0, ON));
    }

    #[tokio::test]
    async fn the_loop_reads_tells_and_keeps_the_tasks_while_the_server_is_away() {
        struct Heard(Mutex<mpsc::Sender<Vec<News>>>);
        impl Host for Heard {
            fn emit(&self, event: Event) {
                if let Event::Work(news) = event {
                    self.0.lock().unwrap().send(news).unwrap();
                }
            }
        }
        async fn next(heard: &mpsc::Receiver<Vec<News>>) -> Vec<News> {
            for _ in 0..400 {
                match heard.try_recv() {
                    Ok(news) => return news,
                    Err(_) => tokio::time::sleep(Duration::from_millis(25)).await,
                }
            }
            panic!("nothing was told");
        }
        let dir = Folder::new("loop");
        let (address, number) = server(7);
        let work = Arc::new(dir.work());
        let (tell, heard) = mpsc::channel();
        spawn(&Handle::current(), work.clone(), Arc::new(Heard(Mutex::new(tell))));
        work.connect(&address, Some("good")).await.unwrap();
        assert!(next(&heard).await.is_empty());
        number.store(2, Ordering::Relaxed);
        work.read_soon();
        assert_eq!(next(&heard).await, [News::Task(2)]);
        let quiet = Options {
            tell_tasks: false,
            ..ON
        };
        number.store(3, Ordering::Relaxed);
        work.set_options(quiet.clone()).unwrap();
        assert!(next(&heard).await.is_empty(), "the user does not want to hear it");
        assert!(work.view().tasks[0].fresh && work.view().problem.is_none());

        // Port 9 of this computer: nobody there.
        let gone = "http://127.0.0.1:9".to_owned();
        let login = Login {
            user: gone.clone(),
            token: "good".into(),
        };
        vault::save_login(&work.target, &login).unwrap();
        work.lock().address = gone;
        work.read_soon();
        assert!(next(&heard).await.is_empty());
        let view = work.view();
        assert_eq!(view.problem.unwrap().code, "OFFLINE");
        assert_eq!(view.tasks[0].task.id, 3);

        work.set_options(Options { on: false, ..quiet }).unwrap();
        work.read_soon();
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(heard.try_recv().is_err(), "off is off");
    }

    #[test]
    fn news_are_comments_of_others_new_tasks_and_changes_by_others() {
        let with = |id: u64, status: &str, comments: &[(u64, bool)]| Task {
            status: Label {
                name: status.into(),
                color: None,
            },
            comments: comments.iter().map(|(id, mine)| comment(*id, *mine)).collect(),
            ..task(id, 1)
        };
        let (first, news) = Saved::default().after(vec![with(1, "New", &[(5, false)]), with(2, "New", &[])], 10);
        assert!(news.is_empty(), "the first reading");
        let shown = |saved: &Saved, id: u64| saved.shown(saved.tasks.iter().find(|task| task.id == id).unwrap());
        assert_eq!(shown(&first, 1).unread, 0);

        // Two comments of others and one of the user, a change of the status by the user.
        let mine = Task {
            by_me: true,
            ..with(2, "Done", &[])
        };
        let comments = [(5, false), (6, false), (7, true), (8, false)];
        let (second, news) = first.after(vec![with(1, "New", &comments), mine], 20);
        assert_eq!(news, [News::Comments(1, 2)]);
        assert_eq!(shown(&second, 1).unread, 2);
        let (same, news) = second.after(second.tasks.clone(), 30);
        assert!(news.is_empty() && shown(&same, 1).unread == 2);

        // One more, then all that the user has not seen.
        let mut comments = comments.to_vec();
        comments.push((9, false));
        let (third, news) = same.after(
            vec![
                with(1, "New", &comments),
                with(2, "Open", &[]),
                with(3, "New", &[(4, false)]),
            ],
            40,
        );
        assert_eq!(
            news,
            [News::Task(3), News::Status(2), News::Comments(1, 3)],
            "in the order of the list"
        );
        let new = shown(&third, 3);
        assert_eq!((new.fresh, new.unread), (true, 0));
    }

    #[test]
    fn a_closed_task_stays_for_its_note_only() {
        let dir = Folder::new("notes");
        let work = dir.work();
        let read = |tasks: Vec<Task>| {
            let mut saved = work.lock();
            let (next, news) = saved.after(tasks, 1);
            work.put(&mut saved, next).unwrap();
            news
        };
        let ids = |shown: &[Shown]| shown.iter().map(|shown| shown.task.id).collect::<Vec<_>>();
        read(vec![task(1, 1), task(2, 1), task(3, 1)]);
        work.set_note(1, "keep").unwrap();
        work.pin(1, true).unwrap();
        work.pin(2, true).unwrap();
        work.set_note(9, "no such task").unwrap();
        assert_eq!(ids(&work.pinned()), [2, 1]);
        read(vec![task(3, 1)]);
        assert_eq!((ids(&work.view().tasks), ids(&work.view().done)), (vec![3], vec![1]));
        assert!(work.pinned().is_empty());
        assert_eq!(read(vec![task(3, 1), task(1, 1)]), [News::Task(1)], "back again");
        assert_eq!(work.view().tasks[1].note, "keep");
        assert!(work.view().done.is_empty() && work.view().tasks[1].fresh);
        work.see(1).unwrap();
        assert!(!work.view().tasks[1].fresh);
        read(vec![task(3, 1)]);
        work.set_note(1, " ").unwrap();
        assert!(work.view().done.is_empty());
        assert_eq!(work.lock().own.len(), 1);
    }

    #[test]
    fn a_file_that_does_not_open_is_put_aside() {
        let dir = Folder::new("broken");
        fs::write(dir.0.join(FILE), "from another account").unwrap();
        assert_eq!(*Work::load(&dir.0).lock(), Saved::default());
        assert_eq!(fs::read(dir.0.join(BROKEN)).unwrap(), b"from another account");
        assert!(!dir.0.join(FILE).exists());
    }

    #[test]
    fn the_minutes_stay_in_bounds() {
        let dir = Folder::new("minutes");
        let work = dir.work();
        for (typed, kept) in [(0, 1), (7, 7), (9999, 240)] {
            work.set_options(Options { minutes: typed, ..ON }).unwrap();
            assert_eq!(work.view().options.minutes, kept);
        }
        let prefix = format!(" ABC-{} ", "x".repeat(40));
        work.set_options(Options { prefix, ..ON }).unwrap();
        assert_eq!(
            work.view().options.prefix,
            format!("ABC-{}", "x".repeat(PREFIX_MAX - 4))
        );
    }

    #[test]
    fn the_most_urgent_comes_first_then_the_latest() {
        let mut tasks = [task(1, 1), task(2, 3), task(3, 3), task(4, 3), task(5, 3)];
        sort(&mut tasks);
        assert_eq!(tasks.map(|task| task.id), [5, 4, 3, 2, 1]);
    }

    /// Reads a real server with a login of the Credential Manager and saves nothing. Prints numbers only, never the text:
    /// `TINYWORLD_WORK_ADDRESS=<address> TINYWORLD_WORK_LOGIN=<target> cargo test -p tinyworld-backend -- --ignored --nocapture a_real_server`
    #[tokio::test]
    #[ignore = "needs a server and a token"]
    async fn a_real_server() {
        let address = tracker::address(&std::env::var("TINYWORLD_WORK_ADDRESS").unwrap()).unwrap();
        let login = vault::login(&std::env::var("TINYWORLD_WORK_LOGIN").unwrap()).unwrap();
        let tracker = Tracker::new(&address, &login.expect("no such login").token).unwrap();
        tracker.check().await.unwrap();
        let me = tracker.me().await.unwrap();
        let start = std::time::Instant::now();
        let mut tasks = tracker.tasks(me, &[]).await.unwrap();
        println!("{} tasks, first reading {:?}", tasks.len(), start.elapsed());
        sort(&mut tasks);
        let count = |wanted: fn(&Task) -> bool| tasks.iter().filter(|task| wanted(task)).count();
        println!(
            "with the color of the priority: {}",
            count(|task| task.priority.color.is_some())
        );
        println!(
            "with the color of the status: {}",
            count(|task| task.status.color.is_some())
        );
        println!("with issues: {}", count(|task| !task.issues.is_empty()));
        println!("comments not read: {}", count(|task| task.updated.is_empty()));
        println!(
            "urgency: {:?}",
            tasks.iter().map(|task| task.urgency).collect::<Vec<_>>()
        );
        let comments: Vec<_> = tasks.iter().flat_map(|task| &task.comments).collect();
        let mine = comments.iter().filter(|comment| comment.mine).count();
        println!("comments: {}, of the user: {mine}", comments.len());
        let texts: Vec<&String> = (tasks.iter().map(|task| &task.text))
            .chain(comments.iter().map(|comment| &comment.text))
            .collect();
        for part in ["![", "| --- |", "</", "&nbsp;", "```"] {
            println!(
                "texts with {part}: {}",
                texts.iter().filter(|text| text.contains(part)).count()
            );
        }
        let start = std::time::Instant::now();
        let again = tracker.tasks(me, &tasks).await.unwrap();
        println!("second reading {:?}, {} tasks", start.elapsed(), again.len());
    }
}
