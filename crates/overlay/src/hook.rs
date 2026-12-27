//! The short runs of this program beside the app: for a hook of Claude Code or Codex (`ai_news`), for files dropped on a
//! pet (`files`), and for the uninstaller.

use crate::window;
use std::io::Read;
use tinyworld_backend::ai_hooks;
use tinyworld_backend::ai_limits::Tool;
use tinyworld_backend::ai_news::{self, News};
use tinyworld_backend::files;

/// The uninstaller runs this: the hooks would go on calling a program that is gone.
const REMOVE: &str = "--remove-ai-hooks";
/// The JSON of a hook holds the last answer or the input of a tool. More than this is not read.
const INPUT_MAX: u64 = 16 * 1024 * 1024;

/// Does what the arguments of the program ask for beside the app. `false`: nothing, the app itself is wanted.
///
/// A hook must not disturb the tool that runs it: it prints nothing and always ends well.
pub fn run(args: &[String]) -> bool {
    match args.first().map(String::as_str) {
        Some(ai_news::FLAG) => {
            if let Some(tool) = args.get(1).and_then(|id| Tool::from_id(id)) {
                tell(tool);
            }
            true
        }
        Some(files::FLAG) => {
            files::serve();
            true
        }
        Some(REMOVE) => {
            ai_hooks::remove();
            true
        }
        _ => false,
    }
}

fn tell(tool: Tool) {
    let mut input = Vec::new();
    if std::io::stdin().take(INPUT_MAX).read_to_end(&mut input).is_err() {
        return;
    }
    let Some(mut news) = serde_json::from_slice(&input)
        .ok()
        .and_then(|hook| News::read(tool, &hook))
    else {
        return;
    };
    news.window = ai_news::window_above(&news.folder);
    window::tell_running(&news);
}
