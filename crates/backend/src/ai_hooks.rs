//! The hooks through which Claude Code and Codex tell about their work (`ai_news`), added to and removed from the settings
//! files of the tools when the user turns the news on or off.
//!
//! These files belong to the user. Everything else in them stays as it is, down to the white space, a file that cannot be
//! read is left alone, and turning the news off takes away exactly what was added. Codex keeps its hooks in `hooks.json`; the
//! `notify` program of its `config.toml` may already be taken by something else. Codex runs a new hook only after the user
//! has allowed it with `/hooks`.

use crate::ai_limits::{self, Tool, Version};
use crate::ai_news::FLAG;
use crate::error::{AppError, AppResult};
use crate::i18n;
use crate::storage::write_atomic;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;
use std::fmt;
use std::path::{Path, PathBuf};

/// Seconds a tool waits for the hook at most. It takes well under one.
const TIMEOUT: u64 = 10;

/// The first version of Claude Code that runs a hook with `args`. Versions before 2.1.101 would do worse than not run it: an
/// event they do not know, such as `StopFailure`, makes them ignore the whole file, with the permissions of the user.
const CLAUDE_NEEDED: Version = [2, 1, 139];

/// Levels of a settings file that are looked into: file, `hooks`, event, group, `hooks`, hook, `args`.
const LEVELS: usize = 7;

/// JSON that keeps its layout, the order of its keys and every value as it was written.
#[derive(Debug, Clone)]
struct Json {
    kind: Kind,
    /// What stands before it: white space, and in an object its key with the colon. `None`: it was not in the file.
    lead: Option<String>,
    /// White space between it and the comma.
    after: String,
    /// White space before its own closing bracket.
    tail: String,
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Object(Vec<(String, Json)>),
    Array(Vec<Json>),
    /// The JSON text of anything else.
    Plain(String),
}

/// The layout does not count.
impl PartialEq for Json {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

impl From<Kind> for Json {
    fn from(kind: Kind) -> Self {
        Self {
            kind,
            lead: None,
            after: String::new(),
            tail: String::new(),
        }
    }
}

/// The line break and the indentation at the end of some white space.
fn line_of(space: &str) -> Option<&str> {
    let at = space.rfind('\n')?;
    Some(&space[at - usize::from(space[..at].ends_with('\r'))..])
}

impl Json {
    /// `text` without white space around it.
    fn parse(text: &str, levels: usize) -> serde_json::Result<Self> {
        /// The values of an object, not looked into yet.
        struct Entries<'a>(Vec<(String, &'a RawValue)>);
        impl<'de: 'a, 'a> Deserialize<'de> for Entries<'a> {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                struct Reader;
                impl<'de> Visitor<'de> for Reader {
                    type Value = Vec<(String, &'de RawValue)>;

                    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                        f.write_str("an object")
                    }
                    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                        let mut entries = Vec::new();
                        while let Some(entry) = map.next_entry()? {
                            entries.push(entry);
                        }
                        Ok(entries)
                    }
                }
                deserializer.deserialize_map(Reader).map(Entries)
            }
        }
        // The end of the last value.
        let mut end = 1;
        let mut children: Vec<Json> = Vec::new();
        let mut child = |raw: &RawValue| {
            let start = raw.get().as_ptr() as usize - text.as_ptr() as usize;
            let mut lead = &text[end..start];
            if let Some(last) = children.last_mut()
                && let Some((after, rest)) = lead.split_once(',')
            {
                after.clone_into(&mut last.after);
                lead = rest;
            }
            end = start + raw.get().len();
            children.push(Self {
                lead: Some(lead.to_owned()),
                ..Self::parse(raw.get(), levels - 1)?
            });
            Ok::<(), serde_json::Error>(())
        };
        let kind = match text.as_bytes().first() {
            Some(b'{') if levels > 0 => {
                let Entries(entries) = serde_json::from_str(text)?;
                entries.iter().try_for_each(|(_, raw)| child(raw))?;
                Kind::Object(entries.into_iter().map(|(key, _)| key).zip(children).collect())
            }
            Some(b'[') if levels > 0 => {
                let items: Vec<&RawValue> = serde_json::from_str(text)?;
                items.into_iter().try_for_each(child)?;
                Kind::Array(children)
            }
            _ => return Ok(Kind::Plain(text.to_owned()).into()),
        };
        Ok(Self {
            tail: text[end..text.len() - 1].to_owned(),
            ..kind.into()
        })
    }

    /// The white space before it, when it was in the file.
    fn space(&self) -> Option<&str> {
        let lead = self.lead.as_deref()?;
        Some(&lead[..lead.len() - lead.trim_start().len()])
    }

    /// Writes it as it was; what is new follows its neighbors. `line`: the line break and the indentation of the line it
    /// stands on, `None` when all goes on one line. `step`: what each level is indented by.
    fn write(&self, out: &mut String, line: Option<&str>, step: &str) {
        let (brackets, items): (_, Vec<(Option<&String>, &Json)>) = match &self.kind {
            Kind::Object(entries) => (
                ['{', '}'],
                entries.iter().map(|(key, value)| (Some(key), value)).collect(),
            ),
            Kind::Array(items) => (['[', ']'], items.iter().map(|item| (None, item)).collect()),
            Kind::Plain(raw) => return out.push_str(raw),
        };
        let neighbor = items.iter().find_map(|(_, item)| item.space());
        let inner = match neighbor {
            Some(space) => line_of(space).map(str::to_owned),
            None => line.map(|line| format!("{line}{step}")),
        };
        out.push(brackets[0]);
        for (i, (key, item)) in items.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            if let Some(lead) = &item.lead {
                out.push_str(lead);
            } else {
                out.push_str(inner.as_deref().unwrap_or(if i > 0 { " " } else { "" }));
                if let Some(key) = key {
                    out.push_str(&serde_json::Value::from(key.as_str()).to_string());
                    out.push_str(": ");
                }
            }
            let own = match item.space() {
                Some(space) => line_of(space).or(line),
                None => inner.as_deref(),
            };
            item.write(out, own, step);
            if i + 1 < items.len() {
                out.push_str(&item.after);
            }
        }
        out.push_str(match neighbor {
            Some(_) => &self.tail,
            None if !items.is_empty() => line.unwrap_or_default(),
            // Emptied.
            None if self.tail.contains('\n') => "",
            None => &self.tail,
        });
        out.push(brackets[1]);
    }

    /// Puts another value in its place.
    fn replace(&mut self, other: &Self) {
        self.kind = other.kind.clone();
        self.tail.clear();
    }

    /// Equal but for upper and lower case, which make no difference in the path of a program.
    fn is_like(&self, other: &Self) -> bool {
        match (&self.kind, &other.kind) {
            (Kind::Object(a), Kind::Object(b)) => {
                a.len() == b.len() && a.iter().zip(b).all(|((k, a), (l, b))| k == l && a.is_like(b))
            }
            (Kind::Array(a), Kind::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is_like(b)),
            (Kind::Plain(a), Kind::Plain(b)) => is_like(a, b),
            _ => false,
        }
    }

    fn text(text: &str) -> Self {
        Kind::Plain(serde_json::Value::from(text).to_string()).into()
    }

    fn array(items: Vec<Json>) -> Self {
        Kind::Array(items).into()
    }

    fn object<const N: usize>(entries: [(&str, Json); N]) -> Self {
        Kind::Object(entries.map(|(key, value)| (key.to_owned(), value)).into()).into()
    }

    fn get(&self, key: &str) -> Option<&Json> {
        match &self.kind {
            Kind::Object(entries) => entries.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The value of `key`, which is put there when it is missing.
    fn entry(&mut self, key: &str, missing: Json) -> Option<&mut Json> {
        let Kind::Object(entries) = &mut self.kind else {
            return None;
        };
        let at = entries.iter().position(|(name, _)| name == key).unwrap_or_else(|| {
            entries.push((key.to_owned(), missing));
            entries.len() - 1
        });
        Some(&mut entries[at].1)
    }

    fn as_text(&self) -> Option<String> {
        match &self.kind {
            Kind::Plain(raw) => serde_json::from_str(raw).ok(),
            _ => None,
        }
    }
}

/// A settings file: its JSON and what stands around that.
struct File<'a> {
    before: &'a str,
    json: Json,
    after: &'a str,
}

