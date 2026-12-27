//! Tasks given to a pet: commands, reminders, launching apps and system actions.

use super::{App, Message, TaskRun};
use crate::ipc;
use crate::sim::pet::PetState;
use crate::sim::tuning as t;
use crate::window;
use crate::{alarm, snip};
use serde_json::json;
use tinyworld_assistant::assistant::{self, CommandOutcome, IconSpot, LaunchTarget, Resolved, SysAction, TaskOption};
use tinyworld_assistant::system;
use tinyworld_backend::alarm_days::Which;
use tinyworld_backend::alarms::{Alarm, AlarmCommand, When};
use tinyworld_backend::settings::OpenMode;
use tinyworld_backend::youtube;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};

impl App {
    // Giao việc (tab Giao việc của khung chat, assistant.rs).

    /// Con đang chat (hoặc con đầu tiên): con nói câu trả lời khi giao việc.
    fn active_pet_index(&self) -> Option<usize> {
        self.listening
            .and_then(|uid| self.world.index_of(uid))
            .or_else(|| (!self.world.pets.is_empty()).then_some(0))
    }

    /// Con đang chat nói `text` và nhún một cái (đang ngủ thì dậy).
    pub(super) fn say_and_hop(&mut self, text: &str) {
        let Some(i) = self.active_pet_index() else {
            return;
        };
        if self.world.pets[i].state() == PetState::Sleep {
            self.world.pet(i).wake();
        }
        if matches!(
            self.world.pets[i].state(),
            PetState::Idle | PetState::Walk | PetState::Run
        ) && self.world.pets[i].listening.is_none()
            && self.world.listener() != Some(self.world.pets[i].uid())
        {
            self.world.pet(i).poke();
        }
        self.world.pets[i].say(text.to_owned(), t::SPEECH_TIME + 1.0);
        self.wake();
    }

    /// Làm việc giao `text` (lệnh "/" hay câu tự nhiên, không cần AI). Không hiểu thì `handled = false`, khung chat
    /// gợi ý lệnh gần giống. Âm lượng, nhạc phải chờ Windows: `TaskRun::Background`, command chạy ở luồng riêng.
    pub(crate) fn execute_command(&mut self, text: &str) -> TaskRun {
        let settings = self.settings.get();
        if !settings.assistant {
            return TaskRun::Done(CommandOutcome::not_handled());
        }
        let lang = self.world.lang;
        let mut outcome = CommandOutcome::done(String::new());
        outcome.reply = match assistant::resolve(text, &self.apps) {
            Resolved::NotCommand => return TaskRun::Done(CommandOutcome::not_handled()),
            Resolved::System(action) if system::in_background(action) => return TaskRun::Background(action, lang),
            Resolved::AppNotFound(query) => {
                outcome.failed = true;
                let reply = lang.tf("assistant.replies.appNotFound", &[("name", &query)]);
                self.say_and_hop(&reply);
                reply
            }
            // Chưa chắc app nào: pet hỏi lại, khung chat hiện các app để bấm.
            Resolved::Choose { query, choices, close } => {
                outcome.failed = true;
                outcome.choices = choices;
                let key = if close {
                    "assistant.replies.appWhich"
                } else {
                    "assistant.replies.appMaybe"
                };
                let reply = lang.tf(key, &[("name", &query)]);
                self.say_and_hop(&reply);
                reply
            }
            Resolved::System(action) => {
                outcome.stay = action == SysAction::Screenshot;
                self.run_system(action)
            }
            Resolved::Launch(target) => self.launch(target, settings.open_mode),
            Resolved::Note { text, group } => match self.notes.add(&text, group.as_deref()) {
                Ok(_) => {
                    // Cửa sổ Ghi chú đang mở thì hiện luôn ghi chú mới.
                    self.ipc.event(
                        tinyworld_backend::events::NOTES_CHANGED,
                        json!(self.notes.get()),
                        Some(ipc::NOTES),
                    );
                    self.sync_stickies();
                    let reply = lang.t("assistant.replies.noteSaved");
                    self.say_and_hop(&reply);
                    reply
                }
                Err(e) => {
                    outcome.failed = true;
                    e.message
                }
            },
            Resolved::Alarm(command) => self.alarm_command(command, &mut outcome),
            Resolved::Music(command) => return self.music_command(command),
        };
        TaskRun::Done(outcome)
    }

