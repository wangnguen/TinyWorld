//! Commands of the development connection. Debug builds only.

use super::{App, Cursor};
use crate::interaction;
use crate::ipc;
use crate::pond;
use crate::sim::Point;
use crate::sim::fishing;
use crate::sim::music::{Corner, Effect};
use crate::sim::world::StudyPlace;
use crate::window::Input;
use serde_json::{Value, json};
use std::time::Instant;
use tinyworld_backend::media;

impl App {
    /// Bản dev: trạng thái overlay cho script thử (`debug_state`).
    pub(crate) fn debug_state(&self) -> Value {
        let pets: Vec<Value> = (self.world.pets.iter())
            .map(|p| {
                let member = self.members.iter().find(|m| m.uid == p.uid());
                json!({
                    "uid": p.uid(),
                    "id": p.id,
                    "state": p.state().name(),
                    "x": p.x,
                    "y": p.y,
                    "facing": p.facing,
                    "mount": p.mount.map(|m| m.id),
                    "speech": p.speech.as_ref().map(|s| s.text.clone()),
                    "sinceInteraction": p.since_interaction,
                    "bounds": member.and_then(|m| m.view.bounds()),
                    "body": member.and_then(|m| m.view.body()),
                })
            })
            .collect();
        json!({
            "running": self.running,
            "hidden": self.hidden,
            "paused": self.paused,
            "resting": self.resting,
            "clickThrough": self.click_through,
            "bounds": [self.world.bounds().left, self.world.bounds().top, self.world.bounds().right, self.world.bounds().floor],
            "screen": self.current,
            "cursor": self.cursor.map(|c| [c.x, c.y]),
            "night": self.world.night,
            "quiet": self.world.quiet,
            "ghost": self.ambience.flying(),
            "fishing": self.world.session.as_ref().map(|s| json!({
                "uid": s.uid,
                "phase": format!("{:?}", s.phase),
                "spot": s.spot,
                "pond": [s.pond.left, s.pond.right, s.pond.top, s.pond.floor],
                "bobber": s.bobber,
                "shadows": s.shadows.len(),
                "fade": s.fade,
                "left": s.left,
            })),
            "music": {
                "nowPlaying": self.now_playing,
                "position": self.now_playing.as_ref().map(|n| n.position_at(media::unix_ms())),
                "open": self.music.is_open(),
                "fade": self.music.fade,
                "side": self.world.music_side,
                "seed": self.world.music_seed,
                "listener": self.world.listener(),
                "level": self.music_level,
                "panel": self.music_panel.origin().map(|o| [o.x, o.y]),
                "button": self.music_button.center().map(|o| [o.x, o.y]),
                "exit": self.music_exit.center().map(|o| [o.x, o.y]),
                "volume": self.music_volume.as_ref().and_then(|(_, v)| *v),
            },
            "vitals": self.vitals_panel.debug(),
            "stickies": self.stickies.debug(),
            "files": self.files_state(),
            "pets": pets,
        })
    }

    /// Debug builds: a focus session to look at. `{"start": true}`, `{"stop": true}`, `{"skip": true}` as the user would,
    /// `{"left": 3}` leaves so many seconds of the running phase, `{"side": -1}` moves the clock, `{"give": ["mug-0"]}` earns
    /// decorations and puts them up.
    pub(crate) fn debug_focus(&mut self, args: &Value) -> tinyworld_backend::error::AppResult<Value> {
        if args["start"] == true {
            self.start_focus();
        }
        if args["stop"] == true {
            self.stop_focus();
        }
        if args["skip"] == true {
            self.skip_rest();
        }
        if let Some(left) = args["left"].as_f64() {
            self.focus.hurry(left);
        }
        if let Some(side) = args["side"].as_i64() {
            let side = if side < 0 { -1 } else { 1 };
            self.world.study = self.world.study.map(|place| StudyPlace { side, ..place });
        }
        if let Some(keys) = args["give"].as_array() {
            self.focus.give(keys.iter().filter_map(Value::as_str));
        }
        let mut state = self.focus_state();
        state["student"] = json!(self.world.student());
        state["quiet"] = json!(self.world.quiet);
        state["place"] = json!(
            self.world
                .study
                .map(|place| json!({ "side": place.side, "shift": place.shift }))
        );
        let area = self.world.study_layout(60.0 * self.size);
        state["area"] = json!([area.left, area.right, area.floor]);
        for (name, button) in [("stopAt", &self.study_stop), ("skipAt", &self.study_skip)] {
            state[name] = json!(button.center().map(|o| [o.x, o.y]));
        }
        Ok(state)
    }

