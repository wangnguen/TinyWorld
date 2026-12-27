//! What Claude Code and Codex tell about their work: done, or waiting for the user.
//!
//! Their hooks (`ai_hooks`) run `tinyworld.exe --ai-news <tool>`. That short process reads the JSON of the hook, finds the
//! window the tool runs in and passes both on to the app that is running. Of the JSON only the kind of news and the name
//! of the folder are used: neither the question nor the answer leaves the process.

use crate::ai_limits::Tool;
use crate::shell;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Console::{AttachConsole, FreeConsole, GetConsoleWindow};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOTOWNER, GW_OWNER, GetAncestor, GetForegroundWindow, GetWindow, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, SW_RESTORE, SetForegroundWindow, ShowWindowAsync,
};
use windows::core::BOOL;

/// The first argument of the process the hooks run; the tool follows.
pub const FLAG: &str = "--ai-news";
/// Longer names of folders are cut, so that the bubble stays small.
const FOLDER_MAX: usize = 32;
/// From the hook up to the program with the window there are a few shells at most.
const ANCESTORS_MAX: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The answer is there.
    Done,
    /// Waits until the user allows something.
    Permission,
    /// Asks the user something.
    Question,
    /// Stopped by an error, such as a limit that is used up.
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct News {
    pub tool: Tool,
    pub kind: Kind,
    /// Name of the folder it works in; empty when unknown.
    pub folder: String,
    /// The window it runs in.
    pub window: Option<isize>,
}

impl News {
    /// From the JSON a hook gets. `None` for what the user need not hear about.
    pub fn read(tool: Tool, hook: &Value) -> Option<Self> {
        let kind = match hook["hook_event_name"].as_str()? {
            // Work in the background goes on and brings another one.
            "Stop"
                if hook["background_tasks"]
                    .as_array()
                    .is_some_and(|tasks| !tasks.is_empty()) =>
            {
                return None;
            }
            "Stop" => Kind::Done,
            "StopFailure" => Kind::Failed,
            "PermissionRequest" => Kind::Permission,
            "Notification" => match hook["notification_type"].as_str()? {
                "permission_prompt" => Kind::Permission,
                "elicitation_dialog" | "elicitation_url_dialog" | "agent_needs_input" => Kind::Question,
                _ => return None,
            },
            _ => return None,
        };
        let folder = hook["cwd"].as_str().map(folder_name).unwrap_or_default();
        Some(Self {
            tool,
            kind,
            folder,
            window: None,
        })
    }

    /// The name of the folder comes from outside.
    pub fn checked(self) -> Self {
        Self {
            folder: short(&self.folder),
            ..self
        }
    }

    /// Nothing is left to tell: the user looks at the window, or closed it.
    pub fn is_over(&self) -> bool {
        self.in_view() || self.window.is_some_and(is_gone)
    }

    /// Whether the user looks at that window right now.
    pub fn in_view(&self) -> bool {
        // SAFETY: only asks which window is in front. A minimized one can be, with nothing to see.
        unsafe {
            let front = GetForegroundWindow();
            self.window == Some(front.0 as isize) && !IsIconic(front).as_bool()
        }
    }
}

/// The window was closed.
fn is_gone(window: isize) -> bool {
    // SAFETY: Windows checks the handle.
    !unsafe { IsWindow(Some(HWND(window as _))) }.as_bool()
}

fn folder_name(cwd: &str) -> String {
    short(&Path::new(cwd).file_name().unwrap_or_default().to_string_lossy())
}

fn short(name: &str) -> String {
    let clean: String = name.chars().filter(|c| !c.is_control()).collect();
    if clean.chars().count() > FOLDER_MAX {
        clean.chars().take(FOLDER_MAX - 1).chain(['…']).collect()
    } else {
        clean
    }
}

/// The window in which the program that started this process runs: the terminal of a console, or else the first program up
/// the line with a window. An editor has one process for all its windows, so the one that names `folder` is taken.
pub fn window_above(folder: &str) -> Option<isize> {
    let parents = parents();
    let mut line = Vec::new();
    let mut pid = std::process::id();
    while line.len() < ANCESTORS_MAX {
        match parents.get(&pid) {
            Some(&parent) if parent != 0 && !line.contains(&parent) => pid = parent,
            _ => break,
        }
        line.push(pid);
    }
    let windows = windows();
    line.iter().find_map(|&pid| {
        let own: Vec<&Window> = windows.iter().filter(|window| window.pid == pid).collect();
        pick(&own, folder).or_else(|| terminal_of(pid))
    })
}

/// A window with a title that a user can switch to.
#[derive(Debug, Clone, PartialEq)]
struct Window {
    id: isize,
    pid: u32,
    title: String,
}

/// Of the windows of one program, topmost first, the one that names `folder`, or else the topmost.
fn pick(windows: &[&Window], folder: &str) -> Option<isize> {
    let named = |window: &&&Window| !folder.is_empty() && window.title.contains(folder.trim_end_matches('…'));
    (windows.iter().find(named)).or(windows.first()).map(|window| window.id)
}