    /// The Tasks box copied the result of a calculation.
    pub fn answer_copied(&mut self, text: &str) {
        /// A result is shorter than this.
        const MAX: usize = 60;
        let text: String = text.chars().take(MAX).collect();
        let reply = self.world.lang.tf("assistant.replies.answerCopied", &[("text", &text)]);
        self.say_and_hop(&reply);
    }

    /// `/hen`: hẹn mới, xem các hẹn đang chờ (kèm nút huỷ từng cái), huỷ hẹn. Trả về câu pet nói.
    fn alarm_command(&mut self, command: AlarmCommand, outcome: &mut CommandOutcome) -> String {
        let lang = self.world.lang;
        let now = jiff::Zoned::now();
        let reply = match command {
            AlarmCommand::Add { when, text } => {
                let times = alarm::due_at(when, &now);
                if times.is_empty() {
                    outcome.failed = true;
                    return lang.t("assistant.replies.alarmPassed");
                }
                let repeat = match when {
                    When::On {
                        which: Which::Every,
                        on,
                    } => Some(on),
                    _ => None,
                };
                let (alarms, new) = match self.alarms.add(&times, &text, repeat) {
                    Ok(added) => added,
                    Err(e) => {
                        outcome.failed = true;
                        return e.message;
                    }
                };
                let clock = alarm::when_label(&alarms, &now, lang);
                if !new {
                    outcome.failed = true;
                    lang.tf("assistant.replies.alarmDuplicate", &[("clock", &clock)])
                } else if text.is_empty() {
                    lang.tf("assistant.replies.alarmSetBare", &[("clock", &clock)])
                } else {
                    lang.tf("assistant.replies.alarmSet", &[("clock", &clock), ("text", &text)])
                }
            }
            AlarmCommand::Ask { hour, minute, text } => {
                // The buttons send the same reminder again, written so that it reads only one way.
                outcome.failed = true;
                let command = |time: String| {
                    let arg = format!("{time} {text}");
                    lang.tf("assistant.replies.alarmAskCommand", &[("arg", &arg.trim_end())])
                };
                let clock = format!("{hour:02}:{minute:02}");
                let choice = |label: String, command: String| TaskOption {
                    label,
                    command,
                    clock: None,
                    detail: None,
                };
                outcome.options = vec![
                    choice(
                        lang.tf("assistant.replies.alarmAskAt", &[("clock", &clock)]),
                        command(clock.clone()),
                    ),
                    choice(
                        alarm::after_label(hour, minute, lang),
                        command(format!("{hour}h{minute:02}p")),
                    ),
                ];
                return lang.t("assistant.replies.alarmAsk");
            }
            AlarmCommand::List => {
                // Xem danh sách thì khỏi lưu vào hàng Gần đây, pet cũng khỏi nhảy.
                outcome.failed = true;
                let list = self.alarms.list();
                if list.is_empty() {
                    return lang.t("assistant.replies.alarmNone");
                }
                let now_ms = now.timestamp().as_millisecond();
                outcome.options = list
                    .iter()
                    .map(|a| TaskOption {
                        label: if a.text.is_empty() {
                            lang.t("assistant.replies.alarmNoText")
                        } else {
                            a.text.clone()
                        },
                        command: lang.tf("assistant.replies.alarmCancelCommand", &[("id", &a.id)]),
                        clock: Some(alarm::clock_label(a.at, &now, lang)),
                        detail: Some({
                            let left = alarm::left_label(a.at - now_ms, lang);
                            a.repeat
                                .map_or(left.clone(), |on| format!("{} · {left}", on.days.label(lang)))
                        }),
                    })
                    .collect();
                if list.len() > 1 {
                    outcome.options.push(TaskOption {
                        label: lang.t("assistant.replies.alarmCancelAll"),
                        command: lang.t("assistant.replies.alarmCancelAllCommand"),
                        clock: None,
                        detail: None,
                    });
                }
                return lang.tf("assistant.replies.alarmList", &[("count", &list.len())]);
            }
            AlarmCommand::Cancel(id) => {
                // Huỷ cũng khỏi lưu vào hàng Gần đây (mã hẹn dùng một lần).
                outcome.failed = true;
                match self.alarms.cancel(id.as_deref()) {
                    Ok(gone) if gone.is_empty() => lang.t("assistant.replies.alarmMissing"),
                    Ok(gone) if id.is_some() => {
                        let clock = alarm::when_label(&gone[..1], &now, lang);
                        lang.tf("assistant.replies.alarmCanceled", &[("clock", &clock)])
                    }
                    Ok(gone) => lang.tf("assistant.replies.alarmCanceledAll", &[("count", &gone.len())]),
                    Err(e) => return e.message,
                }
            }
            AlarmCommand::Help => {
                outcome.failed = true;
                lang.t("assistant.replies.alarmHelp")
            }
        };
        self.say_and_hop(&reply);
        reply
    }

