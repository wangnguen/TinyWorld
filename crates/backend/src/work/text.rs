//! Descriptions and comments of the tracker as plain Markdown. Its editor saves Markdown with HTML in between (line
//! breaks, spaces, tables, pictures, mentions). Notes show no HTML, so here it becomes Markdown or goes away. Code stays
//! as it was written.

use super::Issue;

const FENCES: [&str; 2] = ["```", "~~~"];
/// The longest entity that is looked for, `&#1114111;`.
const ENTITY_MAX: usize = 10;

/// `origin` is the server: links and pictures that only name a path are on it.
pub fn clean(raw: &str, origin: &str) -> String {
    let raw = raw.replace("\r\n", "\n");
    let mut out = String::with_capacity(raw.len());
    let mut prose = String::new();
    let mut fence = None;
    for line in raw.split_inclusive('\n') {
        let start = line.trim_start();
        let mark = FENCES.into_iter().find(|mark| start.starts_with(mark));
        match (fence, mark) {
            (None, None) => prose.push_str(line),
            (None, Some(_)) => {
                out.push_str(&clean_prose(&prose));
                prose.clear();
                out.push_str(line);
                fence = mark;
            }
            (Some(_), _) => {
                out.push_str(line);
                if fence == mark {
                    fence = None;
                }
            }
        }
    }
    out.push_str(&clean_prose(&prose));
    with_origin(out.trim(), origin)
}

fn with_origin(text: &str, origin: &str) -> String {
    let mut parts = text.split("](/");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push_str("](");
        // Two slashes start the name of another server.
        if !part.starts_with('/') {
            out.push_str(origin);
        }
        out.push('/');
        out.push_str(part);
    }
    out
}

/// Everything but fenced code.
fn clean_prose(text: &str) -> String {
    let mut page = Page::default();
    let mut rest = text;
    while let Some(at) = rest.find(['<', '&', '`', '\\']) {
        page.push(&rest[..at]);
        rest = &rest[at..];
        rest = &rest[page.take(rest)..];
    }
    page.push(rest);
    page.finish()
}

#[derive(Default)]
struct Page {
    out: String,
    table: Option<Table>,
    /// Where the links that are open lead; `None` for one without an address.
    links: Vec<Option<String>>,
}

#[derive(Default)]
struct Table {
    rows: Vec<Vec<String>>,
    /// The last cell still takes text.
    in_cell: bool,
    /// Tables inside a cell: only their text is kept.
    inner: usize,
}

impl Page {
    /// Reads what `text` starts with, one of the characters `clean_prose` stops at. Returns how many bytes that was.
    fn take(&mut self, text: &str) -> usize {
        if let Some(len) = line_break(text) {
            self.new_line();
            return len;
        }
        match text.as_bytes()[0] {
            b'`' => {
                let len = code_len(text);
                self.push(&text[..len]);
                len
            }
            // An escaped character is no markup.
            b'\\' => {
                let len = 1 + usize::from(text[1..].starts_with(['<', '&', '`', '\\']));
                self.push(&text[..len]);
                len
            }
            b'&' => match entity(text) {
                Some((c, len)) => {
                    self.push(c.encode_utf8(&mut [0; 4]));
                    len
                }
                None => {
                    self.push("&");
                    1
                }
            },
            _ => {
                if text.starts_with("<!--")
                    && let Some(end) = text.find("-->")
                {
                    return end + 3;
                }
                match Tag::read(text) {
                    Some(tag) => {
                        self.tag(&tag, &text[..tag.len]);
                        tag.len
                    }
                    None => {
                        self.push("<");
                        1
                    }
                }
            }
        }
    }

    fn tag(&mut self, tag: &Tag, written: &str) {
        match (tag.name.as_str(), tag.closes) {
            ("br", _) | ("p" | "div", true) => self.new_line(),
            ("strong" | "b", _) => self.push("**"),
            ("em" | "i", _) => self.push("_"),
            ("li", false) => {
                self.new_line();
                self.push("- ");
            }
            ("a", false) => {
                let to = attribute(tag.attributes, "href");
                if to.is_some() {
                    self.push("[");
                }
                self.links.push(to);
            }
            ("a", true) => {
                if let Some(to) = self.links.pop().flatten() {
                    self.push(&format!("]({to})"));
                }
            }
            ("img", _) => {
                if let Some(from) = attribute(tag.attributes, "src") {
                    let name = attribute(tag.attributes, "alt").unwrap_or_default();
                    self.push(&format!("![{name}]({from})"));
                }
            }
            ("table", closes) => self.table_tag(closes),
            ("tr" | "td" | "th", closes) => self.cell_tag(&tag.name, closes),
            (
                "p" | "div" | "li" | "ul" | "ol" | "span" | "font" | "u" | "ins" | "mark" | "small" | "sub" | "sup"
                | "center" | "label" | "figure" | "figcaption" | "caption" | "colgroup" | "col" | "thead" | "tbody"
                | "tfoot" | "mention" | "macro",
                _,
            ) => {}
            // No tag of the editor: somebody wrote it.
            _ => self.push(written),
        }
    }

