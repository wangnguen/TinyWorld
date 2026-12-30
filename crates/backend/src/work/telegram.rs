//! The few calls of the Telegram Bot API that the phone needs. The token is a part of every address there, so an error
//! never holds the address.

use crate::error::{AppError, AppResult};
use crate::i18n;
use reqwest::header::CONTENT_TYPE;
use reqwest::{Client, RequestBuilder};
use serde_json::{Value, json};
use std::time::Duration;

pub const SERVER: &str = "https://api.telegram.org";
/// Codes of the errors that the user can do something about.
pub const BAD_TOKEN: &str = "PHONE_TOKEN";
/// Somebody else reads what is sent to this bot.
pub const BUSY: &str = "PHONE_BUSY";
/// The user stopped the bot in Telegram.
pub const BLOCKED: &str = "PHONE_BLOCKED";

const TIMEOUT: Duration = Duration::from_secs(20);
/// For a file over a slow network.
const PATIENCE: Duration = Duration::from_secs(120);
/// How long Telegram waits for something new before it answers with nothing (seconds).
const WAIT: u64 = 50;
const TOKEN_MAX: usize = 128;
const ANSWER_MAX: usize = 4 * 1024 * 1024;
/// Messages that are deleted at once.
pub const DELETE_MAX: usize = 100;

pub struct Bot {
    client: Client,
    /// With the token at its end.
    address: String,
}

/// What came from Telegram.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub id: i64,
    /// Who it is from. In a private chat, that is the number of the chat too.
    pub from: i64,
    /// What they call themselves.
    pub name: String,
    /// What was written, or the message with the button that was pressed.
    pub message: Option<i64>,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Words(String),
    /// A button under a message of the bot was pressed.
    Button {
        /// To tell Telegram that it was heard.
        call: String,
        data: String,
    },
    /// Something from a group, or of a kind that is not understood.
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub text: String,
    /// What it says when it is pressed.
    pub data: String,
    pub tint: Tint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Plain,
    /// Stands out from the others.
    Blue,
    /// Takes something away.
    Red,
}

pub type Rows = Vec<Vec<Button>>;

/// A message in the HTML of Telegram, with the buttons under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub html: String,
    pub rows: Rows,
    /// Keys that stay below the chat from now on and write what stands on them. Only without `rows`.
    pub keys: Vec<String>,
    /// The number of an animation that plays once over the chat when the message comes.
    pub effect: Option<&'static str>,
}

impl Reply {
    pub fn text(html: String) -> Self {
        Self {
            html,
            rows: Rows::new(),
            keys: Vec::new(),
            effect: None,
        }
    }

    pub fn with(html: String, rows: Rows) -> Self {
        Self {
            rows,
            ..Self::text(html)
        }
    }

    /// The buttons, `None` without any.
    fn keyboard(&self) -> Option<Value> {
        let button = |button: &Button| {
            let mut told = json!({ "text": button.text, "callback_data": button.data });
            match button.tint {
                Tint::Plain => {}
                Tint::Blue => told["style"] = "primary".into(),
                Tint::Red => told["style"] = "danger".into(),
            }
            told
        };
        if !self.keys.is_empty() {
            let keys: Vec<Value> = self.keys.iter().map(|key| json!({ "text": key })).collect();
            let hint = i18n::t("phone.home.type");
            return Some(
                json!({ "keyboard": [keys], "is_persistent": true, "resize_keyboard": true,
                "input_field_placeholder": hint }),
            );
        }
        let row = |row: &Vec<Button>| row.iter().map(button).collect::<Vec<_>>();
        let rows: Vec<_> = self.rows.iter().map(row).collect();
        (!rows.is_empty()).then(|| json!({ "inline_keyboard": rows }))
    }

    fn message(&self, chat: i64) -> Value {
        let mut message = json!({ "chat_id": chat, "text": self.html, "parse_mode": "HTML" });
        if let Some(keyboard) = self.keyboard() {
            message["reply_markup"] = keyboard;
        }
        message
    }
}