    /// The time of these reminders has come: a pet tells one after the other, in Quiet mode too.
    pub(super) fn alarms_due(&mut self, due: Vec<Alarm>) {
        // Each goes behind those that already wait.
        for alarm in due {
            self.ambience.alarm(alarm);
        }
        self.wake();
    }

    /// Ảnh chụp của `/chup` đã lưu: khung chat hiện ảnh (chép, mở thư mục), pet báo.
    pub(super) fn screenshot_saved(&mut self, shot: snip::Shot) {
        let payload = json!({ "path": shot.path.to_string_lossy(), "src": shot.src });
        self.ipc
            .event(tinyworld_backend::events::TASK_IMAGE, payload, Some("chat"));
        let reply = self.world.lang.t("assistant.replies.screenshotSaved");
        self.say_and_hop(&reply);
    }

    /// Whether the text typed in the Tasks tab is a task a pet can do as is.
    pub(crate) fn understands_task(&self, text: &str) -> bool {
        assistant::understands(text, &self.apps)
    }

    /// Ứng dụng, trang web giao việc mở được (bảng gợi ý `/app`, `/web` của khung chat).
    pub(crate) fn task_targets(&self) -> assistant::TaskTargets {
        assistant::task_targets(&self.apps)
    }

    pub(super) fn run_system(&mut self, action: SysAction) -> String {
        let lang = self.world.lang;
        let reply = assistant::system_reply(action, lang);
        match action {
            SysAction::TellTime => {
                let Some(i) = self.active_pet_index() else {
                    return reply;
                };
                // Pet tự nói giờ, thời tiết (như hỏi giờ ở khay); khung chat ghi lại đúng câu đó.
                self.ambience.tell_time(&mut self.world, i);
                self.wake();
                return self.world.pets[i]
                    .speech
                    .as_ref()
                    .map_or(reply, |speech| speech.text.clone());
            }
            SysAction::StartFishing => {
                // Chỉ còn con đang chat thì nó thôi nghe để đi (`toggle_fishing`).
                if self.world.fisher().is_none() {
                    self.toggle_fishing();
                }
                return reply;
            }
            SysAction::StopFishing => {
                if self.world.fisher().is_some() {
                    self.toggle_fishing();
                }
                return reply;
            }
            SysAction::StartFocus => {
                self.start_focus();
                return reply;
            }
            SysAction::StopFocus => {
                self.stop_focus();
                return reply;
            }
            SysAction::Sleep => {
                // Đang câu thì không tự đi ngủ: thu cần trước, về tới nơi là ngủ.
                if self.world.fisher().is_some() {
                    self.toggle_fishing();
                }
                // Con đang chat đứng nghe thì không bao giờ buồn ngủ: thôi nghe để nó đi ngủ (khung chat vẫn mở).
                self.stop_listening();
                for pet in &mut self.world.pets {
                    pet.since_interaction = 1e6;
                }
                if let Some(i) = self.active_pet_index() {
                    self.world.pets[i].say(reply.clone(), t::SPEECH_TIME);
                }
                self.wake();
                return reply;
            }
            SysAction::WakeUp => {
                self.world.leave_bed();
                self.world.wake_all();
            }
            SysAction::OpenSettings => self.open_settings(),
            SysAction::OpenNotes => self.open_notes(),
            SysAction::Screenshot => {
                let tx = self.tx.clone();
                // Chờ người dùng cắt ảnh (tới 90 giây): luồng riêng.
                std::thread::spawn(move || {
                    if let Some(shot) = snip::capture() {
                        let _ = tx.send(Message::Screenshot(shot));
                        window::wake();
                    }
                });
            }
            _ => {
                assistant::execute_system_os(action);
            }
        }
        self.say_and_hop(&reply);
        reply
    }

