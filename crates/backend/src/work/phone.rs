//! The tasks on the phone of the user, through a Telegram bot of their own. Messages only hold numbers. What is in a task
//! comes as a PDF that opens with a password (`paper`), which never goes through Telegram, and is deleted there after a
//! day. The phone can only look: nothing it sends reaches the work site.
//!
//! The bot answers one person. Who that is, is told by a code that the user reads in Settings and sends to the bot. For
//! everybody else it stays silent.

use super::telegram::{self, Bot, Button, Update, What};
use super::tracker::Tracker;
use super::vault::{self, Login};
use super::{News, Saved, Shown, Work, now, paper};
use crate::error::{AppError, AppResult};
use crate::events::{Event, Host};
use crate::{activity, i18n};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Whoever has the file can try passwords for as long as they like, so a short one is of no use.
const PASSWORD_MIN: usize = 10;
const PASSWORD_MAX: usize = 100;
/// How long a code can be sent, and how many wrong ones until it is no longer good.
const CODE_TIME: Duration = Duration::from_secs(10 * 60);
const CODE_TRIES: u32 = 5;
/// How long the PDFs may take to go away after the user disconnected.
const FAREWELL: Duration = Duration::from_secs(60);
/// A PDF is deleted after this many seconds. Telegram lets a bot delete what is younger than two days.
const KEEP: u64 = 24 * 60 * 60;
const TOO_OLD: u64 = 48 * 60 * 60;
/// Without input for this long, the user is not at the computer.
const AWAY_MS: u64 = 5 * 60 * 1000;
/// Pictures in one PDF.
const PICTURES_MAX: usize = 30;
/// Between two tries when Telegram cannot be reached: twice as long each time.
const RETRY: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(300));

/// How long the phone waits for the work site before it gets what was read before.
const READING: Duration = Duration::from_secs(30);

/// The commands in the menu of the bot, each with a text `phone.commands.<name>`.
const COMMANDS: [&str; 6] = ["tasks", "new", "all", "read", "clear", "help"];
/// What a button says.
const ALL: &str = "all";

/// What is kept of it in `work.bin`. The token and the password are in the Credential Manager.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Phone {
    /// The name of the bot. Empty until there is one.
    bot: String,
    /// Who it answers.
    chat: Option<i64>,
    /// The messages with a PDF, and when they were sent.
    sent: Vec<(i64, u64)>,
}

#[derive(Clone)]
struct Code {
    digits: String,
    until: Instant,
    wrong: u32,
}

/// What is only needed while the app runs.
#[derive(Default)]
pub(super) struct Live {
    code: Option<Code>,
    /// The last update of Telegram that was read.
    after: Option<i64>,
    /// To be told to the phone.
    news: Vec<News>,
    problem: Option<AppError>,
    /// The menu of the bot is there, in this language.
    menu: Option<i18n::Lang>,
    /// Goes up when the bot is another one: what was begun for the one before is not wanted any more.
    turn: u64,
}

/// What Settings shows, matches `WorkPhone` in packages/core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct View {
    /// The name of the bot, empty until there is one.
    bot: String,
    /// To be sent to the bot. `None` when there is none or it is too old.
    code: Option<String>,
    paired: bool,
    /// Why the bot does not answer.
    problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Wish {
    List,
    /// Only the tasks with something new.
    New,
    All,
    Task(u64),
    /// Reads the work site first.
    Read,
    /// Deletes the PDFs in the chat now.
    Clear,
    Help,
}

impl Work {
    pub(super) fn phone_view(&self, saved: &Saved) -> View {
        let live = self.live();
        let code = live.code.as_ref().filter(|code| code.until > Instant::now());
        View {
            bot: saved.phone.bot.clone(),
            code: code.map(|code| code.digits.clone()),
            paired: saved.phone.chat.is_some(),
            problem: live.problem.as_ref().map(|problem| problem.message.clone()),
        }
    }

    /// Checks the token of a bot with Telegram and keeps it with the password for the PDFs. Then the bot waits for the code.
    pub async fn connect_phone(&self, token: &str, password: &str) -> AppResult<()> {
        let length = password.chars().count();
        // Accents are written in more than one way, and a phone may write them in another one than this computer.
        let typed = password.bytes().all(|b| b.is_ascii_graphic() || b == b' ') && password.trim() == password;
        if !(PASSWORD_MIN..=PASSWORD_MAX).contains(&length) || !typed {
            return Err(AppError::bad_request(i18n::t("errors.phonePassword")));
        }
        let turn = self.live().turn;
        let bot = Bot::new(&self.telegram, token)?.name().await?;
        let code = new_code()?;
        let mut saved = self.lock();
        let mut live = self.live();
        if live.turn != turn {
            return Ok(());
        }
        let login = |user: &str, token: &str| Login {
            user: user.to_owned(),
            token: token.to_owned(),
        };
        vault::save_login(&self.phone_target(), &login(&bot, token.trim()))?;
        vault::save_login(&self.password_target(), &login("pdf", password))?;
        let next = Saved {
            phone: Phone {
                bot,
                ..Phone::default()
            },
            ..saved.clone()
        };
        self.put(&mut saved, next)?;
        *live = Live {
            code: Some(code),
            turn: turn + 1,
            ..Live::default()
        };
        self.phone_wake.notify_one();
        Ok(())
    }