impl<'a> File<'a> {
    fn parse(text: &'a str) -> serde_json::Result<Self> {
        let body = text.trim_start_matches('\u{feff}');
        if body.trim().is_empty() {
            return Ok(Self {
                before: "",
                json: Json::object([]),
                after: "\n",
            });
        }
        let raw: &RawValue = serde_json::from_str(body)?;
        let start = raw.get().as_ptr() as usize - text.as_ptr() as usize;
        Ok(Self {
            before: &text[..start],
            json: Json::parse(raw.get(), LEVELS)?,
            after: &text[start + raw.get().len()..],
        })
    }

    /// The text with `json` in the place of what was there.
    fn with(&self, json: &Json) -> String {
        let first = match &self.json.kind {
            Kind::Object(entries) => entries.first().and_then(|(_, value)| value.space()),
            _ => None,
        };
        let step = (first.and_then(line_of)).map_or("", |line| line.trim_start_matches(['\r', '\n']));
        let windows = [self.before, self.after].iter().any(|text| text.contains("\r\n"));
        let mut out = self.before.to_owned();
        json.write(
            &mut out,
            Some(if windows { "\r\n" } else { "\n" }),
            if step.is_empty() { "  " } else { step },
        );
        out + self.after
    }
}

/// The events to hear about, each with its matcher.
fn events(tool: Tool) -> &'static [(&'static str, Option<&'static str>)] {
    match tool {
        // `Notification` comes after some seconds of waiting: whoever answers at once is not disturbed.
        Tool::Claude => &[
            ("Stop", None),
            ("StopFailure", None),
            (
                "Notification",
                Some("permission_prompt|elicitation_dialog|elicitation_url_dialog|agent_needs_input"),
            ),
        ],
        Tool::Codex => &[("Stop", None), ("PermissionRequest", None)],
        // Only its limits are read.
        Tool::Antigravity => &[],
    }
}

