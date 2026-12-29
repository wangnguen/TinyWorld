//! The tasks of the user on an OpenProject server, for the Work page of the notes. Off until the user gives an address
//! and a token, and then only read: nothing is ever changed on the server.
//!
//! What is read belongs to somebody's work, so it stays on this computer. It is kept in `work.bin`, encrypted for the
//! Windows account together with the address, and the token is in the Credential Manager of Windows. Neither goes into a
//! backup, an export or the log.

mod text;
mod tracker;
mod vault;

use crate::error::AppResult;
use crate::storage::write_atomic;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tracker::Tracker;
pub use tracker::{BAD_ADDRESS, BAD_TOKEN, NO_ACCESS};
use vault::Login;

pub const FILE: &str = "work.bin";
/// A file that could not be opened, such as one from another Windows account, is put aside and not lost.
const BROKEN: &str = "work.broken.bin";

/// The name of a priority or a status, with the color it has on the server.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    pub name: String,
    /// `#rrggbb`.
    pub color: Option<String>,
}

/// An issue elsewhere that a task links to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Issue {
    pub url: String,
    pub number: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comment {
    pub id: u64,
    /// When it was written, as the server tells it (`2027-01-05T02:00:00Z`).
    pub at: String,
    /// Markdown.
    pub text: String,
    /// Written by the user and not by somebody else. Who that is, is not kept.
    pub mine: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub title: String,
    pub project: String,
    pub status: Label,
    pub priority: Label,
    /// The higher, the more urgent; 0 when the priority is not known.
    pub urgency: u32,
    /// The day it is due, `YYYY-MM-DD`.
    pub due: Option<String>,
    /// Markdown.
    pub text: String,
    /// The oldest first.
    pub comments: Vec<Comment>,
    /// The issues that the text and the comments link to.
    pub issues: Vec<Issue>,
    /// Changes on the server with every edit and comment. Empty when the comments could not be read.
    pub updated: String,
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
}

/// What is kept in `work.bin`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    /// The address of the server; empty until the user connects.
    pub address: String,
    /// The user on the server that the token belongs to.
    me: u64,
    /// When the tasks were read (seconds since 1970).
    pub read_at: Option<u64>,
    /// The most urgent first, then by the day they are due.
    pub tasks: Vec<Task>,
}

pub struct Work {
    path: PathBuf,
    /// The name of the token in the Credential Manager.
    target: String,
    saved: Mutex<Saved>,
    /// One reading at a time.
    reading: tokio::sync::Mutex<()>,
}

impl Work {
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(FILE);
        // The development build has a folder of its own, and so a token of its own.
        let owner = data_dir.file_name().unwrap_or_default().to_string_lossy();
        Self {
            target: format!("{owner}/work"),
            saved: Mutex::new(open(&path)),
            reading: tokio::sync::Mutex::default(),
            path,
        }
    }

    pub fn saved(&self) -> Saved {
        self.lock().clone()
    }

    /// The page of the task `id` on the server.
    pub fn link(&self, id: u64) -> Option<String> {
        let saved = self.lock();
        let known = saved.tasks.iter().any(|task| task.id == id);
        known.then(|| format!("{}/work_packages/{id}", saved.address))
    }

    /// Checks the address and the token with the server and keeps both. Without a `token` the one that is kept is used,
    /// but only for the address it was given for.
    pub async fn connect(&self, address: &str, token: Option<&str>) -> AppResult<()> {
        let address = tracker::address(address)?;
        let token = match token.map(str::trim).filter(|token| !token.is_empty()) {
            Some(token) => token.to_owned(),
            None => self.token(&address)?,
        };
        let me = Tracker::new(&address, &token)?.me().await?;
        let _reading = self.reading.lock().await;
        let login = Login {
            user: address.clone(),
            token,
        };
        vault::save_login(&self.target, &login)?;
        let mut saved = self.lock();
        if (&saved.address, saved.me) == (&address, me) {
            return Ok(());
        }
        // Somebody else's tasks are of no use any more.
        self.put(
            &mut saved,
            Saved {
                address,
                me,
                ..Saved::default()
            },
        )
    }

    /// Reads the tasks from the server. When that fails, those that were read before stay. Returns whether anything
    /// changed.
    pub async fn read(&self) -> AppResult<bool> {
        let _reading = self.reading.lock().await;
        let before = self.saved();
        if before.address.is_empty() {
            return Ok(false);
        }
        let tracker = Tracker::new(&before.address, &self.token(&before.address)?)?;
        let mut tasks = tracker.tasks(before.me, &before.tasks).await?;
        sort(&mut tasks);
        let mut saved = self.lock();
        // Disconnected meanwhile.
        if saved.address != before.address {
            return Ok(false);
        }
        let changed = saved.tasks != tasks;
        let read_at = Some(now());
        if changed || saved.read_at.is_none() {
            let next = Saved {
                read_at,
                tasks,
                ..saved.clone()
            };
            self.put(&mut saved, next)?;
        } else {
            // The time alone is not worth writing the file.
            saved.read_at = read_at;
        }
        Ok(changed)
    }

    /// Deletes the token and everything that was read.
    pub fn forget(&self) -> AppResult<()> {
        let mut saved = self.lock();
        vault::forget_login(&self.target)?;
        for path in [&self.path, &self.path.with_file_name(BROKEN)] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        *saved = Saved::default();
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
}

