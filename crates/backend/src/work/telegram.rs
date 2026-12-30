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
/// Buttons in a row under a message, and at most.
const ROW: usize = 2;
const BUTTONS_MAX: usize = 60;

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

/// What stands on a button, and what it says when it is pressed.
pub type Button = (String, String);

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

    /// Sends a message. Only numbers and words of the app go in there.
    pub async fn say(&self, chat: i64, words: &str, buttons: &[Button]) -> AppResult<()> {
        let mut message = json!({ "chat_id": chat, "text": words });
        if !buttons.is_empty() {
            let rows: Vec<Vec<Value>> = buttons[..buttons.len().min(BUTTONS_MAX)]
                .chunks(ROW)
                .map(|row| {
                    row.iter()
                        .map(|(text, data)| json!({ "text": text, "callback_data": data }))
                        .collect()
                })
                .collect();
            message["reply_markup"] = json!({ "inline_keyboard": rows });
        }
        self.call("sendMessage", &message, TIMEOUT).await.map(drop)
    }

    /// Sends the PDF as a file `name`, and returns the number of the message to delete it later.
    pub async fn send(&self, chat: i64, name: &str, pdf: &[u8]) -> AppResult<i64> {
        let boundary = "----TinyWorld0c6a4be1d2f8472e95d7";
        let mut form = format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"chat_id\"\r\n\r\n{chat}\r\n\
             --{boundary}\r\nContent-Disposition: form-data; name=\"document\"; filename=\"{name}\"\r\n\
             Content-Type: application/pdf\r\n\r\n"
        )
        .into_bytes();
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
    Some(Update { id, from, what })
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

    #[test]
    fn only_private_chats_are_understood() {
        let words = |kind: &str| json!({"update_id": 5, "message": {"text": "a", "from": {"id": 7}, "chat": {"id": 7, "type": kind}}});
        let of = |from, what| Some(Update { id: 5, from, what });
        assert_eq!(update(&words("private")), of(7, What::Words("a".into())));
        assert_eq!(update(&words("group")), of(0, What::Other));
        let button = json!({"update_id": 5, "callback_query": {
            "id": "c", "data": "all", "from": {"id": 7}, "message": {"chat": {"id": 7, "type": "private"}},
        }});
        let (call, data) = ("c".into(), "all".into());
        assert_eq!(update(&button), of(7, What::Button { call, data }));
        assert_eq!(update(&json!({"update_id": 5, "poll": {}})), of(0, What::Other));
    }
}
