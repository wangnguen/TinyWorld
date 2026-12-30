//! Reads the tasks of the user from an OpenProject server (API v3), and sends what the user does here: a comment with its
//! pictures, or another status. Nothing else is ever changed on the server. Errors never hold the address, so that it
//! cannot end up in the log.

use super::{Choice, Comment, Label, Task, text};
use crate::error::{AppError, AppResult};
use crate::i18n;
use reqwest::header::{ACCEPT, CONTENT_TYPE, LOCATION};
use reqwest::{Client, Response, StatusCode, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

/// Codes of the errors that the user can do something about.
pub const BAD_TOKEN: &str = "WORK_TOKEN";
pub const NO_ACCESS: &str = "WORK_ACCESS";
pub const BAD_ADDRESS: &str = "WORK_ADDRESS";
/// Nobody knows whether what was sent arrived.
pub const UNSURE: &str = "WORK_UNSURE";
/// Somebody else was faster.
pub const CHANGED: &str = "WORK_CHANGED";
/// The rules of the server do not allow it.
pub const REFUSED: &str = "WORK_REFUSED";

const TIMEOUT: Duration = Duration::from_secs(20);
const TOKEN_MAX: usize = 512;
const PAGE: &str = "100";
/// More open tasks than this many pages hold are left out.
const PAGES_MAX: usize = 5;
/// The comments of up to this many tasks are read every time. The server does not mark a task as changed when a comment on
/// it is edited or deleted.
const ALWAYS_MAX: usize = 40;
/// The longest reason of the server that is shown.
const REASON_MAX: usize = 300;
/// More than any answer needs. The address can be anything the user typed.
const ANSWER_MAX: usize = 32 * 1024 * 1024;
/// How the errors of every OpenProject begin.
const OURS: &str = "urn:openproject-org:api:v3:";
/// Between the parts of an upload.
const BOUNDARY: &str = "----TinyWorld7d1c5b0e94f24a6fb3a8";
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

/// How the server is asked.
enum Ask<'a> {
    Read,
    /// Reads something that is not JSON.
    File,
    /// Sends JSON.
    Post(&'a str),
    Patch(&'a str),
    /// Sends the parts of a form, with `BOUNDARY` between them.
    Upload(&'a [u8]),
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

    /// Whether an OpenProject answers there, asked without the token: a mistyped address must not get it.
    pub async fn check(&self) -> AppResult<()> {
        let url = format!("{}/api/v3", self.address);
        let response = self.client.get(url).send().await.map_err(|_| offline())?;
        let answer: Value = serde_json::from_slice(&whole(response).await?).unwrap_or_default();
        let refused = answer["errorIdentifier"]
            .as_str()
            .is_some_and(|id| id.starts_with(OURS));
        match refused || answer["_type"] == "Root" {
            true => Ok(()),
            false => Err(bad_address()),
        }
    }

    /// The id of the user the token belongs to.
    pub async fn me(&self) -> AppResult<u64> {
        self.get("/api/v3/users/me", &[]).await?["id"].as_u64().ok_or_else(odd)
    }

    /// The open tasks of the user `me`. `before` is what was read last: with many tasks, comments are only asked for when a
    /// task changed.
    pub async fn tasks(&self, me: u64, before: &[Task]) -> AppResult<Vec<Task>> {
        let (packages, priorities, statuses) = tokio::try_join!(
            self.packages(),
            async { levels(self.get("/api/v3/priorities", &[]).await) },
            async { levels(self.get("/api/v3/statuses", &[]).await) },
        )?;
        let origin = self.origin();
        let many = packages.len() > ALWAYS_MAX;
        let known = |task: &Task| before.iter().find(|known| known.id == task.id);
        let mut tasks: Vec<Task> = (packages.into_iter())
            .map(|package| package.task(&priorities, &statuses, &origin))
            .collect();
        let changed = |task: &&Task| {
            let same = |known: &Task| !task.updated.is_empty() && known.updated == task.updated;
            !many || !known(task).is_some_and(same)
        };
        let wanted: Vec<u64> = tasks.iter().filter(changed).map(|task| task.id).collect();
        let mut read = self.comments_on(&wanted, me).await?;
        for task in &mut tasks {
            let known = known(task);
            match read.remove(&task.id) {
                Some(Ok((comments, by_me))) => (task.comments, task.by_me) = (comments, by_me),
                // Only this task is in trouble. It is asked again the next time.
                Some(Err(_)) => {
                    task.updated.clear();
                    task.comments = known.map(|known| known.comments.clone()).unwrap_or_default();
                }
                None => {
                    if let Some(known) = known {
                        task.comments.clone_from(&known.comments);
                        task.by_me = known.by_me;
                    }
                }
            }
            task.find_issues();
        }
        Ok(tasks)
    }

    /// What `comments` returns for each of `tasks`, asked for four at a time. The server takes a while for each.
    async fn comments_on(&self, tasks: &[u64], me: u64) -> AppResult<HashMap<u64, AppResult<(Vec<Comment>, bool)>>> {
        let next = AtomicUsize::new(0);
        let some = || async {
            let mut read = Vec::new();
            while let Some(&task) = tasks.get(next.fetch_add(1, Ordering::Relaxed)) {
                let comments = self.comments(task, me).await;
                if let Err(e) = &comments
                    && e.code == offline().code
                {
                    return Err(offline());
                }
                read.push((task, comments));
            }
            Ok(read)
        };
        let (a, b, c, d) = tokio::try_join!(some(), some(), some(), some())?;
        Ok([a, b, c, d].into_iter().flatten().collect())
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
    pub async fn comments(&self, task: u64, me: u64) -> AppResult<(Vec<Comment>, bool)> {
        let path = format!("/api/v3/work_packages/{task}/activities");
        let activities = self.get(&path, &[]).await?;
        Ok((comments(&activities, me, &self.origin()), last_by(&activities, me)))
    }

    /// Writes `text` (Markdown) as a comment of the user on `task`. It is sent once and never again by itself. Returns the
    /// comment as the server keeps it, or `None` when its answer does not tell.
    pub async fn comment(&self, task: u64, me: u64, text: &str) -> AppResult<Option<Comment>> {
        let path = format!("/api/v3/work_packages/{task}/activities");
        let body = json!({ "comment": { "raw": text } }).to_string();
        let (status, answer) = self.ask(&path, &[], Ask::Post(&body)).await?;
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

    /// Adds the picture `png` to `task`, for a comment that shows it. Returns its path on the server.
    pub async fn picture(&self, task: u64, png: &[u8]) -> AppResult<String> {
        // Finds out how the server wants the token, so that a large picture is not sent twice.
        self.me().await?;
        let path = format!("/api/v3/work_packages/{task}/attachments");
        let (status, answer) = self.ask(&path, &[], Ask::Upload(&upload("image.png", png))).await?;
        match status.as_u16() {
            200..=299 => {}
            401 => return Err(bad_token()),
            403 | 404 => return Err(AppError::new(NO_ACCESS, i18n::t("errors.workPicture"))),
            500.. => return Err(unsure()),
            _ => return Err(refused(status, &answer)),
        }
        let picture: Value = serde_json::from_slice(&answer).map_err(|_| odd())?;
        let id = picture["id"].as_u64().ok_or_else(odd)?;
        Ok(format!("{}/api/v3/attachments/{id}/content", self.folder()))
    }

    /// The picture at `url` in a text, if it was added to a task on this server. Nothing else is asked for.
    pub async fn file(&self, url: &str) -> AppResult<Vec<u8>> {
        let id = self.attachment(url).ok_or_else(odd)?;
        let path = format!("/api/v3/attachments/{id}/content");
        let mut response = self.send(&path, &[], &Ask::File).await?;
        if response.status().is_redirection() {
            // The server keeps its files somewhere else, at an address that opens by itself: the token stays here.
            let here = Url::parse(&self.address).map_err(|_| bad_address())?;
            let to = response.headers().get(LOCATION).and_then(|to| to.to_str().ok());
            let to = to.and_then(|to| here.join(to).ok()).ok_or_else(odd)?;
            if to.scheme() != "https" && to.scheme() != here.scheme() {
                return Err(odd());
            }
            response = self.client.get(to).send().await.map_err(|_| offline())?;
        }
        match refusal(response.status()) {
            Some(e) => Err(e),
            None => whole(response).await,
        }
    }

    /// The number of the attachment that `url` leads to. Its page has an address of its own beside the one of the API.
    fn attachment(&self, url: &str) -> Option<u64> {
        let path = url.strip_prefix(&self.address)?;
        let rest = ["/api/v3/attachments/", "/attachments/"].into_iter();
        let rest = rest.filter_map(|start| path.strip_prefix(start)).next()?;
        rest.split(['/', '?', '#']).next()?.parse().ok()
    }

    /// What the status of `task` can be changed to, and the one it has. `version` is the one that was read last: when the
    /// task changed since then, the server is asked for the new one first.
    pub async fn statuses(&self, task: u64, version: u64) -> AppResult<Vec<Choice>> {
        let (mut status, mut answer) = self.form(task, version).await?;
        if status == StatusCode::CONFLICT {
            let (version, _) = self.now(task).await?;
            (status, answer) = self.form(task, version).await?;
        }
        match status.as_u16() {
            403 | 404 => return Err(no_status()),
            409 => return Err(changed()),
            _ => {}
        }
        if let Some(e) = refusal(status) {
            return Err(e);
        }
        let form: Value = serde_json::from_slice(&answer).map_err(|_| odd())?;
        let field = form.pointer("/_embedded/schema/status").ok_or_else(odd)?;
        let allowed = field.pointer("/_embedded/allowedValues").and_then(Value::as_array);
        let mut found: Vec<(u64, Choice)> = (allowed.into_iter().flatten())
            .filter(|_| field["writable"] != false)
            .filter_map(|status| {
                let choice = Choice {
                    id: status["id"].as_u64()?,
                    label: Label {
                        name: status["name"].as_str()?.to_owned(),
                        color: color(status),
                    },
                    closed: status["isClosed"] == true,
                };
                Some((status["position"].as_u64().unwrap_or(u64::MAX), choice))
            })
            .collect();
        found.sort_by_key(|(position, _)| *position);
        Ok(found.into_iter().map(|(_, choice)| choice).collect())
    }

    /// Asks what could be changed in `task`. That changes nothing itself.
    async fn form(&self, task: u64, version: u64) -> AppResult<(StatusCode, Vec<u8>)> {
        let path = format!("/api/v3/work_packages/{task}/form");
        let body = json!({ "lockVersion": version }).to_string();
        let asked = self.ask(&path, &[], Ask::Post(&body)).await;
        asked.map_err(|e| if e.code == UNSURE { offline() } else { e })
    }

    /// The version of `task` on the server and the name of its status.
    pub async fn now(&self, task: u64) -> AppResult<(u64, String)> {
        let gone = |e: AppError| if e.code == BAD_ADDRESS { no_status() } else { e };
        let path = format!("/api/v3/work_packages/{task}");
        let package = Package::deserialize(self.get(&path, &[]).await.map_err(gone)?).map_err(|_| odd())?;
        Ok((package.lock_version, package.links.status.title.unwrap_or_default()))
    }

    /// Gives `task` the status `status`, once and never again by itself. The server refuses with `CHANGED` when the task is
    /// not the `version` any more. Returns the status and the version it has now, or `None` when the answer does not tell.
    pub async fn set_status(&self, task: u64, version: u64, status: u64) -> AppResult<Option<(Label, u64)>> {
        let href = format!("{}/api/v3/statuses/{status}", self.folder());
        let body = json!({ "lockVersion": version, "_links": { "status": { "href": href } } }).to_string();
        let path = format!("/api/v3/work_packages/{task}");
        let (code, answer) = self.ask(&path, &[], Ask::Patch(&body)).await?;
        match code.as_u16() {
            200..=299 => {}
            401 => return Err(bad_token()),
            403 | 404 => return Err(no_status()),
            409 => return Err(changed()),
            500.. => return Err(unsure()),
            _ => return Err(refused(code, &answer)),
        }
        let package: Value = serde_json::from_slice(&answer).unwrap_or_default();
        let name = package.pointer("/_links/status/title").and_then(Value::as_str);
        Ok(name.map(|name| {
            let label = Label {
                name: name.to_owned(),
                color: package.pointer("/_embedded/status").and_then(color),
            };
            (label, package["lockVersion"].as_u64().unwrap_or(0))
        }))
    }

    /// The server without the folder that OpenProject may be in: the links on its pages start there.
    fn origin(&self) -> String {
        Url::parse(&self.address).map_or_else(|_| self.address.clone(), |url| url.origin().ascii_serialization())
    }

    /// The folder that OpenProject is in, empty without one.
    fn folder(&self) -> String {
        Url::parse(&self.address).map_or_else(|_| String::new(), |url| url.path().trim_end_matches('/').to_owned())
    }

    async fn get(&self, path: &str, query: &[(&str, &str)]) -> AppResult<Value> {
        let (status, body) = self.ask(path, query, Ask::Read).await?;
        if let Some(e) = refusal(status) {
            return Err(e);
        }
        serde_json::from_slice(&body).map_err(|_| match body.trim_ascii_start().first() {
            Some(b'<') => bad_address(),
            _ => odd(),
        })
    }

    /// Asks for `path`, or sends something there, and reads the answer.
    async fn ask(&self, path: &str, query: &[(&str, &str)], ask: Ask<'_>) -> AppResult<(StatusCode, Vec<u8>)> {
        let response = self.send(path, query, &ask).await?;
        let status = response.status();
        let answer = whole(response).await;
        match ask {
            Ask::Read | Ask::File => Ok((status, answer?)),
            // The status tells enough.
            _ => Ok((status, answer.unwrap_or_default())),
        }
    }

    /// A request that was refused for the way the token came did nothing, so it is made again the other way.
    async fn send(&self, path: &str, query: &[(&str, &str)], ask: &Ask<'_>) -> AppResult<Response> {
        let url = format!("{}{path}", self.address);
        let mut as_key = self.as_key.load(Ordering::Relaxed);
        let response = loop {
            let json = "application/json";
            let request = match ask {
                Ask::Read | Ask::File => self.client.get(&url),
                Ask::Post(body) => (self.client.post(&url).header(CONTENT_TYPE, json)).body((*body).to_owned()),
                Ask::Patch(body) => (self.client.patch(&url).header(CONTENT_TYPE, json)).body((*body).to_owned()),
                Ask::Upload(parts) => (self.client.post(&url))
                    .header(CONTENT_TYPE, format!("multipart/form-data; boundary={BOUNDARY}"))
                    .body((*parts).to_owned()),
            };
            let wanted = match ask {
                Ask::File => "*/*",
                _ => "application/hal+json, application/json",
            };
            let request = request.query(query).header(ACCEPT, wanted);
            let request = match as_key {
                true => request.basic_auth("apikey", Some(&self.token)),
                false => request.bearer_auth(&self.token),
            };
            // Without an answer something that was sent may have arrived all the same.
            let response = request.send().await.map_err(|e| match ask {
                Ask::Read | Ask::File => offline(),
                _ if e.is_connect() => offline(),
                _ => unsure(),
            })?;
            if response.status() != StatusCode::UNAUTHORIZED || as_key {
                break response;
            }
            as_key = true;
        };
        if response.status() != StatusCode::UNAUTHORIZED {
            self.as_key.store(as_key, Ordering::Relaxed);
        }
        Ok(response)
    }

    /// `text` the way it comes back from the server, to find it among the comments again.
    pub fn told(&self, text: &str) -> String {
        text::clean(text, &self.origin())
    }
}

/// All that the server sends, up to `ANSWER_MAX`.
async fn whole(mut response: Response) -> AppResult<Vec<u8>> {
    let mut answer = Vec::new();
    while let Some(part) = response.chunk().await.map_err(|_| offline())? {
        if answer.len() + part.len() > ANSWER_MAX {
            return Err(odd());
        }
        answer.extend_from_slice(&part);
    }
    Ok(answer)
}

/// The form that uploads the file `name`. OpenProject wants the name first, as JSON.
fn upload(name: &str, data: &[u8]) -> Vec<u8> {
    let head = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"metadata\"\r\nContent-Type: application/json\r\n\r\n{}\r\n\
         --{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: image/png\r\n\r\n",
        json!({ "fileName": name })
    );
    [head.as_bytes(), data, format!("\r\n--{BOUNDARY}--\r\n").as_bytes()].concat()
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

/// The server understood but does not want to, and says why. That is only shown to the user and never logged.
fn refused(status: StatusCode, answer: &[u8]) -> AppError {
    let body: Value = serde_json::from_slice(answer).unwrap_or_default();
    let reasons: Vec<&str> = match body.pointer("/_embedded/errors").and_then(Value::as_array) {
        Some(several) => several.iter().filter_map(|e| e["message"].as_str()).collect(),
        None => body["message"].as_str().into_iter().collect(),
    };
    let reason: String = reasons.join(" ").trim().chars().take(REASON_MAX).collect();
    if reason.is_empty() {
        return refusal(status).unwrap_or_else(odd);
    }
    AppError::new(REFUSED, i18n::tf("errors.workRefused", &[("reason", &reason)]))
}

fn no_status() -> AppError {
    AppError::new(NO_ACCESS, i18n::t("errors.workStatus"))
}

pub fn changed() -> AppError {
    AppError::new(CHANGED, i18n::t("errors.workChanged"))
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
            color: color(level),
            position: level["position"]
                .as_u64()
                .and_then(|p| u32::try_from(p).ok())
                .unwrap_or(0),
        })
    };
    Ok(elements(&body).into_iter().flatten().filter_map(level).collect())
}

/// The color of a priority or a status.
fn color(level: &Value) -> Option<String> {
    let color = level["color"].as_str()?;
    let hex = color.strip_prefix('#')?;
    let good = hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit());
    good.then(|| color.to_ascii_lowercase())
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
    #[serde(default)]
    lock_version: u64,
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
            version: self.lock_version,
            by_me: false,
        }
    }
}