    /// Bản dev: góc nhạc để soát hình (`{"open": true, "seed": n, "side": -1, "effect": "snow"}`): mở ngay không chờ
    /// nhạc, chọn đồ theo `seed`, mép, ép kiểu hiệu ứng (`"effect": null` thôi ép); `"open": false` tắt; `"panel": true`
    /// giữ bảng điều khiển luôn mở.
    pub(crate) fn debug_music(&mut self, args: &Value) -> tinyworld_backend::error::AppResult<Value> {
        match args["open"].as_bool() {
            Some(true) => self.music.summon(),
            Some(false) => self.music = Corner::default(),
            None => {}
        }
        self.step_music(Instant::now());
        if let Some(seed) = args["seed"].as_u64() {
            self.world.music_seed = seed;
        }
        if let Some(side) = args["side"].as_i64() {
            self.world.music_side = if side < 0 { -1 } else { 1 };
        }
        if args.get("effect").is_some() {
            self.music_effect = args["effect"].as_str().and_then(Effect::from_key);
        }
        if let Some(pin) = args["panel"].as_bool() {
            self.music_panel_pin = pin;
        }
        // A made-up song, so that the corner can be checked without playing anything.
        if let Some(title) = args["song"].as_str() {
            self.now_playing = Some(media::NowPlaying {
                app: "debug".into(),
                title: title.into(),
                artist: String::new(),
                playing: true,
                duration: 200.0,
                position: 40.0,
                updated_ms: media::unix_ms(),
                rate: 1.0,
                can_next: true,
                can_prev: true,
                can_seek: true,
                elsewhere: false,
            });
        }
        let at = |key: &str| {
            let a = args[key].as_array()?;
            Some(Point {
                x: a.first()?.as_f64()?,
                y: a.get(1)?.as_f64()?,
            })
        };
        // The cursor as if it were at this point, until the real one moves.
        if let Some(Point { x, y }) = at("cursor") {
            self.cursor = Some(Cursor {
                x,
                y,
                pass_through: false,
                pressed: false,
            });
            // Resting on a pet brings its buttons, like the real one.
            self.hover_since = self.refresh_click_through().then(Instant::now);
        }
        // A click that goes through the same code as the real mouse.
        if let Some(point) = at("click") {
            let px = self.px();
            let (x, y) = ((point.x * px) as i32, (point.y * px) as i32);
            for input in [Input::Down { x, y, time: 0 }, Input::Up { x, y, time: 0 }] {
                if let Err(e) = self.input(input) {
                    log!("debug click: {e}");
                }
            }
        }
        // Presses at `drag` [x, y], moves by `by` [dx, dy] and lets go.
        if let (Some(from), Some(by)) = (at("drag"), at("by")) {
            let px = self.px();
            let point = |share: f64| {
                let css = (from.x + by.x * share, from.y + by.y * share);
                ((css.0 * px) as i32, (css.1 * px) as i32)
            };
            let ((x, y), (half_x, half_y), (end_x, end_y)) = (point(0.0), point(0.5), point(1.0));
            for input in [
                Input::Down { x, y, time: 0 },
                Input::Move {
                    x: half_x,
                    y: half_y,
                    time: 50,
                },
                Input::Move {
                    x: end_x,
                    y: end_y,
                    time: 100,
                },
                Input::Up {
                    x: end_x,
                    y: end_y,
                    time: 110,
                },
            ] {
                if let Err(e) = self.input(input) {
                    log!("debug drag: {e}");
                }
            }
        }
        // Bấm (rồi thả) ở `press` [x, y] (CSS pixel overlay) trên bảng, lăn chuột `wheel` nấc: như dùng chuột thật.
        if let Some(point) = at("press") {
            self.press_music_panel(point);
            self.release_music_panel(true);
        }
        if let Some(delta) = args["wheel"].as_i64() {
            self.wheel_music_panel(delta as i32 * 120);
        }
        // Như bấm nút nghe nhạc cạnh con `call` (uid).
        if let Some(uid) = args["call"].as_u64() {
            self.music_for(uid as u32);
        }
        self.wake();
        Ok(self.debug_state())
    }

