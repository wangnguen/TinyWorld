//! Tasks on paper for a phone: a list of them, then each with its text and its comments, as a locked PDF (`print`).

use super::print::{Book, Color, Failure, Look, MARGIN, Picture, Target, Text};
use super::{Comment, Label, Shown};
use crate::i18n;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd, TextMergeStream};
use std::collections::HashMap;

const INK: Color = Color(0x2a2340);
const MUTED: Color = Color(0x7d7395);
const LINK: Color = Color(0x235bb3);
const NEW: Color = Color(0xd9480f);
const CODE: Color = Color(0xf3f0f8);
const QUOTE: Color = Color(0xcfc8de);
const CLIENT: Color = Color(0xff922b);
const ME: Color = Color(0x8ab4ff);
const SIZE: f32 = 13.0;
const SMALL: f32 = 11.0;
/// Between two paragraphs, and how far a list or a quote moves in.
const GAP: f32 = 7.0;
const INDENT: f32 = 16.0;
/// Lists and quotes in each other move in up to here.
const FAR: f32 = 150.0;
/// Pictures are not larger than this on either side, more than the screen of a phone shows.
const SIDE: u32 = 1600;
const QUALITY: u8 = 85;

const PLAIN: Look = Look {
    size: SIZE,
    color: INK,
    bold: false,
    italic: false,
    struck: false,
    code: false,
};

/// The pictures of the tasks by their address.
pub type Pictures = HashMap<String, Picture>;

/// `tasks` with all that is in them. Several begin with a list that leads to each. Slow: not for a thread that has more
/// to do.
pub fn tasks(tasks: &[Shown], read_at: Option<u64>, pictures: &Pictures, password: &str) -> Result<Vec<u8>, Failure> {
    let mut book = Book::new()?;
    if tasks.len() != 1 {
        list(&mut book, tasks, read_at)?;
    }
    for (index, shown) in tasks.iter().enumerate() {
        if index > 0 || tasks.len() > 1 {
            book.new_page();
        }
        book.begin();
        task(&mut book, shown, pictures)?;
    }
    book.finish(password)
}

/// Shows whether a phone can open what the bot sends. There is nothing of the work in it.
pub fn sample(password: &str) -> Result<Vec<u8>, Failure> {
    let mut book = Book::new()?;
    book.text(&Text::of(&i18n::t("phone.sampleTitle"), title()), MARGIN, None, None)?;
    book.gap(GAP);
    book.text(&Text::of(&i18n::t("phone.sampleText"), PLAIN), MARGIN, None, None)?;
    book.finish(password)
}

fn title() -> Look {
    Look {
        size: 18.0,
        bold: true,
        ..PLAIN
    }
}

fn small(color: Color) -> Look {
    Look {
        size: SMALL,
        color,
        ..PLAIN
    }
}

fn list(book: &mut Book, tasks: &[Shown], read_at: Option<u64>) -> Result<(), Failure> {
    let head = i18n::tf("phone.open", &[("count", &tasks.len())]);
    book.text(&Text::of(&head, title()), MARGIN, None, None)?;
    if let Some(at) = read_at.and_then(|at| Timestamp::from_second(at as i64).ok()) {
        let read = i18n::tf("work.readAt", &[("time", &moment(at))]);
        book.text(&Text::of(&read, small(MUTED)), MARGIN, None, None)?;
    }
    for (index, shown) in tasks.iter().enumerate() {
        book.gap(9.0);
        book.keep(64.0);
        book.rule(MARGIN);
        book.gap(9.0);
        let mut first = Text::of(&format!("#{}", shown.task.id), small(MUTED));
        if let Some(news) = news(shown) {
            first.add("    ", small(MUTED), None);
            first.add(&news, bold(small(NEW)), None);
        }
        book.text(&first, MARGIN, None, None)?;
        let mut name = Text::default();
        name.add(&shown.task.title, bold(PLAIN), Some(Target::Part(index)));
        book.text(&name, MARGIN, None, None)?;
        book.gap(2.0);
        let mut facts = Text::default();
        for label in [&shown.task.priority, &shown.task.status] {
            if !label.name.is_empty() {
                facts.add(&format!("{}    ", label.name), colored(small(INK), label), None);
            }
        }
        if !facts.is_empty() {
            book.text(&facts, MARGIN, None, None)?;
        }
    }
    Ok(())
}

