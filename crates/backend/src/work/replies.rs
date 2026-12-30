//! What the bot says and how it looks: HTML of Telegram with rows of buttons. Only numbers and words of the app go in here.

use super::telegram::{Button, Reply, Rows};
use super::{News, Shown, paper};
use crate::i18n;

/// The commands in the menu of the bot with their picture, each with a text `phone.commands.<name>`. The first ones look at
/// something, the last ones clean up.
pub const COMMANDS: [(&str, &str); 7] = [
    ("tasks", "📋"),
    ("new", "🔸"),
    ("all", "📚"),
    ("read", "🔄"),
    ("help", "💡"),
    ("clear", "🗑"),
    ("wipe", "🧹"),
];
/// How many of them look at something.
const LOOKING: usize = 5;

/// What the buttons say. With an @ the message they stand under becomes the answer.
pub const ALL: &str = "all";
pub const LIST: &str = "list";
pub const DELETE: &str = "delete";
pub const HERE_LIST: &str = "@list";
pub const HERE_NEW: &str = "@new";
pub const HERE_READ: &str = "@read";

/// More tasks than this many have no button. Telegram takes 100 of them.
const BUTTONS_MAX: usize = 90;

/// The commands with what they do, for the menu.
pub fn commands() -> Vec<(&'static str, String)> {
    let about = |(name, picture)| (name, format!("{picture} {}", about(name)));
    COMMANDS.into_iter().map(about).collect()
}

fn about(name: &str) -> String {
    i18n::t(&format!("phone.commands.{name}"))
}

pub fn is_new(shown: &Shown) -> bool {
    shown.fresh || shown.unread > 0
}

/// How many tasks there are, with a button for each.
pub fn list(tasks: &[Shown], read_at: Option<u64>, stale: bool) -> Reply {
    let news = tasks.iter().filter(|shown| is_new(shown)).count();
    let head = match tasks.len() {
        0 => format!("✅ {}", bold(&i18n::t("phone.none"))),
        count => format!("📋 {}", bold(&i18n::tf("phone.open", &[("count", &count)]))),
    };
    let mut facts = Vec::new();
    if news > 0 {
        facts.push(format!("🔸 {}", i18n::tf("phone.changed", &[("count", &news)])));
    }
    if stale {
        facts.push(format!("⚠️ {}", i18n::t("phone.stale")));
    }
    if let Some(at) = read_at.and_then(|at| jiff::Timestamp::from_second(at as i64).ok()) {
        let read = i18n::tf("work.readAt", &[("time", &paper::moment(at))]);
        facts.push(format!("🕘 {read}"));
    }
    let mut rows = task_rows(tasks);
    if tasks.len() > 1 {
        rows.push(vec![button("📚", "phone.all", ALL)]);
    }
    let mut last = vec![button("🔄", "phone.again", HERE_READ)];
    if news > 0 {
        last.insert(0, button("🔸", "phone.onlyNew", HERE_NEW));
    }
    rows.push(last);
    let html = match facts.is_empty() {
        true => head,
        false => format!("{head}\n<blockquote>{}</blockquote>", facts.join("\n")),
    };
    Reply { html, rows }
}

/// The tasks with something new, `tasks`.
pub fn only_new(tasks: &[Shown]) -> Reply {
    let mut rows = task_rows(tasks);
    rows.push(vec![button("⬅️", "phone.back", HERE_LIST)]);
    let html = match tasks.len() {
        0 => format!("✅ {}", bold(&i18n::t("phone.nothingNew"))),
        count => format!("🔸 {}", bold(&i18n::tf("phone.changed", &[("count", &count)]))),
    };
    Reply { html, rows }
}

/// Two or three in a row, those with something new in blue.
fn task_rows(tasks: &[Shown]) -> Rows {
    let one = |shown: &Shown| {
        let new = is_new(shown);
        Button {
            text: format!("#{}{}", shown.task.id, if new { " 🔸" } else { "" }),
            data: shown.task.id.to_string(),
            blue: new,
        }
    };
    let all: Vec<Button> = tasks.iter().take(BUTTONS_MAX).map(one).collect();
    let row = if all.len() > 8 { 3 } else { 2 };
    all.chunks(row).map(<[Button]>::to_vec).collect()
}

pub fn help() -> Reply {
    let line = |(name, picture): &(&str, &str)| format!("{picture} /{name}  {}", about(name));
    let part = |head: &str, commands: &[(&str, &str)]| {
        let lines: Vec<String> = commands.iter().map(line).collect();
        format!("{}\n{}", bold(&i18n::t(head)), lines.join("\n"))
    };
    let html = format!(
        "👋 {}\n\n{}\n\n{}\n\n<blockquote>{}</blockquote>",
        bold("TinyWorld"),
        part("phone.looking", &COMMANDS[..LOOKING]),
        part("phone.cleaning", &COMMANDS[LOOKING..]),
        i18n::t("phone.byNumber"),
    );
    let rows = vec![vec![Button {
        blue: true,
        ..button("📋", "phone.commands.tasks", LIST)
    }]];
    Reply { html, rows }
}

/// The user just paired the phone.
pub fn hello() -> Reply {
    let head = bold(&i18n::t("phone.helloTitle"));
    Reply::text(format!("🎉 {head}\n\n{}", i18n::t("phone.hello")))
}