/// The window that shows the console of `pid`. A terminal such as Windows Terminal owns a hidden window for each console;
/// a console no one sees belongs to nobody.
fn terminal_of(pid: u32) -> Option<isize> {
    // SAFETY: this process has no console of its own to lose, and only asks about the windows of the other one.
    unsafe {
        let _ = FreeConsole();
        AttachConsole(pid).ok()?;
        let console = GetConsoleWindow();
        let _ = FreeConsole();
        let window = GetAncestor(console, GA_ROOTOWNER);
        (!window.is_invalid() && IsWindowVisible(window).as_bool()).then_some(window.0 as isize)
    }
}

/// The parent of every process. A process that has ended may have left its number to another one; a wrong parent can only
/// bring the wrong window to the front.
fn parents() -> HashMap<u32, u32> {
    let mut out = HashMap::new();
    // SAFETY: `entry` has the size Windows asks for and room for one process; the snapshot is closed once.
    unsafe {
        let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(snapshot, &mut entry).is_ok();
        while more {
            out.insert(entry.th32ProcessID, entry.th32ParentProcessID);
            more = Process32NextW(snapshot, &mut entry).is_ok();
        }
        let _ = CloseHandle(snapshot);
    }
    out
}

fn windows() -> Vec<Window> {
    unsafe extern "system" fn add(hwnd: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, which outlives `EnumWindows`; the rest only asks about the window.
        unsafe {
            let list = &mut *(list.0 as *mut Vec<Window>);
            let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
            if IsWindowVisible(hwnd).as_bool() && !owned {
                let mut title = [0u16; 512];
                let length = GetWindowTextW(hwnd, &mut title).max(0) as usize;
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if length > 0 {
                    list.push(Window {
                        id: hwnd.0 as isize,
                        pid,
                        title: String::from_utf16_lossy(&title[..length]),
                    });
                }
            }
        }
        true.into()
    }
    let mut list: Vec<Window> = Vec::new();
    // SAFETY: `add` runs before `EnumWindows` returns, with the list that is passed here.
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut list as isize)) };
    list
}

/// Brings `window` to the front, as the user asked for with a click. `false` when it is gone.
pub fn show(window: isize) -> bool {
    if is_gone(window) {
        return false;
    }
    let window = HWND(window as _);
    // SAFETY: Windows checks the handle, which another program may have closed.
    unsafe {
        if IsIconic(window).as_bool() {
            // Not `ShowWindow`, which waits for a window that may hang.
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        shell::allow_front();
        SetForegroundWindow(window).as_bool()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(hook: Value) -> Option<(Kind, String)> {
        News::read(Tool::Claude, &hook).map(|news| (news.kind, news.folder))
    }

    #[test]
    fn only_what_the_user_waits_for_is_news() {
        let cwd = r"C:\Users\me\Desktop\TinyWorld";
        let folder = "TinyWorld".to_owned();
        assert_eq!(
            read(json!({ "hook_event_name": "Stop", "cwd": cwd, "stop_hook_active": false })),
            Some((Kind::Done, folder.clone()))
        );
        assert_eq!(
            read(json!({ "hook_event_name": "PermissionRequest", "cwd": cwd, "tool_name": "Bash" })),
            Some((Kind::Permission, folder.clone()))
        );
        let notification = |kind: &str| json!({ "hook_event_name": "Notification", "cwd": cwd, "notification_type": kind, "message": "…" });
        assert_eq!(
            read(notification("permission_prompt")),
            Some((Kind::Permission, folder))
        );
        assert_eq!(read(notification("auth_success")), None);
        assert_eq!(read(json!({ "hook_event_name": "PreToolUse" })), None);
        assert_eq!(read(json!("Stop")), None);
        let busy = json!({ "hook_event_name": "Stop", "background_tasks": [{ "id": "1" }] });
        assert_eq!(read(busy), None, "it goes on by itself");
    }

    #[test]
    fn names_of_folders_stay_short() {
        assert_eq!(folder_name(r"C:\"), "");
        assert_eq!(folder_name("C:\\a\\b\u{7}c"), "bc");
        assert_eq!(folder_name(&"x".repeat(80)).chars().count(), FOLDER_MAX);
    }

    #[test]
    fn an_editor_shows_the_window_of_the_folder() {
        let window = |id: isize, title: &str| Window {
            id,
            pid: 1,
            title: title.into(),
        };
        let (other, right) = (
            window(1, "main.rs - Other - Code"),
            window(2, "app.rs - TinyWorld - Code"),
        );
        assert_eq!(pick(&[&other, &right], "TinyWorld"), Some(2));
        assert_eq!(pick(&[&other, &right], "Gone"), Some(1));
        assert_eq!(pick(&[&other, &right], ""), Some(1));
        assert_eq!(pick(&[], "TinyWorld"), None);
    }

    #[test]
    fn a_window_that_is_gone_is_not_shown() {
        assert!(!show(0));
        let news = |window| News {
            tool: Tool::Codex,
            kind: Kind::Done,
            folder: String::new(),
            window,
        };
        assert!(news(Some(0)).is_over());
        assert!(!news(None).is_over(), "it is still worth telling");
    }

    /// Which window this test runs in: `cargo test -p tinyworld-backend finds_the_window -- --ignored --nocapture`.
    #[test]
    #[ignore = "depends on where it is started"]
    fn finds_the_window_it_runs_in() {
        let found = window_above("TinyWorld");
        let window = windows().into_iter().find(|window| Some(window.id) == found);
        println!("{found:?} {window:?}");
        assert!(found.is_some());
    }
}
