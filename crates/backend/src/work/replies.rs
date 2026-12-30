//! What the bot says and how it looks: HTML of Telegram with rows of buttons. Only numbers and words of the app go in here.

use super::telegram::{Button, Reply, Rows, Tint};
use super::{News, Shown, paper};
use crate::i18n;

/// The commands in the menu of the bot with their picture, each with a text `phone.commands.<name>`. The first ones look at
/// something, the last ones clean up.
pub const COMMANDS: [(&str, &str); 8] = [
    ("start", "🏠"),
    ("tasks", "📋"),
    ("new", "🔸"),
    ("all", "📚"),
    ("read", "🔄"),
    ("help", "💡"),
    ("clear", "🗑"),
    ("wipe", "🧹"),
];
/// How many of them look at something.
const LOOKING: usize = 6;

/// What the buttons say. With an @ the message they stand under becomes the answer.
pub const ALL: &str = "all";
pub const LIST: &str = "list";
pub const DELETE: &str = "delete";
pub const SAMPLE: &str = "sample";
pub const WIPE: &str = "wipe";
pub const HERE_HOME: &str = "@home";
pub const HERE_HELP: &str = "@help";
pub const HERE_ASK: &str = "@ask";
pub const HERE_CLEAR: &str = "@clear";
pub const HERE_QUIET: &str = "@quiet";
pub const HERE_LOUD: &str = "@loud";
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

/// What the first page tells.
pub struct Home<'a> {
    /// What the user calls themselves on Telegram.
    pub name: &'a str,
    pub tasks: &'a [Shown],
    pub read_at: Option<u64>,
    /// The work site cannot be read.
    pub stale: bool,
    /// PDFs in the chat.
    pub pdfs: usize,
    /// News is not sent.
    pub quiet: bool,
    pub computer: Computer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Computer {
    Used,
    Locked,
    /// Nobody touched it for so many minutes.
    Alone(u64),
}

/// The first page, from which everything else is one press away.
pub fn home(home: &Home) -> Reply {
    let new = home.tasks.iter().filter(|shown| is_new(shown)).count();
    let comments: usize = home.tasks.iter().map(|shown| shown.unread).sum();
    let fact = |picture: &str, name: &str, value: &str| {
        let name = i18n::t(&format!("phone.home.{name}"));
        format!("{picture} {name}: {}", bold(value))
    };
    let computer = match home.computer {
        Computer::Used => i18n::t("phone.home.used"),
        Computer::Locked => i18n::t("phone.home.locked"),
        Computer::Alone(minutes) => i18n::tf("phone.home.alone", &[("minutes", &minutes)]),
    };
    let site = match (home.stale, time(home.read_at)) {
        (true, _) => fact("⚠️", "site", &i18n::t("phone.home.offline")),
        (false, Some(at)) => fact("🕘", "read", &at),
        (false, None) => fact("🕘", "read", "…"),
    };
    let hello = match home.name.trim() {
        "" => i18n::t("phone.home.hello"),
        name => i18n::tf("phone.home.helloName", &[("name", &name)]),
    };
    let html = [
        format!("✨ {}", bold(&hello)),
        String::new(),
        fact("💻", "computer", &computer),
        fact("📋", "open", &home.tasks.len().to_string()),
        fact("🔸", "new", &new.to_string()),
        fact("💬", "comments", &comments.to_string()),
        fact("🔒", "pdfs", &home.pdfs.to_string()),
        site,
        String::new(),
        format!("⚡ {}", bold(&i18n::t("phone.home.quick"))),
        format!("⬇️ {}", i18n::t("phone.home.keys")),
    ]
    .join("\n");
    let only_new = Button {
        text: format!("🔸 {} ({new})", i18n::t("phone.onlyNew")),
        data: HERE_NEW.to_owned(),
        tint: if new > 0 { Tint::Blue } else { Tint::Plain },
    };
    let news = match home.quiet {
        true => button("🔕", "phone.home.quiet", HERE_LOUD),
        false => button("🔔", "phone.home.loud", HERE_QUIET),
    };
    let rows = vec![
        vec![button("📋", "phone.commands.tasks", HERE_LIST), only_new],
        vec![button("📚", "phone.commands.all", ALL)],
        vec![button("🔄", "phone.commands.read", HERE_READ)],
        vec![news, button("🧪", "phone.home.sample", SAMPLE)],
        vec![
            button("🗑", "phone.home.clear", HERE_CLEAR),
            button("🧹", "phone.cleaning", HERE_ASK),
        ],
        vec![button("💡", "phone.commands.help", HERE_HELP)],
    ];
    Reply::with(html, rows)
}

/// One emoji alone in a message is large and moves on every phone. Others only move for those who pay Telegram.
pub fn waiting() -> Reply {
    Reply::text("⏳".to_owned())
}

/// `reply` with confetti.
pub fn festive(reply: Reply) -> Reply {
    Reply {
        effect: Some("5046509860389126442"),
        ..reply
    }
}

/// The keys below the chat, with a hand that waves. What they write begins with the picture (`Key`).
pub fn keys() -> Reply {
    let key = |(picture, name): (&str, &str)| format!("{picture} {}", i18n::t(name));
    let keys = [
        (KEY_HOME, "phone.home.back"),
        (KEY_LIST, "phone.back"),
        (KEY_NEW, "phone.onlyNew"),
    ];
    Reply {
        keys: keys.map(key).to_vec(),
        ..Reply::text("👋".to_owned())
    }
}