    /// Debug builds: files without a mouse. `{"over": 0, "paths": [...]}` holds them over a pet, `{"hold": [x, y]}` moves
    /// the pointer with them, `{"drop": [x, y], "paths": [...], "index": 0}` lets them go and `{"over": null}` takes them
    /// away. `{"pause": true}` pauses the pets like the tray menu, `{"type": "abc"}` fills in a password. `debug_music` moves the pointer and clicks.
    pub(crate) fn debug_files(&mut self, args: &Value) -> tinyworld_backend::error::AppResult<Value> {
        use crate::drop_target::Event;
        if let Some(paused) = args["pause"].as_bool() {
            self.set_paused(paused);
            return Ok(self.debug_state());
        }
        if let Some(text) = args["type"].as_str() {
            self.secret_input.set_text(text);
            return Ok(self.files_state());
        }
        let uid = |key: &str| {
            let index = args[key].as_u64().unwrap_or(0) as usize;
            self.world.pets.get(index).map(|p| p.uid()).unwrap_or_default()
        };
        let paths = || -> Vec<std::path::PathBuf> {
            let paths = args["paths"].as_array().into_iter().flatten();
            paths.filter_map(Value::as_str).map(Into::into).collect()
        };
        let point = |key: &str| Some((args[key][0].as_f64()?, args[key][1].as_f64()?));
        let event = if let Some((x, y)) = point("drop") {
            let (x, y) = self.overlay.geometry().to_physical(x, y);
            Some(Event::Drop {
                pet: uid("index"),
                paths: paths(),
                at: (x as i32, y as i32),
            })
        } else {
            args.get("over").map(|over| match over {
                Value::Null => Event::Away,
                _ => Event::Over {
                    pet: uid("over"),
                    paths: paths(),
                },
            })
        };
        if let Some((x, y)) = point("hold") {
            self.cursor = Some(Cursor {
                x,
                y,
                pass_through: false,
                pressed: true,
            });
        }
        if let Some(event) = event {
            self.file_drag(event)
                .map_err(tinyworld_backend::error::AppError::internal)?;
        }
        Ok(self.files_state())
    }

    /// Bản dev: mở cửa sổ Cài đặt (`{"window": "settings"}`) hoặc khung chat với con thứ `index`, như bấm khay hay click
    /// chuột phải.
    pub(crate) fn debug_open(&mut self, args: &Value) -> tinyworld_backend::error::AppResult<Value> {
        if args["window"] == "settings" {
            self.open_settings();
            return Ok(Value::Null);
        }
        // Dựng sẵn hay thôi dựng sẵn cửa sổ (`{"warm": "settings"}`, `{"cool": "chat"}`), như bấm khay, trỏ vào pet.
        for (key, warm) in [("warm", true), ("cool", false)] {
            if let Some(window) = [ipc::SETTINGS, ipc::CHAT].into_iter().find(|w| args[key] == *w) {
                if warm {
                    self.ipc.warm(window);
                } else {
                    self.ipc.cool(window);
                }
                return Ok(Value::Null);
            }
        }
        let index = args["index"].as_u64().unwrap_or(0) as usize;
        let uid = self.world.pets.get(index).map(|p| p.uid()).unwrap_or_default();
        let center = (self.members.iter())
            .find(|m| m.uid == uid)
            .and_then(|m| m.view.body())
            .map(|b| Point {
                x: b.x + b.width / 2.0,
                y: b.y + b.height / 2.0,
            });
        if let Some(point) = center {
            self.context_menu(point)
                .map_err(tinyworld_backend::error::AppError::internal)?;
        }
        Ok(self.debug_state())
    }

    /// Bản dev: tạo lại thiết bị GPU như lúc mất thiết bị.
    pub(crate) fn debug_rebuild(&mut self) -> tinyworld_backend::error::AppResult<Value> {
        self.recreate_graphics()
            .map_err(tinyworld_backend::error::AppError::internal)?;
        Ok(self.debug_state())
    }