    /// Another code, after the one before got too old.
    pub fn new_phone_code(&self) -> AppResult<()> {
        let code = new_code()?;
        let saved = self.lock();
        if !saved.phone.bot.is_empty() && saved.phone.chat.is_none() {
            self.live().code = Some(code);
        }
        Ok(())
    }

    /// Deletes the PDFs that are still in the chat. To be made before the bot is forgotten, and to run after that.
    pub fn clear_phone(&self) -> impl Future<Output = ()> + Send + use<> {
        let bot = self.bot().ok().flatten();
        let sent = self.lock().phone.sent.clone();
        async move {
            let Some((bot, Some(chat))) = bot else { return };
            let all = async {
                for (message, _) in sent {
                    let _ = bot.delete(chat, message).await;
                }
            };
            let _ = tokio::time::timeout(FAREWELL, all).await;
        }
    }

    /// Deletes the token, the password and who the bot answers.
    pub fn forget_phone(&self) -> AppResult<()> {
        let mut saved = self.lock();
        self.forget_phone_secrets()?;
        let next = Saved {
            phone: Phone::default(),
            ..saved.clone()
        };
        if next != *saved {
            self.put(&mut saved, next)?;
        }
        Ok(())
    }

    pub(super) fn forget_phone_secrets(&self) -> AppResult<()> {
        let mut live = self.live();
        *live = Live {
            turn: live.turn + 1,
            ..Live::default()
        };
        self.phone_wake.notify_one();
        vault::forget_login(&self.phone_target())?;
        vault::forget_login(&self.password_target())
    }

    /// Sends a PDF without anything of the work, to see whether the phone opens it.
    pub async fn try_phone(&self) -> AppResult<()> {
        let Some((bot, Some(chat))) = self.bot()? else {
            return Ok(());
        };
        self.send_sample(&bot, chat).await
    }

    /// The bot, and who it answers. `None` when there is none.
    fn bot(&self) -> AppResult<Option<(Bot, Option<i64>)>> {
        let phone = {
            let saved = self.lock();
            if !saved.options.on || saved.phone.bot.is_empty() {
                return Ok(None);
            }
            saved.phone.clone()
        };
        let login = vault::login(&self.phone_target())?.filter(|login| login.user == phone.bot);
        let token = login.ok_or_else(telegram::bad_token)?.token;
        Ok(Some((Bot::new(&self.telegram, &token)?, phone.chat)))
    }

    /// The phone gets `news` when the user is not at the computer, where a pet tells them.
    pub(super) fn tell_phone(&self, news: &[News], away: bool) {
        if news.is_empty() || !away || self.lock().phone.chat.is_none() {
            return;
        }
        self.live().news.extend(news);
        self.phone_wake.notify_one();
    }