    /// Mở trang web, ứng dụng: chế độ `Walk` thì tìm icon ở luồng nền (`IconLocated`) rồi cho pet chạy tới mở, không
    /// thì mở ngay.
    fn launch(&mut self, target: LaunchTarget, mode: OpenMode) -> String {
        let lang = self.world.lang;
        if mode == OpenMode::Walk && !self.hidden && !self.paused && !self.world.pets.is_empty() {
            let task = self.next_task;
            self.next_task += 1;
            let reply = lang.tf("assistant.replies.walkingToOpen", &[("name", &target.label)]);
            let hints = target.hints.clone();
            self.launches.insert(task, target);
            let geometry = self.overlay.geometry();
            let windows = self.windows.current().windows;
            let tx = self.tx.clone();
            // UI Automation duyệt Desktop, Taskbar có khi mất vài trăm ms: không làm trên luồng vẽ.
            std::thread::spawn(move || {
                let spot = assistant::locate_icon(&hints, &geometry, &windows);
                let _ = tx.send(Message::IconLocated { task, spot });
                window::wake();
            });
            return reply;
        }
        let reply = self.open_now(target);
        self.say_and_hop(&reply);
        reply
    }

    /// Mở `target` ngay (ở luồng riêng, `open_detached`), trả về câu báo đã mở.
    fn open_now(&self, target: LaunchTarget) -> String {
        let reply = self
            .world
            .lang
            .tf("assistant.replies.openedFast", &[("name", &target.label)]);
        self.open_detached(target);
        reply
    }

    /// Opens `target` through the Windows Shell on its own thread. ShellExecute waits for the app to start (reading
    /// shortcuts, permission prompts), which can take seconds and would freeze the pets. A YouTube search opens its
    /// first video, or the results page when none is found. The pet speaks up when opening fails
    /// (`Message::TaskSaid`).
    fn open_detached(&self, mut target: LaunchTarget) {
        let tx = self.tx.clone();
        let lang = self.world.lang;
        std::thread::spawn(move || {
            if let Some(video) = youtube::first_result(&target.target) {
                target.target = video;
            }
            // ShellExecute needs a single-threaded COM apartment for Shell extensions.
            // SAFETY: initializes COM for this new thread and passes no pointers.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            if !assistant::execute_launch(&target) {
                let _ = tx.send(Message::TaskSaid(
                    lang.tf("assistant.replies.openFailed", &[("name", &target.label)]),
                ));
                window::wake();
            }
        });
    }

    /// Đã có chỗ icon: giao cho con rảnh nhất chạy (nhảy) tới; không con nào rảnh, hay pet đang ẩn thì mở luôn.
    pub(super) fn icon_located(&mut self, task: u64, spot: IconSpot) {
        let Some(label) = self.launches.get(&task).map(|target| target.label.clone()) else {
            return;
        };
        let chosen = if self.hidden || self.paused {
            None
        } else {
            // Con đang đứng nghe chat cũng phải đi: thôi đứng nghe.
            self.stop_listening();
            self.world.send_to_icon(task, spot.x, spot.y, spot.desktop)
        };
        match chosen {
            Some(i) => {
                let line = self
                    .world
                    .lang
                    .tf("assistant.replies.walkingToOpen", &[("name", &label)]);
                self.world.pets[i].say(line, t::SPEECH_TIME + 1.5);
            }
            None => {
                if let Some(target) = self.launches.remove(&task) {
                    let reply = self.open_now(target);
                    self.say_and_hop(&reply);
                }
            }
        }
        self.wake();
    }

    /// Pet vừa chạy (nhảy) chạm tới icon: mở thứ đã giao.
    pub(super) fn complete_icon_tasks(&mut self) {
        for task in std::mem::take(&mut self.world.completed_tasks) {
            if let Some(target) = self.launches.remove(&task) {
                self.open_detached(target);
            }
        }
    }
}
