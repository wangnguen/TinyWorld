//! Nối với tiến trình giao diện (Cài đặt, khung chat: Tauri + React, chạy `tinyworld.exe --ui` lúc cần). Đóng cửa sổ thì
//! tiến trình đó chỉ ẩn cửa sổ, mấy phút không mở lại mới thoát; sắp mở (bấm icon khay, con trỏ dừng trên pet lúc đã bật
//! chat) thì overlay bảo nó dựng sẵn cửa sổ ẩn, khỏi chờ WebView2 khởi động lúc mở. Overlay nghe ở cổng loopback ngẫu
//! nhiên; tiến trình con nhận cổng và mã bí mật qua biến môi trường `TINYWORLD_IPC` ("cổng mã"), kết nối rồi gửi mã trước
//! tiên. Mỗi dòng một JSON:
//!
//! - giao diện gửi: `{"hello": mã}`, `{"id": n, "call": tên command, "args": {...}}`, `{"closed": "chat"}`
//! - overlay gửi: `{"id": n, "ok": giá trị}` hoặc `{"id": n, "err": AppError}`, `{"event": tên, "payload": ...,
//!   "to": cửa sổ | null}`, `{"open": "settings"}`, `{"open": "chat", ...}`, `{"open": "import", "pet": ...,
//!   "title": ...}`, `{"warm": cửa sổ}` (dựng sẵn),
//!   `{"cool": cửa sổ}` (thôi dựng sẵn), `{"keepNotes": bool, "title": ...}`, `{"close": "chat"}`, `{"title": ...}`, `{"quit": true}`
//!
//! Chỉ một tiến trình giao diện được nối mỗi lúc; mất kết nối thì lần mở sau chạy tiến trình mới.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard};
use tinyworld_backend::error::AppError;
use tinyworld_backend::vitals;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, GetForegroundWindow, GetWindowThreadProcessId,
};

/// Biến môi trường tiến trình giao diện đọc để nối về overlay.
pub const ENV: &str = "TINYWORLD_IPC";
/// Tên các cửa sổ của tiến trình giao diện.
pub const SETTINGS: &str = "settings";
pub const CHAT: &str = "chat";
pub const IMPORT: &str = "import";
pub const NOTES: &str = "notes";
/// With less free memory than this no window is prepared (`can_prepare`).
const SPARE_MEMORY: u64 = 1 << 30;

/// Đầu ghi của kết nối, dùng chung giữa vòng lặp chính và các tác vụ trả lời chậm (chat, tìm thành phố).
#[derive(Clone)]
pub struct Writer(Arc<Mutex<TcpStream>>);

impl Writer {
    pub fn send(&self, message: &Value) {
        let mut line = message.to_string();
        line.push('\n');
        let mut stream = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = stream.write_all(line.as_bytes()) {
            log!("Không gửi được cho cửa sổ giao diện: {e}");
        }
    }

    pub fn reply(&self, id: u64, result: Result<Value, AppError>) {
        self.send(&match result {
            Ok(value) => json!({ "id": id, "ok": value }),
            Err(e) => json!({ "id": id, "err": e }),
        });
    }
}

/// Tin từ tiến trình giao diện, đưa vào vòng lặp chính.
pub enum Message {
    Connected(Writer),
    /// Gọi command; trả lời vào `writer`.
    Call {
        id: u64,
        name: String,
        args: Value,
        writer: Writer,
    },
    /// Cửa sổ chat vừa đóng.
    ChatClosed,
    Disconnected,
}

pub struct Ipc(Arc<Mutex<Shared>>);

/// Dùng chung giữa vòng lặp chính và khay (`Launcher`).
struct Shared {
    /// Exe chạy được `--ui`; `None` thì không mở được cửa sổ nào.
    exe: Option<PathBuf>,
    /// Giá trị `ENV` cho tiến trình con.
    env: String,
    writer: Option<Writer>,
    child: Option<Child>,
    /// Tin chờ gửi lúc tiến trình giao diện vừa nối (mở cửa sổ nào).
    pending: Vec<Value>,
    /// Cửa sổ đang dựng sẵn mà chưa mở.
    warm: Vec<&'static str>,
    /// The UI process was told to keep the Notes window ready (`Ipc::keep_notes`).
    kept: bool,
}