    /// Presses and lets go the left button at `x`, `y` (CSS pixels of the overlay), also while the screen is locked. The
    /// real pointer stays where it is.
    pub(crate) fn debug_click(&mut self, args: &Value) -> tinyworld_backend::error::AppResult<Value> {
        let at = |key: &str| (args[key].as_f64().unwrap_or(0.0) * self.px()).round() as i32;
        let (x, y, time) = (at("x"), at("y"), 0);
        for input in [Input::Down { x, y, time }, Input::Up { x, y, time }] {
            self.input(input)
                .map_err(tinyworld_backend::error::AppError::internal)?;
        }
        Ok(self.debug_state())
    }

    /// Bản dev: làm gì đó với con thứ `index` (`debug_pet`): click, nhấc lên, kéo, thả, nói, buồn ngủ, bấm đúp.
    pub(crate) fn debug_pet(&mut self, args: &Value) -> tinyworld_backend::error::AppResult<Value> {
        use tinyworld_backend::error::AppError;
        let index = args["index"].as_u64().unwrap_or(0) as usize;
        let Some(uid) = self.world.pets.get(index).map(|p| p.uid()) else {
            return Err(AppError::bad_request("không có con đó"));
        };
        let num = |key: &str| args[key].as_f64().unwrap_or(0.0);
        match args["action"].as_str().unwrap_or_default() {
            // Like a click of the user.
            "poke" => crate::interaction::Host::poke(self, self.world.pets[index].uid()),
            "grab" => self.world.pet(index).grab(),
            "drag" => self.world.pet(index).drag_to(num("x"), num("y")),
            "release" => self.world.pet(index).release(num("vx"), num("vy")),
            // `{"text": "...", "seconds": 5, "badge": "NEW"}`
            "say" => {
                let pet = &mut self.world.pets[index];
                pet.say(args["text"].as_str().unwrap_or_default(), num("seconds").max(1.0));
                if let Some(speech) = &mut pet.speech {
                    speech.badge = args["badge"].as_str().map(str::to_owned);
                }
            }
            "sleepy" => self.world.pets[index].since_interaction = 1e6,
            "double" => interaction::Host::double_click(self, uid),
            "fish" => {
                self.toggle_fishing();
            }
            "reel" => {
                self.world.fish_click(index);
            }
            look if look.starts_with("style:") => {
                self.pond.style = pond::Style::from_key(&look[6..]).unwrap_or_default();
            }
            look if look.starts_with("rod:") => self.pond.rod = pond::Rod::from_key(&look[4..]).unwrap_or_default(),
            // Forces the pond weather (`weather:storm`, `weather:calm`) until `weather:none`. Kinds that only come by day
            // (sunny, rainbow) or at night (clear, meteor) force day or night too.
            look if look.starts_with("weather:") => {
                use crate::sim::pond_weather::Weather;
                let weather = Weather::from_key(&look[8..]);
                self.ambience.forced_pond_weather = match &look[8..] {
                    "calm" => Some(None),
                    _ => weather.map(Some),
                };
                match weather {
                    Some(w) if !Weather::NIGHT.contains(&w) => self.pond.force_night = Some(false),
                    Some(w) if !Weather::DAY.contains(&w) => self.pond.force_night = Some(true),
                    None => self.pond.force_night = None,
                    _ => {}
                }
            }
            "day" => self.pond.force_night = Some(false),
            "night" => self.pond.force_night = Some(true),
            // Mọi con trong ao thành cá to (thử kéo co).
            "big" => {
                let species = fishing::TABLE.fish.iter().position(|s| s.id == "ho").unwrap_or(0);
                for s in self.world.session.iter_mut() {
                    let scale = s.pond.scale;
                    for f in &mut s.shadows {
                        let practice = f.catch.practice;
                        f.catch = fishing::Catch {
                            species,
                            size: Some(150.0),
                            variant: None,
                            record: false,
                            practice,
                        };
                        f.length = f.catch.shadow_length() * scale;
                    }
                }
            }
            other => return Err(AppError::bad_request(format!("không hiểu {other}"))),
        }
        self.wake();
        Ok(self.debug_state())
    }
}