/// `exe` as the start of a command line. Codex hands the line to PowerShell, where a path in quotes is only a text without
/// the `&` before it. A plain path does without both and is understood by other shells too.
fn in_powershell(exe: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, ':' | '\\' | '.' | '-' | '_');
    if exe.chars().all(plain) {
        exe.to_owned()
    } else {
        // Curly ones count as quotes there too.
        let quote = |c: char| matches!(c, '\'' | '‘' | '’' | '‚' | '‛');
        let doubled = exe
            .chars()
            .flat_map(|c| std::iter::repeat_n(c, 1 + usize::from(quote(c))));
        format!("& '{}'", doubled.collect::<String>())
    }
}

fn hook(tool: Tool, exe: &str) -> Json {
    let kind = ("type", Json::text("command"));
    let timeout = ("timeout", Kind::Plain(TIMEOUT.to_string()).into());
    match tool {
        // With `args` no shell comes between, whose rules for paths differ. `async`: the turn does not wait.
        Tool::Claude => Json::object([
            kind,
            ("command", Json::text(exe)),
            ("args", Json::array(vec![Json::text(FLAG), Json::text(tool.id())])),
            ("async", Kind::Plain(true.to_string()).into()),
            timeout,
        ]),
        Tool::Codex => Json::object([
            kind,
            (
                "command",
                Json::text(&format!("{} {FLAG} {}", in_powershell(exe), tool.id())),
            ),
            timeout,
        ]),
        Tool::Antigravity => Json::object([]),
    }
}

