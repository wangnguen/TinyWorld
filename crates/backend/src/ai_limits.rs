//! How much of the plan limits of Claude Code, Codex and Antigravity is left, for the tools that are installed.
//!
//! The tools are asked themselves, `claude -p /usage`, `codex app-server` and `agy -p /usage`, so the app never touches
//! their sign-in. They answer without calling a model, which costs no tokens; should Claude Code or Antigravity ever
//! report a cost for it, it is not asked again (`Answer::Costly`). Nothing runs unless somebody watches (`Watch::set`).
//! Signing in is up to the tool as well: `Watch::sign_in` opens its own command in a console window.

use crate::{activity, shell};
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_TIMEOUT};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject};
use windows::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW, WaitForSingleObject};
use windows::Win32::UI::Shell::{
    SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

/// The tools are asked again this often, and by a click at most this often.
const EVERY: Duration = Duration::from_secs(5 * 60);
const GAP: Duration = Duration::from_secs(20);
/// The same after a tool could not be read.
const RETRY_GAP: Duration = Duration::from_secs(3);
/// The same after a limit has started again, should the tool not answer.
const RESET_GAP: Duration = Duration::from_secs(60);
/// How often to look whether it is time, and whether the user is done signing in.
const TICK: Duration = Duration::from_secs(20);
const SIGN_IN_TICK: Duration = Duration::from_secs(1);
/// With nobody at the computer the tools are left alone.
const IDLE_MS: u64 = 10 * 60_000;
/// A tool that has not answered by then is ended.
const PATIENCE: Duration = Duration::from_secs(40);
const GOODBYE: Duration = Duration::from_secs(3);
/// The same when it only has to tell its version, for which the user waits.
#[cfg(not(test))]
const VERSION_PATIENCE: Duration = Duration::from_secs(3);
/// The tests compare versions. A busy computer can take longer than 3 s to start the scripts that tell them.
#[cfg(test)]
const VERSION_PATIENCE: Duration = PATIENCE;
/// Numbers older than this are not shown when the tool stops answering (seconds).
const STALE: i64 = 60 * 60;

pub const SESSION_MINUTES: u32 = 5 * 60;
pub const WEEK_MINUTES: u32 = 7 * 24 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Claude,
    Codex,
    Antigravity,
}

impl Tool {
    pub const ALL: [Self; 3] = [Self::Claude, Self::Codex, Self::Antigravity];

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude",
            Self::Codex => "Codex",
            Self::Antigravity => "Antigravity",
        }
    }

    /// As written in settings and on the command line.
    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Antigravity => "antigravity",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.id() == id)
    }

    /// What the program of the tool wants to hear to sign in.
    fn sign_in(self) -> &'static str {
        match self {
            Self::Claude => "auth login",
            Self::Codex | Self::Antigravity => "login",
        }
    }
}

/// One limit of a plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    /// How long it lasts.
    pub minutes: u32,
    /// Only counts this model, or this group of models.
    pub model: Option<String>,
    /// Percent.
    pub left: f64,
    /// When it is full again (Unix seconds).
    pub resets: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Asked for the first time.
    Waiting,
    /// Read at `at` (Unix seconds).
    Ready {
        windows: Vec<Window>,
        at: i64,
    },
    SignedOut,
    /// The console window of the tool is open.
    SigningIn,
    /// Pays per use with an API key, which has no such limits.
    NoPlan,
    Failed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Limits {
    pub tool: Tool,
    pub state: State,
    /// Being asked right now.
    pub busy: bool,
}

enum Order {
    Set(Vec<Tool>),
    Refresh,
    SignIn(Tool),
    /// From the thread that asked the tool.
    Answered(Tool, Answer),
}

pub struct Watch(Sender<Order>);

impl Watch {
    /// The tools to ask; none stops everything.
    pub fn set(&self, tools: Vec<Tool>) {
        let _ = self.0.send(Order::Set(tools));
    }

    /// Ask now, unless that was just done.
    pub fn refresh(&self) {
        let _ = self.0.send(Order::Refresh);
    }

    /// Opens the console window in which `tool` signs in, and asks it again once that is closed.
    pub fn sign_in(&self, tool: Tool) {
        let _ = self.0.send(Order::SignIn(tool));
    }
}

/// Starts the thread, which waits for `Watch::set` and lives as long as the app. `send` gets the installed tools
/// whenever something changed.
pub fn spawn(send: impl Fn(Vec<Limits>) + Send + 'static) -> Watch {
    let (tx, rx) = mpsc::channel();
    let answers = tx.clone();
    std::thread::spawn(move || watch(&rx, &answers, &send));
    Watch(tx)
}

