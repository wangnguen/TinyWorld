//! Command của cửa sổ Cài đặt và khung chat, gửi qua cổng giao diện (`ipc.rs`): cùng tên, cùng tham số với các Tauri
//! command cũ (`apps/desktop/src/shared/tauri/index.ts`). Command chờ mạng (tìm thành phố, chat, cập nhật) chạy trên runtime tokio và trả
//! lời khi xong; còn lại trả lời ngay trên vòng lặp chính.

use crate::app::{App, Message, TaskRun};
use crate::ipc::Writer;
use crate::sprites;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};
use tinyworld_assistant::assistant::CommandOutcome;
use tinyworld_assistant::chat::{self, Chat};
use tinyworld_assistant::system;
use tinyworld_backend::activity::Activity;
use tinyworld_backend::backup;
use tinyworld_backend::error::{AppError, AppResult};
use tinyworld_backend::events::{self, Event, Host};
use tinyworld_backend::notes::{MAX_IMAGE_BYTES, MAX_IMAGE_SIDE, NotesState, NotesStore};
use tinyworld_backend::petdex::Petdex;
use tinyworld_backend::settings::SettingsStore;
use tinyworld_backend::shell;
use tinyworld_backend::update::Updater;
use tinyworld_backend::user_pets;
use tinyworld_backend::weather::{self, Weather};
use tinyworld_backend::work::Work;
use tinyworld_backend::{autostart, i18n};

/// Dịch vụ dùng chung giữa vòng lặp chính và các tác vụ trả lời chậm.
pub struct Services {
    pub settings: Arc<SettingsStore>,
    pub weather: Arc<Weather>,
    pub activity: Arc<Activity>,
    pub updater: Arc<Updater>,
    pub chat: Arc<Chat>,
    pub petdex: Arc<Petdex>,
    pub notes: Arc<NotesStore>,
    pub work: Arc<Work>,
    pub data_dir: PathBuf,
    pub runtime: tokio::runtime::Handle,
    pub tx: Sender<Message>,
}

/// Mỗi lúc chỉ lưu một pet nhập, để hai lần lưu không chọn trùng mã hay ghi đè thư mục tạm của nhau.
static SAVING: Mutex<()> = Mutex::new(());

/// Event của lúc tải bộ cài (tiến độ) gửi vào vòng lặp chính như event của luồng nền.
struct Forward(Sender<Message>);

impl Host for Forward {
    fn emit(&self, event: Event) {
        let _ = self.0.send(Message::Backend(event));
        crate::window::wake();
    }
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> AppResult<T> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|e| AppError::bad_request(format!("{name}: {e}")))
}

fn ok(value: impl serde::Serialize) -> AppResult<Value> {
    serde_json::to_value(value).map_err(|e| AppError::internal(e.to_string()))
}

/// Chạy `task` trên runtime rồi trả lời.
fn later<F>(services: &Services, writer: Writer, id: u64, task: F)
where
    F: Future<Output = AppResult<Value>> + Send + 'static,
{
    services.runtime.spawn(async move {
        writer.reply(id, task.await);
    });
}

/// Chạy `task` (đọc ghi file, giải mã ảnh) ở luồng riêng rồi trả lời, để pet không khựng trong lúc chờ.
fn blocking<F>(writer: Writer, id: u64, task: F)
where
    F: FnOnce() -> AppResult<Value> + Send + 'static,
{
    std::thread::spawn(move || writer.reply(id, task()));
}

/// The picture that was pasted into an editor, as PNG.
fn picture(args: &Value) -> AppResult<Vec<u8>> {
    let data: String = arg(args, "data")?;
    if data.len() > MAX_IMAGE_BYTES.div_ceil(3) * 4 {
        return Err(bad_picture());
    }
    let png = STANDARD.decode(data).map_err(|_| bad_picture())?;
    if png.len() > MAX_IMAGE_BYTES {
        return Err(bad_picture());
    }
    Ok(png)
}

fn bad_picture() -> AppError {
    AppError::bad_request(i18n::t("errors.noteImage"))
}

/// Backups go to Documents\TinyWorld, beside the exported notes.
fn backup_folder() -> AppResult<PathBuf> {
    crate::snip::documents().ok_or_else(|| AppError::internal(i18n::t("errors.backupFolder")))
}

/// Sheet gốc gửi kèm lúc lưu pet nhập.
#[derive(Deserialize)]
struct SourceArg {
    data: String,
    ext: String,
}