fn is_like(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Whether `hook` was added by this app: by any version and copy of it, or only by the one at `exe`.
fn is_ours(hook: &Json, exe: Option<&str>) -> bool {
    let Some(command) = hook.get("command").and_then(Json::as_text) else {
        return false;
    };
    let ids = [Tool::Claude, Tool::Codex].map(Tool::id);
    if let Some(Kind::Array(args)) = hook.get("args").map(|args| &args.kind) {
        let args: Vec<_> = args.iter().filter_map(Json::as_text).collect();
        return matches!(&args[..], [flag, id] if flag == FLAG && ids.contains(&id.as_str()))
            && exe.is_none_or(|exe| is_like(exe, &command));
    }
    let program = ids.iter().find_map(|id| {
        let line = command.strip_suffix(id)?.strip_suffix(' ')?;
        line.strip_suffix(FLAG)?.strip_suffix(' ')
    });
    program.is_some_and(|program| exe.is_none_or(|exe| is_like(&in_powershell(exe), program)))
}

/// Goes through the hooks of ours in `groups`. The first one becomes `wanted` (its group and the hook) right where it
/// stands, since Codex knows an approved hook by its place and text. All others go. Returns whether there was one.
fn settle(groups: &mut Vec<Json>, wanted: Option<(&Json, &Json)>, exe: Option<&str>) -> bool {
    let mut wanted = wanted;
    let mut found = false;
    groups.retain_mut(|group| {
        let Some(Kind::Array(hooks)) = (match &mut group.kind {
            Kind::Object(entries) => (entries.iter_mut().find(|(key, _)| key == "hooks")).map(|(_, v)| &mut v.kind),
            _ => None,
        }) else {
            return true;
        };
        let (mut placed, mut removed) = (None, false);
        hooks.retain_mut(|hook| {
            if !is_ours(hook, exe) {
                return true;
            }
            found = true;
            match wanted.take() {
                Some((whole, own)) => {
                    if !hook.is_like(own) {
                        hook.replace(own);
                    }
                    placed = Some(whole);
                    true
                }
                None => {
                    removed = true;
                    false
                }
            }
        });
        let count = hooks.len();
        // Alone in its group: that one was made for it.
        if let (Some(whole), 1) = (placed, count)
            && !group.is_like(whole)
        {
            group.replace(whole);
        }
        !removed || count > 0
    });
    found
}

/// Takes away what `with_hooks` added, also by an older version or a copy of the app in another folder. With `exe` only
/// the hooks of the copy that stands there go.
fn without_hooks(mut file: Json, exe: Option<&str>) -> Json {
    let Kind::Object(entries) = &mut file.kind else {
        return file;
    };
    let Some(at) = entries.iter().position(|(key, _)| key == "hooks") else {
        return file;
    };
    let mut touched = false;
    if let Kind::Object(events) = &mut entries[at].1.kind {
        events.retain_mut(|(_, groups)| {
            let Kind::Array(groups) = &mut groups.kind else {
                return true;
            };
            let found = settle(groups, None, exe);
            touched |= found;
            !found || !groups.is_empty()
        });
        if touched && events.is_empty() {
            entries.remove(at);
        }
    }
    file
}

/// `None`: the file has something else where the hooks belong.
fn with_hooks(mut file: Json, tool: Tool, exe: &str) -> Option<Json> {
    let events = events(tool);
    let Kind::Object(there) = &mut file.entry("hooks", Json::object([]))?.kind else {
        return None;
    };
    // An older version may have asked for more.
    there.retain_mut(|(event, groups)| match &mut groups.kind {
        Kind::Array(groups) if !events.iter().any(|(name, _)| name == event) => {
            !settle(groups, None, None) || !groups.is_empty()
        }
        _ => true,
    });
    for (event, matcher) in events {
        let Kind::Array(groups) = &mut file
            .entry("hooks", Json::object([]))?
            .entry(event, Json::array(Vec::new()))?
            .kind
        else {
            return None;
        };
        let own = hook(tool, exe);
        let hooks = ("hooks", Json::array(vec![own.clone()]));
        let group = match matcher {
            Some(matcher) => Json::object([("matcher", Json::text(matcher)), hooks]),
            None => Json::object([hooks]),
        };
        if !settle(groups, Some((&group, &own)), None) {
            groups.push(group);
        }
    }
    Some(file)
}

/// One tool on this computer.
struct Place {
    tool: Tool,
    /// The settings file that holds its hooks.
    file: PathBuf,
    /// Its program was found, or it left its folder here: the desktop apps bring a program of their own but share the
    /// settings.
    present: bool,
    /// Its programs, which all read this file.
    programs: Vec<PathBuf>,
}

impl Place {
    /// A program that is too old for the hooks.
    fn outdated(&self) -> Option<&Path> {
        match self.tool {
            Tool::Claude => (self.programs.iter().map(PathBuf::as_path))
                .find(|program| !ai_limits::is_at_least(program, CLAUDE_NEEDED)),
            // Its file holds hooks only, and an old version does not read it.
            Tool::Codex | Tool::Antigravity => None,
        }
    }
}

fn places() -> Vec<Place> {
    let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
    [
        (Tool::Claude, "CLAUDE_CONFIG_DIR", ".claude", "settings.json"),
        (Tool::Codex, "CODEX_HOME", ".codex", "hooks.json"),
    ]
    .into_iter()
    .filter_map(|(tool, variable, folder, file)| {
        let folder = match std::env::var_os(variable).filter(|dir| !dir.is_empty()) {
            Some(folder) => PathBuf::from(folder),
            None => home.as_ref()?.join(folder),
        };
        let programs = ai_limits::programs(tool);
        Some(Place {
            tool,
            file: folder.join(file),
            present: folder.is_dir() || !programs.is_empty(),
            programs,
        })
    })
    .collect()
}

/// What to do with the hooks in a file.
#[derive(Clone, Copy)]
enum Wish<'a> {
    /// They run the program at this path.
    Add(&'a str),
    Remove,
    /// Only those that run the program at this path go.
    RemoveOf(&'a str),
}

/// A file that has to change.
struct Change {
    path: PathBuf,
    /// `None`: there is no file.
    before: Option<Vec<u8>>,
    after: Option<Vec<u8>>,
}

impl Change {
    /// `None` when the file is already right.
    fn plan(path: &Path, tool: Tool, wish: Wish) -> AppResult<Option<Self>> {
        let unreadable = || cannot_change(path);
        let before = match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => return Err(unreadable()),
        };
        let text = std::str::from_utf8(before.as_deref().unwrap_or_default()).map_err(|_| unreadable())?;
        let file = File::parse(text).map_err(|_| unreadable())?;
        let old = &file.json;
        let new = match wish {
            Wish::Add(exe) => with_hooks(old.clone(), tool, exe).ok_or_else(unreadable)?,
            Wish::Remove => without_hooks(old.clone(), None),
            Wish::RemoveOf(exe) => without_hooks(old.clone(), Some(exe)),
        };
        if new == *old {
            return Ok(None);
        }
        // `hooks.json` holds nothing else, and was most likely made for these hooks.
        let after = if tool == Tool::Codex && new == Json::object([]) {
            None
        } else {
            Some(file.with(&new).into_bytes())
        };
        // The file may be a link into a folder with the settings of the user, which has to stay one.
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        Ok(Some(Self { path, before, after }))
    }

    fn write(&self, content: Option<&[u8]>) -> AppResult<()> {
        let Some(content) = content else {
            return Ok(std::fs::remove_file(&self.path)?);
        };
        // Installed, but never started.
        if let Some(folder) = self.path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        write_atomic(&self.path, content)
    }

    fn apply(&self) -> AppResult<()> {
        self.write(self.after.as_deref())
    }

    fn undo(&self) -> AppResult<()> {
        self.write(self.before.as_deref())
    }
}

fn cannot_change(file: &Path) -> AppError {
    AppError::bad_request(i18n::tf("errors.aiHooks", &[("file", &file.display())]))
}

/// The hooks for `exe` in the tools that are on this computer: in all of them, or in none when one cannot be changed.
fn add_in(places: &[Place], exe: &str) -> AppResult<()> {
    if let Some(program) = places.iter().find_map(Place::outdated) {
        let needed = CLAUDE_NEEDED.map(|n| n.to_string()).join(".");
        let words: [(&str, &dyn fmt::Display); 2] = [("version", &needed), ("program", &program.display())];
        return Err(AppError::bad_request(i18n::tf("errors.aiOld", &words)));
    }
    let plans = (places.iter().filter(|place| place.present))
        .map(|place| Change::plan(&place.file, place.tool, Wish::Add(exe)))
        .collect::<AppResult<Vec<_>>>()?;
    let plans: Vec<Change> = plans.into_iter().flatten().collect();
    for (i, plan) in plans.iter().enumerate() {
        if let Err(e) = plan.apply() {
            for done in &plans[..i] {
                if let Err(e) = done.undo() {
                    log!("Could not put {} back: {}", done.path.display(), e.message);
                }
            }
            log!("Could not write {}: {}", plan.path.display(), e.message);
            return Err(cannot_change(&plan.path));
        }
    }
    Ok(())
}

/// Does what it can in each file. What went wrong is in the log.
fn tidy_in(places: &[Place], wish: Wish) {
    for place in places {
        let Place {
            tool, file, present, ..
        } = place;
        // The hooks also go when the tool itself is gone.
        let mut wish = wish;
        if matches!(wish, Wish::Add(_)) {
            if !present {
                continue;
            }
            // Such as after an older version was installed again.
            if let Some(program) = place.outdated() {
                log!("Too old for the hooks: {}", program.display());
                wish = Wish::Remove;
            }
        }
        let done = Change::plan(file, *tool, wish).and_then(|plan| plan.map_or(Ok(()), |plan| plan.apply()));
        if let Err(e) = done {
            log!("Could not change the hooks of {}: {}", tool.name(), e.message);
        }
    }
}

fn own_path() -> AppResult<String> {
    Ok(std::env::current_exe()?.to_string_lossy().into_owned())
}

/// Turns the news on for the tools that are on this computer. Changes nothing when one of the files cannot be changed.
pub fn add() -> AppResult<()> {
    add_in(&places(), &own_path()?).inspect_err(|e| log!("Could not add the hooks: {}", e.message))
}

/// Turns the news off. A file that cannot be read keeps its hooks, which then do nothing: the app drops what they tell.
pub fn remove() {
    tidy_in(&places(), Wish::Remove);
}

/// When the app starts. The app may have moved, or one of the tools may be new, since the hooks were added. With the news
/// off, hooks can be left from a file that could not be read or from before a backup was restored; those of another copy
/// of the app are not its business.
pub fn renew(on: bool) {
    match own_path() {
        Ok(exe) if on => tidy_in(&places(), Wish::Add(&exe)),
        Ok(exe) => tidy_in(&places(), Wish::RemoveOf(&exe)),
        Err(e) => log!("Could not look after the hooks: {}", e.message),
    }
}

/// What Settings has to know.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// One of the tools with hooks is on this computer, so that there can be news.
    news: bool,
    /// One of them, or Antigravity, has a program that can be asked for its limits.
    limits: bool,
    /// Codex has the hooks, which the user has to allow there.
    codex_hooks: bool,
}