impl Bot {
    pub fn new(server: &str, token: &str) -> AppResult<Self> {
        let token = token.trim();
        // Nothing else can be a part of the address.
        let known = |(number, secret): (&str, &str)| {
            !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit())
                && secret.len() >= 20
                && secret.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        };
        if token.len() > TOKEN_MAX || !token.split_once(':').is_some_and(known) {
            return Err(bad_token());
        }
        let client = Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| AppError::internal(i18n::tf("errors.httpClient", &[("error", &e.without_url())])))?;
        Ok(Self {
            client,
            address: format!("{server}/bot{token}"),
        })
    }

    /// The name of the bot, without the @.
    pub async fn name(&self) -> AppResult<String> {
        let about = self.call("getMe", &json!({}), TIMEOUT).await?;
        about["username"].as_str().map(str::to_owned).ok_or_else(|| failed(0))
    }

    /// Shows `commands` with what each does in the menu of the `chat`, and of no other one.
    pub async fn menu(&self, chat: i64, commands: &[(&str, String)]) -> AppResult<()> {
        let command = |(name, about): &(&str, String)| json!({ "command": name, "description": about });
        let menu = json!({
            "commands": commands.iter().map(command).collect::<Vec<_>>(), "scope": { "type": "chat", "chat_id": chat },
        });
        self.call("setMyCommands", &menu, TIMEOUT).await.map(drop)
    }

    /// Waits for what comes after the update `after`.
    pub async fn updates(&self, after: Option<i64>) -> AppResult<Vec<Update>> {
        let mut ask = json!({ "timeout": WAIT, "allowed_updates": ["message", "callback_query"] });
        if let Some(after) = after {
            ask["offset"] = (after + 1).into();
        }
        let answer = self
            .call("getUpdates", &ask, Duration::from_secs(WAIT) + TIMEOUT)
            .await?;
        Ok(answer.as_array().into_iter().flatten().filter_map(update).collect())
    }

    /// Sends a message and returns its number. Only numbers and words of the app go in there.
    pub async fn say(&self, chat: i64, reply: &Reply) -> AppResult<i64> {
        let mut message = reply.message(chat);
        let mut sent = Err(failed(0));
        if let Some(effect) = reply.effect {
            message["message_effect_id"] = effect.into();
            sent = self.call("sendMessage", &message, TIMEOUT).await;
            if let Some(message) = message.as_object_mut() {
                message.remove("message_effect_id");
            }
        }
        let sent = match sent {
            // It matters more that the message comes than how.
            Err(e) if e.code != "OFFLINE" => self.call("sendMessage", &message, TIMEOUT).await?,
            sent => sent?,
        };
        sent["message_id"].as_i64().ok_or_else(|| failed(0))
    }

    /// Puts `reply` in the place of a message of the bot.
    pub async fn edit(&self, chat: i64, message: i64, reply: &Reply) -> AppResult<()> {
        let mut with = reply.message(chat);
        with["message_id"] = message.into();
        self.call("editMessageText", &with, TIMEOUT).await.map(drop)
    }

    /// Shows for a moment that a file is on its way.
    pub async fn busy(&self, chat: i64) -> AppResult<()> {
        let what = json!({ "chat_id": chat, "action": "upload_document" });
        self.call("sendChatAction", &what, TIMEOUT).await.map(drop)
    }

    /// Sends the PDF as a file `name` with `under` below it, and returns the number of the message to delete it later.
    pub async fn send(&self, chat: i64, name: &str, pdf: &[u8], under: &Reply) -> AppResult<i64> {
        let boundary = "----TinyWorld0c6a4be1d2f8472e95d7";
        let mut fields = vec![
            ("chat_id", chat.to_string()),
            ("caption", under.html.clone()),
            ("parse_mode", "HTML".to_owned()),
        ];
        fields.extend(under.keyboard().map(|keyboard| ("reply_markup", keyboard.to_string())));
        let mut form = String::new();
        for (field, value) in fields {
            form.push_str(&format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n"
            ));
        }
        form.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"document\"; filename=\"{name}\"\r\n\
             Content-Type: application/pdf\r\n\r\n"
        ));
        let mut form = form.into_bytes();
        form.extend_from_slice(pdf);
        form.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let request = (self.client.post(format!("{}/sendDocument", self.address)))
            .header(CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
            .body(form);
        let sent = answer(request.timeout(PATIENCE)).await?;
        sent["message_id"].as_i64().ok_or_else(|| failed(0))
    }

    pub async fn delete(&self, chat: i64, message: i64) -> AppResult<()> {
        let which = json!({ "chat_id": chat, "message_id": message });
        self.call("deleteMessage", &which, TIMEOUT).await.map(drop)
    }

    /// Deletes up to `DELETE_MAX` messages, whoever wrote them. Those that are gone already do not matter.
    pub async fn delete_all(&self, chat: i64, messages: &[i64]) -> AppResult<()> {
        let which = json!({ "chat_id": chat, "message_ids": messages });
        self.call("deleteMessages", &which, TIMEOUT).await.map(drop)
    }

    /// The button was heard: it stops turning, and `words` show for a moment.
    pub async fn heard(&self, call: &str, words: &str) -> AppResult<()> {
        let which = json!({ "callback_query_id": call, "text": words });
        self.call("answerCallbackQuery", &which, TIMEOUT).await.map(drop)
    }

    async fn call(&self, method: &str, with: &Value, timeout: Duration) -> AppResult<Value> {
        let request = (self.client.post(format!("{}/{method}", self.address)))
            .header(CONTENT_TYPE, "application/json")
            .body(with.to_string());
        answer(request.timeout(timeout)).await
    }
}