/// The comments among the activities of a task, the oldest first. Who wrote them is only kept as `mine`.
fn comments(activities: &Value, me: u64, origin: &str) -> Vec<Comment> {
    let found = elements(activities).into_iter().flatten().enumerate();
    found
        .filter_map(|(i, activity)| {
            let mut comment = comment(activity, me, origin)?;
            if comment.anchor.is_empty() {
                // An older server counts all activities of the task.
                comment.anchor = format!("activity-{}", i + 1);
            }
            Some(comment)
        })
        .collect()
}

/// The comment in `activity`, if there is one. Servers since 16.1 tell whether it is `internal`, and those find a comment by
/// its id. Before that its place among all activities is needed, which a single one does not tell.
fn comment(activity: &Value, me: u64, origin: &str) -> Option<Comment> {
    let text = text::clean(activity.pointer("/comment/raw")?.as_str()?, origin);
    (!text.is_empty()).then(|| Comment {
        id: activity["id"].as_u64().unwrap_or(0),
        at: activity["createdAt"].as_str().unwrap_or_default().to_owned(),
        mine: author(activity) == Some(me),
        anchor: match (activity.get("internal"), activity["id"].as_u64()) {
            (Some(_), Some(id)) => format!("comment-{id}"),
            _ => String::new(),
        },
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
    use std::net::{Ipv4Addr, TcpListener, TcpStream};
    use std::sync::{Arc, Condvar, Mutex};

    /// A server on this computer that gives `answer` the path and the way the token came, and sends the status and the
    /// body it returns. Remembers the paths. For what is sent to it the path is `POST <path> <body>` or `PATCH …`.
    pub fn serve(
        answer: impl Fn(&str, &str) -> (u16, String) + Send + Sync + 'static,
    ) -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (log, answer) = (asked.clone(), Arc::new(answer));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (stream, log, answer) = (stream.unwrap(), log.clone(), answer.clone());
                std::thread::spawn(move || serve_one(stream, &log, &*answer));
            }
        });
        (address, asked)
    }

    fn serve_one(mut stream: TcpStream, log: &Mutex<Vec<String>>, answer: &dyn Fn(&str, &str) -> (u16, String)) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let head: Vec<String> = (reader.by_ref().lines())
            .map_while(Result::ok)
            .take_while(|line| !line.is_empty())
            .collect();
        let Some(first) = head.first() else { return };
        let header = |name: &str| {
            let of = |line: &String| {
                let (found, value) = line.split_once(": ")?;
                found.eq_ignore_ascii_case(name).then(|| value.to_owned())
            };
            head.iter().find_map(of)
        };
        let mut path = first.split(' ').nth(1).unwrap().to_owned();
        let method = first.split(' ').next().unwrap();
        if method != "GET" {
            let kind = header("content-type").unwrap();
            assert!(kind == "application/json" || kind == format!("multipart/form-data; boundary={BOUNDARY}"));
            let mut sent = vec![0; header("content-length").unwrap().parse().unwrap()];
            reader.read_exact(&mut sent).unwrap();
            path = format!("{method} {path} {}", String::from_utf8_lossy(&sent));
        }
        let token = header("authorization").unwrap_or_default();
        let (status, body) = match path.as_str() {
            // What every OpenProject tells somebody without a token (`Tracker::check`).
            "/api/v3" if token.is_empty() => (401, format!(r#"{{"errorIdentifier":"{OURS}errors:Unauthenticated"}}"#)),
            path => {
                log.lock().unwrap().push(path.to_owned());
                answer(path, &token)
            }
        };
        // A redirect leads to what it has for a body.
        let to = match body.starts_with("http") {
            true => &body,
            false => "https://elsewhere.example/",
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {status} X\r\nLocation: {to}\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        );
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

    #[test]
    fn a_comment_can_be_found_on_the_web() {
        let anchors = |activities: &Value| -> Vec<String> {
            let found = comments(activities, 7, "");
            found.into_iter().map(|comment| comment.anchor).collect()
        };
        let mut told: Value = serde_json::from_str(&activities()).unwrap();
        // The first activity is no comment, but counts.
        assert_eq!(anchors(&told), ["activity-2", "activity-3", "activity-4"]);
        for activity in told["_embedded"]["elements"].as_array_mut().unwrap() {
            activity["internal"] = json!(false);
            activity["id"] = json!(activity["id"].as_u64().unwrap() + 800);
        }
        assert_eq!(anchors(&told), ["comment-802", "comment-803", "comment-804"]);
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
        let sent = tracker.comment(11, 7, "Xong  \nnhé").await.unwrap().unwrap();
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

    #[tokio::test]
    async fn a_picture_is_added_to_its_task() {
        let (address, asked) = serve(|path, _| match path {
            "/tracker/api/v3/users/me" => (200, r#"{"id":7}"#.into()),
            path if path.contains("/12/") => (403, "{}".into()),
            path if path.contains("/13/") => (422, r#"{"message":"File is too large."}"#.into()),
            _ => (201, r#"{"id":31}"#.into()),
        });
        let tracker = Tracker::new(&format!("{address}/tracker"), "t").unwrap();
        let path = tracker.picture(11, b"\x89PNG data").await.unwrap();
        assert_eq!(path, "/tracker/api/v3/attachments/31/content");
        let sent = asked.lock().unwrap()[1].clone();
        assert!(
            sent.starts_with("POST /tracker/api/v3/work_packages/11/attachments --"),
            "{sent}"
        );
        let parts: Vec<&str> = sent.split(&format!("--{BOUNDARY}")).collect();
        assert_eq!(parts.len(), 4, "{sent}");
        assert!(
            parts[1].contains("name=\"metadata\"") && parts[1].ends_with("\r\n\r\n{\"fileName\":\"image.png\"}\r\n")
        );
        assert!(parts[2].contains("name=\"file\"; filename=\"image.png\"") && parts[2].ends_with("PNG data\r\n"));
        assert_eq!(parts[3], "--\r\n");
        assert_eq!(tracker.picture(12, b"").await.unwrap_err().code, NO_ACCESS);
        let large = tracker.picture(13, b"").await.unwrap_err();
        assert!(
            large.code == REFUSED && large.message.contains("File is too large."),
            "{large}"
        );
    }

    #[tokio::test]
    async fn only_pictures_of_this_server_are_read_and_the_token_goes_no_further() {
        let (store, stored) = serve(|_, token| (if token.is_empty() { 200 } else { 500 }, "from the store".into()));
        let (address, asked) = serve(move |path, _| match path {
            "/op/api/v3/attachments/31/content" => (200, "a picture".into()),
            "/op/api/v3/attachments/32/content" => (302, format!("{store}/32?signed=1")),
            "/op/api/v3/attachments/33/content" => (302, "http-nonsense://x".into()),
            _ => (404, "{}".into()),
        });
        let tracker = Tracker::new(&format!("{address}/op"), "t").unwrap();
        for url in [
            "/op/api/v3/attachments/31/content",
            "/op/attachments/31/a.png",
            "/op/attachments/31",
        ] {
            assert_eq!(tracker.file(&format!("{address}{url}")).await.unwrap(), b"a picture");
        }
        let moved = format!("{address}/op/attachments/32/b.png");
        assert_eq!(
            tracker.file(&moved).await.unwrap(),
            b"from the store",
            "asked without the token"
        );
        assert_eq!(*stored.lock().unwrap(), ["/32?signed=1"]);
        assert!(tracker.file(&format!("{address}/op/attachments/33")).await.is_err());
        assert!(tracker.file(&format!("{address}/op/attachments/34")).await.is_err());
        let before = asked.lock().unwrap().len();
        for other in [
            "https://elsewhere.example/op/attachments/31".to_owned(),
            format!("{address}/op/logout"),
            format!("{address}/op/attachments/../logout"),
            format!("{address}/attachments/31"),
        ] {
            assert!(tracker.file(&other).await.is_err(), "{other}");
        }
        assert_eq!(asked.lock().unwrap().len(), before, "not even asked for");
    }

    #[tokio::test]
    async fn a_status_is_changed_only_from_what_the_user_saw() {
        let (address, asked) = serve(|path, _| {
            let status = |id: u64, name: &str, position: u64, closed: bool| {
                json!({
                    "id": id, "name": name, "position": position, "isClosed": closed, "color": "#33AA33",
                    "_links": {"self": {"href": format!("/op/api/v3/statuses/{id}")}},
                })
            };
            let package = json!({
                "id": 11, "subject": "Task", "lockVersion": 4,
                "_links": {"status": {"href": "/op/api/v3/statuses/7", "title": "Closed"}},
                "_embedded": {"status": status(12, "Closed", 9, true)},
            });
            let form = |writable: bool| {
                let allowed = [status(12, "Closed", 9, true), status(7, "New", 1, false)];
                json!({"_embedded": {"schema": {"status": {
                    "writable": writable, "_embedded": {"allowedValues": allowed},
                }}}})
            };
            let two =
                json!({"_embedded": {"errors": [{"message": "Hours are missing."}, {"message": "So is a version."}]}});
            match path {
                path if path.contains("/16/form ") => (404, "{}".into()),
                // This task is at version 4.
                path if path.contains("/form ") && !path.contains(r#""lockVersion":4"#) => (409, "{}".into()),
                path if path.contains("/form ") => (200, form(!path.contains("/12/")).to_string()),
                path if path.starts_with("PATCH") && path.contains(r#""lockVersion":3"#) => (409, "{}".into()),
                path if path.starts_with("PATCH") && path.contains("/13 ") => (422, two.to_string()),
                path if path.starts_with("PATCH") && path.contains("/14 ") => (502, "<html>".into()),
                path if path.starts_with("PATCH") && path.contains("/15 ") => (200, String::new()),
                _ => (200, package.to_string()),
            }
        });
        let tracker = Tracker::new(&format!("{address}/op"), "t").unwrap();
        let choices = tracker.statuses(11, 4).await.unwrap();
        assert_eq!(asked.lock().unwrap().len(), 1, "one question is enough");
        let told: Vec<_> = (choices.iter())
            .map(|one| (one.id, one.label.name.as_str(), one.closed))
            .collect();
        assert_eq!(
            told,
            [(7, "New", false), (12, "Closed", true)],
            "in the order of the server"
        );
        assert_eq!(choices[0].label.color.as_deref(), Some("#33aa33"));
        assert_eq!(
            tracker.statuses(11, 3).await.unwrap(),
            choices,
            "the task changed meanwhile"
        );
        assert!(tracker.statuses(12, 4).await.unwrap().is_empty(), "not writable");
        assert_eq!(tracker.statuses(16, 4).await.unwrap_err().code, NO_ACCESS);
        assert!(!asked.lock().unwrap().iter().any(|path| path.starts_with("PATCH")));

        let (now, version) = tracker.set_status(11, 4, 12).await.unwrap().unwrap();
        assert_eq!(
            (now.name.as_str(), now.color.as_deref(), version),
            ("Closed", Some("#33aa33"), 4)
        );
        assert_eq!(
            *asked.lock().unwrap().last().unwrap(),
            r#"PATCH /op/api/v3/work_packages/11 {"_links":{"status":{"href":"/op/api/v3/statuses/12"}},"lockVersion":4}"#
        );
        assert_eq!(tracker.set_status(11, 3, 12).await.unwrap_err().code, CHANGED);
        let refused = tracker.set_status(13, 4, 12).await.unwrap_err();
        assert!(
            refused.message.contains("Hours are missing. So is a version."),
            "{refused}"
        );
        assert_eq!(tracker.set_status(14, 4, 12).await.unwrap_err().code, UNSURE);
        assert_eq!(
            tracker.set_status(15, 4, 12).await.unwrap(),
            None,
            "changed, but not told"
        );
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

        // Somebody edited a comment, which leaves no mark on the task.
        asked.lock().unwrap().clear();
        let mut before = tasks.clone();
        before[0].comments[0].text = "Before the edit".into();
        assert_eq!(tracker.tasks(7, &before).await.unwrap(), tasks);
        let asked = asked.lock().unwrap();
        assert_eq!(asked.iter().filter(|path| path.contains("activities")).count(), 2);
    }

    #[tokio::test]
    async fn with_many_tasks_only_the_changed_ones_are_read_again() {
        let many = ALWAYS_MAX as u64 + 1;
        let (address, asked) = serve(move |path, _| {
            let all: Vec<Value> = (1..=many).map(|id| package(id, "High", "a")).collect();
            match path.split('?').next().unwrap() {
                "/api/v3/work_packages" => (200, list(&all, all.len())),
                "/api/v3/priorities" | "/api/v3/statuses" => (200, levels_body()),
                _ => (200, activities()),
            }
        });
        let tracker = Tracker::new(&address, "t").unwrap();
        let mut before = tracker.tasks(7, &[]).await.unwrap();
        assert_eq!(before.len() as u64, many);
        asked.lock().unwrap().clear();
        before[1].updated = "older".into();
        tracker.tasks(7, &before).await.unwrap();
        let asked = asked.lock().unwrap();
        let comments: Vec<_> = asked.iter().filter(|path| path.contains("activities")).collect();
        assert_eq!(comments, ["/api/v3/work_packages/2/activities"]);
    }

    #[tokio::test]
    async fn the_comments_of_several_tasks_are_asked_for_at_the_same_time() {
        let several = Arc::new((Mutex::new(0), Condvar::new()));
        let coming = several.clone();
        let (address, _) = serve(move |path, _| {
            let all: Vec<Value> = (1..=6).map(|id| package(id, "High", "a")).collect();
            match path.split('?').next().unwrap() {
                "/api/v3/work_packages" => (200, list(&all, all.len())),
                "/api/v3/priorities" | "/api/v3/statuses" => (200, levels_body()),
                _ => {
                    // No answer before the fourth question.
                    *coming.0.lock().unwrap() += 1;
                    coming.1.notify_all();
                    let asked = coming.0.lock().unwrap();
                    let patience = Duration::from_secs(10);
                    let waited = coming.1.wait_timeout_while(asked, patience, |asked| *asked < 4);
                    let late = waited.unwrap().1.timed_out();
                    (if late { 500 } else { 200 }, activities())
                }
            }
        });
        let tracker = Tracker::new(&address, "t").unwrap();
        let tasks = tracker.tasks(7, &[]).await.unwrap();
        let told: Vec<_> = tasks.iter().map(|task| (task.id, task.comments.len())).collect();
        assert_eq!(told, [1, 2, 3, 4, 5, 6].map(|id| (id, 3)), "in the order of the server");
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
