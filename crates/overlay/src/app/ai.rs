//! What Claude Code and Codex are doing, told by a pet: done, waiting for the user, almost out of their limits.

use super::App;
use crate::ambience::Behind;
use crate::vitals_panel;
use tinyworld_backend::ai_alerts::Alert;
use tinyworld_backend::ai_hooks;
use tinyworld_backend::ai_limits::{Limits, WEEK_MINUTES, Window};
use tinyworld_backend::ai_news::{self, Kind, News};
use tinyworld_backend::error::AppResult;
use tinyworld_backend::i18n::Lang;

impl App {
    /// A hook told something. Nothing is said about a window the user looks at, nor while the tray says Quiet.
    pub(super) fn ai_told(&mut self, news: News) {
        if !self.settings.get().ai_news || self.quiet.is_some() || news.in_view() {
            return;
        }
        self.ambience.ai_news(news_line(&news, self.world.lang), news);
        self.flush_ambience();
    }

    /// Tells about limits that are almost used up or have started again.
    pub(super) fn ai_limits_told(&mut self, limits: &[Limits]) {
        if !self.settings.get().ai_limit_news {
            return;
        }
        let now = jiff::Timestamp::now().as_second();
        for alert in self.ai_alerts.read(limits, now) {
            self.ambience.ai_limit(alert);
        }
        self.flush_ambience();
    }

    /// A click on the pet that tells news shows what it is about. Returns whether it did.
    pub(super) fn open_door(&mut self, uid: u32) -> bool {
        let Some(behind) = self.ambience.take_door(&self.world, uid) else {
            return false;
        };
        if let Some(i) = self.world.index_of(uid) {
            self.world.pets[i].speech = None;
        }
        match behind {
            Behind::Window(window) => {
                ai_news::show(window);
            }
            Behind::Work(task) => self.open_work(task),
        }
        true
    }

    /// Adds the hooks to the tools or removes them, before the switch in Settings is saved. It can always be turned off.
    pub(super) fn switch_ai_hooks(&mut self, before: bool, after: bool) -> AppResult<()> {
        match (before, after) {
            (false, true) => ai_hooks::add(),
            (true, false) => {
                self.ambience.drop_ai_news();
                ai_hooks::remove();
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

/// Looks after the hooks when the app starts (`ai_hooks::renew`).
pub(super) fn renew_hooks(on: bool) {
    std::thread::spawn(move || ai_hooks::renew(on));
}

fn news_line(news: &News, lang: Lang) -> String {
    let kind = match news.kind {
        Kind::Done => "done",
        Kind::Permission => "permission",
        Kind::Question => "question",
        Kind::Failed => "failed",
    };
    let place = if news.folder.is_empty() { "" } else { "In" };
    let line = lang.tf(
        &format!("pet.ai.{kind}{place}"),
        &[("tool", &news.tool.name()), ("folder", &news.folder)],
    );
    // Without a window a click would do nothing.
    match news.window {
        Some(_) => lang.tf("pet.ai.open", &[("line", &line)]),
        None => line,
    }
}

pub(crate) fn alert_line(alert: &Alert, now: i64, lang: Lang) -> String {
    let (Alert::Low(tool, window) | Alert::Again(tool, window)) = alert;
    let (tool, limit) = (tool.name(), limit_name(window, lang));
    let left = vitals_panel::whole_left(window.left);
    match (alert, window.resets.filter(|at| *at > now)) {
        (Alert::Again(..), _) => lang.tf("pet.ai.again", &[("tool", &tool), ("limit", &limit)]),
        (Alert::Low(..), None) => lang.tf("pet.ai.low", &[("tool", &tool), ("limit", &limit), ("left", &left)]),
        (Alert::Low(..), Some(at)) => {
            let time = vitals_panel::wait(at - now, lang);
            let values: [(&str, &dyn std::fmt::Display); 4] =
                [("tool", &tool), ("limit", &limit), ("left", &left), ("time", &time)];
            lang.tf("pet.ai.lowUntil", &values)
        }
    }
}

/// "tuần", "tuần Opus" or "5 giờ", inside a sentence.
fn limit_name(window: &Window, lang: Lang) -> String {
    if window.minutes != WEEK_MINUTES {
        return vitals_panel::limit_label(window, lang);
    }
    let week = lang.t("aiNews.week");
    match &window.model {
        Some(model) => format!("{week} {model}"),
        None => week,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tinyworld_backend::ai_limits::{SESSION_MINUTES, Tool};

    #[test]
    fn the_pet_names_the_tool_and_the_folder() {
        let news = |kind, folder: &str| News {
            tool: Tool::Claude,
            kind,
            folder: folder.into(),
            window: None,
        };
        assert_eq!(
            news_line(&news(Kind::Permission, "TinyWorld"), Lang::Vi),
            "Claude Code đang chờ cậu cho phép ở TinyWorld"
        );
        let found = News {
            window: Some(1),
            ..news(Kind::Done, "")
        };
        assert_eq!(news_line(&found, Lang::Vi), "Claude Code làm xong rồi, bấm mình để xem");
        for lang in [Lang::Vi, Lang::En] {
            for kind in [Kind::Done, Kind::Permission, Kind::Question, Kind::Failed] {
                for folder in ["", "TinyWorld"] {
                    let line = news_line(&news(kind, folder), lang);
                    assert!(line.contains("Claude Code") && !line.contains('{'), "{line}");
                    assert_eq!(line.contains("TinyWorld"), !folder.is_empty());
                }
            }
        }
    }

    #[test]
    fn a_low_limit_tells_when_it_is_back() {
        let window = |minutes, model: Option<&str>, resets| Window {
            minutes,
            model: model.map(Into::into),
            left: 7.6,
            resets,
        };
        let line = |alert| alert_line(&alert, 1_000, Lang::Vi);
        assert_eq!(
            line(Alert::Low(
                Tool::Codex,
                window(SESSION_MINUTES, None, Some(1_000 + 90 * 60))
            )),
            "Codex chỉ còn 8% hạn mức 5 giờ, 1h30p nữa có lại"
        );
        assert_eq!(
            line(Alert::Low(Tool::Claude, window(WEEK_MINUTES, None, None))),
            "Claude Code chỉ còn 8% hạn mức tuần"
        );
        assert_eq!(
            line(Alert::Again(Tool::Claude, window(WEEK_MINUTES, Some("Opus"), None))),
            "Hạn mức tuần Opus của Claude Code có lại rồi"
        );
    }
}