impl Shared {
    fn running(&mut self) -> bool {
        self.child
            .as_mut()
            .is_some_and(|child| matches!(child.try_wait(), Ok(None)))
    }

    /// Gửi ngay nếu tiến trình giao diện đang nối, chưa nối thì chờ lúc nối; chưa chạy thì chạy nếu `launch`.
    fn send(&mut self, message: Value, launch: bool) {
        if let Some(writer) = &self.writer {
            writer.send(&message);
            return;
        }
        if self.running() {
            self.pending.push(message);
            return;
        }
        let Some(exe) = self.exe.as_ref().filter(|_| launch) else {
            return;
        };
        match Command::new(exe).arg("--ui").env(ENV, &self.env).spawn() {
            Ok(child) => {
                self.child = Some(child);
                // Tin chờ của tiến trình trước (thoát trước khi kịp nối) không còn đúng.
                self.pending = vec![message];
                self.warm.clear();
                self.kept = false;
            }
            Err(e) => log!("Không chạy được tiến trình giao diện {}: {e}", exe.display()),
        }
    }

    fn warm(&mut self, window: &'static str) {
        if self.exe.is_none() || self.warm.contains(&window) {
            return;
        }
        if !self.has_room() {
            return;
        }
        self.send(json!({ "warm": window }), true);
        self.warm.push(window);
    }

    /// The UI process runs already, or this PC can start it ahead of time.
    fn has_room(&mut self) -> bool {
        self.running() || {
            let cores = std::thread::available_parallelism().map_or(1, NonZero::get);
            let (used, total) = vitals::memory();
            can_prepare(cores, total.saturating_sub(used))
        }
    }

    fn keep_notes(&mut self, on: bool, title: &str) {
        if self.kept == on || self.exe.is_none() || (on && !self.has_room()) {
            return;
        }
        self.send(json!({ "keepNotes": on, "title": title }), on);
        self.kept = on;
    }
}