    fn table_tag(&mut self, closes: bool) {
        match (&mut self.table, closes) {
            (None, false) => self.table = Some(Table::default()),
            (None, true) => {}
            (Some(table), false) => table.inner += 1,
            (Some(table), true) if table.inner > 0 => table.inner -= 1,
            (Some(_), true) => self.close_table(),
        }
    }

    fn cell_tag(&mut self, name: &str, closes: bool) {
        let Some(table) = &mut self.table else { return };
        if table.inner > 0 {
            self.push(" ");
            return;
        }
        match (name, closes) {
            ("tr", false) => table.rows.push(Vec::new()),
            ("tr", true) | (_, true) => table.in_cell = false,
            (_, false) => {
                if table.rows.is_empty() {
                    table.rows.push(Vec::new());
                }
                if let Some(row) = table.rows.last_mut() {
                    row.push(String::new());
                    table.in_cell = true;
                }
            }
        }
    }

    fn close_table(&mut self) {
        let Some(table) = self.table.take() else { return };
        let text = table.markdown();
        if text.is_empty() {
            return;
        }
        let kept = self.out.trim_end().len();
        self.out.truncate(kept);
        if kept > 0 {
            self.out.push_str("\n\n");
        }
        self.out.push_str(&text);
    }

    fn new_line(&mut self) {
        self.push(if self.table.is_some() { " " } else { "\n" });
    }

    fn push(&mut self, text: &str) {
        let text = text.replace('\u{a0}', " ");
        match &mut self.table {
            Some(table) if table.in_cell => {
                if let Some(cell) = table.rows.last_mut().and_then(|row| row.last_mut()) {
                    cell.push_str(&text);
                }
            }
            // Between the tags of a table there are only line breaks; its caption goes before it.
            Some(_) if text.trim().is_empty() => {}
            _ => self.out.push_str(&text),
        }
    }

    fn finish(mut self) -> String {
        self.close_table();
        self.out
    }
}

impl Table {
    fn markdown(&self) -> String {
        let width = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        let mut out = String::new();
        if width == 0 {
            return out;
        }
        for (i, row) in self.rows.iter().filter(|row| !row.is_empty()).enumerate() {
            for column in 0..width {
                let cell = row.get(column).map_or("", String::as_str);
                let words: Vec<&str> = cell.split_whitespace().collect();
                out.push_str("| ");
                out.push_str(&words.join(" ").replace('|', "\\|"));
                out.push(' ');
            }
            out.push_str("|\n");
            if i == 0 {
                out.push_str(&"| --- ".repeat(width));
                out.push_str("|\n");
            }
        }
        out
    }
}

struct Tag<'a> {
    name: String,
    closes: bool,
    attributes: &'a str,
    len: usize,
}

impl<'a> Tag<'a> {
    /// The tag `text` starts with. An address in angle brackets is none.
    fn read(text: &'a str) -> Option<Self> {
        let inside = text.strip_prefix('<')?;
        let (closes, inside) = match inside.strip_prefix('/') {
            Some(inside) => (true, inside),
            None => (false, inside),
        };
        let name = inside.find(|c: char| !c.is_ascii_alphanumeric())?;
        let (name, attributes) = inside.split_at(name);
        if !name.starts_with(|c: char| c.is_ascii_alphabetic())
            || !attributes.starts_with(|c: char| c == '>' || c == '/' || c.is_whitespace())
        {
            return None;
        }
        let mut quote = None;
        let end = attributes.find(|c: char| {
            match quote {
                Some(open) if c == open => quote = None,
                Some(_) => {}
                None if c == '"' || c == '\'' => quote = Some(c),
                None => return c == '>',
            }
            false
        })?;
        Some(Self {
            name: name.to_ascii_lowercase(),
            closes,
            attributes: &attributes[..end],
            len: text.len() - attributes.len() + end + 1,
        })
    }
}