/// The result in the answer to `request`.
async fn answer(request: RequestBuilder) -> AppResult<Value> {
    let mut response = request.send().await.map_err(|_| offline())?;
    let status = response.status().as_u16();
    let mut body = Vec::new();
    while let Some(part) = response.chunk().await.map_err(|_| offline())? {
        if body.len() + part.len() > ANSWER_MAX {
            return Err(failed(status));
        }
        body.extend_from_slice(&part);
    }
    let mut answer: Value = serde_json::from_slice(&body).unwrap_or_default();
    if answer["ok"] == true {
        return Ok(answer["result"].take());
    }
    let why = answer["description"].as_str().unwrap_or_default();
    if why.contains("message is not modified") {
        // It says that already.
        return Ok(Value::Null);
    }
    Err(match status {
        // A token that never was one is not found.
        401 | 404 => bad_token(),
        403 => AppError::new(BLOCKED, i18n::t("errors.phoneBlocked")),
        409 => AppError::new(BUSY, i18n::t("errors.phoneBusy")),
        status => failed(status),
    })
}

fn update(update: &Value) -> Option<Update> {
    let id = update["update_id"].as_i64()?;
    let (message, call) = (&update["message"], &update["callback_query"]);
    let private = |message: &Value| message["chat"]["type"] == "private";
    let from = |from: &Value| from["id"].as_i64();
    let known = if private(message) {
        let words = message["text"].as_str().unwrap_or_default().to_owned();
        from(&message["from"]).map(|from| (from, What::Words(words)))
    } else if private(&call["message"]) {
        let text = |name: &str| call[name].as_str().unwrap_or_default().to_owned();
        let (data, call_id) = (text("data"), text("id"));
        from(&call["from"]).map(|from| (from, What::Button { call: call_id, data }))
    } else {
        None
    };
    // It counts as read all the same.
    let (from, what) = known.unwrap_or((0, What::Other));
    let place = if from == 0 {
        &Value::Null
    } else if private(message) {
        message
    } else {
        &call["message"]
    };
    let who = if private(message) {
        &message["from"]
    } else {
        &call["from"]
    };
    let name = who["first_name"].as_str().unwrap_or_default().to_owned();
    Some(Update {
        id,
        from,
        name,
        message: place["message_id"].as_i64(),
        what,
    })
}

pub fn bad_token() -> AppError {
    AppError::new(BAD_TOKEN, i18n::t("errors.phoneToken"))
}

fn offline() -> AppError {
    AppError::offline(i18n::t("errors.phoneOffline"))
}