/// Whether this PC can get a window ready that may never be opened. That takes some 110 MB, and on a single core the pets
/// freeze for about a second. Without it the window opens up to a second later.
fn can_prepare(cores: usize, free: u64) -> bool {
    cores > 1 && free >= SPARE_MEMORY
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

impl Ipc {
    /// Mở cổng nghe; mỗi tin nhận được thì gửi vào `tx` rồi gọi `wake`. Bản dev ghi cổng và mã vào `debug` để
    /// script thử nối vào gọi command (`{"hello": mã, "debug": true}`, không thay kết nối của cửa sổ giao diện).
    pub fn start(tx: Sender<Message>, wake: fn(), exe: Option<PathBuf>, debug: Option<&Path>) -> std::io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = listener.local_addr()?.port();
        let token = token();
        if let Some(path) = debug.filter(|_| cfg!(debug_assertions)) {
            std::fs::write(path, json!({ "port": port, "token": token }).to_string())?;
        }
        let env = format!("{port} {token}");
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (expected, tx) = (token.clone(), tx.clone());
                std::thread::spawn(move || serve(stream, &expected, &tx, wake));
            }
        });
        let shared = Shared {
            exe,
            env,
            writer: None,
            child: None,
            pending: Vec::new(),
            warm: Vec::new(),
            kept: false,
        };
        Ok(Self(Arc::new(Mutex::new(shared))))
    }

    /// Cho khay dựng sẵn Cài đặt.
    pub fn launcher(&self) -> Launcher {
        Launcher(self.0.clone())
    }

    pub fn connected(&mut self, writer: Writer) {
        let mut shared = lock(&self.0);
        for message in shared.pending.drain(..) {
            writer.send(&message);
        }
        shared.writer = Some(writer);
    }

    pub fn disconnected(&mut self) {
        let mut shared = lock(&self.0);
        shared.writer = None;
        shared.pending.clear();
        shared.warm.clear();
        shared.kept = false;
        if let Some(mut child) = shared.child.take() {
            let _ = child.try_wait();
        }
    }

    /// Mở cửa sổ `message["open"]`: gửi cho tiến trình giao diện, chưa chạy thì chạy rồi gửi lúc nó nối.
    pub fn open(&mut self, message: Value) {
        let mut shared = lock(&self.0);
        shared.warm.retain(|window| message["open"] != *window);
        shared.send(message, true);
        if shared.exe.is_none() {
            log!("Không có tiến trình giao diện để mở cửa sổ.");
        }
        // Tiến trình giao diện chạy từ trước không tự đưa cửa sổ lên trước được; overlay vừa được bấm (khay, pet) nên
        // cho phép nó.
        if let Some(child) = &shared.child {
            // SAFETY: takes the number of a process.
            unsafe {
                let _ = AllowSetForegroundWindow(child.id());
            }
        }
    }

    /// The window in use belongs to the UI process.
    pub fn in_front(&self) -> bool {
        let shared = lock(&self.0);
        let mut owner = 0u32;
        // SAFETY: `owner` outlives the call; a missing foreground window leaves it at 0.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut owner)) };
        shared.child.as_ref().is_some_and(|child| child.id() == owner)
    }

    /// `window` may open soon: builds it hidden and starts the UI process if needed. Does nothing when it is already being
    /// prepared, or on a PC too weak for it (`can_prepare`).
    pub fn warm(&mut self, window: &'static str) {
        lock(&self.0).warm(window);
    }

    /// Keeps the Notes window ready out of sight as long as `on`, so that a task is there at once after a click. Does
    /// nothing on a PC too weak for it; asked again later it may have room.
    pub fn keep_notes(&mut self, on: bool, title: &str) {
        lock(&self.0).keep_notes(on, title);
    }

    /// Thôi dựng sẵn `window` (chưa mở): tiến trình giao diện đóng cửa sổ đó, không còn cửa sổ nào thì thoát.
    pub fn cool(&mut self, window: &str) {
        let mut shared = lock(&self.0);
        let Some(i) = shared.warm.iter().position(|w| *w == window) else {
            return;
        };
        shared.warm.remove(i);
        // Chưa kịp gửi thì bỏ luôn tin dựng sẵn.
        let warm = json!({ "warm": window });
        shared.pending.retain(|message| *message != warm);
        shared.send(json!({ "cool": window }), false);
    }

    /// Gửi tin cho tiến trình giao diện nếu đang chạy (không chạy thì thôi: chưa có cửa sổ nào cần biết).
    pub fn send(&self, message: Value) {
        if let Some(writer) = &lock(&self.0).writer {
            writer.send(&message);
        }
    }

    /// Gửi event cho cửa sổ `to` (hoặc mọi cửa sổ).
    pub fn event(&self, name: &str, payload: Value, to: Option<&str>) {
        self.send(json!({ "event": name, "payload": payload, "to": to }));
    }

    /// App thoát: đóng luôn các cửa sổ giao diện.
    pub fn quit(&mut self) {
        self.send(json!({ "quit": true }));
        lock(&self.0).writer = None;
    }
}

/// Luồng khay gọi lúc bấm icon, ngay trước khi menu hiện, để khỏi chờ vòng lặp chính.
#[derive(Clone)]
pub struct Launcher(Arc<Mutex<Shared>>);

impl Launcher {
    /// Prepares Settings hidden, so that choosing it in the menu shows it at once; if the menu closes without that, the
    /// main loop calls `cool`. Follows the same rule as `Ipc::warm`.
    pub fn warm_settings(&self) {
        lock(&self.0).warm(SETTINGS);
    }
}

/// Mã bí mật cho một lần chạy: tiến trình khác trên máy không đoán được để gọi command.
fn token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    (0..4)
        .map(|i| {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u64(i);
            hasher.write_u128(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos()),
            );
            format!("{:016x}", hasher.finish())
        })
        .collect()
}