/// The value of `name` among the attributes of a tag; `None` when it is missing or empty.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    let mut rest = attributes;
    loop {
        rest = rest.trim_start_matches(|c: char| c == '/' || c.is_whitespace());
        if rest.is_empty() {
            return None;
        }
        let key = rest.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(rest.len());
        let (key, after) = rest.split_at(key);
        rest = after.trim_start();
        let mut value = "";
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let quoted = after.strip_prefix('"').map(|inside| (inside, '"'));
            (value, rest) = match quoted.or_else(|| after.strip_prefix('\'').map(|inside| (inside, '\''))) {
                Some((inside, quote)) => inside.split_once(quote)?,
                None => after.split_at(after.find(char::is_whitespace).unwrap_or(after.len())),
            };
        }
        if key.eq_ignore_ascii_case(name) {
            return Some(decode(value.trim())).filter(|value| !value.is_empty());
        }
    }
}

fn decode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let (c, len) = entity(rest).unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[len..];
    }
    out.push_str(rest);
    out
}

/// The character that the entity at the start of `text` stands for, and the length of the entity.
fn entity(text: &str) -> Option<(char, usize)> {
    let end = text.bytes().take(ENTITY_MAX).position(|b| b == b';')?;
    let c = match text.get(1..end)? {
        "nbsp" => ' ',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "amp" => '&',
        name => {
            let number = name.strip_prefix('#')?;
            let code = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(code).filter(|c| *c != '\0')?
        }
    };
    Some((c, end + 1))
}

/// The length of a `<br>` at the start of `text`, also of one that was pasted as text and is escaped now.
fn line_break(text: &str) -> Option<usize> {
    let rest = text.strip_prefix('\\').unwrap_or(text);
    let rest = rest.strip_prefix('<').or_else(|| rest.strip_prefix("&lt;"))?;
    if !rest.get(..2)?.eq_ignore_ascii_case("br") {
        return None;
    }
    let rest = rest[2..].trim_start_matches(' ');
    let rest = rest.strip_prefix('/').unwrap_or(rest);
    let rest = rest.strip_prefix('\\').unwrap_or(rest);
    let rest = rest.strip_prefix('>').or_else(|| rest.strip_prefix("&gt;"))?;
    Some(text.len() - rest.len())
}

/// The length of the code between backticks at the start of `text`, or of the backticks alone when nothing closes them
/// in the same line.
fn code_len(text: &str) -> usize {
    let ticks = |text: &str| text.bytes().take_while(|b| *b == b'`').count();
    let open = ticks(text);
    let line = text.lines().next().unwrap_or(text);
    let mut at = open;
    while let Some(next) = line[at..].find('`') {
        at += next;
        let run = ticks(&line[at..]);
        at += run;
        if run == open {
            return at;
        }
    }
    open
}

/// Links to issues in `text`, once each, in the order they come: `/<owner>/<repo>/issues/<number>`, with `/-/` before
/// `issues` on GitLab.
pub fn issues(text: &str) -> Vec<Issue> {
    let mut found: Vec<Issue> = Vec::new();
    for (at, _) in text.match_indices("https://") {
        let link = &text[at..];
        let end = link.find(|c: char| c.is_whitespace() || "()<>[]\"'`|".contains(c));
        if let Some(issue) = issue(&link[..end.unwrap_or(link.len())])
            && !found.iter().any(|known| known.url == issue.url)
        {
            found.push(issue);
        }
    }
    found
}

