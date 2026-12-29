//! The tasks of the work site: the sheets of paper for those the user pinned, and what a pet tells about them.

use super::App;
use crate::ipc;
use crate::stickies;
use serde_json::{Value, json};
use tinyworld_backend::error::AppResult;
use tinyworld_backend::events::{WORK_CHANGED, WORK_FOCUS};
use tinyworld_backend::i18n::{self, Lang};
use tinyworld_backend::notes::{Note, NoteGroup, NotesState};
use tinyworld_backend::work::{News, Shown};

/// Links to issues on a sheet. The page in the Notes window has all of them.
const ISSUES: usize = 4;
/// The strip of a sheet whose priority has no color.
const NO_COLOR: &str = "#8ab4ff";

impl App {
    /// The work site was read. Nothing is told that the user turned off (`Work::read`).
    pub(super) fn work_read(&mut self, news: Vec<News>) {
        self.show_work();
        self.ambience.work_news(news);
        self.flush_ambience();
    }

    /// The user changed something about the tasks: the windows and the sheets follow.
    pub(crate) fn work_changed(&mut self) {
        self.ipc.event(WORK_CHANGED, Value::Null, None);
        self.show_work();
    }

    /// Brings the sheets and the strip up to date. The Notes window stays ready as long as there are tasks to click.
    fn show_work(&mut self) {
        self.sync_stickies();
        self.count_tasks();
        self.ipc.keep_notes(self.work.ready(), &i18n::t("notes.title"));
    }

    /// The user looks at the task `id` in the Notes window.
    pub(crate) fn see_work(&mut self, id: u64) -> AppResult<()> {
        self.work.see(id)?;
        self.ambience.work_seen(&mut self.world, id);
        self.work_changed();
        Ok(())
    }

    /// Opens the Work page of the Notes window, at the task `id` if there is one.
    pub(super) fn open_work(&mut self, id: Option<u64>) {
        self.work_focus = Some(id);
        // First: a window that was out of sight has the task by the time it shows.
        self.ipc.event(WORK_FOCUS, Value::Null, Some(ipc::NOTES));
        self.open_notes();
    }

    /// The Work page should be shown (`open_work`), told once: `{ "task": <id or null> }`, or null.
    pub(crate) fn take_work_focus(&mut self) -> Value {
        self.work_focus.take().map_or(Value::Null, |id| json!({ "task": id }))
    }
}

/// What a pet says about `news`, as short as it gets: which tasks they are is seen after a click.
pub(crate) fn news_line(news: &[News], lang: Lang) -> String {
    let line = match news {
        [News::Task(id)] => lang.tf("pet.work.task", &[("id", id)]),
        [News::Comments(id, count)] => lang.tf("pet.work.comments", &[("id", id), ("count", count)]),
        [News::Status(id)] => lang.tf("pet.work.status", &[("id", id)]),
        _ => lang.tf("pet.work.many", &[("count", &news.len())]),
    };
    lang.tf("pet.ai.open", &[("line", &line)])
}

/// Adds the pinned tasks to the notes that are on the screen.
pub(super) fn add_sheets(state: &mut NotesState, tasks: Vec<Shown>) {
    for shown in tasks {
        let id = stickies::work_id(shown.task.id);
        state.groups.push(NoteGroup {
            id: id.clone(),
            name: String::new(),
            color: shown.task.priority.color.clone().unwrap_or_else(|| NO_COLOR.to_owned()),
        });
        state.notes.push(Note {
            group: Some(id.clone()),
            id,
            title: format!("#{}", shown.task.id),
            text: sheet(&shown),
            pinned: false,
            sticky: true,
            created: 0,
            updated: 0,
        });
    }
}

/// What the sheet of a task says, as Markdown.
fn sheet(shown: &Shown) -> String {
    let task = &shown.task;
    let mut lines = vec![escaped(&task.title), String::new()];
    if !task.priority.name.is_empty() {
        lines.push(format!("**{}**", escaped(&task.priority.name)));
    }
    lines.push(escaped(&task.status.name));
    if shown.fresh {
        lines.push(format!("**{}**", i18n::t("work.fresh")));
    } else if shown.unread > 0 {
        lines.push(format!("**{}**", i18n::tf("work.unread", &[("count", &shown.unread)])));
    }
    lines.push(String::new());
    for issue in task.issues.iter().take(ISSUES) {
        let label = i18n::tf("work.issue", &[("number", &issue.number)]);
        lines.push(format!("[{label}]({})", issue.url));
    }
    lines.push(format!("[{}]({})", i18n::t("work.open"), shown.url));
    lines.join("\n")
}

/// `text` in one line and without any meaning in Markdown.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(if c.is_control() { ' ' } else { c });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tinyworld_backend::work::{Issue, Label, Task};

    fn shown(title: &str, unread: usize, fresh: bool) -> Shown {
        Shown {
            task: Task {
                id: 12,
                title: title.into(),
                project: String::new(),
                status: Label {
                    name: "In progress".into(),
                    color: None,
                },
                priority: Label {
                    name: "High".into(),
                    color: Some("#ff922b".into()),
                },
                urgency: 3,
                text: "secret".into(),
                comments: Vec::new(),
                issues: vec![Issue {
                    url: "https://git.example/a/b/issues/88".into(),
                    number: 88,
                }],
                updated: String::new(),
                by_me: false,
                version: 0,
            },
            url: "https://op.example/work_packages/12".into(),
            note: "mine".into(),
            seen: 0,
            unread,
            fresh,
            pinned: true,
        }
    }

    #[test]
    fn news_come_in_one_line_without_titles() {
        let line = |news: &[News]| news_line(news, Lang::Vi);
        assert_eq!(
            line(&[News::Comments(12, 2)]),
            "Khách có 2 comment mới ở task 12, bấm mình để xem"
        );
        assert!(line(&[News::Task(12)]).contains("12") && line(&[News::Status(12)]).contains("12"));
        assert!(line(&[News::Task(12), News::Status(13)]).contains("2 task"));
    }

    #[test]
    fn a_sheet_has_the_facts_of_the_task_and_no_text() {
        let mut state = NotesState::default();
        add_sheets(&mut state, vec![shown("- [x] a_b", 2, false)]);
        let note = &state.notes[0];
        assert!(note.sticky && stickies::work_of(&note.id) == Some(12));
        assert_eq!(state.groups[0].color, "#ff922b");
        let lines: Vec<&str> = note.text.lines().collect();
        assert_eq!(lines[..4], ["\\- \\[x\\] a\\_b", "", "**High**", "In progress"]);
        assert!(lines[4].contains('2'));
        assert_eq!(lines[6], "[Issue #88](https://git.example/a/b/issues/88)");
        assert!(lines[7].ends_with("](https://op.example/work_packages/12)"));
        assert!(!note.text.contains("secret") && !note.text.contains("mine"));
        assert_eq!(sheet(&shown("a\nb", 0, false)).lines().count(), 7);
    }
}