/// How the text of each key begins, in every language.
pub const KEY_HOME: &str = "🏠";
pub const KEY_LIST: &str = "📋";
pub const KEY_NEW: &str = "🔸";

/// Whether the whole chat should really go.
pub fn ask_wipe() -> Reply {
    let rows = vec![vec![
        Button {
            tint: Tint::Red,
            ..button("🧹", "phone.home.wipe", WIPE)
        },
        button("⬅️", "work.cancel", HERE_HOME),
    ]];
    let html = format!(
        "🧹 {}\n<blockquote>{}</blockquote>",
        bold(&i18n::t("phone.home.wipeAsk")),
        i18n::t("phone.home.wipeHint")
    );
    Reply::with(html, rows)
}

fn time(at: Option<u64>) -> Option<String> {
    let at = jiff::Timestamp::from_second(at? as i64).ok()?;
    Some(paper::moment(at))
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
    if let Some(at) = time(read_at) {
        let read = i18n::tf("work.readAt", &[("time", &at)]);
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
    rows.push(vec![button("🏠", "phone.home.back", HERE_HOME)]);
    let html = match facts.is_empty() {
        true => head,
        false => format!("{head}\n<blockquote>{}</blockquote>", facts.join("\n")),
    };
    Reply::with(html, rows)
}

/// The tasks with something new, `tasks`.
pub fn only_new(tasks: &[Shown]) -> Reply {
    let mut rows = task_rows(tasks);
    rows.push(vec![
        button("⬅️", "phone.back", HERE_LIST),
        button("🏠", "phone.home.back", HERE_HOME),
    ]);
    let html = match tasks.len() {
        0 => format!("✅ {}", bold(&i18n::t("phone.nothingNew"))),
        count => format!("🔸 {}", bold(&i18n::tf("phone.changed", &[("count", &count)]))),
    };
    Reply::with(html, rows)
}

/// Two or three in a row, those with something new in blue.
fn task_rows(tasks: &[Shown]) -> Rows {
    let one = |shown: &Shown| {
        let new = is_new(shown);
        Button {
            text: format!("#{}{}", shown.task.id, if new { " 🔸" } else { "" }),
            data: shown.task.id.to_string(),
            tint: if new { Tint::Blue } else { Tint::Plain },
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
    Reply::with(html, vec![vec![button("🏠", "phone.home.back", HERE_HOME)]])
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
    let html = format!("🔒 {}\n<i>{}</i>", bold(&head), i18n::t("phone.locked"));
    Reply::with(html, rows)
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
            all.push(Button {
                text,
                data,
                tint: Tint::Blue,
            });
        }
    }
    let mut rows: Rows = all.chunks(2).map(<[Button]>::to_vec).collect();
    rows.push(vec![button("📋", "phone.commands.tasks", LIST)]);
    let html = format!("🔔 {}\n\n{}", bold(&i18n::t("phone.news")), lines.join("\n"));
    Reply::with(html, rows)
}

fn button(picture: &str, text: &str, data: &str) -> Button {
    Button {
        text: format!("{picture} {}", i18n::t(text)),
        data: data.to_owned(),
        tint: Tint::Plain,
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
            [
                vec!["1", "2"],
                vec!["3"],
                vec![ALL],
                vec![HERE_NEW, HERE_READ],
                vec![HERE_HOME]
            ]
        );
        let blue: Vec<bool> = reply.rows[0].iter().map(|button| button.tint == Tint::Blue).collect();
        assert_eq!(blue, [true, false]);
        assert_eq!(reply.html.lines().count(), 4);
        for reply in [reply, only_new(&tasks), pdf(&tasks), pdf(&tasks[..1])] {
            assert!(!reply.html.contains("Nút lưu") && !reply.html.contains("Web"));
        }
        let none = list(&[], None, false);
        assert_eq!(data(&none), [[HERE_READ], [HERE_HOME]]);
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

    fn first_page(tasks: &[Shown], name: &str, quiet: bool) -> Reply {
        home(&Home {
            name,
            tasks,
            read_at: Some(1),
            stale: false,
            pdfs: 2,
            quiet,
            computer: Computer::Alone(12),
        })
    }

    #[test]
    fn the_first_page_has_the_numbers_and_leads_everywhere() {
        let mut two = shown(2, "text");
        two.unread = 3;
        let page = first_page(&[shown(1, "text"), two], "A <b>", false);
        assert!(
            page.html.contains("A &lt;b&gt;") && page.html.contains("<b>4</b>"),
            "{}",
            page.html
        );
        assert!(page.html.contains("12") && !page.html.contains("Nút lưu"));
        let all: Vec<&str> = data(&page).concat();
        for wanted in [
            HERE_LIST, HERE_NEW, ALL, HERE_READ, HERE_QUIET, SAMPLE, HERE_CLEAR, HERE_ASK, HERE_HELP,
        ] {
            assert!(all.contains(&wanted), "{wanted}");
        }
        assert!(data(&first_page(&[], "", true)).concat().contains(&HERE_LOUD));
        assert_eq!(data(&ask_wipe()), [[WIPE, HERE_HOME]]);
        let keys = keys();
        assert!(keys.rows.is_empty() && keys.keys.len() == 3);
    }

    #[test]
    fn every_tag_is_closed_and_nothing_else_looks_like_one() {
        assert_eq!(sorry("a < b & c > d").html, "⚠️ a &lt; b &amp; c &gt; d");
        let one = [shown(1, "")];
        for reply in [
            help(),
            keys(),
            ask_wipe(),
            first_page(&one, "", false),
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