pub fn cleared(count: usize) -> Reply {
    Reply::text(format!("🗑 {}", i18n::tf("phone.cleared", &[("count", &count)])))
}

/// Something went wrong.
pub fn sorry(why: &str) -> Reply {
    Reply::text(format!("⚠️ {}", plain(why)))
}

/// Under a PDF with `tasks`.
pub fn pdf(tasks: &[Shown]) -> Reply {
    let head = match tasks {
        [one] => format!("#{}", one.task.id),
        tasks => i18n::tf("phone.open", &[("count", &tasks.len())]),
    };
    let rows = vec![vec![
        button("⬅️", "phone.back", LIST),
        button("🗑", "phone.remove", DELETE),
    ]];
    Reply {
        html: format!("🔒 {}\n<i>{}</i>", bold(&head), i18n::t("phone.locked")),
        rows,
    }
}

/// Under the PDF that only shows whether the phone opens it.
pub fn sample() -> Reply {
    Reply::text(format!("🔒 <i>{}</i>", i18n::t("phone.locked")))
}

/// What a pet would tell if the user was there.
pub fn told(news: &[News]) -> Reply {
    let line = |news: &News| match news {
        News::Task(id) => format!("🆕 {}", i18n::tf("pet.work.task", &[("id", id)])),
        News::Comments(id, count) => {
            format!("💬 {}", i18n::tf("pet.work.comments", &[("id", id), ("count", count)]))
        }
        News::Status(id) => format!("🔁 {}", i18n::tf("pet.work.status", &[("id", id)])),
    };
    let lines: Vec<String> = news.iter().map(line).collect();
    let mut all: Vec<Button> = Vec::new();
    for id in news.iter().map(|news| news.task()) {
        let data = id.to_string();
        if all.len() < BUTTONS_MAX && all.iter().all(|known| known.data != data) {
            let text = format!("#{id}");
            all.push(Button { text, data, blue: true });
        }
    }
    let mut rows: Rows = all.chunks(2).map(<[Button]>::to_vec).collect();
    rows.push(vec![button("📋", "phone.commands.tasks", LIST)]);
    Reply {
        html: format!("🔔 {}\n\n{}", bold(&i18n::t("phone.news")), lines.join("\n")),
        rows,
    }
}

fn button(picture: &str, text: &str, data: &str) -> Button {
    Button {
        text: format!("{picture} {}", i18n::t(text)),
        data: data.to_owned(),
        blue: false,
    }
}

fn bold(text: &str) -> String {
    format!("<b>{}</b>", plain(text))
}

/// `text` without anything that Telegram would take for a tag.
fn plain(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::work::paper::tests::shown;

    fn data(reply: &Reply) -> Vec<Vec<&str>> {
        (reply.rows.iter())
            .map(|row| row.iter().map(|button| button.data.as_str()).collect())
            .collect()
    }

    #[test]
    fn the_list_has_what_is_new_in_blue_and_no_titles() {
        let mut quiet = shown(2, "text");
        quiet.unread = 0;
        let tasks = [shown(1, "text"), quiet, shown(3, "text")];
        let reply = list(&tasks, Some(1), true);
        assert_eq!(
            data(&reply),
            [vec!["1", "2"], vec!["3"], vec![ALL], vec![HERE_NEW, HERE_READ]]
        );
        let blue: Vec<bool> = reply.rows[0].iter().map(|button| button.blue).collect();
        assert_eq!(blue, [true, false]);
        assert_eq!(reply.html.lines().count(), 4);
        for reply in [reply, only_new(&tasks), pdf(&tasks), pdf(&tasks[..1])] {
            assert!(!reply.html.contains("Nút lưu") && !reply.html.contains("Web"));
        }
        let none = list(&[], None, false);
        assert_eq!(data(&none), [[HERE_READ]]);
        assert!(!none.html.contains("blockquote"), "an empty one would look odd");
        let many: Vec<Shown> = (0..200).map(|id| shown(id, "")).collect();
        assert!(list(&many, None, false).rows.iter().flatten().count() <= 100);
    }

    #[test]
    fn news_has_a_button_for_each_task_once() {
        let reply = told(&[News::Task(1), News::Comments(1, 2), News::Status(4)]);
        assert_eq!(data(&reply), [vec!["1", "4"], vec![LIST]]);
        assert_eq!(reply.html.lines().count(), 5);
    }

    #[test]
    fn every_tag_is_closed_and_nothing_else_looks_like_one() {
        assert_eq!(sorry("a < b & c > d").html, "⚠️ a &lt; b &amp; c &gt; d");
        let one = [shown(1, "")];
        for reply in [
            help(),
            hello(),
            cleared(2),
            sample(),
            list(&one, Some(1), true),
            only_new(&[]),
            pdf(&one),
        ] {
            for tag in ["b", "i", "blockquote"] {
                let count = |tag: String| reply.html.matches(&tag).count();
                assert_eq!(count(format!("<{tag}>")), count(format!("</{tag}>")), "{}", reply.html);
            }
        }
        for (name, _) in COMMANDS {
            assert!(help().html.contains(&format!("/{name} ")));
        }
    }
}