pub fn found() -> Found {
    let places = places();
    Found {
        limits: places.iter().any(|place| !place.programs.is_empty())
            || !ai_limits::programs(Tool::Antigravity).is_empty(),
        ..found_in(&places)
    }
}

fn found_in(places: &[Place]) -> Found {
    let hooked = |place: &Place| {
        std::fs::read_to_string(&place.file)
            .ok()
            .and_then(|text| File::parse(&text).ok().map(|file| file.json))
            // Something would go: there are some.
            .is_some_and(|file| without_hooks(file.clone(), None) != file)
    };
    Found {
        news: places.iter().any(|place| place.present),
        limits: false,
        codex_hooks: places.iter().any(|place| place.tool == Tool::Codex && hooked(place)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Users\An Bình\AppData\Local\TinyWorld\tinyworld.exe";
    const MINE: &str = r#"{
  "zebra": 1,
  "permissions": {
    "allow": [
      "Bash(ls:*)"
    ]
  },
  "hooks": {
    "Stop": [
      {
        "hooks": [
          {
            "type": "command",
            "command": "say done"
          }
        ]
      }
    ],
    "PreToolUse": []
  },
  "alpha": null,
  "ratio": 0.50,
  "id": 12345678901234567890123,
  "big": 1e3,
  "name": "T\\u00ean"
}"#;

    fn parse(text: &str) -> Json {
        File::parse(text).unwrap().json
    }

    fn pretty(json: &Json) -> String {
        let mut out = String::new();
        json.write(&mut out, Some("\n"), "  ");
        out
    }

    #[test]
    fn the_layout_stays() {
        let tabs = MINE.replace("  ", "\t");
        let wide = MINE.replace("  ", "    ");
        let windows = format!("\u{feff}{}\r\n", MINE.replace('\n', "\r\n"));
        let loose = "\n{ \"a\" :1 ,\n\n   \"hooks\": {\"Stop\" : [ {\"hooks\": [\n{\"command\": \"x\"} ]}, {}\n ] , \"X\": [1,2 ,3] },\"b\": [ ] }\n\n";
        for text in [
            MINE,
            &tabs,
            &wide,
            &windows,
            loose,
            r#"{"model":"opus","hooks":{"Stop":[{"hooks":[{"type":"command","command":"x"}]}]},"list":[1, 2,3]}"#,
            r#"{"model": "opus"}"#,
            "{\n  \"model\": \"opus\",\n  \"allow\": [\"Bash(ls:*)\", \"Read\"]\n}\n",
            "{}",
            "{ }\n",
        ] {
            let file = File::parse(text).unwrap();
            assert_eq!(file.with(&file.json), text);
            for tool in [Tool::Claude, Tool::Codex] {
                let on = file.with(&with_hooks(file.json.clone(), tool, EXE).unwrap());
                let there = File::parse(&on).unwrap();
                assert_eq!(there.json, with_hooks(file.json.clone(), tool, EXE).unwrap(), "{on}");
                assert_eq!(
                    there.with(&without_hooks(there.json.clone(), None)),
                    text.replace("{ }", "{}")
                );
                // Whatever is new stands on lines of its own only where its neighbors do.
                assert_eq!(on.contains('\n'), text.contains('\n') || text.len() < 4, "{on}");
                assert_eq!(
                    on.matches("\r\n").count(),
                    if text.contains('\r') {
                        on.matches('\n').count()
                    } else {
                        0
                    }
                );
            }
        }
        let on = |text| {
            File::parse(text)
                .unwrap()
                .with(&with_hooks(parse(text), Tool::Codex, "t.exe").unwrap())
        };
        assert_eq!(
            on("{\n\t\"a\": [1, 2]\n}\n").replace('\t', "->"),
            r#"{
->"a": [1, 2],
->"hooks": {
->->"Stop": [
->->->{
->->->->"hooks": [
->->->->->{
->->->->->->"type": "command",
->->->->->->"command": "t.exe --ai-news codex",
->->->->->->"timeout": 10
->->->->->}
->->->->]
->->->}
->->],
->->"PermissionRequest": [
->->->{
->->->->"hooks": [
->->->->->{
->->->->->->"type": "command",
->->->->->->"command": "t.exe --ai-news codex",
->->->->->->"timeout": 10
->->->->->}
->->->->]
->->->}
->->]
->}
}
"#
        );
    }

    #[test]
    fn what_the_user_has_there_stays_as_it_is() {
        let mine = parse(MINE);
        assert_eq!(pretty(&mine), MINE);
        for tool in [Tool::Claude, Tool::Codex] {
            let on = with_hooks(mine.clone(), tool, EXE).unwrap();
            assert!(pretty(&on).contains("say done"));
            assert_eq!(pretty(&without_hooks(on, None)), MINE);
        }
        // Also when there were no hooks at all.
        let bare = parse(r#"{"model":"opus"}"#);
        let on = with_hooks(bare.clone(), Tool::Claude, EXE).unwrap();
        assert_eq!(without_hooks(on, None), bare);
        let empty = parse(r#"{"hooks":{}}"#);
        assert_eq!(without_hooks(empty.clone(), None), empty, "not ours");
    }

    #[test]
    fn turning_it_on_again_adds_nothing_twice_and_follows_the_app() {
        let once = with_hooks(parse("{}"), Tool::Claude, "old.exe").unwrap();
        let again = with_hooks(once, Tool::Claude, EXE).unwrap();
        assert_eq!(again, with_hooks(parse("{}"), Tool::Claude, EXE).unwrap());
        assert!(!pretty(&again).contains("old.exe"));
    }

    #[test]
    fn each_tool_gets_the_command_it_understands() {
        let value = |tool| -> serde_json::Value {
            serde_json::from_str(&pretty(&with_hooks(parse("{}"), tool, EXE).unwrap())).unwrap()
        };
        let claude = value(Tool::Claude);
        let hook = &claude["hooks"]["Stop"][0]["hooks"][0];
        assert_eq!(
            (hook["command"].as_str(), hook["async"].as_bool()),
            (Some(EXE), Some(true))
        );
        assert_eq!(hook["args"], serde_json::json!(["--ai-news", "claude"]));
        assert!(
            claude["hooks"]["Notification"][0]["matcher"]
                .as_str()
                .unwrap()
                .contains("permission_prompt")
        );
        let codex = value(Tool::Codex);
        assert_eq!(
            codex["hooks"]["PermissionRequest"][0]["hooks"][0]["command"],
            format!("& '{EXE}' --ai-news codex")
        );
        assert_eq!(in_powershell(r"C:\Apps\tinyworld.exe"), r"C:\Apps\tinyworld.exe");
        assert_eq!(in_powershell(r"C:\It's $me\t.exe"), r"& 'C:\It''s $me\t.exe'");
        assert_eq!(in_powershell(r"C:\O’Brien\t.exe"), r"& 'C:\O’’Brien\t.exe'");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_left_alone() {
        let dir = std::env::temp_dir().join(format!("tinyworld-hooks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        for odd in ["{ // mine\n}", "[1]", r#"{"hooks":[]}"#, r#"{"hooks":{"Stop":3}}"#] {
            std::fs::write(&path, odd).unwrap();
            assert!(Change::plan(&path, Tool::Claude, Wish::Add(EXE)).is_err(), "{odd}");
            assert_eq!(std::fs::read_to_string(&path).unwrap(), odd);
        }
        std::fs::remove_file(&path).unwrap();
        assert!(
            Change::plan(&path, Tool::Claude, Wish::Remove).unwrap().is_none(),
            "nothing to remove"
        );
        let plan = Change::plan(&path, Tool::Claude, Wish::Add(EXE)).unwrap().unwrap();
        plan.apply().unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains(FLAG));
        assert!(
            Change::plan(&path, Tool::Claude, Wish::Add(EXE)).unwrap().is_none(),
            "already right"
        );
        plan.undo().unwrap();
        assert!(!path.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// Two tools in an empty folder, of which `present` are on the computer. Those in `used` have been started.
    fn computer(name: &str, present: &[Tool], used: &[Tool]) -> (PathBuf, Vec<Place>) {
        let dir = std::env::temp_dir().join(format!("tinyworld-hooks-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let place = |tool: Tool, file: &str| {
            let folder = dir.join(tool.id());
            if used.contains(&tool) {
                std::fs::create_dir(&folder).unwrap();
            }
            Place {
                tool,
                file: folder.join(file),
                present: present.contains(&tool),
                programs: Vec::new(),
            }
        };
        let places = vec![place(Tool::Claude, "settings.json"), place(Tool::Codex, "hooks.json")];
        (dir, places)
    }

    #[test]
    fn a_computer_without_the_tools_is_left_alone() {
        let (dir, places) = computer("none", &[], &[]);
        assert!(!found_in(&places).news);
        for wish in [Wish::Add(EXE), Wish::Remove] {
            add_in(&places, EXE).unwrap();
            tidy_in(&places, wish);
            assert_eq!(
                std::fs::read_dir(&dir).unwrap().count(),
                0,
                "no folder of a tool appears"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_the_tool_that_is_there_gets_hooks() {
        for tool in [Tool::Claude, Tool::Codex] {
            for used in [&[][..], &[tool]] {
                let (dir, places) = computer(&format!("only-{}-{}", tool.id(), used.len()), &[tool], used);
                assert!(found_in(&places).news);
                add_in(&places, EXE).unwrap();
                for place in &places {
                    assert_eq!(place.file.exists(), place.tool == tool);
                }
                assert_eq!(found_in(&places).codex_hooks, tool == Tool::Codex);
                tidy_in(&places, Wish::Remove);
                assert!(!found_in(&places).codex_hooks);
                assert!(!places[1].file.exists(), "no empty file stays behind");
                std::fs::remove_dir_all(&dir).unwrap();
            }
        }
    }

    #[test]
    fn an_old_claude_code_gets_no_hooks() {
        let both = [Tool::Claude, Tool::Codex];
        let (dir, mut places) = computer("old", &both, &both);
        std::fs::write(&places[0].file, MINE).unwrap();
        let mine = |places: &[Place]| std::fs::read_to_string(&places[0].file).unwrap() == MINE;
        // Like the scripts of npm, which have no version in the file.
        let program = |name: &str, says: &str| {
            let path = dir.join(format!("{name}.cmd"));
            std::fs::write(&path, format!("@echo {says}\r\n")).unwrap();
            path
        };
        let new = program("new", "2.1.139 (Claude Code)");
        let olds = [
            program("old", "2.1.138 (Claude Code)"),
            program("first", "1.0.200 (Claude Code)"),
            program("broken", "Cannot find module"),
            dir.join("gone.cmd"),
        ];
        for old in &olds {
            // One of several is enough: they share the file.
            places[0].programs = vec![new.clone(), old.clone()];
            let refused = add_in(&places, EXE).unwrap_err();
            assert!(refused.message.contains("2.1.139"), "{}", refused.message);
            assert!(refused.message.contains(&*old.to_string_lossy()));
            assert!(mine(&places) && !places[1].file.exists(), "nothing was changed");
        }
        places[0].programs = vec![new];
        add_in(&places, EXE).unwrap();
        assert!(!mine(&places) && found_in(&places).codex_hooks);
        // The older version was installed again: its hooks go when the app starts, the others stay.
        places[0].programs = vec![olds[0].clone()];
        tidy_in(&places, Wish::Add(EXE));
        assert!(mine(&places) && found_in(&places).codex_hooks);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn hooks_go_with_a_tool_that_is_gone() {
        let both = [Tool::Claude, Tool::Codex];
        let (dir, mut places) = computer("gone", &both, &both);
        add_in(&places, EXE).unwrap();
        for place in &mut places {
            place.present = false;
        }
        tidy_in(&places, Wish::Remove);
        assert!(!found_in(&places).codex_hooks);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn one_file_that_cannot_be_changed_leaves_both_alone() {
        let both = [Tool::Claude, Tool::Codex];
        let (dir, places) = computer("both", &both, &both);
        let read = |place: &Place| std::fs::read_to_string(&place.file).ok();
        // Unreadable: nothing is written at all, whichever it is.
        for bad in &places {
            std::fs::write(&bad.file, "{ // mine\n}").unwrap();
            assert!(add_in(&places, EXE).is_err());
            for place in &places {
                assert_eq!(read(place), (place.tool == bad.tool).then(|| "{ // mine\n}".into()));
            }
            std::fs::remove_file(&bad.file).unwrap();
        }
        // Readable but not writable: the first one is put back.
        std::fs::write(&places[0].file, MINE).unwrap();
        std::fs::write(&places[1].file, "{}").unwrap();
        let read_only = |on: bool| {
            let mut rights = std::fs::metadata(&places[1].file).unwrap().permissions();
            rights.set_readonly(on);
            std::fs::set_permissions(&places[1].file, rights).unwrap();
        };
        read_only(true);
        let failed = add_in(&places, EXE);
        read_only(false);
        assert!(failed.unwrap_err().message.contains("hooks.json"), "tells which file");
        assert_eq!(
            (read(&places[0]), read(&places[1])),
            (Some(MINE.into()), Some("{}".into()))
        );
        let left = std::fs::read_dir(dir.join("codex")).unwrap().count();
        assert_eq!(left, 1, "no copy of the settings stays behind");
        // Off: one bad file does not keep the hooks in the other.
        add_in(&places, EXE).unwrap();
        std::fs::write(&places[0].file, "{ broken").unwrap();
        tidy_in(&places, Wish::Remove);
        assert!(!found_in(&places).codex_hooks);
        assert_eq!(read(&places[0]).unwrap(), "{ broken");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_hook_of_ours_stays_where_it_is() {
        // Codex knows an approved hook by its place.
        let mine = parse(r#"{"hooks":[{"type":"command","command":"mine.exe"}]}"#);
        let on = with_hooks(parse("{}"), Tool::Codex, "old.exe").unwrap();
        let mut both = on;
        let Kind::Array(stop) = &mut (both.entry("hooks", Json::object([])).unwrap())
            .entry("Stop", Json::array(Vec::new()))
            .unwrap()
            .kind
        else {
            panic!("no Stop");
        };
        stop.push(mine.clone());
        let again = with_hooks(both.clone(), Tool::Codex, "old.exe").unwrap();
        assert_eq!(again, both, "nothing to do");
        let moved = with_hooks(both, Tool::Codex, EXE).unwrap();
        let value = serde_json::from_str::<serde_json::Value>(&pretty(&moved)).unwrap();
        let line = |i: usize| {
            value["hooks"]["Stop"][i]["hooks"][0]["command"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        assert_eq!(
            (line(0), line(1)),
            (format!("& '{EXE}' --ai-news codex"), "mine.exe".into())
        );
        // Ours put into a group of the user: only the hook itself is changed.
        let shared =
            r#"{"hooks":{"Stop":[{"matcher":"x","hooks":[{"command":"a"},{"command":"o.exe --ai-news codex"}]}]}}"#;
        let shared = with_hooks(parse(shared), Tool::Codex, EXE).unwrap();
        let shared: serde_json::Value = serde_json::from_str(&pretty(&shared)).unwrap();
        let group = &shared["hooks"]["Stop"][0];
        assert_eq!(
            (group["matcher"].as_str(), group["hooks"].as_array().unwrap().len()),
            (Some("x"), 2)
        );
        assert_eq!(group["hooks"][1]["command"], format!("& '{EXE}' --ai-news codex"));
    }

    #[test]
    fn another_spelling_of_the_path_changes_nothing() {
        for tool in [Tool::Claude, Tool::Codex] {
            let empty = Json::object([]);
            let there = with_hooks(empty.clone(), tool, r"C:\Users\Ánh\TinyWorld.exe").unwrap();
            let other = r"c:\users\ánh\TINYWORLD.EXE";
            assert_eq!(with_hooks(there.clone(), tool, other), Some(there.clone()));
            assert_eq!(without_hooks(there.clone(), Some(other)), empty);
            assert_eq!(without_hooks(there.clone(), Some(r"C:\Other\TinyWorld.exe")), there);
        }
    }

    #[test]
    fn hooks_that_only_look_alike_are_not_touched() {
        for hook in [
            r#"{"type":"command","command":"python notify.py --ai-news-letter"}"#,
            r#"{"type":"command","command":"python","args":["n.py","--ai-news","claude"]}"#,
            r#"{"type":"command","command":"echo --ai-news"}"#,
            r#"{"type":"prompt","prompt":"Check that the docs mention --ai-news codex"}"#,
            r#"{"type":"command","command":"x--ai-news codex"}"#,
        ] {
            let file = parse(&format!(r#"{{"hooks":{{"Stop":[{{"hooks":[{hook}]}}]}}}}"#));
            assert_eq!(without_hooks(file.clone(), None), file, "{hook}");
            for tool in [Tool::Claude, Tool::Codex] {
                let on = with_hooks(file.clone(), tool, EXE).unwrap();
                assert_eq!(without_hooks(on, None), file, "{hook}");
            }
        }
    }

    #[test]
    fn at_the_start_only_hooks_of_this_copy_go() {
        for tool in [Tool::Claude, Tool::Codex] {
            let on = with_hooks(parse("{}"), tool, EXE).unwrap();
            assert_eq!(without_hooks(on.clone(), Some("other.exe")), on);
            assert_eq!(without_hooks(on, Some(EXE)), parse("{}"));
        }
    }

    #[test]
    fn every_kind_of_news_that_is_asked_for_is_understood() {
        for tool in [Tool::Claude, Tool::Codex] {
            for (event, matcher) in events(tool) {
                for kind in matcher.unwrap_or("").split('|') {
                    let hook = serde_json::json!({ "hook_event_name": event, "notification_type": kind });
                    assert!(crate::ai_news::News::read(tool, &hook).is_some(), "{event} {kind}");
                }
            }
        }
    }
}