fn task(book: &mut Book, shown: &Shown, pictures: &Pictures) -> Result<(), Failure> {
    let task = &shown.task;
    let mut first = Text::of(&format!("#{}", task.id), small(MUTED));
    if let Some(news) = news(shown) {
        first.add("    ", small(MUTED), None);
        first.add(&news, bold(small(NEW)), None);
    }
    book.text(&first, MARGIN, None, None)?;
    book.text(&Text::of(&task.title, title()), MARGIN, None, None)?;
    book.gap(GAP);
    let mut facts: Vec<(String, Text)> = Vec::new();
    for (name, label) in [("phone.priority", &task.priority), ("phone.status", &task.status)] {
        if !label.name.is_empty() {
            facts.push((i18n::t(name), Text::of(&label.name, colored(bold(PLAIN), label))));
        }
    }
    if !task.project.is_empty() {
        facts.push((i18n::t("phone.project"), Text::of(&task.project, PLAIN)));
    }
    for issue in &task.issues {
        let mut link = Text::default();
        let target = Some(Target::Web(issue.url.clone()));
        link.add(
            &i18n::tf("work.issue", &[("number", &issue.number)]),
            linked(PLAIN),
            target,
        );
        facts.push((i18n::t("work.issues"), link));
    }
    let mut before = String::new();
    for (name, value) in facts {
        // Several issues have their name once.
        let told = if name == before { String::new() } else { name.clone() };
        let mark = Text::of(&told, Look { color: MUTED, ..PLAIN });
        book.text(&value, MARGIN + 110.0, Some((&mark, MARGIN)), None)?;
        before = name;
    }
    heading(book, &i18n::t("work.text"))?;
    match task.text.trim().is_empty() {
        true => book.text(
            &Text::of(&i18n::t("work.noText"), Look { color: MUTED, ..PLAIN }),
            MARGIN,
            None,
            None,
        )?,
        false => markdown(book, &task.text, MARGIN, pictures)?,
    }
    heading(book, &format!("{} {}", i18n::t("work.comments"), task.comments.len()))?;
    if task.comments.is_empty() {
        let none = Text::of(&i18n::t("work.noComments"), Look { color: MUTED, ..PLAIN });
        book.text(&none, MARGIN, None, None)?;
    }
    // The latest first, as in the Notes window.
    for said in task.comments.iter().rev() {
        comment(book, said, shown.seen, pictures)?;
    }
    Ok(())
}

fn comment(book: &mut Book, comment: &Comment, seen: u64, pictures: &Pictures) -> Result<(), Failure> {
    book.keep(48.0);
    let (name, color) = match comment.mine {
        true => (i18n::t("work.me"), ME),
        false => (i18n::t("work.client"), CLIENT),
    };
    book.bars.push((MARGIN, color));
    let left = MARGIN + 12.0;
    let mut head = Text::of(&name, bold(PLAIN));
    if let Ok(at) = comment.at.parse() {
        head.add(&format!("   {}", moment(at)), small(MUTED), None);
    }
    if !comment.mine && comment.id > seen {
        head.add(&format!("   {}", i18n::t("work.new")), bold(small(NEW)), None);
    }
    let told = book.text(&head, left, None, None).and_then(|()| {
        book.gap(2.0);
        markdown(book, &comment.text, left, pictures)
    });
    book.bars.pop();
    book.gap(12.0);
    told
}

fn heading(book: &mut Book, words: &str) -> Result<(), Failure> {
    book.gap(18.0);
    book.keep(70.0);
    let look = Look {
        size: 15.0,
        bold: true,
        ..PLAIN
    };
    book.text(&Text::of(words, look), MARGIN, None, None)?;
    book.gap(3.0);
    book.rule(MARGIN);
    book.gap(8.0);
    Ok(())
}

/// What is new in the task.
fn news(shown: &Shown) -> Option<String> {
    match shown.unread {
        _ if shown.fresh => Some(i18n::t("work.fresh")),
        0 => None,
        count => Some(i18n::tf("work.unread", &[("count", &count)])),
    }
}

fn bold(look: Look) -> Look {
    Look { bold: true, ..look }
}

fn linked(look: Look) -> Look {
    Look { color: LINK, ..look }
}