fn failed(status: u16) -> AppError {
    AppError::unavailable(i18n::tf("errors.phoneFailed", &[("status", &status)]))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::{Arc, Mutex};

    pub const TOKEN: &str = "123456:AAaaBBbbCCccDDddEEeeFFff";

    /// What was sent: the method and the body.
    pub type Sent = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

    /// A Telegram on this computer. `answer` gets the method and the body, and returns the status and the result.
    pub fn serve(answer: impl Fn(&str, &[u8]) -> (u16, Value) + Send + Sync + 'static) -> (String, Sent) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let sent = Sent::default();
        let (log, answer) = (sent.clone(), Arc::new(answer));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let (mut stream, log, answer) = (stream.unwrap(), log.clone(), answer.clone());
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let head: Vec<String> = (reader.by_ref().lines())
                        .map_while(Result::ok)
                        .take_while(|line| !line.is_empty())
                        .collect();
                    let Some(path) = head.first().and_then(|first| first.split(' ').nth(1)) else {
                        return;
                    };
                    let length = head.iter().find_map(|line| {
                        let (name, value) = line.split_once(": ")?;
                        name.eq_ignore_ascii_case("content-length")
                            .then(|| value.parse().ok())?
                    });
                    let mut body = vec![0; length.unwrap_or(0)];
                    reader.read_exact(&mut body).unwrap();
                    let (status, result) = match path.strip_prefix(&format!("/bot{TOKEN}/")) {
                        Some(method) => {
                            log.lock().unwrap().push((method.to_owned(), body.clone()));
                            answer(method, &body)
                        }
                        None => (401, Value::Null),
                    };
                    let answer = match status {
                        200 => json!({ "ok": true, "result": result }),
                        _ => json!({ "ok": false, "error_code": status, "description": "no" }),
                    }
                    .to_string();
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                        answer.len()
                    );
                });
            }
        });
        (server, sent)
    }

    #[test]
    fn only_a_token_goes_into_the_address() {
        for bad in [
            "",
            "abc",
            "12:short",
            "x1:AAaaBBbbCCccDDddEEeeFFff",
            "12:AAaaBBbbCCccDDddEE/../x",
            "12:AAaaBBbbCC ccDDddEEee",
        ] {
            assert_eq!(Bot::new(SERVER, bad).err().unwrap().code, BAD_TOKEN, "{bad}");
        }
        assert!(Bot::new(SERVER, &format!(" {TOKEN}\n")).is_ok());
    }

    #[tokio::test]
    async fn refusals_say_what_is_wrong_without_the_token() {
        for (status, code) in [
            (401, BAD_TOKEN),
            (403, BLOCKED),
            (409, BUSY),
            (429, "UNAVAILABLE"),
            (500, "UNAVAILABLE"),
        ] {
            let (server, _) = serve(move |_, _| (status, Value::Null));
            let refused = Bot::new(&server, TOKEN).unwrap().name().await.unwrap_err();
            assert_eq!(refused.code, code);
            assert!(!refused.to_string().contains("AAaa"));
        }
        let gone = Bot::new("http://127.0.0.1:9", TOKEN).unwrap();
        let refused = gone.name().await.unwrap_err();
        assert!(refused.code == "OFFLINE" && !refused.to_string().contains("AAaa"));
    }

    #[tokio::test]
    async fn a_message_comes_without_its_effect_when_that_is_refused() {
        let (server, sent) = serve(
            |_, body| match String::from_utf8_lossy(body).contains("message_effect_id") {
                true => (400, Value::Null),
                false => (200, json!({ "message_id": 9 })),
            },
        );
        let mut reply = Reply::text("a".into());
        reply.effect = Some("1");
        let bot = Bot::new(&server, TOKEN).unwrap();
        assert_eq!(bot.say(7, &reply).await.unwrap(), 9);
        assert_eq!(sent.lock().unwrap().len(), 2);
        bot.edit(7, 9, &reply).await.unwrap();
    }

    #[test]
    fn only_private_chats_are_understood() {
        let words = |kind: &str| json!({"update_id": 5, "message": {"message_id": 3, "text": "a", "from": {"id": 7}, "chat": {"id": 7, "type": kind}}});
        let of = |from, what| {
            let message = (from != 0).then_some(3);
            Some(Update {
                id: 5,
                from,
                name: String::new(),
                message,
                what,
            })
        };
        assert_eq!(update(&words("private")), of(7, What::Words("a".into())));
        assert_eq!(update(&words("group")), of(0, What::Other));
        let button = json!({"update_id": 5, "callback_query": {
            "id": "c", "data": "all", "from": {"id": 7}, "message": {"message_id": 3, "chat": {"id": 7, "type": "private"}},
        }});
        let (call, data) = ("c".into(), "all".into());
        assert_eq!(update(&button), of(7, What::Button { call, data }));
        assert_eq!(update(&json!({"update_id": 5, "poll": {}})), of(0, What::Other));
    }
}