/// Lưu pet nhập (command `save_user_pet`): ghi vào thư mục tạm, kiểm tra pack như lúc nạp, ổn thì thay pet cũ rồi báo
/// vòng lặp chính (`Message::UserPetsChanged`). `pet`: mã pet đang sửa, không có thì tạo mã mới từ `hint`.
fn save_user_pet(data_dir: &Path, tx: &Sender<Message>, args: &Value) -> AppResult<Value> {
    let editing: Option<String> = arg(args, "pet")?;
    let hint: Option<String> = arg(args, "hint")?;
    let manifest: Value = arg(args, "manifest")?;
    let atlas: String = arg(args, "atlas")?;
    let source: Option<SourceArg> = arg(args, "source")?;
    let info: Value = arg(args, "info")?;
    let files = user_pets::Files::decode(
        &manifest,
        &atlas,
        source.as_ref().map(|s| (s.data.as_str(), s.ext.as_str())),
        &info,
    )?;
    let _saving = SAVING.lock().unwrap_or_else(PoisonError::into_inner);
    let pet = match editing {
        Some(id) => id,
        None => user_pets::new_id(data_dir, hint.as_deref().unwrap_or_default()),
    };
    let staged = user_pets::stage(data_dir, &pet, &files)?;
    if let Err(e) = sprites::check_user_pack(&pet, &staged) {
        user_pets::discard(&staged);
        return Err(AppError::bad_request(i18n::tf("errors.petBroken", &[("error", &e)])));
    }
    if let Err(e) = user_pets::commit(data_dir, &pet, &staged) {
        user_pets::discard(&staged);
        return Err(AppError::internal(i18n::tf("errors.petSave", &[("error", &e.message)])));
    }
    sprites::reload();
    let _ = tx.send(Message::UserPetsChanged {
        reload: Some(pet.clone()),
    });
    crate::window::wake();
    ok(json!({ "id": pet }))
}