/// In the color that `label` has on the server, unless that is too light to read on paper.
fn colored(look: Look, label: &Label) -> Look {
    let color = (label.color.as_deref())
        .and_then(|color| u32::from_str_radix(color.strip_prefix('#')?, 16).ok())
        .filter(|color| {
            let part = |shift: u32| color >> shift & 0xff;
            part(16) * 30 + part(8) * 59 + part(0) * 11 < 15_000
        });
    Look {
        color: color.map_or(look.color, Color),
        ..look
    }
}

/// `14:05` today, with the day in front before that, like `moment` in the windows.
pub fn moment(at: Timestamp) -> String {
    let zone = TimeZone::system();
    let (at, now) = (at.to_zoned(zone.clone()), Timestamp::now().to_zoned(zone));
    let day = match i18n::current() {
        i18n::Lang::Vi => "%d/%m",
        i18n::Lang::En => "%m/%d",
    };
    let form = match (at.date() == now.date(), at.year() == now.year()) {
        (true, _) => "%H:%M".to_owned(),
        (_, true) => format!("{day} %H:%M"),
        _ => format!("{day}/%Y %H:%M"),
    };
    at.strftime(&form).to_string()
}

/// The addresses of the pictures in `text`.
pub fn pictures_in(text: &str) -> Vec<String> {
    let picture = |event| match event {
        Event::Start(Tag::Image { dest_url, .. }) => Some(dest_url.to_string()),
        _ => None,
    };
    Parser::new_ext(text, options()).filter_map(picture).collect()
}

/// A picture as it goes on the paper, `None` when it is of a kind that cannot be read.
pub fn picture(data: &[u8]) -> Option<Picture> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(20_000), Some(20_000));
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    if picture.width().max(picture.height()) > SIDE {
        picture = picture.resize(SIDE, SIDE, image::imageops::FilterType::Triangle);
    }
    // What can be seen through is white, like the paper.
    let picture = picture.into_rgba8();
    let flat = image::RgbImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [r, g, b, a] = picture.get_pixel(x, y).0;
        let on_white = |part: u8| ((u32::from(part) * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8;
        image::Rgb([on_white(r), on_white(g), on_white(b)])
    });
    let mut jpeg = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, QUALITY);
    flat.write_with_encoder(encoder).ok()?;
    Some(Picture {
        jpeg,
        width: flat.width(),
        height: flat.height(),
    })
}

fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

fn markdown(book: &mut Book, text: &str, left: f32, pictures: &Pictures) -> Result<(), Failure> {
    let mut writer = Writer {
        book,
        pictures,
        left,
        text: Text::default(),
        look: PLAIN,
        deep: [0; 3],
        target: None,
        mark: None,
        lists: Vec::new(),
        code: None,
        table: None,
        skip: 0,
        begun: false,
    };
    for event in TextMergeStream::new(Parser::new_ext(text, options())) {
        writer.take(event)?;
    }
    writer.flush()
}

struct Writer<'a> {
    book: &'a mut Book,
    pictures: &'a Pictures,
    left: f32,
    /// The paragraph so far.
    text: Text,
    look: Look,
    /// How many times bold, italic and struck were begun.
    deep: [usize; 3],
    target: Option<Target>,
    /// Stands before the next paragraph.
    mark: Option<String>,
    /// The next number of each list the text is in, or `None` with dots, and where the text was before it.
    lists: Vec<(Option<u64>, f32)>,
    code: Option<String>,
    table: Option<Vec<Vec<Text>>>,
    /// Inside of a picture, whose words are not shown.
    skip: usize,
    /// Something is on the paper already.
    begun: bool,
}