    /// Tells the phone what is new, then waits for what it wants and answers it. Returns whether Settings should show
    /// something else.
    async fn serve_phone(&self, bot: &Bot, chat: Option<i64>) -> AppResult<bool> {
        if let Some(chat) = chat {
            let news = std::mem::take(&mut self.live().news);
            if !news.is_empty() {
                let (words, buttons) = told(&news);
                if let Err(e) = bot.say(chat, &words, &buttons).await {
                    self.live().news.splice(0..0, news);
                    return Err(e);
                }
            }
            self.clear(bot, chat, KEEP).await?;
            self.show_menu(bot, chat).await?;
        }
        if self.live().code.take_if(|code| code.until <= Instant::now()).is_some() {
            return Ok(true);
        }
        let waits = |work: &Self| work.live().code.is_some();
        let waited = waits(self);
        let (after, turn) = {
            let live = self.live();
            (live.after, live.turn)
        };
        let asked = Instant::now();
        let updates = tokio::select! {
            updates = bot.updates(after) => updates?,
            // There is news, or another bot.
            () = self.phone_wake.notified() => return Ok(false),
        };
        if updates.is_empty() && asked.elapsed() < Duration::from_secs(1) {
            // It did not wait at all.
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        let mut paired = None;
        let mut wishes = Vec::new();
        {
            let mut live = self.live();
            if live.turn != turn {
                return Ok(false);
            }
            live.after = updates.iter().map(|update| update.id).max().or(after);
        }
        let mut calls = Vec::new();
        for update in updates {
            match chat.or(paired) {
                Some(chat) if update.from == chat => {
                    if let What::Button { call, .. } = &update.what {
                        calls.push(call.clone());
                    }
                    let wish = wish(&update);
                    // After hours without the computer, the same wish is there more than once.
                    if let Some(wish) = wish.filter(|wish| !wishes.contains(wish)) {
                        wishes.push(wish);
                    }
                }
                None if self.is_code(&update) => {
                    self.pair(update.from)?;
                    paired = Some(update.from);
                }
                _ => {}
            }
        }
        for call in calls {
            // Telegram forgets a button after a while, and then nobody waits for this.
            let _ = bot.heard(&call, &i18n::t("phone.making")).await;
        }
        if let Some(chat) = paired {
            bot.say(chat, &i18n::t("phone.hello"), &[]).await?;
            self.send_sample(bot, chat).await?;
        }
        if let Some(chat) = chat.or(paired) {
            for wish in wishes {
                self.fulfil(bot, chat, &wish).await?;
            }
        }
        Ok(paired.is_some() || waits(self) != waited)
    }

    /// Whether `update` is the code that Settings shows.
    fn is_code(&self, update: &Update) -> bool {
        let What::Words(words) = &update.what else {
            return false;
        };
        let digits: String = words.chars().filter(char::is_ascii_digit).collect();
        let mut live = self.live();
        let Some(code) = live.code.as_mut().filter(|code| code.until > Instant::now()) else {
            return false;
        };
        if digits == code.digits {
            live.code = None;
            return true;
        }
        if !digits.is_empty() {
            code.wrong += 1;
            if code.wrong >= CODE_TRIES {
                live.code = None;
            }
        }
        false
    }

    fn pair(&self, chat: i64) -> AppResult<()> {
        let mut saved = self.lock();
        let mut next = saved.clone();
        next.phone.chat = Some(chat);
        self.put(&mut saved, next)
    }

    async fn show_menu(&self, bot: &Bot, chat: i64) -> AppResult<()> {
        let lang = i18n::current();
        if self.live().menu == Some(lang) {
            return Ok(());
        }
        match bot.menu(chat, &commands()).await {
            Err(e) if e.code == "OFFLINE" => return Err(e),
            // The commands work without the menu too.
            _ => self.live().menu = Some(lang),
        }
        Ok(())
    }

    async fn fulfil(&self, bot: &Bot, chat: i64, wish: &Wish) -> AppResult<()> {
        if *wish == Wish::Read {
            let mut readings = self.readings.subscribe();
            self.read_soon();
            let _ = tokio::time::timeout(READING, readings.changed()).await;
        }
        let (tasks, read_at) = {
            let saved = self.lock();
            let tasks: Vec<Shown> = saved.tasks.iter().map(|task| saved.shown(task)).collect();
            (tasks, saved.read_at)
        };
        let stale = self.problem.lock().unwrap_or_else(PoisonError::into_inner).is_some();
        let (name, wanted) = match wish {
            Wish::List | Wish::Read => {
                let (words, buttons) = list(&tasks, read_at, stale);
                return bot.say(chat, &words, &buttons).await;
            }
            Wish::New => {
                let new: Vec<Shown> = tasks.into_iter().filter(is_new).collect();
                let words = match new.len() {
                    0 => i18n::t("phone.nothingNew"),
                    count => i18n::tf("phone.changed", &[("count", &count)]),
                };
                return bot.say(chat, &words, &buttons(&new)).await;
            }
            Wish::Clear => {
                let count = self.clear(bot, chat, 0).await?;
                let words = i18n::tf("phone.cleared", &[("count", &count)]);
                return bot.say(chat, &words, &[]).await;
            }
            Wish::Help => {
                let line = |(name, about): (&str, String)| format!("/{name}: {about}");
                let mut lines: Vec<String> = commands().into_iter().map(line).collect();
                lines.push(i18n::t("phone.byNumber"));
                return bot.say(chat, &lines.join("\n"), &[]).await;
            }
            Wish::All => ("tasks.pdf".to_owned(), tasks),
            Wish::Task(id) => {
                let wanted: Vec<Shown> = tasks.into_iter().filter(|shown| shown.task.id == *id).collect();
                (format!("{id}.pdf"), wanted)
            }
        };
        if wanted.is_empty() {
            return bot.say(chat, &i18n::t("errors.workGone"), &[]).await;
        }
        let pictures = self.pictures(&wanted).await;
        let make = move |password: &str| paper::tasks(&wanted, read_at, &pictures, password);
        match self.locked(make).await {
            Ok(pdf) => self.send(bot, chat, &name, &pdf).await,
            Err(e) => {
                log!("Could not make a PDF for the phone: {}", e.code);
                bot.say(chat, &e.message, &[]).await
            }
        }
    }

    async fn send_sample(&self, bot: &Bot, chat: i64) -> AppResult<()> {
        let pdf = self.locked(paper::sample).await?;
        self.send(bot, chat, "tinyworld.pdf", &pdf).await
    }

    /// A PDF that `make` makes with the password of the user, on a thread that may take its time.
    async fn locked(
        &self,
        make: impl FnOnce(&str) -> Result<Vec<u8>, super::print::Failure> + Send + 'static,
    ) -> AppResult<Vec<u8>> {
        let failed = || AppError::internal(i18n::t("errors.phonePaper"));
        // Without one nothing is sent.
        let password = vault::login(&self.password_target())?.ok_or_else(failed)?.token;
        let made = tokio::task::spawn_blocking(move || make(&password)).await;
        made.ok().and_then(Result::ok).ok_or_else(failed)
    }

    async fn send(&self, bot: &Bot, chat: i64, name: &str, pdf: &[u8]) -> AppResult<()> {
        let message = bot.send(chat, name, pdf).await?;
        let mut saved = self.lock();
        let mut next = saved.clone();
        if next.phone.chat == Some(chat) {
            next.phone.sent.push((message, now()));
            self.put(&mut saved, next)?;
        }
        Ok(())
    }

    /// Deletes the PDFs that were sent at least `age` seconds ago from the chat. Returns how many are gone now.
    async fn clear(&self, bot: &Bot, chat: i64, age: u64) -> AppResult<usize> {
        let mut gone = 0;
        let now = now();
        let old: Vec<(i64, u64)> = {
            let saved = self.lock();
            let sent = saved.phone.sent.iter();
            sent.filter(|(_, at)| now.saturating_sub(*at) >= age).copied().collect()
        };
        for (message, at) in old {
            if now.saturating_sub(at) < TOO_OLD {
                match bot.delete(chat, message).await {
                    Ok(()) => gone += 1,
                    Err(e) if e.code == "OFFLINE" => return Err(e),
                    // The user deleted it already.
                    Err(_) => {}
                }
            }
            let mut saved = self.lock();
            let mut next = saved.clone();
            next.phone.sent.retain(|(known, _)| *known != message);
            self.put(&mut saved, next)?;
        }
        Ok(gone)
    }

    /// The pictures in `tasks` that are on the work site, which the phone cannot reach.
    async fn pictures(&self, tasks: &[Shown]) -> paper::Pictures {
        let mut found = paper::Pictures::new();
        let address = self.lock().address.clone();
        let Some(tracker) = (self.token(&address).ok()).and_then(|token| Tracker::new(&address, &token).ok()) else {
            return found;
        };
        let texts = |shown: &Shown| {
            let said = shown.task.comments.iter().rev().map(|comment| comment.text.clone());
            said.chain([shown.task.text.clone()]).collect::<Vec<_>>()
        };
        let mut wanted: Vec<String> = Vec::new();
        for url in tasks.iter().flat_map(texts).flat_map(|text| paper::pictures_in(&text)) {
            if !wanted.contains(&url) {
                wanted.push(url);
            }
        }
        for url in wanted.into_iter().take(PICTURES_MAX) {
            let data = match tracker.file(&url).await {
                Ok(data) => data,
                // The others would only take as long to fail.
                Err(e) if e.code == "OFFLINE" => break,
                Err(_) => continue,
            };
            let read = tokio::task::spawn_blocking(move || paper::picture(&data)).await;
            if let Ok(Some(picture)) = read {
                found.insert(url, picture);
            }
        }
        found
    }

    fn phone_target(&self) -> String {
        format!("{}-phone", self.target)
    }

    fn password_target(&self) -> String {
        format!("{}-pdf", self.target)
    }

    fn live(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Answers the phone as long as the app runs, and tells `host` when Settings should show something else.
pub(super) async fn run(work: Arc<Work>, host: Arc<dyn Host>) {
    let mut pause = RETRY.0;
    loop {
        let served = match work.bot() {
            Ok(Some((bot, chat))) => work.serve_phone(&bot, chat).await,
            Ok(None) => {
                work.phone_wake.notified().await;
                continue;
            }
            Err(e) => Err(e),
        };
        let problem = served.as_ref().err().cloned();
        let code = |problem: &Option<AppError>| problem.as_ref().map(|e| e.code);
        let before = std::mem::replace(&mut work.live().problem, problem.clone());
        let changed = code(&before) != code(&problem);
        if changed && let Some(e) = &problem {
            log!("Could not reach the phone: {}", e.code);
        }
        if changed || served.unwrap_or_default() {
            host.emit(Event::Work(Vec::new()));
        }
        if problem.is_none() {
            pause = RETRY.0;
            continue;
        }
        tokio::select! {
            () = tokio::time::sleep(pause) => pause = (pause * 2).min(RETRY.1),
            () = work.phone_wake.notified() => pause = RETRY.0,
        }
    }
}

/// Whether the user is somewhere else.
pub(super) fn is_away() -> bool {
    activity::session_locked() || activity::idle_ms().is_some_and(|idle| idle >= AWAY_MS)
}

fn new_code() -> AppResult<Code> {
    let number = super::print::random::<8>().map_err(AppError::internal)?;
    Ok(Code {
        digits: format!("{:06}", u64::from_le_bytes(number) % 1_000_000),
        until: Instant::now() + CODE_TIME,
        wrong: 0,
    })
}

/// The commands with what they do.
fn commands() -> Vec<(&'static str, String)> {
    let about = |name| (name, i18n::t(&format!("phone.commands.{name}")));
    COMMANDS.into_iter().map(about).collect()
}

/// Whatever the user writes, the answer is the list, unless it is a command or the number of a task.
fn wish(update: &Update) -> Option<Wish> {
    match &update.what {
        What::Words(words) => Some(written(words.trim())),
        What::Button { data, .. } if data == ALL => Some(Wish::All),
        What::Button { data, .. } => data.parse().ok().map(Wish::Task),
        What::Other => None,
    }
}

fn written(words: &str) -> Wish {
    if let Ok(id) = words.trim_start_matches(['/', '#']).parse() {
        return Wish::Task(id);
    }
    // Telegram may put the name of the bot behind the command: `/new@my_bot`.
    let first = words.split([' ', '\n', '@']).next().unwrap_or_default();
    match first.to_ascii_lowercase().as_str() {
        "/new" => Wish::New,
        "/all" => Wish::All,
        "/read" => Wish::Read,
        "/clear" => Wish::Clear,
        // Telegram sends the first one when the user presses Start.
        "/start" | "/help" => Wish::Help,
        _ => Wish::List,
    }
}

fn is_new(shown: &Shown) -> bool {
    shown.fresh || shown.unread > 0
}

/// How many tasks there are, with a button for each.
fn list(tasks: &[Shown], read_at: Option<u64>, stale: bool) -> (String, Vec<Button>) {
    let mut lines = Vec::new();
    let news = tasks.iter().filter(|shown| is_new(shown)).count();
    match tasks.len() {
        0 => lines.push(i18n::t("phone.none")),
        count => lines.push(i18n::tf("phone.open", &[("count", &count)])),
    }
    if news > 0 {
        lines.push(i18n::tf("phone.changed", &[("count", &news)]));
    }
    if stale {
        lines.push(i18n::t("phone.stale"));
    }
    if let Some(at) = read_at.and_then(|at| jiff::Timestamp::from_second(at as i64).ok()) {
        lines.push(i18n::tf("work.readAt", &[("time", &paper::moment(at))]));
    }
    let mut all: Vec<Button> = Vec::new();
    if tasks.len() > 1 {
        all.push((i18n::t("phone.all"), ALL.to_owned()));
    }
    all.extend(buttons(tasks));
    (lines.join("\n"), all)
}

/// One for each of `tasks`.
fn buttons(tasks: &[Shown]) -> Vec<Button> {
    let button = |shown: &Shown| {
        let new = if is_new(shown) { " 🔸" } else { "" };
        (format!("#{}{new}", shown.task.id), shown.task.id.to_string())
    };
    tasks.iter().map(button).collect()
}

fn told(news: &[News]) -> (String, Vec<Button>) {
    let line = |news: &News| match news {
        News::Task(id) => i18n::tf("pet.work.task", &[("id", id)]),
        News::Comments(id, count) => i18n::tf("pet.work.comments", &[("id", id), ("count", count)]),
        News::Status(id) => i18n::tf("pet.work.status", &[("id", id)]),
    };
    let mut buttons: Vec<Button> = Vec::new();
    for id in news.iter().map(|news| news.task()) {
        let button = (format!("#{id}"), id.to_string());
        if !buttons.contains(&button) {
            buttons.push(button);
        }
    }
    (news.iter().map(line).collect::<Vec<_>>().join("\n"), buttons)
}

#[cfg(test)]
mod tests {
    use super::super::telegram::tests::{Sent, TOKEN, serve};
    use super::super::tests::{Folder, server};
    use super::*;
    use lopdf::{Document, LoadOptions};
    use serde_json::{Value, json};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    const PASSWORD: &str = "mot cau de nho 7";
    const ME: i64 = 70;

    /// A Telegram with what people sent to the bot. It answers with the error `broken` unless that is 0.
    struct Chat {
        inbox: Arc<Mutex<Vec<Value>>>,
        sent: Sent,
        broken: Arc<AtomicU64>,
    }

    impl Chat {
        fn new(work: &mut Work) -> Self {
            let (inbox, broken) = (Arc::new(Mutex::new(Vec::<Value>::new())), Arc::new(AtomicU64::new(0)));
            let (updates, error, number) = (inbox.clone(), broken.clone(), AtomicU64::new(500));
            let (server, sent) = serve(move |method, body| {
                let error = error.load(Ordering::Relaxed);
                if error > 0 {
                    return (error as u16, Value::Null);
                }
                let result = match method {
                    "getMe" => json!({ "username": "my_bot" }),
                    "getUpdates" => {
                        let ask: Value = serde_json::from_slice(body).unwrap();
                        assert!(ask.get("offset").is_none_or(Value::is_i64));
                        let from = ask["offset"].as_i64().unwrap_or(0);
                        let new = |update: &&Value| update["update_id"].as_i64() >= Some(from);
                        updates.lock().unwrap().iter().filter(new).cloned().collect()
                    }
                    "sendMessage" | "sendDocument" => json!({ "message_id": number.fetch_add(1, Ordering::Relaxed) }),
                    _ => json!(true),
                };
                (200, result)
            });
            work.telegram = server;
            Self { inbox, sent, broken }
        }

        fn write(&self, from: i64, words: &str) {
            let mut inbox = self.inbox.lock().unwrap();
            let message = json!({ "text": words, "from": { "id": from }, "chat": { "id": from, "type": "private" } });
            let id = inbox.len() + 1;
            inbox.push(json!({ "update_id": id, "message": message }));
        }

        fn press(&self, from: i64, data: &str) {
            let mut inbox = self.inbox.lock().unwrap();
            let chat = json!({ "chat": { "id": from, "type": "private" } });
            let call = json!({ "id": "c", "data": data, "from": { "id": from }, "message": chat });
            let id = inbox.len() + 1;
            inbox.push(json!({ "update_id": id, "callback_query": call }));
        }

        /// What the bot did since the last time, without the questions for something new.
        fn done(&self) -> Vec<(String, Vec<u8>)> {
            let mut sent = std::mem::take(&mut *self.sent.lock().unwrap());
            sent.retain(|(method, _)| !matches!(method.as_str(), "getUpdates" | "getMe" | "setMyCommands"));
            sent
        }
    }

    fn methods(done: &[(String, Vec<u8>)]) -> Vec<&str> {
        done.iter().map(|(method, _)| method.as_str()).collect()
    }

    /// The PDF in a form, and the form around it.
    fn pdf(form: &[u8]) -> (&[u8], String) {
        let at = |part: &[u8]| form.windows(part.len()).position(|here| here == part).unwrap();
        let end = form.windows(6).rposition(|here| here == b"\r\n----").unwrap();
        let start = at(b"%PDF");
        (&form[start..end], String::from_utf8_lossy(&form[..start]).into_owned())
    }

    async fn turn(work: &Work) -> bool {
        // Being woken ends a turn early. The loop goes on with the next one.
        let _ = tokio::time::timeout(Duration::ZERO, work.phone_wake.notified()).await;
        let (bot, chat) = work.bot().unwrap().unwrap();
        work.serve_phone(&bot, chat).await.unwrap()
    }

    /// With task 1 of the server, and a bot that waits for the code.
    async fn begun(dir: &Folder) -> (Work, Chat) {
        let mut work = dir.work();
        let chat = Chat::new(&mut work);
        work.connect(&server(7).0, Some("good")).await.unwrap();
        work.read().await.unwrap();
        work.connect_phone(TOKEN, PASSWORD).await.unwrap();
        (work, chat)
    }

    async fn paired(dir: &Folder) -> (Work, Chat) {
        let (work, chat) = begun(dir).await;
        chat.write(ME, &work.view().phone.code.unwrap());
        assert!(turn(&work).await);
        chat.done();
        (work, chat)
    }

    #[tokio::test]
    async fn the_bot_answers_one_person_and_tells_nothing_in_the_open() {
        let dir = Folder::new("phone");
        let (work, chat) = begun(&dir).await;
        let view = work.view().phone;
        assert_eq!((view.bot.as_str(), view.paired, view.problem), ("my_bot", false, None));
        let code = view.code.unwrap();
        assert!(code.len() == 6 && code.bytes().all(|b| b.is_ascii_digit()));
        chat.write(66, "/start");
        chat.press(66, ALL);
        assert!(!turn(&work).await);
        assert!(chat.done().is_empty(), "a stranger hears nothing");

        chat.write(ME, &format!(" {} {} ", &code[..3], &code[3..]));
        assert!(turn(&work).await, "Settings shows it");
        let view = work.view().phone;
        assert!(view.paired && view.code.is_none());
        let hello = chat.done();
        assert_eq!(methods(&hello), ["sendMessage", "sendDocument"]);
        assert!(Document::load_mem_with_options(pdf(&hello[1].1).0, LoadOptions::with_password(PASSWORD)).is_ok());

        chat.write(66, &code);
        chat.write(ME, "cho xem nào");
        chat.write(ME, "cho xem nào");
        chat.press(ME, "1");
        chat.press(ME, "99");
        turn(&work).await;
        let done = chat.done();
        assert_eq!(
            methods(&done),
            [
                "answerCallbackQuery",
                "answerCallbackQuery",
                "sendMessage",
                "sendDocument",
                "sendMessage"
            ],
            "the same wish is answered once"
        );
        let list: Value = serde_json::from_slice(&done[2].1).unwrap();
        assert_eq!(list["chat_id"], ME);
        assert_eq!(list["reply_markup"]["inline_keyboard"][0][0]["callback_data"], "1");
        for (_, body) in &done {
            let open = String::from_utf8_lossy(body);
            for secret in ["Task 1", "Web", "fixed", "127.0.0.1", PASSWORD] {
                assert!(!open.contains(secret), "{secret}");
            }
        }
        let (locked, form) = pdf(&done[3].1);
        assert!(
            form.contains("filename=\"1.pdf\"") && form.contains("\r\n\r\n70\r\n"),
            "{form}"
        );
        assert!(Document::load_mem_with_options(locked, LoadOptions::with_password("another one")).is_err());
        let opened = Document::load_mem_with_options(locked, LoadOptions::with_password(PASSWORD)).unwrap();
        let words: String = opened.extract_text(&[1]).unwrap().split_whitespace().collect();
        assert!(words.contains("Task1") && words.contains("Lỗikhilưu"), "{words}");

        // Everything is there after a restart, and nothing of it can be read in the file.
        let file = std::fs::read(dir.0.join(super::super::FILE)).unwrap();
        for secret in ["my_bot", TOKEN, PASSWORD] {
            assert!(
                !file.windows(secret.len()).any(|part| part == secret.as_bytes()),
                "{secret}"
            );
        }
        let again = Work::load(&dir.0);
        assert!(again.view().phone.paired && again.bot().unwrap().unwrap().1 == Some(ME));
        assert_eq!(again.lock().phone.sent.len(), 2);
    }

    #[tokio::test]
    async fn a_code_is_good_for_a_few_tries_and_a_few_minutes() {
        let dir = Folder::new("phone-code");
        let (work, chat) = begun(&dir).await;
        let code = work.view().phone.code.unwrap();
        for _ in 0..CODE_TRIES {
            chat.write(66, "1234567");
        }
        chat.write(66, &code);
        assert!(turn(&work).await, "Settings shows that it is gone");
        let view = work.view().phone;
        assert!(!view.paired && view.code.is_none());

        work.new_phone_code().unwrap();
        let code = work.view().phone.code.unwrap();
        work.live().code.as_mut().unwrap().until = Instant::now();
        assert!(work.view().phone.code.is_none());
        chat.write(ME, &code);
        assert!(turn(&work).await, "it was too old");
        assert!(!turn(&work).await && !work.view().phone.paired);
        assert!(chat.done().is_empty());
    }

    #[tokio::test]
    async fn only_a_good_token_and_a_long_password_are_kept() {
        let dir = Folder::new("phone-token");
        let mut work = dir.work();
        let chat = Chat::new(&mut work);
        for password in [
            "short",
            "có dấu tiếng việt",
            " spaces around ",
            &"x".repeat(PASSWORD_MAX + 1),
        ] {
            assert_eq!(
                work.connect_phone(TOKEN, password).await.unwrap_err().code,
                "BAD_REQUEST",
                "{password}"
            );
        }
        assert_eq!(
            work.connect_phone("nonsense", PASSWORD).await.unwrap_err().code,
            telegram::BAD_TOKEN
        );
        chat.broken.store(401, Ordering::Relaxed);
        assert_eq!(
            work.connect_phone(TOKEN, PASSWORD).await.unwrap_err().code,
            telegram::BAD_TOKEN
        );
        assert!(work.view().phone.bot.is_empty() && work.bot().unwrap().is_none());
        assert!(vault::login(&work.password_target()).unwrap().is_none());
    }

    #[tokio::test]
    async fn news_goes_to_the_phone_only_while_the_user_is_away() {
        let dir = Folder::new("phone-news");
        let (work, chat) = paired(&dir).await;
        let news = [News::Task(1), News::Comments(1, 2)];
        work.tell_phone(&news, false);
        work.tell_phone(&[], true);
        assert!(work.live().news.is_empty());

        work.tell_phone(&news, true);
        chat.broken.store(500, Ordering::Relaxed);
        let (bot, to) = work.bot().unwrap().unwrap();
        assert!(work.serve_phone(&bot, to).await.is_err());
        assert_eq!(work.live().news, news, "told later");
        chat.done();
        chat.broken.store(0, Ordering::Relaxed);
        turn(&work).await;
        let done = chat.done();
        assert_eq!(methods(&done), ["sendMessage"]);
        let told: Value = serde_json::from_slice(&done[0].1).unwrap();
        assert_eq!(told["text"].as_str().unwrap().lines().count(), 2);
        assert_eq!(
            told["reply_markup"]["inline_keyboard"],
            json!([[{ "text": "#1", "callback_data": "1" }]])
        );
    }

    #[tokio::test]
    async fn pdfs_leave_the_chat_after_a_day_or_with_the_bot() {
        let dir = Folder::new("phone-old");
        let (work, chat) = paired(&dir).await;
        let now = now();
        work.lock().phone.sent = vec![(1, now - TOO_OLD), (2, now - KEEP), (3, now - KEEP + 60), (4, now)];
        turn(&work).await;
        let deleted = |done: Vec<(String, Vec<u8>)>| -> Vec<i64> {
            assert!(done.iter().all(|(method, _)| method == "deleteMessage"));
            let number = |body: &Vec<u8>| serde_json::from_slice::<Value>(body).unwrap()["message_id"].as_i64();
            done.iter().filter_map(|(_, body)| number(body)).collect()
        };
        assert_eq!(
            deleted(chat.done()),
            [2],
            "Telegram does not delete the first one any more"
        );
        let left: Vec<i64> = work.lock().phone.sent.iter().map(|sent| sent.0).collect();
        assert_eq!(left, [3, 4]);

        let clear = work.clear_phone();
        work.forget_phone().unwrap();
        clear.await;
        assert_eq!(deleted(chat.done()), [3, 4]);
        assert!(work.bot().unwrap().is_none() && !work.view().phone.paired);
        for target in [work.phone_target(), work.password_target()] {
            assert!(vault::login(&target).unwrap().is_none());
        }
        assert_eq!(work.view().tasks.len(), 1, "the tasks stay");
    }

    #[test]
    fn commands_and_numbers_are_understood_and_the_rest_is_the_list() {
        for (words, wanted) in [
            ("/start", Wish::Help),
            ("hi", Wish::List),
            ("", Wish::List),
            ("/tasks", Wish::List),
            ("/New@my_bot", Wish::New),
            ("/all please", Wish::All),
            ("/read", Wish::Read),
            ("/clear", Wish::Clear),
            ("/help", Wish::Help),
            ("new", Wish::List),
            ("#120418", Wish::Task(120_418)),
            ("/12", Wish::Task(12)),
            (" 12 ", Wish::Task(12)),
        ] {
            assert_eq!(written(words.trim()), wanted, "{words}");
        }
        assert!(
            commands()
                .iter()
                .all(|(name, about)| !about.is_empty() && !about.contains(name))
        );
    }

    #[tokio::test]
    async fn commands_show_what_is_new_read_again_and_clean_the_chat() {
        let dir = Folder::new("phone-commands");
        let (work, chat) = paired(&dir).await;
        let text = |body: &[u8]| -> String {
            let said: Value = serde_json::from_slice(body).unwrap();
            said["text"].as_str().unwrap().to_owned()
        };
        turn(&work).await;
        turn(&work).await;
        let menus: Vec<Value> = (chat.sent.lock().unwrap().iter())
            .filter(|(method, _)| method == "setMyCommands")
            .map(|(_, body)| serde_json::from_slice(body).unwrap())
            .collect();
        assert_eq!(menus.len(), 1, "once is enough");
        assert_eq!(menus[0]["scope"], json!({ "type": "chat", "chat_id": ME }));
        assert_eq!(menus[0]["commands"].as_array().unwrap().len(), COMMANDS.len());
        chat.done();

        chat.write(ME, "/new");
        turn(&work).await;
        assert_eq!(text(&chat.done()[0].1), i18n::t("phone.nothingNew"));
        work.lock().own.get_mut(&1).unwrap().fresh = true;
        chat.write(ME, "/new");
        chat.write(ME, "/help");
        turn(&work).await;
        let done = chat.done();
        assert!(String::from_utf8_lossy(&done[0].1).contains("#1 🔸"));
        assert_eq!(text(&done[1].1).lines().count(), COMMANDS.len() + 1);

        // The sample is still there.
        chat.write(ME, "1");
        chat.write(ME, "/clear");
        turn(&work).await;
        let done = chat.done();
        assert_eq!(
            methods(&done),
            ["sendDocument", "deleteMessage", "deleteMessage", "sendMessage"]
        );
        assert_eq!(text(&done[3].1), i18n::tf("phone.cleared", &[("count", &2)]));
        assert!(work.lock().phone.sent.is_empty());

        chat.write(ME, "/read");
        // What woke the reader before does not count.
        let _ = tokio::time::timeout(Duration::ZERO, work.wake.notified()).await;
        let (work, reads) = (Arc::new(work), Arc::new(AtomicU64::new(0)));
        let (reader, count) = (work.clone(), reads.clone());
        let reading = tokio::spawn(async move {
            reader.wake.notified().await;
            count.fetch_add(1, Ordering::Relaxed);
            reader.readings.send_modify(|count| *count += 1);
        });
        turn(&work).await;
        reading.await.unwrap();
        assert_eq!(reads.load(Ordering::Relaxed), 1);
        assert_eq!(methods(&chat.done()), ["sendMessage"]);
    }

    #[tokio::test]
    async fn the_bot_rests_while_the_work_site_is_turned_off() {
        let dir = Folder::new("phone-off");
        let (work, _chat) = paired(&dir).await;
        let off = super::super::Options {
            on: false,
            ..work.view().options
        };
        work.set_options(off).unwrap();
        assert!(work.bot().unwrap().is_none());
        work.forget().unwrap();
        assert!(
            vault::login(&work.phone_target()).unwrap().is_none(),
            "everything goes together"
        );
        assert!(work.view().phone.bot.is_empty());
    }
}
