//! Reads the tasks of the user from an OpenProject server (API v3), and sends the comments the user writes here. Nothing
//! else is ever changed on the server. Errors never hold the address, so that it cannot end up in the log.

use super::{Comment, Label, Task, text};
use crate::error::{AppError, AppResult};
use crate::i18n;
use reqwest::header::{ACCEPT, CONTENT_TYPE};
use reqwest::{Client, StatusCode, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Codes of the errors that the user can do something about.
pub const BAD_TOKEN: &str = "WORK_TOKEN";
pub const NO_ACCESS: &str = "WORK_ACCESS";
pub const BAD_ADDRESS: &str = "WORK_ADDRESS";
/// Nobody knows whether the comment arrived.
pub const UNSURE: &str = "WORK_UNSURE";

const TIMEOUT: Duration = Duration::from_secs(20);
const TOKEN_MAX: usize = 512;
const PAGE: &str = "100";
/// More open tasks than this many pages hold are left out.
const PAGES_MAX: usize = 5;
/// Open tasks that are assigned to the owner of the token, in every project.
const MINE: &str = r#"[{"assignee":{"operator":"=","values":["me"]}},{"status":{"operator":"o","values":[]}}]"#;
/// A fixed order, so that no task falls between two pages.
const ORDER: &str = r#"[["id","asc"]]"#;
/// Where the pages of OpenProject begin after its address, for an address copied from one of them.
const PAGES: [&str; 8] = [
    "projects",
    "work_packages",
    "wp",
    "api",
    "my",
    "users",
    "login",
    "notifications",
];

pub struct Tracker {
    client: Client,
    address: String,
    token: String,
    /// The server wants the token the way of an API key.
    as_key: AtomicBool,
}

impl Tracker {
    /// `address` comes from `address`.
    pub fn new(address: &str, token: &str) -> AppResult<Self> {
        let token = token.trim();
        if token.is_empty() || token.len() > TOKEN_MAX || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(bad_token());
        }
        let client = Client::builder()
            .timeout(TIMEOUT)
            // The token goes to the address of the user and nowhere else.
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("TinyWorld/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| AppError::internal(i18n::tf("errors.httpClient", &[("error", &e.without_url())])))?;
        Ok(Self {
            client,
            address: address.to_owned(),
            token: token.to_owned(),
            as_key: AtomicBool::new(false),
        })
    }

    /// The id of the user the token belongs to.
    pub async fn me(&self) -> AppResult<u64> {
        self.get("/api/v3/users/me", &[]).await?["id"].as_u64().ok_or_else(odd)
    }

    /// The open tasks of the user `me`. `before` is what was read last: comments are only asked for when a task changed.
    pub async fn tasks(&self, me: u64, before: &[Task]) -> AppResult<Vec<Task>> {
        let packages = self.packages().await?;
        let priorities = levels(self.get("/api/v3/priorities", &[]).await)?;
        let statuses = levels(self.get("/api/v3/statuses", &[]).await)?;
        let origin = self.origin();
        let mut tasks = Vec::with_capacity(packages.len());
        for package in packages {
            let mut task = package.task(&priorities, &statuses, &origin);
            let known = before.iter().find(|known| known.id == task.id);
            match known {
                Some(known) if !task.updated.is_empty() && known.updated == task.updated => {
                    task.comments.clone_from(&known.comments);
                    task.by_me = known.by_me;
                }
                _ => match self.comments(task.id, me).await {
                    Ok((comments, by_me)) => (task.comments, task.by_me) = (comments, by_me),
                    Err(e) if e.code == offline().code => return Err(e),
                    // Only this task is in trouble. It is asked again the next time.
                    Err(_) => {
                        task.updated.clear();
                        task.comments = known.map(|known| known.comments.clone()).unwrap_or_default();
                    }
                },
            }
            task.find_issues();
            tasks.push(task);
        }
        Ok(tasks)
    }

    async fn packages(&self) -> AppResult<Vec<Package>> {
        let mut found: Vec<Package> = Vec::new();
        let mut seen = HashSet::new();
        for page in 1..=PAGES_MAX {
            let query = [
                ("filters", MINE),
                ("sortBy", ORDER),
                ("pageSize", PAGE),
                ("offset", &page.to_string()),
            ];
            let body = self.get("/api/v3/work_packages", &query).await?;
            let part = elements(&body).ok_or_else(odd)?;
            for package in part {
                let package = Package::deserialize(package).map_err(|_| odd())?;
                if seen.insert(package.id) {
                    found.push(package);
                }
            }
            let total = body["total"].as_u64().unwrap_or(0);
            if part.is_empty() || found.len() as u64 >= total {
                break;
            }
        }
        Ok(found)
    }

    /// The comments on `task`, and whether the last change was made by the user `me`.
    async fn comments(&self, task: u64, me: u64) -> AppResult<(Vec<Comment>, bool)> {
        let path = format!("/api/v3/work_packages/{task}/activities");
        let activities = self.get(&path, &[]).await?;
        Ok((comments(&activities, me, &self.origin()), last_by(&activities, me)))
    }

    /// Writes `text` (Markdown) as a comment of the user on `task`. It is sent once and never again by itself. Returns the
    /// comment as the server keeps it, or `None` when its answer does not tell.
    pub async fn comment(&self, task: u64, me: u64, text: &str) -> AppResult<Option<Comment>> {
        let path = format!("/api/v3/work_packages/{task}/activities");
        let body = json!({ "comment": { "raw": with_breaks(text) } }).to_string();
        let (status, answer) = self.ask(&path, &[], Some(&body)).await?;
        match status.as_u16() {
            200..=299 => {}
            401 => return Err(bad_token()),
            403 | 404 => return Err(AppError::new(NO_ACCESS, i18n::t("errors.workReply"))),
            500.. => return Err(unsure()),
            _ => return Err(refusal(status).unwrap_or_else(odd)),
        }
        let activity: Option<Value> = serde_json::from_slice(&answer).ok();
        Ok(activity.and_then(|activity| comment(&activity, me, &self.origin())))
    }

    /// The server without the folder that OpenProject may be in: the links on its pages start there.
    fn origin(&self) -> String {
        Url::parse(&self.address).map_or_else(|_| self.address.clone(), |url| url.origin().ascii_serialization())
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> AppResult<Value> {
        let (status, body) = self.ask(path, query, None).await?;
        if let Some(e) = refusal(status) {
            return Err(e);
        }
        serde_json::from_slice(&body).map_err(|_| match body.trim_ascii_start().first() {
            Some(b'<') => bad_address(),
            _ => odd(),
        })
    }

    /// Asks for `path`, or sends `body` there. A request that was refused for the way the token came did nothing, so it is
    /// made again the other way.
    async fn ask(&self, path: &str, query: &[(&str, &str)], body: Option<&str>) -> AppResult<(StatusCode, Vec<u8>)> {
        let url = format!("{}{path}", self.address);
        let mut as_key = self.as_key.load(Ordering::Relaxed);
        let response = loop {
            let request = match body {
                Some(body) => (self.client.post(&url))
                    .header(CONTENT_TYPE, "application/json")
                    .body(body.to_owned()),
                None => self.client.get(&url),
            };
            let request = request
                .query(query)
                .header(ACCEPT, "application/hal+json, application/json");
            let request = match as_key {
                true => request.basic_auth("apikey", Some(&self.token)),
                false => request.bearer_auth(&self.token),
            };
            // Without an answer something that was sent may have arrived all the same.
            let response = request.send().await.map_err(|e| match body {
                Some(_) if !e.is_connect() => unsure(),
                _ => offline(),
            })?;
            if response.status() != StatusCode::UNAUTHORIZED || as_key {
                break response;
            }
            as_key = true;
        };
        let status = response.status();
        if status != StatusCode::UNAUTHORIZED {
            self.as_key.store(as_key, Ordering::Relaxed);
        }
        let answer = response.bytes().await;
        match body {
            // The status tells enough.
            Some(_) => Ok((status, answer.map(Vec::from).unwrap_or_default())),
            None => Ok((status, answer.map_err(|_| offline())?.into())),
        }
    }
}

/// `text` with its line breaks marked, which Markdown would take for spaces.
fn with_breaks(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
    let mut out = String::with_capacity(text.len());
    for (i, line) in lines.iter().enumerate() {
        out.push_str(line);
        if let Some(next) = lines.get(i + 1) {
            out.push_str(if line.is_empty() || next.is_empty() {
                "\n"
            } else {
                "  \n"
            });
        }
    }
    out
}

/// The address of the server from what the user typed or copied from the browser. Only HTTPS, except on this computer.
pub fn address(typed: &str) -> AppResult<String> {
    let typed = typed.trim();
    let typed = match typed.contains("://") {
        true => typed.to_owned(),
        false => format!("https://{typed}"),
    };
    let url = Url::parse(&typed).map_err(|_| bad_address())?;
    let host = url.host_str().ok_or_else(bad_address)?;
    let here = matches!(host, "localhost" | "127.0.0.1");
    if url.scheme() != "https" && !(url.scheme() == "http" && here) {
        return Err(bad_address());
    }
    let mut address = format!("{}://{host}", url.scheme());
    if let Some(port) = url.port() {
        address.push_str(&format!(":{port}"));
    }
    for part in url.path_segments().into_iter().flatten() {
        if part.is_empty() || PAGES.contains(&part) {
            break;
        }
        address.push('/');
        address.push_str(part);
    }
    Ok(address)
}

/// Why the server did not answer the question, `None` when it did.
fn refusal(status: StatusCode) -> Option<AppError> {
    match status.as_u16() {
        200..=299 => None,
        401 => Some(bad_token()),
        403 => Some(AppError::new(NO_ACCESS, i18n::t("errors.workAccess"))),
        300..=399 | 404 => Some(bad_address()),
        code => Some(AppError::unavailable(i18n::tf(
            "errors.workFailed",
            &[("status", &code)],
        ))),
    }
}

fn offline() -> AppError {
    AppError::offline(i18n::t("errors.workOffline"))
}

fn unsure() -> AppError {
    AppError::new(UNSURE, i18n::t("errors.workUnsure"))
}

pub fn bad_token() -> AppError {
    AppError::new(BAD_TOKEN, i18n::t("errors.workToken"))
}

fn bad_address() -> AppError {
    AppError::new(BAD_ADDRESS, i18n::t("errors.workAddress"))
}

fn odd() -> AppError {
    AppError::internal(i18n::t("errors.workOdd"))
}

fn elements(body: &Value) -> Option<&Vec<Value>> {
    body.pointer("/_embedded/elements")?.as_array()
}

/// A priority or a status as the admin of the server set it up.
struct Level {
    name: String,
    color: Option<String>,
    /// Priorities go up from the least urgent.
    position: u32,
}

/// The levels in `answer`. Tasks are fine without them when the user may not see them.
fn levels(answer: AppResult<Value>) -> AppResult<Vec<Level>> {
    let body = match answer {
        Ok(body) => body,
        Err(e) if e.code == NO_ACCESS || e.code == BAD_ADDRESS => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let level = |level: &Value| {
        Some(Level {
            name: level["name"].as_str()?.to_owned(),
            color: level["color"]
                .as_str()
                .filter(|color| is_color(color))
                .map(str::to_ascii_lowercase),
            position: level["position"]
                .as_u64()
                .and_then(|p| u32::try_from(p).ok())
                .unwrap_or(0),
        })
    };
    Ok(elements(&body).into_iter().flatten().filter_map(level).collect())
}

fn is_color(color: &str) -> bool {
    (color.strip_prefix('#')).is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A task as the server tells it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Package {
    id: u64,
    subject: String,
    #[serde(default)]
    description: Option<Words>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(rename = "_links")]
    links: Links,
}

#[derive(Deserialize)]
struct Words {
    #[serde(default)]
    raw: Option<String>,
}

#[derive(Deserialize)]
struct Links {
    #[serde(default)]
    status: Link,
    #[serde(default)]
    priority: Link,
    #[serde(default)]
    project: Link,
}

#[derive(Default, Deserialize)]
struct Link {
    #[serde(default)]
    title: Option<String>,
}

impl Link {
    fn label(self, levels: &[Level]) -> (Label, u32) {
        let name = self.title.unwrap_or_default();
        let level = levels.iter().find(|level| level.name == name);
        let color = level.and_then(|level| level.color.clone());
        (Label { name, color }, level.map_or(0, |level| level.position))
    }
}

impl Package {
    /// Without the comments, which the server tells apart.
    fn task(self, priorities: &[Level], statuses: &[Level], origin: &str) -> Task {
        let (priority, urgency) = self.links.priority.label(priorities);
        Task {
            id: self.id,
            title: self.subject.trim().to_owned(),
            project: self.links.project.title.unwrap_or_default(),
            status: self.links.status.label(statuses).0,
            priority,
            urgency,
            text: text::clean(
                &self.description.and_then(|words| words.raw).unwrap_or_default(),
                origin,
            ),
            comments: Vec::new(),
            issues: Vec::new(),
            updated: self.updated_at.unwrap_or_default(),
            by_me: false,
        }
    }
}

/// The comments among the activities of a task, the oldest first. Who wrote them is only kept as `mine`.
fn comments(activities: &Value, me: u64, origin: &str) -> Vec<Comment> {
    let found = elements(activities).into_iter().flatten();
    found.filter_map(|activity| comment(activity, me, origin)).collect()
}

/// The comment in `activity`, if there is one.
fn comment(activity: &Value, me: u64, origin: &str) -> Option<Comment> {
    let text = text::clean(activity.pointer("/comment/raw")?.as_str()?, origin);
    (!text.is_empty()).then(|| Comment {
        id: activity["id"].as_u64().unwrap_or(0),
        at: activity["createdAt"].as_str().unwrap_or_default().to_owned(),
        mine: author(activity) == Some(me),
        text,
    })
}

/// Whether the last of the activities is one of `me`.
fn last_by(activities: &Value, me: u64) -> bool {
    let last = elements(activities)
        .into_iter()
        .flatten()
        .max_by_key(|activity| activity["id"].as_u64());
    last.and_then(author) == Some(me)
}

/// The id of the user an activity is by.
fn author(activity: &Value) -> Option<u64> {
    user_id(activity.pointer("/_links/user/href")?.as_str()?)
}

/// `/api/v3/users/9` is user 9.
fn user_id(link: &str) -> Option<u64> {
    link.rsplit_once("/users/")?.1.parse().ok()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::{Arc, Mutex};

    /// A server on this computer that gives `answer` the path and the way the token came, and sends the status and the
    /// body it returns. Remembers the paths. For what is sent to it the path is `POST <path> <body>`.
    pub fn serve(answer: impl Fn(&str, &str) -> (u16, String) + Send + 'static) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let head: Vec<String> = (reader.by_ref().lines())
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .collect();
                let Some(first) = head.first() else { continue };
                let header = |name: &str| {
                    let of = |line: &String| {
                        let (found, value) = line.split_once(": ")?;
                        found.eq_ignore_ascii_case(name).then(|| value.to_owned())
                    };
                    head.iter().find_map(of)
                };
                let mut path = first.split(' ').nth(1).unwrap().to_owned();
                if first.starts_with("POST") {
                    assert_eq!(header("content-type").unwrap(), "application/json");
                    let mut sent = vec![0; header("content-length").unwrap().parse().unwrap()];
                    reader.read_exact(&mut sent).unwrap();
                    path = format!("POST {path} {}", String::from_utf8(sent).unwrap());
                }
                let (status, body) = answer(&path, &header("authorization").unwrap_or_default());
                log.lock().unwrap().push(path);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nLocation: https://elsewhere.example/\r\nContent-Length: {}\r\n\
                     Connection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (address, asked)
    }

    pub fn package(id: u64, priority: &str, updated: &str) -> Value {
        json!({
            "id": id, "subject": format!(" Task {id} "), "updatedAt": updated,
            "description": {"format": "markdown", "raw": "one<br>two https://github.com/acme/web/issues/88"},
            "_links": {"status": {"title": "New"}, "priority": {"title": priority}, "project": {"title": "Web"}},
        })
    }

    pub fn list(elements: &[Value], total: usize) -> String {
        json!({"total": total, "_embedded": {"elements": elements}}).to_string()
    }

    pub fn activities() -> String {
        let elements = json!([
            {"id": 1, "createdAt": "2027-01-01T01:00:00Z", "comment": {"raw": ""}},
            {"id": 2, "createdAt": "2027-01-01T02:00:00Z", "comment": {"raw": " Lỗi khi lưu "},
             "_links": {"user": {"href": "/api/v3/users/9", "title": "Somebody"}}},
            {"id": 3, "createdAt": "2027-01-01T03:00:00Z", "comment": {"raw": "fixed"},
             "_links": {"user": {"href": "/api/v3/users/7", "title": "Me"}}},
            {"id": 4, "createdAt": "2027-01-01T04:00:00Z", "comment": {"raw": "by the system"}},
        ]);
        list(elements.as_array().unwrap(), 4)
    }

    fn levels_body() -> String {
        let levels = json!([
            {"name": "Low", "position": 1, "color": "red"},
            {"name": "High", "position": 3, "color": "#FF922B"},
            {"name": "New", "position": 1, "color": "#1A67A3"},
        ]);
        list(levels.as_array().unwrap(), 3)
    }

    #[tokio::test]
    async fn a_comment_is_sent_once_and_told_as_the_server_keeps_it() {
        let (address, asked) = serve(|path, token| match path {
            _ if token != "Basic YXBpa2V5OnQwa2Vu" => (401, "{}".into()),
            path if path.contains("/12/") => (403, "{}".into()),
            path if path.contains("/13/") => (502, "<html>".into()),
            path if path.contains("/14/") => (201, String::new()),
            _ => {
                let activity = json!({
                    "id": 5, "createdAt": "2027-01-05T02:00:00Z", "comment": {"raw": "Xong  \nnhé"},
                    "_links": {"user": {"href": "/api/v3/users/7"}},
                });
                (201, activity.to_string())
            }
        });
        let tracker = Tracker::new(&address, "t0ken").unwrap();
        let sent = tracker.comment(11, 7, "Xong\nnhé").await.unwrap().unwrap();
        assert_eq!((sent.id, sent.mine), (5, true));
        let wanted = r#"POST /api/v3/work_packages/11/activities {"comment":{"raw":"Xong  \nnhé"}}"#;
        assert_eq!(*asked.lock().unwrap(), [wanted, wanted], "refused the first time");
        assert_eq!(tracker.comment(12, 7, "a").await.unwrap_err().code, NO_ACCESS);
        assert_eq!(tracker.comment(13, 7, "a").await.unwrap_err().code, UNSURE);
        assert_eq!(tracker.comment(14, 7, "a").await.unwrap(), None, "sent, but not told");
        assert_eq!(asked.lock().unwrap().len(), 5);
        let nobody = Tracker::new("http://127.0.0.1:1", "t0ken").unwrap();
        let offline = nobody.comment(11, 7, "a").await.unwrap_err();
        assert_eq!(offline.code, super::offline().code, "it never left");
    }

    #[test]
    fn line_breaks_are_kept() {
        assert_eq!(with_breaks("a\r\nb \n\nc\n- d"), "a  \nb\n\nc  \n- d");
        assert_eq!(with_breaks("a"), "a");
    }

    #[test]
    fn an_address_may_be_copied_from_any_page() {
        for (typed, wanted) in [
            (" https://op.example.com/ ", "https://op.example.com"),
            ("op.example.com", "https://op.example.com"),
            (
                "https://op.example.com/projects/a/work_packages/12/activity?x=1#y",
                "https://op.example.com",
            ),
            (
                "https://op.example.com:8443/tracker/my/page",
                "https://op.example.com:8443/tracker",
            ),
            ("https://me:secret@op.example.com/", "https://op.example.com"),
            ("http://localhost:8080/login", "http://localhost:8080"),
        ] {
            assert_eq!(address(typed).unwrap(), wanted);
        }
        for bad in [
            "",
            "https://",
            "http://op.example.com",
            "ftp://op.example.com",
            "a b",
            "file:///c:/x",
        ] {
            assert_eq!(address(bad).unwrap_err().code, BAD_ADDRESS, "{bad}");
        }
    }

    #[test]
    fn a_token_that_cannot_be_sent_is_refused() {
        for bad in ["", "  ", "a b", "a\nb", "mã", &"x".repeat(TOKEN_MAX + 1)] {
            assert_eq!(
                Tracker::new("https://op.example.com", bad).err().unwrap().code,
                BAD_TOKEN
            );
        }
    }

    #[tokio::test]
    async fn tasks_come_with_levels_comments_and_issues() {
        let (address, asked) = serve(|path, token| {
            // This server knows API keys only: "apikey:t0ken".
            if token != "Basic YXBpa2V5OnQwa2Vu" {
                return (401, "{}".into());
            }
            (
                200,
                match path.split('?').next().unwrap() {
                    "/api/v3/users/me" => r#"{"id":7}"#.into(),
                    "/api/v3/priorities" | "/api/v3/statuses" => levels_body(),
                    "/api/v3/work_packages" if path.ends_with("offset=1") => list(&[package(11, "High", "a")], 2),
                    "/api/v3/work_packages" => list(&[package(11, "High", "a"), package(12, "Odd", "b")], 2),
                    _ => activities(),
                },
            )
        });
        let tracker = Tracker::new(&address, " t0ken ").unwrap();
        assert_eq!(tracker.me().await.unwrap(), 7);
        let tasks = tracker.tasks(7, &[]).await.unwrap();
        assert_eq!(tasks.iter().map(|task| task.id).collect::<Vec<_>>(), [11, 12]);
        let task = &tasks[0];
        assert_eq!((task.title.as_str(), task.project.as_str()), ("Task 11", "Web"));
        assert_eq!(task.text, "one\ntwo https://github.com/acme/web/issues/88");
        assert_eq!((task.issues.len(), task.issues[0].number), (1, 88));
        assert_eq!((task.priority.color.as_deref(), task.urgency), (Some("#ff922b"), 3));
        assert_eq!(task.status.color.as_deref(), Some("#1a67a3"));
        assert_eq!((tasks[1].priority.color.as_deref(), tasks[1].urgency), (None, 0));
        let comments: Vec<_> = task.comments.iter().map(|c| (c.id, c.mine, c.text.as_str())).collect();
        assert_eq!(
            comments,
            [
                (2, false, "Lỗi khi lưu"),
                (3, true, "fixed"),
                (4, false, "by the system")
            ]
        );
        let saved = serde_json::to_string(&tasks).unwrap();
        assert!(!saved.contains("Somebody"), "names are not kept");

        // Nothing changed but the second task: only its comments are asked for again.
        asked.lock().unwrap().clear();
        let mut before = tasks.clone();
        before[1].updated = "older".into();
        assert_eq!(tracker.tasks(7, &before).await.unwrap(), tasks);
        let asked = asked.lock().unwrap();
        let comments: Vec<_> = asked.iter().filter(|path| path.contains("activities")).collect();
        assert_eq!(comments, ["/api/v3/work_packages/12/activities"]);
    }

    #[tokio::test]
    async fn trouble_with_one_task_keeps_its_comments_and_asks_again() {
        let (address, _) = serve(|path, _| match path.split('?').next().unwrap() {
            "/api/v3/work_packages" => (200, list(&[package(11, "High", "new")], 1)),
            "/api/v3/priorities" => (403, "{}".into()),
            "/api/v3/statuses" => (404, "{}".into()),
            _ => (500, "{}".into()),
        });
        let tracker = Tracker::new(&address, "t").unwrap();
        let mut before = tracker.tasks(7, &[]).await.unwrap();
        assert!(before[0].comments.is_empty() && before[0].priority.color.is_none());
        before[0].comments = comments(&serde_json::from_str(&activities()).unwrap(), 7, "");
        let after = tracker.tasks(7, &before).await.unwrap();
        assert_eq!(after[0].comments.len(), 3);
        assert_eq!(after[0].updated, "");
    }

    #[tokio::test]
    async fn refusals_say_what_is_wrong_without_the_address() {
        for (status, body, code) in [
            (401, "{}", BAD_TOKEN),
            (403, "{}", NO_ACCESS),
            (404, "{}", BAD_ADDRESS),
            (302, "", BAD_ADDRESS),
            (200, " <!DOCTYPE html>", BAD_ADDRESS),
            (200, "[]", "INTERNAL"),
            (200, "cut {", "INTERNAL"),
            (429, "{}", "UNAVAILABLE"),
            (502, "<html>", "UNAVAILABLE"),
        ] {
            let (address, _) = serve(move |_, _| (status, body.into()));
            let e = Tracker::new(&address, "t").unwrap().me().await.unwrap_err();
            assert_eq!(e.code, code, "{status} {body}");
            assert!(!e.message.contains("127.0.0.1"), "{e}");
        }
        // Nobody listens there.
        let closed = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let e = Tracker::new(&format!("http://{closed}"), "t")
            .unwrap()
            .me()
            .await
            .unwrap_err();
        assert_eq!(e.code, "OFFLINE");
        assert!(!e.message.contains("127.0.0.1"), "{e}");
    }

    #[test]
    fn users_are_known_by_the_end_of_their_link() {
        assert_eq!(user_id("/api/v3/users/9"), Some(9));
        assert_eq!(user_id("https://op.example.com/api/v3/users/12"), Some(12));
        assert_eq!(user_id("/api/v3/users/me"), None);
        assert_eq!(user_id("/api/v3/groups/3"), None);
    }
}