impl Writer<'_> {
    fn take(&mut self, event: Event) -> Result<(), Failure> {
        if self.skip > 0 {
            match event {
                Event::Start(_) => self.skip += 1,
                Event::End(_) => self.skip -= 1,
                _ => {}
            }
            return Ok(());
        }
        match event {
            Event::Start(tag) => self.start(tag)?,
            Event::End(tag) => self.end(tag)?,
            Event::Text(words) => match &mut self.code {
                Some(code) => code.push_str(&words),
                None => self.words(&words),
            },
            Event::Code(words) => {
                let look = Look {
                    code: true,
                    ..self.looks()
                };
                self.add(&words, look, self.target.clone());
            }
            // Only shown: nothing on paper runs.
            Event::Html(words) | Event::InlineHtml(words) => self.words(words.trim_end_matches('\n')),
            Event::SoftBreak => self.words(" "),
            Event::HardBreak => self.words("\n"),
            Event::Rule => {
                self.flush()?;
                self.gap(GAP);
                self.book.rule(self.left);
                self.gap(GAP);
            }
            // As a letter and not as a colorful picture.
            Event::TaskListMarker(done) => self.mark = Some(if done { "☑\u{fe0e}" } else { "☐" }.to_owned()),
            _ => {}
        }
        Ok(())
    }

    fn start(&mut self, tag: Tag) -> Result<(), Failure> {
        match tag {
            Tag::Heading { level, .. } => {
                self.flush()?;
                if self.begun {
                    self.book.gap(GAP);
                }
                self.book.keep(52.0);
                self.look.size = match level {
                    HeadingLevel::H1 => 16.5,
                    HeadingLevel::H2 => 15.0,
                    _ => 14.0,
                };
                self.deep[0] += 1;
            }
            Tag::BlockQuote(_) => {
                self.flush()?;
                self.gap(GAP);
                // The first line of it needs no more room.
                self.begun = false;
                self.book.bars.push((self.left, QUOTE));
                self.left += 12.0;
            }
            Tag::CodeBlock(kind) => {
                self.flush()?;
                // The language is of no use here.
                let (CodeBlockKind::Fenced(_) | CodeBlockKind::Indented) = kind;
                self.code = Some(String::new());
            }
            Tag::List(first) => {
                self.flush()?;
                self.lists.push((first, self.left));
                self.left = (self.left + INDENT).min(FAR);
            }
            Tag::Item => {
                self.flush()?;
                self.mark = Some(match self.lists.last_mut() {
                    Some((Some(number), _)) => {
                        *number += 1;
                        format!("{}.", *number - 1)
                    }
                    _ => "•".to_owned(),
                });
            }
            Tag::Table(_) => {
                self.flush()?;
                self.table = Some(Vec::new());
            }
            Tag::TableHead => {
                self.deep[0] += 1;
                self.new_row();
            }
            Tag::TableRow => self.new_row(),
            Tag::Strong => self.deep[0] += 1,
            Tag::Emphasis => self.deep[1] += 1,
            Tag::Strikethrough => self.deep[2] += 1,
            Tag::Link { dest_url, .. } => self.target = web(&dest_url),
            Tag::Image { dest_url, .. } => {
                self.skip = 1;
                match self.pictures.get(&*dest_url).filter(|_| self.table.is_none()) {
                    Some(picture) => {
                        self.flush()?;
                        self.gap(GAP);
                        self.book.picture(picture.clone(), self.left);
                    }
                    None => self.add(&i18n::t("work.picture"), linked(self.looks()), web(&dest_url)),
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn end(&mut self, tag: TagEnd) -> Result<(), Failure> {
        match tag {
            TagEnd::Paragraph | TagEnd::Item | TagEnd::HtmlBlock => self.flush()?,
            TagEnd::Heading(_) => {
                self.flush()?;
                self.look.size = SIZE;
                self.deep[0] -= 1;
            }
            TagEnd::BlockQuote(_) => {
                self.flush()?;
                self.book.bars.pop();
                self.left -= 12.0;
            }
            TagEnd::CodeBlock => {
                let code = self.code.take().unwrap_or_default();
                let look = Look {
                    size: SMALL,
                    code: true,
                    ..PLAIN
                };
                let code = Text::of(&code.trim_end().replace('\t', "    "), look);
                if !code.is_empty() {
                    self.gap(GAP);
                    self.book.text(&code, self.left, None, Some(CODE))?;
                }
            }
            TagEnd::List(_) => {
                self.flush()?;
                if let Some((_, left)) = self.lists.pop() {
                    self.left = left;
                }
                self.mark = None;
            }
            TagEnd::Table => {
                if let Some(rows) = self.table.take() {
                    self.gap(GAP);
                    self.book.table(&rows, self.left)?;
                }
            }
            TagEnd::TableHead => self.deep[0] -= 1,
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.text);
                if let Some(row) = self.table.as_mut().and_then(|rows| rows.last_mut()) {
                    row.push(cell);
                }
            }
            TagEnd::Strong => self.deep[0] -= 1,
            TagEnd::Emphasis => self.deep[1] -= 1,
            TagEnd::Strikethrough => self.deep[2] -= 1,
            TagEnd::Link => self.target = None,
            _ => {}
        }
        Ok(())
    }

    /// Room before what comes next, unless it is the first.
    fn gap(&mut self, height: f32) {
        if self.begun {
            self.book.gap(height);
        }
        self.begun = true;
    }

    fn new_row(&mut self) {
        if let Some(rows) = &mut self.table {
            rows.push(Vec::new());
        }
    }

    fn looks(&self) -> Look {
        Look {
            bold: self.deep[0] > 0,
            italic: self.deep[1] > 0,
            struck: self.deep[2] > 0,
            color: if self.target.is_some() { LINK } else { INK },
            ..self.look
        }
    }

    /// Words, with the addresses in them as links.
    fn words(&mut self, words: &str) {
        let look = self.looks();
        if self.target.is_some() {
            return self.add(words, look, self.target.clone());
        }
        let mut rest = words;
        while let Some((before, address, after)) = address(rest) {
            self.add(before, look, None);
            self.add(address, linked(look), web(address));
            rest = after;
        }
        self.add(rest, look, None);
    }

    fn add(&mut self, words: &str, look: Look, target: Option<Target>) {
        if !words.is_empty() {
            self.text.add(words, look, target);
        }
    }

    /// Puts the paragraph on the paper.
    fn flush(&mut self) -> Result<(), Failure> {
        let text = std::mem::take(&mut self.text);
        if text.is_empty() {
            return Ok(());
        }
        // Items of a list stand closer together.
        self.gap(if self.lists.is_empty() { GAP } else { 3.0 });
        let mark = (self.mark.take()).map(|mark| Text::of(&mark, PLAIN));
        let mark = mark.as_ref().map(|mark| (mark, self.left - INDENT + 2.0));
        self.book.text(&text, self.left, mark, None)
    }
}

/// Only what a browser opens.
fn web(address: &str) -> Option<Target> {
    let known = address.starts_with("https://") || address.starts_with("http://");
    known.then(|| Target::Web(address.to_owned()))
}

/// The first address in `text`, with what is before and after it.
fn address(text: &str) -> Option<(&str, &str, &str)> {
    let start = [text.find("https://"), text.find("http://")]
        .into_iter()
        .flatten()
        .min()?;
    let rest = &text[start..];
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
        .unwrap_or(rest.len());
    let address = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')', '\'', '*']);
    Some((&text[..start], address, &rest[address.len()..]))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::work::{Issue, Task};
    use lopdf::{Document, LoadOptions};

    const PASSWORD: &str = "mot cau de nho 7";

    pub fn shown(id: u64, text: &str) -> Shown {
        let label = |name: &str, color: &str| Label {
            name: name.into(),
            color: Some(color.into()),
        };
        let said = |id, mine, at: &str, text: &str| Comment {
            id,
            at: at.into(),
            text: text.into(),
            mine,
            anchor: String::new(),
        };
        Shown {
            task: Task {
                id,
                title: format!("Nút lưu bấm hai lần thì tạo hai đơn {id}"),
                project: "Web".into(),
                status: label("In progress", "#1c7ed6"),
                priority: label("High", "#ffe066"),
                text: text.into(),
                comments: vec![
                    said(1, false, "2026-12-27T02:00:00Z", "Nhờ bạn xem sớm giúp."),
                    said(2, true, "2026-12-28T03:00:00Z", "Mình *tìm ra* rồi, `chiều nay` xong."),
                    said(
                        3,
                        false,
                        "2026-12-28T09:30:00Z",
                        "Cảm ơn bạn\n\n![](https://op.example/a.png)",
                    ),
                ],
                issues: vec![Issue {
                    url: "https://git.example/a/b/issues/88".into(),
                    number: 88,
                }],
                ..Task::default()
            },
            url: String::new(),
            note: "ghi chú riêng".into(),
            seen: 1,
            unread: 1,
            fresh: false,
            pinned: false,
        }
    }

    pub const TEXT: &str = "## Cách làm lại\n\n1. Mở trang **đơn hàng**\n2. Bấm **Lưu** hai lần thật nhanh\n   - \
        nhanh hơn một giây\n   - xem https://example.com/very/long/path/that/does/not/fit/in/one/line/of/the/phone?a=1.\n\n\
        - [x] đã thử\n- [ ] chưa thử\n\n> Mong muốn: chỉ có `một` đơn được tạo, ~~hai~~.\n\n```js\nconst order = \
        await save(form);\nif (order.sent) return order;\n```\n\n| Trình duyệt | Bị lỗi | Ghi chú |\n|---|---|---|\n\
        | Chrome | Có | Lần nào cũng bị khi mạng chậm |\n| Edge | Có | |\n\n保存ボタンを二回押すと 😀 שלום";

    fn read(pdf: &[u8], password: &str) -> Result<String, lopdf::Error> {
        let pdf = Document::load_mem_with_options(pdf, LoadOptions::with_password(password))?;
        let pages: Vec<u32> = pdf.get_pages().into_keys().collect();
        pdf.extract_text(&pages)
    }

    #[test]
    fn a_task_can_only_be_read_with_the_password() {
        let red = image::RgbaImage::from_pixel(1800, 900, image::Rgba([200, 30, 30, 255]));
        let mut png = std::io::Cursor::new(Vec::new());
        red.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let small = picture(&png.into_inner()).unwrap();
        assert_eq!((small.width, small.height), (1600, 800));
        let pictures = Pictures::from([("https://op.example/a.png".to_owned(), small)]);
        let shown = shown(120_418, TEXT);
        assert_eq!(pictures_in(&shown.task.comments[2].text), ["https://op.example/a.png"]);
        let pdf = tasks(&[shown], Some(1), &pictures, PASSWORD).unwrap();
        // To look at, when a folder for it is given.
        if let Some(dir) = std::env::var_os("TINYWORLD_PAPER") {
            std::fs::write(std::path::Path::new(&dir).join("task.pdf"), &pdf).unwrap();
        }
        assert!(pdf.len() < 400_000, "{} bytes", pdf.len());
        assert!(read(&pdf, "").is_err() && read(&pdf, "mot cau de nho 8").is_err());
        let text = read(&pdf, PASSWORD).unwrap();
        let whole: String = text.split_whitespace().collect();
        for words in [
            "#120418",
            "tạohaiđơn",
            "Cáchlàmlại",
            "Lầnnàocũngbị",
            "awaitsave(form);",
            "保存ボタン",
        ] {
            assert!(whole.contains(words), "{words}: {text}");
        }
        assert!(!whole.contains("ghichúriêng"), "a note is for this computer");
        // Neither words nor addresses stand in the file as they are.
        for secret in ["example.com", "git.example", "issues/88"] {
            assert!(
                !pdf.windows(secret.len()).any(|part| part == secret.as_bytes()),
                "{secret}"
            );
        }
    }

    #[test]
    fn several_tasks_begin_with_a_list_that_leads_to_them() {
        let all = [shown(1, "một"), shown(2, ""), shown(3, &"dài ".repeat(4000))];
        let pdf = tasks(&all, None, &Pictures::new(), PASSWORD).unwrap();
        if let Some(dir) = std::env::var_os("TINYWORLD_PAPER") {
            std::fs::write(std::path::Path::new(&dir).join("tasks.pdf"), &pdf).unwrap();
        }
        let pdf = Document::load_mem_with_options(&pdf, LoadOptions::with_password(PASSWORD)).unwrap();
        let pages = pdf.get_pages();
        assert!(pages.len() > 6, "a long text goes on on the next page");
        let first = pdf.get_page_annotations(pages[&1]).unwrap();
        let leads: Vec<_> = (first.iter().filter_map(|link| link.get(b"Dest").ok()))
            .map(|place| place.as_array().unwrap()[0].as_reference().unwrap())
            .collect();
        assert_eq!(leads, [pages[&2], pages[&3], pages[&4]]);
        assert!(sample(PASSWORD).unwrap().len() > 1000);
        assert!(tasks(&[], None, &Pictures::new(), PASSWORD).is_ok());
    }

    #[test]
    fn addresses_in_the_text_are_found_without_what_follows() {
        assert_eq!(
            address("xem (https://a.example/b?c=1). Rồi"),
            Some(("xem (", "https://a.example/b?c=1", "). Rồi"))
        );
        assert_eq!(address("không có"), None);
        assert!(web("javascript:alert(1)").is_none() && web("file:///c:/a").is_none());
        assert!(picture(b"not a picture").is_none());
    }
}