/// Đọc một kết nối tới khi đóng. Dòng đầu phải là mã bí mật, sai thì bỏ kết nối.
fn serve(stream: TcpStream, token: &str, tx: &Sender<Message>, wake: fn()) {
    let Ok(read) = stream.try_clone() else {
        return;
    };
    let mut lines = BufReader::new(read).lines();
    let hello = lines
        .next()
        .and_then(Result::ok)
        .and_then(|line| serde_json::from_str::<Value>(&line).ok());
    if hello.as_ref().and_then(|h| h["hello"].as_str()) != Some(token) {
        log!("Kết nối giao diện sai mã, bỏ qua.");
        return;
    }
    let send = |message| {
        let _ = tx.send(message);
        wake();
    };
    let writer = Writer(Arc::new(Mutex::new(stream)));
    let debug = cfg!(debug_assertions) && hello.as_ref().is_some_and(|h| h["debug"] == true);
    if !debug {
        send(Message::Connected(writer.clone()));
    }
    for line in lines {
        let Ok(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if let (Some(id), Some(name)) = (message["id"].as_u64(), message["call"].as_str()) {
            send(Message::Call {
                id,
                name: name.to_owned(),
                args: message["args"].clone(),
                writer: writer.clone(),
            });
        } else if message["closed"] == "chat" {
            send(Message::ChatClosed);
        }
    }
    if !debug {
        send(Message::Disconnected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

    #[test]
    fn a_weak_pc_prepares_no_window() {
        assert!(can_prepare(2, 4 << 30));
        assert!(!can_prepare(1, 4 << 30), "a single core");
        assert!(!can_prepare(8, 600 << 20), "little memory left");
        assert!(!can_prepare(8, 0), "Windows did not tell");
    }

    const WAIT: Duration = Duration::from_secs(5);

    /// The overlay's side with its messages, and the port and token a window gets.
    fn overlay() -> (Ipc, Receiver<Message>, u16, String) {
        let (tx, rx) = mpsc::channel();
        let ipc = Ipc::start(tx, || {}, None, None).unwrap();
        let env = lock(&ipc.0).env.clone();
        let (port, token) = env.split_once(' ').unwrap();
        (ipc, rx, port.parse().unwrap(), token.to_owned())
    }

    /// A window process as the overlay sees it.
    struct Window {
        stream: TcpStream,
        lines: std::io::Lines<BufReader<TcpStream>>,
    }

    impl Window {
        fn connect(port: u16, first: &str) -> Self {
            let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            stream.set_read_timeout(Some(WAIT)).unwrap();
            stream.write_all(first.as_bytes()).unwrap();
            let lines = BufReader::new(stream.try_clone().unwrap()).lines();
            Self { stream, lines }
        }

        fn say(&mut self, line: &str) {
            self.stream.write_all(format!("{line}\n").as_bytes()).unwrap();
        }

        fn hear(&mut self) -> Value {
            serde_json::from_str(&self.lines.next().unwrap().unwrap()).unwrap()
        }
    }

    fn hello(token: &str) -> String {
        format!("{}\n", json!({ "hello": token }))
    }

    fn connected(rx: &Receiver<Message>) -> Writer {
        match rx.recv_timeout(WAIT).unwrap() {
            Message::Connected(writer) => writer,
            _ => panic!("something came before the connection"),
        }
    }

    #[test]
    fn a_wrong_token_or_none_is_turned_away() {
        let (_ipc, rx, port, token) = overlay();
        for first in [
            hello("guess"),
            hello(&token[1..]),
            "{\"id\":1,\"call\":\"quit\"}\n".into(),
            "not json\n".into(),
            "\n".into(),
        ] {
            let mut window = Window::connect(port, &first);
            // It is hung up on without a word, and what it asks for afterwards never arrives.
            let _ = window.stream.write_all(b"{\"id\":1,\"call\":\"quit\"}\n");
            let mut rest = Vec::new();
            let _ = window.stream.read_to_end(&mut rest);
            assert!(rest.is_empty(), "{first:?} got an answer");
        }
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn calls_arrive_in_order_and_answers_find_their_way_back() {
        let (_ipc, rx, port, token) = overlay();
        let mut window = Window::connect(port, &hello(&token));
        connected(&rx);
        window.say(r#"{"id":7,"call":"set_settings","args":{"settings":{"lang":"Tiếng Việt"}}}"#);
        // Broken or unknown lines are skipped, the next ones still count.
        for line in [
            "{",
            "",
            "[]",
            r#"{"id":-1,"call":"x"}"#,
            r#"{"id":8}"#,
            r#"{"closed":"settings"}"#,
        ] {
            window.say(line);
        }
        window.say(r#"{"closed":"chat"}"#);
        window.say(r#"{"id":9,"call":"tackle"}"#);

        let Message::Call { id, name, args, writer } = rx.recv_timeout(WAIT).unwrap() else {
            panic!("no call");
        };
        assert_eq!((id, name.as_str()), (7, "set_settings"));
        assert_eq!(args["settings"]["lang"], "Tiếng Việt");
        assert!(matches!(rx.recv_timeout(WAIT).unwrap(), Message::ChatClosed));
        let Message::Call { id: later, args, .. } = rx.recv_timeout(WAIT).unwrap() else {
            panic!("no second call");
        };
        assert!(args.is_null());

        // The slow answer comes last although it was asked for first.
        writer.reply(later, Ok(json!({ "coins": 3 })));
        writer.reply(id, Err(AppError::bad_request("hai\ndòng")));
        assert_eq!(window.hear(), json!({ "id": 9, "ok": { "coins": 3 } }));
        let answer = window.hear();
        assert_eq!(answer["id"], 7);
        assert_eq!(answer["err"]["message"], "hai\ndòng");
    }

    #[test]
    fn answers_from_many_threads_stay_whole() {
        let (_ipc, rx, port, token) = overlay();
        let mut window = Window::connect(port, &hello(&token));
        let writer = connected(&rx);
        let long = "x".repeat(20_000);
        let threads: Vec<_> = (0..8u64)
            .map(|t| {
                let (writer, long) = (writer.clone(), long.clone());
                std::thread::spawn(move || (0..20).for_each(|i| writer.reply(t * 100 + i, Ok(json!(long)))))
            })
            .collect();
        let mut seen: Vec<u64> = (0..160)
            .map(|_| {
                let answer = window.hear();
                assert_eq!(answer["ok"].as_str().map(str::len), Some(long.len()));
                answer["id"].as_u64().unwrap()
            })
            .collect();
        threads.into_iter().for_each(|t| t.join().unwrap());
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 160);
    }

    #[test]
    fn events_reach_the_window_until_it_leaves() {
        let (mut ipc, rx, port, token) = overlay();
        // Nobody listens yet: the event is dropped, not kept.
        ipc.event("early", json!(1), None);
        let mut window = Window::connect(port, &hello(&token));
        ipc.connected(connected(&rx));
        ipc.event("focus-changed", json!({ "today": 1 }), Some("settings"));
        assert_eq!(
            window.hear(),
            json!({ "event": "focus-changed", "payload": { "today": 1 }, "to": "settings" })
        );
        drop(window);
        assert!(matches!(rx.recv_timeout(WAIT).unwrap(), Message::Disconnected));
        ipc.disconnected();
        ipc.event("late", json!(1), None);
        // The next window process connects as before.
        let mut next = Window::connect(port, &hello(&token));
        ipc.connected(connected(&rx));
        ipc.quit();
        assert_eq!(next.hear(), json!({ "quit": true }));
        assert!(lock(&ipc.0).writer.is_none(), "still talks to it after quitting");
    }

    #[test]
    fn messages_wait_for_a_window_process_that_is_starting() {
        let (mut ipc, rx, port, token) = overlay();
        {
            let mut shared = lock(&ipc.0);
            shared.pending = vec![json!({ "warm": SETTINGS }), json!({ "open": SETTINGS })];
            shared.warm = vec![SETTINGS];
        }
        let mut window = Window::connect(port, &hello(&token));
        ipc.connected(connected(&rx));
        assert_eq!(window.hear(), json!({ "warm": "settings" }));
        assert_eq!(window.hear(), json!({ "open": "settings" }));
        // A prepared window that is not wanted any more is told so once.
        ipc.cool(SETTINGS);
        ipc.cool(SETTINGS);
        ipc.event("next", json!(null), None);
        assert_eq!(window.hear(), json!({ "cool": "settings" }));
        assert_eq!(window.hear()["event"], "next");
    }

    #[test]
    fn every_run_has_its_own_token() {
        let (a, b) = (token(), token());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
    }
}