pub fn call(app: &mut App, id: u64, name: &str, args: Value, writer: Writer) {
    let services = app.services();
    let result: AppResult<Value> = match name {
        "get_settings" => ok(app.settings_snapshot()),
        "set_settings" => arg(&args, "settings").and_then(|s| app.set_settings(s)).and_then(ok),
        "get_autostart" => autostart::is_enabled().and_then(ok),
        "set_autostart" => arg(&args, "enabled").and_then(autostart::set_enabled).and_then(ok),
        "ai_tools" => ok(tinyworld_backend::ai_hooks::found()),
        "get_weather" => ok(services.weather.current(services.settings.get().city.as_ref())),
        "get_stats" => ok(services.activity.stats()),
        "clear_stats" => services.activity.clear().and_then(ok),
        "idle_ms" => ok(tinyworld_backend::activity::idle_ms()),
        "preview_weather" => arg(&args, "preview").and_then(|p| app.preview_weather(p)).and_then(ok),
        "preview_ghost" => app.preview_ghost().and_then(ok),
        "preview_mutation" => arg::<Option<String>>(&args, "mutation")
            .and_then(|m| app.preview_mutation(m))
            .and_then(ok),
        "pond_schedule" => Ok(app.pond_schedule()),
        "get_preview" => ok(app.preview_state()),
        "chat_target" => ok(app.chat_target()),
        "take_chat_prefill" => ok(app.take_chat_prefill()),
        "quick_key_taken" => ok(app.shortcut_taken()),
        "pause_quick_key" => arg(&args, "paused")
            .map(|paused| app.pause_shortcut(paused))
            .and_then(ok),
        "run_command" => match arg::<String>(&args, "text").map(|text| app.execute_command(&text)) {
            Ok(TaskRun::Done(outcome)) => ok(outcome),
            Ok(TaskRun::Background(action, lang)) => {
                let tx = services.tx.clone();
                return blocking(writer, id, move || {
                    let reply = system::run(action, lang);
                    let _ = tx.send(Message::TaskSaid(reply.clone()));
                    crate::window::wake();
                    ok(CommandOutcome::done(reply))
                });
            }
            Ok(TaskRun::Later(job)) => {
                let tx = services.tx.clone();
                return blocking(writer, id, move || {
                    let outcome = job();
                    let _ = tx.send(Message::TaskSaid(outcome.reply.clone()));
                    crate::window::wake();
                    ok(outcome)
                });
            }
            Err(e) => Err(e),
        },
        "open_screenshots" => {
            let opened = crate::snip::folder().is_some_and(|dir| {
                std::fs::create_dir_all(&dir).is_ok() && shell::open_in_front(&dir.to_string_lossy())
            });
            if opened {
                ok(())
            } else {
                Err(AppError::internal(i18n::t("errors.screenshotFolder")))
            }
        }
        "task_targets" => ok(app.task_targets()),
        "understands_task" => arg::<String>(&args, "text").and_then(|text| ok(app.understands_task(&text))),
        "answer_copied" => arg::<String>(&args, "text")
            .map(|text| app.answer_copied(&text))
            .and_then(ok),
        "close_chat" => {
            app.close_chat();
            ok(())
        }
        "open_notes" => {
            app.open_notes();
            ok(())
        }
        "get_notes" => ok(services.notes.get()),
        "remove_note" => arg::<String>(&args, "id")
            .and_then(|id| app.remove_note(&id))
            .and_then(ok),
        "take_notes_focus" => ok(app.take_notes_focus()),
        "get_work" => ok(services.work.view()),
        "take_work_focus" => Ok(app.take_work_focus()),
        "set_work_options" => arg(&args, "options")
            .and_then(|options| services.work.set_options(options))
            .and_then(|()| {
                app.work_changed();
                ok(services.work.view())
            }),
        "connect_work" => {
            let work = services.work.clone();
            return later(&services, writer, id, async move {
                let address: String = arg(&args, "address")?;
                let token: Option<String> = arg(&args, "token")?;
                work.connect(&address, token.as_deref()).await?;
                ok(work.view())
            });
        }
        "reply_work" => {
            let work = services.work.clone();
            return later(&services, writer, id, async move {
                work.reply(arg(&args, "id")?, &arg::<String>(&args, "text")?).await?;
                ok(work.view())
            });
        }
        // Before the answer that shows the picture: returns its path on the server.
        "add_work_picture" => {
            let work = services.work.clone();
            return later(&services, writer, id, async move {
                let task: u64 = arg(&args, "id")?;
                ok(work.picture(task, &picture(&args)?).await?)
            });
        }
        "get_work_statuses" => {
            let work = services.work.clone();
            return later(&services, writer, id, async move {
                ok(work.statuses(arg(&args, "id")?).await?)
            });
        }
        "set_work_status" => {
            let work = services.work.clone();
            return later(&services, writer, id, async move {
                let seen: String = arg(&args, "seen")?;
                work.set_status(arg(&args, "id")?, &seen, arg(&args, "status")?).await?;
                ok(work.view())
            });
        }
        "read_work" => {
            services.work.read_soon();
            ok(())
        }
        "forget_work" => {
            let clear = services.work.clear_phone();
            services.work.forget().and_then(|()| {
                services.runtime.spawn(clear);
                app.work_changed();
                ok(services.work.view())
            })
        }
        "connect_phone" => {
            let work = services.work.clone();
            return later(&services, writer, id, async move {
                let token: String = arg(&args, "token")?;
                work.connect_phone(&token, &arg::<String>(&args, "password")?).await?;
                ok(work.view())
            });
        }
        "new_phone_code" => services.work.new_phone_code().and_then(|()| ok(services.work.view())),
        "try_phone" => {
            let work = services.work.clone();
            return later(&services, writer, id, async move { ok(work.try_phone().await?) });
        }
        "forget_phone" => {
            let clear = services.work.clear_phone();
            services.work.forget_phone().and_then(|()| {
                services.runtime.spawn(clear);
                ok(services.work.view())
            })
        }
        "see_work" => arg(&args, "id").and_then(|id| app.see_work(id)).and_then(ok),
        "pin_work" => arg(&args, "id")
            .and_then(|id| services.work.pin(id, arg(&args, "pinned")?))
            .and_then(|()| {
                app.work_changed();
                ok(())
            }),
        // The page that wrote it knows it already, and nothing else shows it.
        "save_work_note" => arg(&args, "id")
            .and_then(|id| services.work.set_note(id, &arg::<String>(&args, "note")?))
            .and_then(ok),
        "store_note_image" | "read_note_image" => {
            let store = name == "store_note_image";
            let notes = services.notes.clone();
            return blocking(writer, id, move || {
                if store {
                    let png = picture(&args)?;
                    let mut reader =
                        image::ImageReader::with_format(std::io::Cursor::new(&png), image::ImageFormat::Png);
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(MAX_IMAGE_SIDE);
                    limits.max_image_height = Some(MAX_IMAGE_SIDE);
                    limits.max_alloc = Some(32 * 1024 * 1024);
                    reader.limits(limits);
                    reader.decode().map_err(|_| bad_picture())?;
                    ok(notes.store_image(&png)?)
                } else {
                    let reference: String = arg(&args, "reference")?;
                    ok(format!(
                        "data:image/png;base64,{}",
                        STANDARD.encode(notes.read_image(&reference)?)
                    ))
                }
            });
        }
        "save_notes" => {
            let state: NotesState = match arg(&args, "state") {
                Ok(state) => state,
                Err(e) => return writer.reply(id, Err(e)),
            };
            let notes = services.notes.clone();
            let tx = services.tx.clone();
            return blocking(writer, id, move || {
                let saved = notes.save(state)?;
                // Tờ dán trên màn hình vẽ lại theo bản mới.
                let _ = tx.send(Message::NotesSaved);
                crate::window::wake();
                ok(saved)
            });
        }
        // Ghi cả bộ ra Documents\TinyWorld\notes.md rồi mở file đó.
        "export_notes" => {
            let notes = services.notes.clone();
            return blocking(writer, id, move || {
                let path = crate::snip::documents()
                    .map(|dir| dir.join("notes.md"))
                    .ok_or_else(|| AppError::internal(i18n::t("errors.notesExport")))?;
                notes.export(&path)?;
                shell::open_in_front(&path.to_string_lossy());
                ok(path.to_string_lossy())
            });
        }
        "create_backup" => {
            // The newest positions and minutes are still in memory.
            app.save_now();
            let (data_dir, version) = (services.data_dir.clone(), services.updater.version().to_owned());
            return blocking(writer, id, move || {
                let folder = backup_folder()?;
                let now = jiff::Zoned::now();
                let path = folder.join(format!("TinyWorld-{}.zip", now.strftime("%Y-%m-%d-%H%M")));
                backup::create(&data_dir, &path, &version, now.timestamp().as_millisecond())?;
                shell::open_in_front(&folder.to_string_lossy());
                ok(path.to_string_lossy())
            });
        }
        "backup_folder" => backup_folder().and_then(|dir| ok(dir.to_string_lossy())),
        "inspect_backup" => match arg::<PathBuf>(&args, "path") {
            Ok(path) => return blocking(writer, id, move || backup::inspect(&path).and_then(ok)),
            Err(e) => Err(e),
        },
        // Unpacks the backup beside the data, then restarts the app, which swaps the two before loading anything.
        "restore_backup" => match arg::<PathBuf>(&args, "path") {
            Ok(path) => {
                let (data_dir, tx) = (services.data_dir.clone(), services.tx.clone());
                return blocking(writer, id, move || {
                    let info = backup::stage(&data_dir, &path)?;
                    let _ = tx.send(Message::Restart);
                    crate::window::wake();
                    ok(info)
                });
            }
            Err(e) => Err(e),
        },
        "open_import" => arg::<Option<String>>(&args, "pet").and_then(|pet| {
            if pet.as_deref().is_some_and(|id| !user_pets::is_user_id(id)) {
                return Err(AppError::bad_request(i18n::t("errors.petNotFound")));
            }
            app.open_import(pet);
            ok(())
        }),
        "fishbook" => Ok(app.fishbook()),
        "tackle" => Ok(app.tackle()),
        "sell_fish" => arg::<Vec<u64>>(&args, "keys").and_then(|keys| app.sell_fish(&keys)),
        "buy_look" => {
            arg(&args, "kind").and_then(|kind| arg::<String>(&args, "id").and_then(|id| app.set_look(kind, &id, true)))
        }
        "equip_look" => {
            arg(&args, "kind").and_then(|kind| arg::<String>(&args, "id").and_then(|id| app.set_look(kind, &id, false)))
        }
        "preview_look" => arg(&args, "kind")
            .and_then(|kind| arg::<String>(&args, "id").and_then(|id| app.preview_look(kind, &id)))
            .and_then(ok),
        "take_settings_tab" => ok(app.take_settings_tab()),
        "focus_state" => Ok(app.focus_state()),
        "start_focus" => {
            app.start_focus();
            Ok(app.focus_state())
        }
        "stop_focus" => {
            app.stop_focus();
            Ok(app.focus_state())
        }
        "skip_rest" => {
            app.skip_rest();
            Ok(app.focus_state())
        }
        "set_focus_plan" => arg(&args, "plan").and_then(|plan| app.set_focus_plan(plan)),
        "place_decoration" => arg::<String>(&args, "key").and_then(|key| app.place_decoration(&key)),
        "import_target" => ok(app.import_target()),
        "open_link" => arg::<String>(&args, "url")
            .and_then(|url| shell::open_link(&url))
            .and_then(ok),
        "open_log_folder" => {
            let opened = tinyworld_backend::log::dir().is_some_and(|dir| shell::open_in_front(&dir.to_string_lossy()));
            if opened {
                ok(())
            } else {
                Err(AppError::internal(i18n::t("errors.logFolder")))
            }
        }
        "get_update" => ok(services.updater.latest()),
        "quit" => {
            let _ = services.tx.send(Message::Quit);
            crate::window::wake();
            ok(())
        }
        "search_city" => {
            let query: String = match arg(&args, "query") {
                Ok(query) => query,
                Err(e) => return writer.reply(id, Err(e)),
            };
            return later(&services, writer, id, async move {
                weather::search(&query).await.and_then(ok)
            });
        }
        // Câu gợi ý của hôm nay (`today` "2026-10-01" và `date` "Thứ Năm 01/10/2026" theo giờ máy); rỗng thì khung chat
        // dùng câu có sẵn.
        "chat_suggestions" => {
            let (today, date): (String, String) = match (arg(&args, "today"), arg(&args, "date")) {
                (Ok(today), Ok(date)) => (today, date),
                (Err(e), _) | (_, Err(e)) => return writer.reply(id, Err(e)),
            };
            let (chat, on) = (services.chat.clone(), services.settings.get().chat);
            return later(&services, writer, id, async move {
                if !on || today.len() > 10 || date.chars().count() > 40 {
                    return ok(Vec::<String>::new());
                }
                ok(chat.suggestions(&today, &date).await)
            });
        }
        "send_chat" => {
            let prompt: String = match arg(&args, "prompt") {
                Ok(prompt) => prompt,
                Err(e) => return writer.reply(id, Err(e)),
            };
            let request: String = match arg(&args, "request") {
                Ok(request) => request,
                Err(e) => return writer.reply(id, Err(e)),
            };
            let (chat, on) = (services.chat.clone(), services.settings.get().chat);
            // Câu trả lời hiện dần trong khung chat trong lúc chờ.
            let to_chat = writer.clone();
            let partial = move |text: &str| {
                to_chat.send(&json!({ "event": events::CHAT_PARTIAL, "payload": { "request": request, "text": text }, "to": "chat" }));
            };
            return later(&services, writer, id, async move {
                if !on {
                    return Err(chat::chat_off());
                }
                chat.send(&prompt, partial).await.and_then(ok)
            });
        }
        "list_user_pets" => {
            let dir = services.data_dir.clone();
            return blocking(writer, id, move || ok(user_pets::list(&dir)));
        }
        "get_user_pet" => {
            let pet: String = match arg(&args, "pet") {
                Ok(pet) => pet,
                Err(e) => return writer.reply(id, Err(e)),
            };
            let dir = services.data_dir.clone();
            return blocking(writer, id, move || user_pets::source(&dir, &pet).and_then(ok));
        }
        "save_user_pet" => {
            let (dir, tx) = (services.data_dir.clone(), services.tx.clone());
            return blocking(writer, id, move || save_user_pet(&dir, &tx, &args));
        }
        "delete_user_pet" => arg::<String>(&args, "pet")
            .and_then(|pet| app.delete_user_pet(&pet))
            .and_then(ok),
        "fetch_petdex" => {
            let query: String = match arg(&args, "query") {
                Ok(query) => query,
                Err(e) => return writer.reply(id, Err(e)),
            };
            let petdex = services.petdex.clone();
            return later(
                &services,
                writer,
                id,
                async move { petdex.fetch(&query).await.and_then(ok) },
            );
        }
        "check_update" => {
            let (updater, host) = (services.updater.clone(), Forward(services.tx.clone()));
            return later(&services, writer, id, async move {
                updater.check_now(&host).await.and_then(ok)
            });
        }
        // Tải và kiểm tra bộ cài rồi thoát app; bộ cài chạy lúc app thoát hẳn (`Updater::launch_pending`).
        "install_update" => {
            let (updater, tx) = (services.updater.clone(), services.tx.clone());
            let host = Forward(tx.clone());
            return later(&services, writer, id, async move {
                updater.install(&host).await?;
                let _ = tx.send(Message::Quit);
                crate::window::wake();
                ok(())
            });
        }
        #[cfg(debug_assertions)]
        "debug_state" => Ok(app.debug_state()),
        #[cfg(debug_assertions)]
        "debug_pet" => app.debug_pet(&args),
        #[cfg(debug_assertions)]
        "debug_open" => app.debug_open(&args),
        #[cfg(debug_assertions)]
        "debug_music" => app.debug_music(&args),
        #[cfg(debug_assertions)]
        "debug_focus" => app.debug_focus(&args),
        #[cfg(debug_assertions)]
        "debug_files" => app.debug_files(&args),
        #[cfg(debug_assertions)]
        "debug_click" => app.debug_click(&args),
        #[cfg(debug_assertions)]
        "debug_rebuild" => app.debug_rebuild(),
        other => Err(AppError::bad_request(format!("Không có command {other}."))),
    };
    writer.reply(id, result);
}