/// Never waits for a tool, so that one that hangs holds up neither the other nor a click.
fn watch(orders: &Receiver<Order>, answers: &Sender<Order>, send: &impl Fn(Vec<Limits>)) {
    let mut chosen: Vec<Tool> = Vec::new();
    let mut tools = Tool::ALL.map(Known::new);
    let mut told = None;
    loop {
        let signing_in = tools.iter().any(|known| known.console.is_some());
        let order = if chosen.is_empty() {
            orders.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            orders.recv_timeout(if signing_in { SIGN_IN_TICK } else { TICK })
        };
        let mut refresh = false;
        match order {
            Ok(Order::Set(next)) => (chosen, told) = (next, None),
            Ok(Order::Refresh) => refresh = true,
            Ok(Order::SignIn(tool)) => tools[tool as usize].sign_in(),
            Ok(Order::Answered(tool, answer)) => tools[tool as usize].answered(answer),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let away = activity::idle_ms().is_some_and(|ms| ms > IDLE_MS);
        for tool in &chosen {
            let known = &mut tools[*tool as usize];
            known.look_at_console();
            if known.due(refresh, away, now()) {
                known.ask(answers);
            }
        }
        let installed = chosen
            .iter()
            .map(|tool| &tools[*tool as usize])
            .filter(|known| known.installed);
        let news = Some(installed.map(|known| known.limits.clone()).collect::<Vec<_>>());
        if !chosen.is_empty() && news != told {
            send(news.clone().unwrap_or_default());
            told = news;
        }
    }
}

/// One tool and how it is doing.
struct Known {
    limits: Limits,
    installed: bool,
    asked: Option<Instant>,
    /// It charged for an answer.
    costly: bool,
    /// The user signs in there.
    console: Option<Console>,
}

impl Known {
    fn new(tool: Tool) -> Self {
        Self {
            limits: Limits {
                tool,
                state: State::Waiting,
                busy: false,
            },
            installed: false,
            asked: None,
            costly: false,
            console: None,
        }
    }

    /// Whether to ask it now. `away`: nobody is at the computer.
    fn due(&self, refresh: bool, away: bool, now: i64) -> bool {
        if self.limits.busy || self.console.is_some() {
            return false;
        }
        let Some(since) = self.asked.map(|at| at.elapsed()) else {
            return true;
        };
        let gap = if self.limits.state == State::Failed {
            RETRY_GAP
        } else {
            GAP
        };
        refresh && since >= gap
            || !away && (since >= EVERY || since >= RESET_GAP && started_again(&self.limits.state, now))
    }

    /// Asks on a thread of its own, which sends `Order::Answered`.
    fn ask(&mut self, answers: &Sender<Order>) {
        self.asked = Some(Instant::now());
        let tool = self.limits.tool;
        let program = find(tool);
        self.installed = program.is_some();
        let Some(program) = program else { return };
        if self.costly {
            return self.answered(Answer::Failed);
        }
        self.limits.busy = true;
        let answers = answers.clone();
        std::thread::spawn(move || {
            let answer = ask(tool, &program).unwrap_or_else(|e| {
                log!("Could not ask {}: {e}", tool.name());
                Answer::Failed
            });
            let _ = answers.send(Order::Answered(tool, answer));
        });
    }

    fn answered(&mut self, answer: Answer) {
        self.limits.busy = false;
        if answer == Answer::Costly {
            log!(
                "{} charged for its limits, so it is not asked again.",
                self.limits.tool.name()
            );
            self.costly = true;
        }
        // The user began to sign in meanwhile: asked again once that is over.
        if self.console.is_none() {
            self.limits.state = next_state(&self.limits.state, answer, now());
        }
    }

    fn sign_in(&mut self) {
        let tool = self.limits.tool;
        if self.limits.state != State::SignedOut || self.console.is_some() {
            return;
        }
        let Some(program) = find(tool) else { return };
        match Console::open(&program, tool.sign_in()) {
            Ok(console) => {
                self.console = Some(console);
                self.limits.state = State::SigningIn;
            }
            Err(e) => log!("Could not open the sign-in of {}: {e}", tool.name()),
        }
    }

    /// Once the window is closed the tool is asked again at once.
    fn look_at_console(&mut self) {
        if self.console.take_if(|console| !console.is_open()).is_some() {
            self.limits.state = State::Waiting;
            self.asked = None;
        }
    }
}

fn now() -> i64 {
    Timestamp::now().as_second()
}

/// A limit was used up in part when it was read and has started again since.
fn started_again(state: &State, now: i64) -> bool {
    match state {
        State::Ready { windows, at } => windows
            .iter()
            .filter_map(|window| window.resets)
            .any(|resets| *at < resets && resets + 5 <= now),
        _ => false,
    }
}

/// What a tool said.
#[derive(Debug, PartialEq)]
enum Answer {
    Windows(Vec<Window>),
    SignedOut,
    /// Signed in, but the sign-in seems to be over.
    Expired,
    NoPlan,
    Failed,
    /// It called a model to answer.
    Costly,
}

/// Without an answer the last numbers stay for a while: the internet may just be gone.
fn next_state(before: &State, answer: Answer, now: i64) -> State {
    match answer {
        Answer::Windows(windows) => State::Ready { windows, at: now },
        Answer::SignedOut => State::SignedOut,
        Answer::NoPlan => State::NoPlan,
        Answer::Expired | Answer::Failed | Answer::Costly => match before {
            State::Ready { at, .. } if now - at < STALE => before.clone(),
            _ if answer == Answer::Expired => State::SignedOut,
            _ => State::Failed,
        },
    }
}

fn ask(tool: Tool, program: &Path) -> io::Result<Answer> {
    let until = Instant::now() + PATIENCE;
    match tool {
        Tool::Claude => {
            // Without the user's settings none of their hooks and MCP servers start just for this.
            let mut running = Running::start(
                Command::new(program)
                    .args(["-p", "/usage", "--output-format", "json", "--no-session-persistence"])
                    .args(["--strict-mcp-config", "--setting-sources", ""])
                    .env("DISABLE_AUTOUPDATER", "1"),
            )?;
            drop(running.input.take());
            while let Some(message) = running.next(until) {
                if message["type"] == "result" {
                    let answer = read_claude(&message, Timestamp::now());
                    if answer != Answer::Failed || !only_costs(&message) {
                        return Ok(answer);
                    }
                    let mut asked = Running::start(
                        Command::new(program)
                            .args(["auth", "status"])
                            .env("DISABLE_AUTOUPDATER", "1"),
                    )?;
                    drop(asked.input.take());
                    return Ok(asked.whole(until).map_or(answer, |status| read_status(&status)));
                }
            }
        }
        Tool::Codex => {
            let mut running = Running::start(Command::new(program).arg("app-server"))?;
            let client = json!({ "name": "desktop_widget", "title": "Desktop widget", "version": "1.0.0" });
            running.say(&json!({ "id": 1, "method": "initialize", "params": { "clientInfo": client } }))?;
            while let Some(message) = running.next(until) {
                if message["id"] == 1 {
                    running.say(&json!({ "method": "initialized" }))?;
                    running.say(&json!({ "id": 2, "method": "account/rateLimits/read" }))?;
                } else if message["id"] == 2 {
                    return Ok(read_codex(&message));
                }
            }
        }
        Tool::Antigravity => {
            let agy = |args: &[&str]| {
                let mut command = Command::new(program);
                command.args(args).env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
                command
            };
            // Signed out, `/usage` would open the page to sign in and wait for it, every time. This only looks, and asks
            // the server whether the sign-in still counts. Versions before 1.5.28 do not know it and are not asked.
            let (signed_in, said) = Running::outcome(&mut agy(&["login", "--status"]), until)?;
            if !signed_in || is_api_key(&said) {
                return Ok(read_sign_in(signed_in, &said));
            }
            // It would keep a log file of every question.
            let usage = ["-p", "/usage", "--output-format", "json", "--log-file", "NUL"];
            let mut running = Running::start(&mut agy(&usage))?;
            drop(running.input.take());
            while let Some(message) = running.next(until) {
                if message["status"].is_string() {
                    return Ok(read_antigravity(&message));
                }
            }
        }
    }
    Err(io::Error::new(io::ErrorKind::TimedOut, "no answer"))
}

/// A tool that runs without a window, together with whatever it starts (npm installs a script that starts Node).
struct Running {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<String>,
    job: Option<HANDLE>,
}

impl Running {
    fn start(command: &mut Command) -> io::Result<Self> {
        Self::start_with(command, Stdio::null())
    }

    /// Runs `command` to its end. Whether it did what it should, and everything it said, errors included.
    fn outcome(command: &mut Command, until: Instant) -> io::Result<(bool, String)> {
        let mut running = Self::start_with(command, Stdio::piped())?;
        drop(running.input.take());
        let late = || io::Error::new(io::ErrorKind::TimedOut, "no answer");
        let said = running.text(until).ok_or_else(late)?;
        loop {
            if let Some(status) = running.child.try_wait()? {
                return Ok((status.success(), said));
            }
            if Instant::now() >= until {
                return Err(late());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn start_with(command: &mut Command, errors: Stdio) -> io::Result<Self> {
        let mut child = command
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(errors)
            .creation_flags(CREATE_NO_WINDOW.0 | BELOW_NORMAL_PRIORITY_CLASS.0)
            .spawn()?;
        // SAFETY: the handle of the child is valid while `child` lives; the job is closed in `Drop`.
        let job = unsafe {
            let job = CreateJobObjectW(None, PCWSTR::null()).ok();
            if let Some(job) = job {
                let _ = AssignProcessToJobObject(job, HANDLE(child.as_raw_handle()));
            }
            job
        };
        let (tx, lines) = mpsc::channel();
        if let Some(errors) = child.stderr.take() {
            pass_on(errors, tx.clone());
        }
        if let Some(output) = child.stdout.take() {
            pass_on(output, tx);
        }
        Ok(Self {
            input: child.stdin.take(),
            child,
            lines,
            job,
        })
    }

    fn say(&mut self, message: &Value) -> io::Result<()> {
        let input = self.input.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        writeln!(input, "{message}")?;
        input.flush()
    }

    /// The next line that is JSON; `None` once the tool has ended or the time is over.
    fn next(&self, until: Instant) -> Option<Value> {
        loop {
            let line = self
                .lines
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .ok()?;
            if let Ok(value) = serde_json::from_str(&line) {
                return Some(value);
            }
        }
    }

    /// Everything the tool says until it ends, as one JSON value.
    fn whole(&self, until: Instant) -> Option<Value> {
        serde_json::from_str(&self.text(until)?).ok()
    }

    /// The same as it stands; `None` once the time is over.
    fn text(&self, until: Instant) -> Option<String> {
        let mut text = String::new();
        loop {
            match (self.lines).recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(line) => text.extend([line.as_str(), "\n"]),
                Err(RecvTimeoutError::Disconnected) => return Some(text),
                Err(RecvTimeoutError::Timeout) => return None,
            }
        }
    }
}

/// Sends the lines of `output` on a thread of its own, until one of both ends is gone.
fn pass_on(output: impl io::Read + Send + 'static, lines: Sender<String>) {
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines() {
            if line.is_err() || line.is_ok_and(|line| lines.send(line).is_err()) {
                break;
            }
        }
    });
}

impl Drop for Running {
    fn drop(&mut self) {
        // Both end by themselves after the answer, Codex when its input closes.
        drop(self.input.take());
        let until = Instant::now() + GOODBYE;
        while !matches!(self.child.try_wait(), Ok(Some(_))) {
            if Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            if let Some(job) = self.job {
                // SAFETY: the job holds only what this app started.
                let _ = unsafe { TerminateJobObject(job, 1) };
            }
            let _ = self.child.kill();
            break;
        }
        if let Some(job) = self.job.take() {
            // SAFETY: created in `start` and not used again.
            let _ = unsafe { CloseHandle(job) };
        }
    }
}

/// A console window in which a tool talks to the user.
struct Console(HANDLE);

// SAFETY: a process handle may be used from any thread.
unsafe impl Send for Console {}

impl Console {
    /// Opened by the shell: it also starts the scripts of npm, and gives the program its own console whatever the output
    /// of this app is connected to.
    fn open(program: &Path, args: &str) -> io::Result<Self> {
        let wide = |s: &OsStr| s.encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
        let (file, args) = (wide(program.as_os_str()), wide(OsStr::new(args)));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpFile: PCWSTR(file.as_ptr()),
            lpParameters: PCWSTR(args.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        shell::allow_front();
        // SAFETY: the strings end with 0 and outlive the call; the process handle is closed in `Drop`.
        unsafe { ShellExecuteExW(&mut info)? };
        if info.hProcess.is_invalid() {
            return Err(io::Error::other("no process"));
        }
        Ok(Self(info.hProcess))
    }

    fn is_open(&self) -> bool {
        // SAFETY: the handle is open until `Drop`.
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_TIMEOUT }
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        // SAFETY: from `ShellExecuteExW` and not used again. The window itself stays open.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// The program of `tool` to ask.
fn find(tool: Tool) -> Option<PathBuf> {
    programs(tool).into_iter().next()
}

/// The programs of `tool` that may be in use: the one on the PATH or where its installers put it, then those inside its
/// editor extensions.
pub fn programs(tool: Tool) -> Vec<PathBuf> {
    let (names, extension): (&[&str], _) = match tool {
        Tool::Claude => (
            &["claude.exe", "claude.cmd"],
            Some(("anthropic.claude-code-", "resources/native-binary/claude.exe")),
        ),
        Tool::Codex => (
            &["codex.exe", "codex.cmd"],
            Some(("openai.chatgpt-", "bin/windows-x86_64/codex.exe")),
        ),
        // The editor puts it into `.gemini`, its own installer into `agy`.
        Tool::Antigravity => (&["agy.exe"], None),
    };
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = std::env::split_paths(&path).filter(|dir| dir.is_absolute()).collect();
    folders.extend(home.iter().map(|home| home.join(".local/bin")));
    folders.extend(std::env::var_os("APPDATA").map(|dir| PathBuf::from(dir).join("npm")));
    folders.extend(std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join("agy/bin")));
    folders.extend(home.iter().map(|home| home.join(".gemini/bin")));
    let command = (folders.iter())
        .flat_map(|dir| names.iter().map(move |name| dir.join(name)))
        .find(|program| program.is_file());
    let in_editors = [".vscode", ".vscode-insiders", ".cursor", ".windsurf"]
        .iter()
        .filter_map(|editor| {
            let (prefix, inside) = extension?;
            in_extension(&home.as_ref()?.join(editor).join("extensions"), prefix, inside)
        });
    command.into_iter().chain(in_editors).collect()
}

/// Whether `program`, one of Claude Code, is of this version or a later one. The number in the file is read at once. Where
/// that is no proof, such as for the scripts of npm, the program is asked, which takes a moment.
pub fn is_at_least(program: &Path, needed: Version) -> bool {
    version_in(program).is_some_and(|version| version >= needed)
        || version_told(program).is_some_and(|version| version >= needed)
}

pub type Version = [u32; 3];

/// The version that Windows shows in the properties of a program.
fn version_in(program: &Path) -> Option<Version> {
    let path: Vec<u16> = program.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let path = PCWSTR(path.as_ptr());
    // SAFETY: `path` ends with 0 and outlives the calls. `data` is as large as it is told to be. `about` points into `data`
    // to a structure of the size that is checked, made of numbers only, and is read unaligned while `data` lives.
    unsafe {
        let size = GetFileVersionInfoSizeW(path, None);
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(path, None, size, data.as_mut_ptr().cast()).ok()?;
        let (mut about, mut length) = (std::ptr::null_mut(), 0);
        let found = VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut about, &mut length).as_bool();
        if !found || about.is_null() || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let about = about.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let (high, low) = (about.dwFileVersionMS, about.dwFileVersionLS);
        Some([high >> 16, high & 0xffff, low >> 16])
    }
}

/// What the program itself says.
fn version_told(program: &Path) -> Option<Version> {
    let asked = Running::start(Command::new(program).arg("--version").env("DISABLE_AUTOUPDATER", "1"));
    read_version(&asked.ok()?.lines.recv_timeout(VERSION_PATIENCE).ok()?)
}

/// Such as `2.1.353 (Claude Code)`.
fn read_version(line: &str) -> Option<Version> {
    let mut parts = line.split_whitespace().next()?.splitn(3, '.');
    let mut part = || {
        let part = parts.next()?;
        let digits = part.find(|c: char| !c.is_ascii_digit()).unwrap_or(part.len());
        part[..digits].parse().ok()
    };
    Some([part()?, part()?, part()?])
}

/// `inside` of the extension updated last whose folder starts with `prefix`; editors keep old versions for a while.
fn in_extension(extensions: &Path, prefix: &str, inside: &str) -> Option<PathBuf> {
    std::fs::read_dir(extensions)
        .ok()?
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .map(|entry| entry.path().join(inside))
        .filter(|program| program.is_file())
        .max_by_key(|program| program.metadata().and_then(|about| about.modified()).ok())
}

/// The result of `/usage`, whose text has lines such as
/// `Current session: 6% used · 21m of 5h · resets Dec 27, 3:20am (Asia/Bangkok)`.
fn read_claude(message: &Value, now: Timestamp) -> Answer {
    let costly = |key: &str| message[key].as_f64().is_some_and(|n| n > 0.0);
    if costly("total_cost_usd") || costly("num_turns") {
        return Answer::Costly;
    }
    if message["is_error"] == true {
        return Answer::SignedOut;
    }
    let text = message["result"].as_str().unwrap_or_default();
    let windows: Vec<Window> = text.lines().filter_map(|line| claude_window(line, now)).collect();
    if windows.is_empty() {
        Answer::Failed
    } else {
        Answer::Windows(windows)
    }
}

/// Without a plan to tell about `/usage` only has what the session cost, whatever the reason. Versions that answer this
/// way (2.1.118) also know `auth status` (2.1.41); an older one could take that for a question to the model.
fn only_costs(message: &Value) -> bool {
    let text = message["result"].as_str().unwrap_or_default();
    text.contains(" cost: ") && !text.contains("using your subscription")
}

/// The answer to `claude auth status` when `/usage` told no limits.
fn read_status(status: &Value) -> Answer {
    match (status["loggedIn"].as_bool(), status["authMethod"].as_str()) {
        (Some(false), _) => Answer::SignedOut,
        (Some(true), Some("claude.ai")) => Answer::Expired,
        (Some(true), _) => Answer::NoPlan,
        _ => Answer::Failed,
    }
}

fn claude_window(line: &str, now: Timestamp) -> Option<Window> {
    let (label, numbers) = line.trim().strip_prefix("Current ")?.split_once(": ")?;
    let (minutes, model) = if label == "session" {
        (SESSION_MINUTES, None)
    } else {
        let model = label.strip_prefix("week")?.trim().trim_matches(['(', ')']);
        (
            WEEK_MINUTES,
            (!model.is_empty() && model != "all models").then(|| model.to_owned()),
        )
    };
    let (used, _) = numbers.split_once("% used")?;
    let used: f64 = used.trim_start_matches('<').trim().parse().ok()?;
    Some(Window {
        minutes,
        model,
        left: (100.0 - used).clamp(0.0, 100.0),
        resets: numbers.split_once("resets ").and_then(|(_, at)| reset_time(at, now)),
    })
}

/// "Dec 27, 3:20am (Asia/Bangkok)", or without the date for today, as Unix seconds.
fn reset_time(text: &str, now: Timestamp) -> Option<i64> {
    let (at, zone) = match text.split_once(" (") {
        Some((at, zone)) => (at, zone.split(')').next().unwrap_or_default()),
        None => (text, ""),
    };
    let zone = TimeZone::get(zone).unwrap_or_else(|_| TimeZone::system());
    let today = now.to_zoned(zone.clone()).date();
    let at = at.replace(" at ", ", ");
    let (day, clock) = match at.trim().rsplit_once(", ") {
        Some((day, clock)) => (Some(day), clock),
        None => (None, at.trim()),
    };
    let clock = clock.to_lowercase();
    let (hours, evening) = match clock.strip_suffix("pm") {
        Some(hours) => (hours, 12),
        None => (clock.strip_suffix("am")?, 0),
    };
    let (hour, minute) = hours.trim().split_once(':').unwrap_or((hours.trim(), "0"));
    let time = Time::new(hour.parse::<i8>().ok()? % 12 + evening, minute.parse().ok()?, 0, 0).ok()?;
    let moment = |date: Date| {
        Some(
            date.to_datetime(time)
                .to_zoned(zone.clone())
                .ok()?
                .timestamp()
                .as_second(),
        )
    };
    let Some(day) = day else {
        let first = moment(today)?;
        return if first > now.as_second() {
            Some(first)
        } else {
            moment(today.tomorrow().ok()?)
        };
    };
    let (month, day) = day.split_once(' ')?;
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = MONTHS.iter().position(|name| month.starts_with(name))? as i8 + 1;
    let date = Date::new(today.year(), month, day.trim().parse().ok()?).ok()?;
    // In the last days of December a limit starts again in January.
    let long_ago = today.checked_sub(60.days()).ok()?;
    moment(if date < long_ago {
        Date::new(today.year() + 1, month, date.day()).ok()?
    } else {
        date
    })
}

/// The answer to `account/rateLimits/read`.
fn read_codex(message: &Value) -> Answer {
    if let Some(error) = message["error"]["message"].as_str() {
        if error.contains("chatgpt authentication required") {
            return Answer::NoPlan;
        }
        // 401: the server ended the session, although Codex still counts as signed in.
        if error.contains("authentication required") || error.contains("401 Unauthorized") {
            return Answer::SignedOut;
        }
        let short: String = error.lines().next().unwrap_or_default().chars().take(160).collect();
        log!("Codex could not tell its limits: {short}");
        return Answer::Failed;
    }
    let limits = &message["result"]["rateLimits"];
    let mut windows: Vec<Window> = ["primary", "secondary"]
        .iter()
        .filter_map(|key| {
            let window = &limits[*key];
            Some(Window {
                minutes: window["windowDurationMins"].as_u64()? as u32,
                model: None,
                left: (100.0 - window["usedPercent"].as_f64()?).clamp(0.0, 100.0),
                resets: window["resetsAt"].as_i64(),
            })
        })
        .collect();
    windows.sort_by_key(|window| window.minutes);
    if windows.is_empty() {
        Answer::Failed
    } else {
        Answer::Windows(windows)
    }
}

/// The answer to `agy login --status`, unless there are limits to ask for.
fn read_sign_in(signed_in: bool, said: &str) -> Answer {
    if signed_in && is_api_key(said) {
        return Answer::NoPlan;
    }
    // `invalid_grant`: the server ended the session.
    if said.contains("not signed in") || said.contains("invalid_grant") {
        return Answer::SignedOut;
    }
    // Such as without internet. What it says may hold the address of the user, so only its kind is told.
    let kind = if said.contains("could not verify") {
        "the sign-in could not be checked"
    } else {
        "it may be older than 1.5.28"
    };
    log!("Antigravity could not tell its limits: {kind}");
    Answer::Failed
}

fn is_api_key(said: &str) -> bool {
    said.to_lowercase().contains("api key")
}

/// The answer of Antigravity to `/usage`. Its limits count groups of models, all of them a week and, depending on the
/// plan, five hours as well. Its own models come first.
fn read_antigravity(message: &Value) -> Answer {
    let costly = |count: &Value| count.as_f64().is_some_and(|n| n > 0.0);
    if costly(&message["num_turns"]) || costly(&message["usage"]["total_tokens"]) {
        return Answer::Costly;
    }
    let name = |group: &Value| group["name"].as_str().unwrap_or_default().trim().to_owned();
    let mut groups: Vec<&Value> = (message["command"]["data"]["groups"].as_array().into_iter())
        .flatten()
        .collect();
    groups.sort_by_key(|group| !name(group).starts_with("Gemini"));
    let mut windows = Vec::new();
    for group in groups {
        // "Claude and GPT models" is long for a card.
        let name = name(group);
        let short = name.strip_suffix(" models").or(name.strip_suffix(" Models"));
        let model = short.unwrap_or(&name).replace(" and ", "/");
        let mut limits: Vec<Window> = (group["buckets"].as_array().into_iter().flatten())
            .filter(|bucket| bucket["disabled"] != true)
            .filter_map(|bucket| antigravity_window(bucket, &model))
            .collect();
        limits.sort_by_key(|window| window.minutes);
        windows.append(&mut limits);
    }
    if !windows.is_empty() {
        Answer::Windows(windows)
    } else if message["error"].as_str().is_some_and(is_api_key) {
        Answer::NoPlan
    } else {
        Answer::Failed
    }
}

fn antigravity_window(bucket: &Value, model: &str) -> Option<Window> {
    let minutes = match bucket["window"].as_str()? {
        "5h" => SESSION_MINUTES,
        "weekly" => WEEK_MINUTES,
        other => {
            log!("Antigravity has a limit of an unknown length: {other}");
            return None;
        }
    };
    Some(Window {
        minutes,
        model: Some(model.to_owned()),
        // Left out while the server does not tell it, which does not mean that nothing is left.
        left: (bucket["remaining_fraction"].as_f64()? * 100.0).clamp(0.0, 100.0),
        // 1970 for a limit that was not used yet.
        resets: (bucket["reset_time"].as_str())
            .and_then(|at| at.parse::<Timestamp>().ok())
            .map(Timestamp::as_second)
            .filter(|at| *at > 0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const USAGE: &str = "You are currently using your subscription to power your Claude Code usage\n\n\
        Current session: 6% used · 21m of 5h · resets Dec 27, 3:20am (Asia/Bangkok)\n\
        Current week (all models): 35% used · day 7 of 7 · resets Dec 27, 7pm (Asia/Bangkok)\n\
        Current week (Opus): <1% used\n\n\
        What's contributing to your usage?\n  67%  Start fresh when you switch tasks · run /clear";

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    fn window(minutes: u32, model: Option<&str>, left: f64, resets: Option<&str>) -> Window {
        Window {
            minutes,
            model: model.map(str::to_owned),
            left,
            resets: resets.map(|t| at(t).as_second()),
        }
    }

    #[test]
    fn claude_code_tells_what_is_used_in_words() {
        let message =
            json!({ "type": "result", "is_error": false, "num_turns": 0, "total_cost_usd": 0, "result": USAGE });
        assert_eq!(
            read_claude(&message, at("2026-12-26T16:00:00Z")),
            Answer::Windows(vec![
                window(SESSION_MINUTES, None, 94.0, Some("2026-12-26T20:20:00Z")),
                window(WEEK_MINUTES, None, 65.0, Some("2026-12-27T12:00:00Z")),
                window(WEEK_MINUTES, Some("Opus"), 99.0, None),
            ])
        );
    }

    #[test]
    fn an_answer_that_cost_something_is_noticed_before_anything_else() {
        for (turns, cost) in [(1, 0.0), (0, 0.33)] {
            let message = json!({ "is_error": false, "num_turns": turns, "total_cost_usd": cost, "result": USAGE });
            assert_eq!(read_claude(&message, Timestamp::now()), Answer::Costly);
        }
        let signed_out = json!({ "is_error": true, "num_turns": 0, "total_cost_usd": 0, "result": "Not logged in" });
        assert_eq!(read_claude(&signed_out, Timestamp::now()), Answer::SignedOut);
        let other = json!({ "is_error": false, "result": "Something new" });
        assert_eq!(read_claude(&other, Timestamp::now()), Answer::Failed);
    }

    #[test]
    fn claude_code_without_limits_is_asked_who_is_signed_in() {
        // What 2.1.353 says signed out, with an expired sign-in and with an API key alike.
        let costs =
            "Estimated cost:        $0.0000\nTotal duration (API):  0s\nUsage:                 0 input, 0 output";
        let message = json!({ "is_error": false, "num_turns": 0, "total_cost_usd": 0, "result": costs });
        assert_eq!(read_claude(&message, Timestamp::now()), Answer::Failed);
        assert!(only_costs(&message));
        assert!(!only_costs(&json!({ "result": USAGE })));
        assert!(
            !only_costs(&json!({ "result": "Unknown command: /usage" })),
            "an older version"
        );

        let status =
            |signed_in: bool, method: &str| read_status(&json!({ "loggedIn": signed_in, "authMethod": method }));
        assert_eq!(status(false, "none"), Answer::SignedOut);
        assert_eq!(status(true, "claude.ai"), Answer::Expired);
        assert_eq!(status(true, "api_key"), Answer::NoPlan);
        assert_eq!(read_status(&json!({})), Answer::Failed);
    }

    #[test]
    fn reset_times_with_and_without_a_date() {
        let reset =
            |text: &str, now: &str| reset_time(text, at(now)).map(|s| Timestamp::from_second(s).unwrap().to_string());
        let now = "2026-12-26T16:00:00Z";
        assert_eq!(
            reset("11:30pm (Asia/Bangkok)", now).as_deref(),
            Some("2026-12-26T16:30:00Z")
        );
        assert_eq!(
            reset("12am (Asia/Bangkok)", now).as_deref(),
            Some("2026-12-26T17:00:00Z")
        );
        assert_eq!(
            reset("10pm (Asia/Bangkok)", now).as_deref(),
            Some("2026-12-27T15:00:00Z"),
            "tomorrow"
        );
        assert_eq!(
            reset("Jan 2 at 12pm (UTC)", now).as_deref(),
            Some("2027-01-02T12:00:00Z")
        );
        assert_eq!(reset("soon", now), None);
    }

    #[test]
    fn codex_answers_with_numbers() {
        let message = json!({ "id": 2, "result": { "rateLimits": {
            "primary": { "usedPercent": 12, "windowDurationMins": 300, "resetsAt": 1798312091 },
            "secondary": { "usedPercent": 2, "windowDurationMins": 10080, "resetsAt": 1798898891 }
        }}});
        let Answer::Windows(windows) = read_codex(&message) else {
            panic!()
        };
        assert_eq!(
            (windows[0].minutes, windows[0].left, windows[0].resets),
            (300, 88.0, Some(1798312091))
        );
        assert_eq!((windows[1].minutes, windows[1].left), (WEEK_MINUTES, 98.0));
        let error = |text: &str| read_codex(&json!({ "id": 2, "error": { "code": -32600, "message": text } }));
        assert_eq!(
            error("codex account authentication required to read rate limits"),
            Answer::SignedOut
        );
        assert_eq!(
            error("chatgpt authentication required to read rate limits"),
            Answer::NoPlan,
            "an API key"
        );
        assert_eq!(error("failed to fetch codex rate limits"), Answer::Failed);
        assert_eq!(
            error("GET https://example.com failed: 401 Unauthorized; body={}"),
            Answer::SignedOut
        );
        // An API key has no plan.
        let none = json!({ "id": 2, "result": { "rateLimits": { "primary": null, "secondary": null } } });
        assert_eq!(read_codex(&none), Answer::Failed);
    }

    /// What 1.5.14 and 1.6.4 print, shortened.
    fn antigravity(groups: Value) -> Value {
        json!({ "conversation_id": "", "status": "SUCCESS", "num_turns": 0, "usage": { "total_tokens": 0 },
            "command": { "name": "usage", "data": { "groups": groups } } })
    }

    #[test]
    fn antigravity_without_a_large_plan_only_has_a_week() {
        let message = antigravity(json!([{ "name": "Gemini Models", "buckets": [{
            "id": "gemini-weekly", "name": "Weekly Limit Remaining", "window": "weekly",
            "remaining_fraction": 0.96875, "reset_time": "2027-01-03T15:36:12Z"
        }] }]));
        assert_eq!(
            read_antigravity(&message),
            Answer::Windows(vec![window(
                WEEK_MINUTES,
                Some("Gemini"),
                96.875,
                Some("2027-01-03T15:36:12Z")
            )])
        );
    }

    #[test]
    fn antigravity_with_a_large_plan_has_five_hours_and_a_week_for_each_group() {
        let bucket = |window: &str, left: f64, reset: &str| json!({ "window": window, "remaining_fraction": left, "reset_time": reset });
        let unused = "1970-01-01T00:00:00Z";
        // The groups may come in any order.
        let message = antigravity(json!([
            { "name": "Claude and GPT models", "buckets": [bucket("weekly", 1.0, unused), bucket("5h", 0.0, "2026-12-27T18:00:00Z")] },
            { "name": "Gemini Models", "buckets": [
                bucket("weekly", 0.5, "2027-01-01T00:00:00Z"),
                bucket("5h", 0.25, "2026-12-27T17:00:00Z"),
                { "window": "5h", "disabled": true, "remaining_fraction": 0.1 },
                { "window": "daily", "remaining_fraction": 0.1 },
                { "window": "weekly", "reset_time": "2027-01-01T00:00:00Z" },
            ] },
        ]));
        assert_eq!(
            read_antigravity(&message),
            Answer::Windows(vec![
                window(SESSION_MINUTES, Some("Gemini"), 25.0, Some("2026-12-27T17:00:00Z")),
                window(WEEK_MINUTES, Some("Gemini"), 50.0, Some("2027-01-01T00:00:00Z")),
                window(SESSION_MINUTES, Some("Claude/GPT"), 0.0, Some("2026-12-27T18:00:00Z")),
                window(WEEK_MINUTES, Some("Claude/GPT"), 100.0, None),
            ])
        );
    }

    #[test]
    fn antigravity_that_called_a_model_is_noticed() {
        // What it printed when `/usage` reached it as a question.
        let asked = json!({ "status": "SUCCESS", "response": "", "num_turns": 1, "usage": { "total_tokens": 11944 } });
        assert_eq!(read_antigravity(&asked), Answer::Costly);
        let none = antigravity(json!([]));
        assert_eq!(read_antigravity(&none), Answer::Failed);
        let error = json!({ "status": "ERROR", "error": "not available with an API key", "num_turns": 0 });
        assert_eq!(read_antigravity(&error), Answer::NoPlan);
    }

    #[test]
    fn antigravity_is_only_asked_for_limits_while_signed_in() {
        for (signed_in, said, answer) in [
            (
                false,
                "Error: not signed in; run 'agy.exe login' to sign in",
                Answer::SignedOut,
            ),
            (
                false,
                "Error: could not verify saved credentials: oauth2: \"invalid_grant\"",
                Answer::SignedOut,
            ),
            // Without internet.
            (
                false,
                "Error: could not verify saved credentials: Post \"https://oauth2.googleapis.com/token\": dial tcp",
                Answer::Failed,
            ),
            // Before 1.5.28.
            (false, "Error: unexpected argument \"login\".", Answer::Failed),
            (true, "Signed in with a Gemini API key.", Answer::NoPlan),
        ] {
            assert_eq!(read_sign_in(signed_in, said), answer, "{said}");
        }
        assert!(!is_api_key("Signed in as an@example.com (Google OAuth)."));
    }

    #[test]
    fn a_program_is_heard_to_its_end() {
        let shell = |line: &str| {
            let mut command = Command::new("cmd.exe");
            command.args(["/d", "/c", line]);
            Running::outcome(&mut command, Instant::now() + Duration::from_secs(20)).unwrap()
        };
        let (done, said) = shell("echo fine");
        assert!(done && said.trim() == "fine", "{said}");
        let (done, said) = shell("echo wrong 1>&2 & exit 1");
        assert!(!done && said.trim() == "wrong", "{said}");
    }

    #[test]
    fn the_last_numbers_stay_for_a_while_without_an_answer() {
        let ready = State::Ready {
            windows: vec![window(300, None, 50.0, None)],
            at: 1000,
        };
        assert_eq!(next_state(&ready, Answer::Failed, 1000 + STALE - 1), ready);
        assert_eq!(next_state(&ready, Answer::Failed, 1000 + STALE), State::Failed);
        assert_eq!(next_state(&ready, Answer::SignedOut, 1001), State::SignedOut);
        // A sign-in can only seem to be over while there is no internet.
        assert_eq!(next_state(&ready, Answer::Expired, 1001), ready);
        assert_eq!(next_state(&ready, Answer::Expired, 1000 + STALE), State::SignedOut);
        assert_eq!(next_state(&State::Waiting, Answer::NoPlan, 1000), State::NoPlan);
        assert_eq!(next_state(&State::Waiting, Answer::Failed, 1000), State::Failed);
    }

    /// A console window shows up for a moment.
    #[test]
    #[ignore = "opens a window"]
    fn a_console_is_open_until_its_program_ends() {
        let dir = std::env::temp_dir().join(format!("tinyworld console {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("tool.cmd");
        std::fs::write(
            &script,
            "@echo %1 %2> \"%~dp0said.txt\"\r\n@ping -n 3 127.0.0.1 > nul\r\n",
        )
        .unwrap();
        let console = Console::open(&script, Tool::Claude.sign_in()).unwrap();
        assert!(console.is_open());
        let until = Instant::now() + Duration::from_secs(20);
        while console.is_open() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(!console.is_open());
        assert_eq!(
            std::fs::read_to_string(dir.join("said.txt")).unwrap().trim(),
            "auth login"
        );
        std::fs::remove_dir_all(dir).unwrap();
        assert!(Console::open(Path::new("C:/missing/tool.exe"), "").is_err());
    }

    #[test]
    fn a_limit_that_starts_again_is_read_again_once() {
        let known = |at, resets| State::Ready {
            windows: vec![Window {
                minutes: 300,
                model: None,
                left: 10.0,
                resets: Some(resets),
            }],
            at,
        };
        assert!(!started_again(&known(100, 200), 199));
        assert!(started_again(&known(100, 200), 205));
        // The tool still tells the old time right after the reset: wait for the usual turn.
        assert!(!started_again(&known(206, 200), 230));
    }

    #[test]
    fn a_tool_is_asked_neither_twice_at_once_nor_too_often() {
        let ago = |seconds| Instant::now().checked_sub(Duration::from_secs(seconds));
        let mut known = Known::new(Tool::Codex);
        assert!(known.due(false, true, 0), "the first time");
        known.limits.busy = true;
        assert!(!known.due(true, false, 0), "still asking");
        known.answered(Answer::NoPlan);
        for (seconds, refresh, away, due) in [
            (5, true, false, false),
            (21, true, true, true),
            (21, false, false, false),
            (301, false, false, true),
            (301, false, true, false),
        ] {
            known.asked = ago(seconds);
            assert_eq!(
                known.due(refresh, away, 0),
                due,
                "{seconds} s, refresh {refresh}, away {away}"
            );
        }
        // A failed one may be tried again soon.
        known.answered(Answer::Failed);
        known.asked = ago(5);
        assert!(known.due(true, false, 0));
        // A reset is worth a question, but not one every few seconds while there is no internet.
        let window = window(300, None, 10.0, Some("2026-12-26T20:00:00Z"));
        let reset = window.resets.unwrap();
        known.limits.state = State::Ready {
            windows: vec![window],
            at: reset - 100,
        };
        assert!(!known.due(false, false, reset + 10));
        known.asked = ago(61);
        assert!(known.due(false, false, reset + 10));
        assert!(!known.due(false, false, reset - 10));
    }

    #[test]
    fn the_newest_extension_wins() {
        let dir = std::env::temp_dir().join(format!("tinyworld-extensions-{}", std::process::id()));
        for version in ["tool-1.9.0", "tool-1.10.0", "other-3"] {
            std::fs::create_dir_all(dir.join(version)).unwrap();
            std::fs::write(dir.join(version).join("tool.exe"), version).unwrap();
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            in_extension(&dir, "tool-", "tool.exe"),
            Some(dir.join("tool-1.10.0").join("tool.exe"))
        );
        assert_eq!(in_extension(&dir, "tool-", "missing.exe"), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn versions_are_read_from_what_a_tool_says_and_from_its_file() {
        assert_eq!(read_version("2.1.353 (Claude Code)"), Some([2, 1, 353]));
        assert_eq!(read_version("2.1.9-beta.2"), Some([2, 1, 9]));
        assert_eq!(read_version("2.1"), None);
        assert_eq!(read_version("command not found"), None);
        assert_eq!(read_version(""), None);
        // Every Windows has this one, with the build of Windows. A program without a manifest is told 6.2 instead of 10.0.
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let [major, minor, build] = version_in(&windows.join("System32/cmd.exe")).unwrap();
        assert!(major >= 6 && build >= 10_240, "{major}.{minor}.{build}");
        assert_eq!(version_in(&windows.join("win.ini")), None);
        assert_eq!(version_in(&windows.join("gone.exe")), None);
    }

    /// The versions of the tools on this computer: run with `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_versions() {
        for tool in Tool::ALL {
            for program in programs(tool) {
                let start = Instant::now();
                let in_file = version_in(&program);
                let read = start.elapsed();
                let told = version_told(&program);
                println!(
                    "{} {in_file:?} {read:?}, told {told:?} {:?}",
                    program.display(),
                    start.elapsed()
                );
            }
        }
    }

    /// Asks the tools on this computer: run with `--ignored --nocapture`.
    #[test]
    #[ignore = "needs Claude Code, Codex or Antigravity, signed in"]
    fn asks_the_installed_tools() {
        for tool in Tool::ALL {
            let started = Instant::now();
            let program = find(tool);
            let answer = program.as_ref().map(|program| ask(tool, program));
            println!("{} at {program:?}: {answer:?} in {:?}", tool.name(), started.elapsed());
        }
    }
}