fn open(path: &Path) -> Saved {
    let Ok(locked) = std::fs::read(path) else {
        return Saved::default();
    };
    let opened = vault::unlock(&locked).and_then(|data| Ok(serde_json::from_slice(&data)?));
    opened.unwrap_or_else(|_| {
        log!("Could not open {FILE}, it is kept as {BROKEN}");
        if let Err(e) = std::fs::rename(path, path.with_file_name(BROKEN)) {
            log!("Could not put {FILE} aside: {e}");
        }
        Saved::default()
    })
}

fn sort(tasks: &mut [Task]) {
    tasks.sort_by_cached_key(|task| {
        (
            Reverse(task.urgency),
            task.due.is_none(),
            task.due.clone(),
            Reverse(task.id),
        )
    });
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::tracker::tests::{activities, list, package, serve};
    use super::*;
    use std::fs;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// A data folder that goes away with the token in it.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("tinyworld-work-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = Work::load(&self.0).forget();
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A server with one task per round, for user `me`.
    fn server(me: u64) -> (String, Arc<AtomicU64>) {
        let round = Arc::new(AtomicU64::new(1));
        let now = round.clone();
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
        (address, round)
    }

    #[tokio::test]
    async fn tasks_stay_after_a_restart_but_nobody_else_can_read_them() {
        let dir = Folder::new("restart");
        let (address, round) = server(7);
        let work = Work::load(&dir.0);
        assert!(!work.read().await.unwrap(), "nothing to ask yet");
        assert_eq!(work.connect(&address, Some("bad")).await.unwrap_err().code, BAD_TOKEN);
        assert_eq!(work.saved(), Saved::default());
        work.connect(&format!("{address}/projects/a"), Some("good"))
            .await
            .unwrap();
        assert!(work.read().await.unwrap());
        assert!(!work.read().await.unwrap(), "nothing new");
        assert_eq!(work.link(1).unwrap(), format!("{address}/work_packages/1"));
        assert!(work.link(2).is_none());

        let file = fs::read(dir.0.join(FILE)).unwrap();
        for secret in ["Task 1", "127.0.0.1", "good", "fixed"] {
            assert!(
                !file.windows(secret.len()).any(|part| part == secret.as_bytes()),
                "{secret}"
            );
        }
        let again = Work::load(&dir.0);
        assert_eq!(again.saved().tasks, work.saved().tasks);
        round.store(2, Ordering::Relaxed);
        assert!(again.read().await.unwrap(), "the token is still there");
        assert_eq!(again.saved().tasks[0].id, 2);

        again.forget().unwrap();
        assert_eq!(again.saved(), Saved::default());
        assert!(!dir.0.join(FILE).exists());
        assert_eq!(again.connect(&address, None).await.unwrap_err().code, BAD_TOKEN);
    }

    #[tokio::test]
    async fn a_token_never_goes_to_another_address() {
        let dir = Folder::new("address");
        let (first, _) = server(7);
        let (second, _) = server(8);
        let work = Work::load(&dir.0);
        work.connect(&first, Some("good")).await.unwrap();
        work.read().await.unwrap();
        assert_eq!(work.connect(&second, None).await.unwrap_err().code, BAD_TOKEN);
        assert_eq!(work.saved().address, first);
        work.connect(&first, None).await.unwrap();
        assert_eq!(work.saved().tasks.len(), 1, "the same user keeps the tasks");
        work.connect(&second, Some("good")).await.unwrap();
        assert_eq!((work.saved().address, work.saved().tasks.len()), (second, 0));
    }

    #[tokio::test]
    async fn tasks_stay_while_the_server_is_out_of_reach() {
        let dir = Folder::new("offline");
        let (address, _) = server(7);
        let work = Work::load(&dir.0);
        work.connect(&address, Some("good")).await.unwrap();
        work.read().await.unwrap();
        let before = work.saved();
        // Port 9 of this computer: nobody there.
        let gone = "http://127.0.0.1:9".to_owned();
        let login = Login {
            user: gone.clone(),
            token: "good".into(),
        };
        vault::save_login(&work.target, &login).unwrap();
        work.lock().address = gone.clone();
        assert_eq!(work.read().await.unwrap_err().code, "OFFLINE");
        assert_eq!(
            work.saved(),
            Saved {
                address: gone,
                ..before
            }
        );
    }

    #[test]
    fn a_file_that_does_not_open_is_put_aside() {
        let dir = Folder::new("broken");
        fs::write(dir.0.join(FILE), "from another account").unwrap();
        assert_eq!(Work::load(&dir.0).saved(), Saved::default());
        assert_eq!(fs::read(dir.0.join(BROKEN)).unwrap(), b"from another account");
        assert!(!dir.0.join(FILE).exists());
    }

    /// Reads a real server with a login of the Credential Manager and saves nothing. Prints numbers only, never the text:
    /// `TINYWORLD_WORK_ADDRESS=<address> TINYWORLD_WORK_LOGIN=<target> cargo test -p tinyworld-backend -- --ignored --nocapture a_real_server`
    #[tokio::test]
    #[ignore = "needs a server and a token"]
    async fn a_real_server() {
        let address = tracker::address(&std::env::var("TINYWORLD_WORK_ADDRESS").unwrap()).unwrap();
        let login = vault::login(&std::env::var("TINYWORLD_WORK_LOGIN").unwrap()).unwrap();
        let tracker = Tracker::new(&address, &login.expect("no such login").token).unwrap();
        let me = tracker.me().await.unwrap();
        let start = std::time::Instant::now();
        let mut tasks = tracker.tasks(me, &[]).await.unwrap();
        println!("{} tasks, first reading {:?}", tasks.len(), start.elapsed());
        sort(&mut tasks);
        let count = |wanted: fn(&Task) -> bool| tasks.iter().filter(|task| wanted(task)).count();
        println!("with a day they are due: {}", count(|task| task.due.is_some()));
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

    #[test]
    fn the_most_urgent_comes_first_then_what_is_due() {
        let task = |id, urgency, due: Option<&str>| Task {
            id,
            title: String::new(),
            project: String::new(),
            status: Label::default(),
            priority: Label::default(),
            urgency,
            due: due.map(str::to_owned),
            text: String::new(),
            comments: Vec::new(),
            issues: Vec::new(),
            updated: String::new(),
        };
        let mut tasks = [
            task(1, 1, Some("2027-01-01")),
            task(2, 3, None),
            task(3, 3, Some("2027-02-01")),
            task(4, 3, Some("2027-01-15")),
            task(5, 3, None),
        ];
        sort(&mut tasks);
        assert_eq!(tasks.map(|task| task.id), [4, 3, 5, 2, 1]);
    }
}