fn issue(link: &str) -> Option<Issue> {
    let url = reqwest::Url::parse(link).ok()?;
    let parts: Vec<&str> = url.path_segments()?.collect();
    let at = parts.iter().position(|part| *part == "issues")?;
    let place = parts[..at].strip_suffix(&["-"]).unwrap_or(&parts[..at]);
    if place.len() < 2 || place.iter().any(|part| part.is_empty()) {
        return None;
    }
    // The end of a sentence may stick to the number.
    let last = parts.get(at + 1)?;
    let digits = last.bytes().take_while(u8::is_ascii_digit).count();
    if last[digits..].starts_with(|c: char| c.is_ascii_alphanumeric()) {
        return None;
    }
    let number: u64 = last[..digits].parse().ok()?;
    Some(Issue {
        url: format!("https://{}/{}/issues/{number}", url.host_str()?, parts[..at].join("/")),
        number,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(raw: &str) -> String {
        super::clean(raw, "https://op.example")
    }

    #[test]
    fn html_of_the_editor_becomes_markdown() {
        let raw = "以下について<br>確認&nbsp;ください。<br/>\n<p>補足:</p>\n<strong>Bổ sung</strong> &amp; &lt;x&gt; \
                   &#39;a&#39; &#x41;\n`<br>` stays\n```\n<br> &nbsp;\n```\nend";
        assert_eq!(
            clean(raw),
            "以下について\n確認 ください。\n\n補足:\n\n**Bổ sung** & <x> 'a' A\n`<br>` stays\n```\n<br> &nbsp;\n```\nend"
        );
        assert_eq!(clean("plain text"), "plain text");
        assert_eq!(clean("&amp;lt; & &nope; a < b"), "&lt; & &nope; a < b");
        assert_eq!(clean("a\u{a0}b\r\nc"), "a b\nc");
        assert_eq!(
            clean("a\n\\<br\\>\nb &lt;br&gt; c<BR />d"),
            "a\n\n\nb \n c\nd",
            "pasted as text"
        );
    }

    #[test]
    fn links_pictures_and_mentions_keep_what_matters() {
        assert_eq!(
            clean(r#"see <a class="x" href="https://a.example/?a=1&amp;b=2">the page</a>, <a>here</a>"#),
            "see [the page](https://a.example/?a=1&b=2), here"
        );
        assert_eq!(
            clean(r#"<figure class="image"><img src='/api/v3/attachments/7/content' alt="a > b"></figure>"#),
            "![a > b](https://op.example/api/v3/attachments/7/content)"
        );
        assert_eq!(
            clean("[a](/x) [b](//c.d) (/e)"),
            "[a](https://op.example/x) [b](//c.d) (/e)"
        );
        assert_eq!(clean(r#"<mention data-id="1">@Dev</mention> hi <!-- -->"#), "@Dev hi");
        assert_eq!(
            clean("<https://a.example> \\<b\\> <T> <ul><li>one</li></ul>"),
            "<https://a.example> \\<b\\> <T> \n- one"
        );
    }

    #[test]
    fn tables_become_markdown_tables() {
        let raw = "before\n<figure><table class=\"t\"><thead><tr><th>Name</th><th>Note</th></tr></thead>\n<tbody><tr><td>a\
                   </td><td><p>one</p><p>t|wo</p></td></tr><tr><td>b <table><tr><td>in</td></tr></table></td></tr></tbody>\
                   </table></figure>after";
        assert_eq!(
            clean(raw),
            "before\n\n| Name | Note |\n| --- | --- |\n| a | one t\\|wo |\n| b in |  |\nafter"
        );
        assert_eq!(clean("<table><tr><td>cut"), "| cut |\n| --- |");
        assert_eq!(clean("a<table></table>b</td>"), "ab");
    }

    #[test]
    fn odd_text_never_breaks_it() {
        for raw in [
            "<",
            "</",
            "<b",
            "<a href=\"x",
            "<a href=>t</a>",
            "&",
            "&#",
            "&#x110000;",
            "&#0;",
            "\\",
            "`",
            "``a`",
            "<é>",
            "&é;",
            "<br",
            "<!--",
            "</a></table></td>",
            "<img>",
            "<a =x href = y >z</a>",
            "```",
            "🐈<🐈>&🐈;\\🐈`🐈",
        ] {
            let _ = clean(raw);
        }
        assert_eq!(clean("<a =x href = y >z</a>"), "[z](y)");
        assert_eq!(clean("``a`b`` <br>"), "``a`b``");
    }

    #[test]
    fn issues_are_found_once_in_order() {
        let text = "Xem https://github.com/acme/web/issues/456, lặp lại https://github.com/acme/web/issues/456#issuecomment-1 \
                    và (https://gitlab.example.com/acme/sub/desktop/-/issues/12)。見て https://github.com/acme/web/issues/457。\
                    https://github.com/acme/web/pull/3 https://github.com/issues/1 https://github.com/a/b/issues/1x \
                    https://github.com/a/b/issues";
        let found: Vec<_> = issues(text)
            .into_iter()
            .map(|issue| (issue.number, issue.url))
            .collect();
        assert_eq!(
            found,
            [
                (456, "https://github.com/acme/web/issues/456".to_owned()),
                (12, "https://gitlab.example.com/acme/sub/desktop/-/issues/12".to_owned()),
                (457, "https://github.com/acme/web/issues/457".to_owned()),
            ]
        );
    }
}
