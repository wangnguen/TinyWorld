//! Tiến trình overlay (`main.ts` của bản web cộng phần overlay của shell Tauri): một cửa sổ DirectComposition phủ
//! vùng làm việc của một màn hình, các luồng nền (thời tiết, giờ ngồi máy, cập nhật, danh sách cửa sổ, app
//! fullscreen), icon khay, và cổng nối với tiến trình giao diện (Cài đặt, khung chat).
//!
//! Vòng lặp chính chạy trên luồng tạo cửa sổ: xử lý message, đọc con trỏ khoảng 60 lần mỗi giây (overlay để chuột đi
//! xuyên nên không tự nhận sự kiện chuột), bước mô phỏng 30 lần mỗi giây và vẽ lúc có gì đổi. Cả nhóm đứng yên thì chỉ
//! thức dậy lúc có con đổi frame; cả nhóm ngủ thì không vẽ gì, chỉ còn đọc con trỏ.

mod ai;
mod bed;
mod chat;
#[cfg(debug_assertions)]
mod debug;
mod files;
mod fishing;
mod focus;
mod music;
mod notes;
mod pets;
mod pointer;
mod previews;
mod screen;
mod tasks;
mod vitals;
mod work;

pub(crate) use ai::alert_line;
pub(crate) use work::news_line;

use crate::actions::PetActions;
use crate::ambience::{self, Ambience};
use crate::clock::now_ms;
use crate::corner_button::CornerButton;
use crate::drop_target::{self, DropTarget};
use crate::field::Field;
use crate::file_scene::FileScene;
use crate::focus::Focus;
use crate::gfx::Gfx;
use crate::ghost::Ghost;
use crate::interaction::Interaction;
use crate::ipc::{self, Ipc, Writer};
use crate::member::Member;
use crate::music_corner::{self, MusicCorner};
use crate::music_list;
use crate::music_panel::{self, MusicPanel, Part as MusicPart, Remote};
use crate::pond::{self, Pond};
use crate::quick_key::Shortcut;
use crate::said::Said;
use crate::sim::fishing::{Phase, Session, pond_hour, pond_light};
use crate::sim::music::{Corner, Effect, Rhythm};
use crate::sim::pet::PetState;
use crate::sim::pond_weather::Weather as PondWeather;
use crate::sim::snapshot::{PetSnapshot, parse_world_snapshot};
use crate::sim::step::{FixedStep, StepBlend};
use crate::sim::terrain::Bounds;
use crate::sim::world::World;
use crate::sim::{Point, Rect};
use crate::stickies::{self, Stickies};
use crate::study_corner::StudyCorner;
use crate::tackle::Tackle;
use crate::tag::TemperatureTag;
use crate::tray::{self, Tray};
use crate::vitals_panel::{self, Peek, VitalsPanel};
use crate::window;
use crate::{alarm, screens, snip, sprites, view};
use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use tinyworld_assistant::assistant::{AppIndex, CommandOutcome, IconSpot, LaunchTarget, SysAction};
use tinyworld_assistant::chat::Chat;
use tinyworld_backend::activity::{self, Activity};
use tinyworld_backend::ai_alerts::{self, Alerts};
use tinyworld_backend::ai_limits::{self, Limits};
use tinyworld_backend::alarms::{Alarm, AlarmsStore};
use tinyworld_backend::events::{Event, Host};
use tinyworld_backend::files::Told;
use tinyworld_backend::geometry::{Geometry, Overlay, ScreenInfo};
use tinyworld_backend::media::{self, Meter, NowPlaying};
use tinyworld_backend::notes::NotesStore;
use tinyworld_backend::petdex::Petdex;
use tinyworld_backend::playlist::Playlist;
use tinyworld_backend::preview::Preview;
use tinyworld_backend::settings::{Settings, SettingsStore};
use tinyworld_backend::storage::Storage;
use tinyworld_backend::taskbar::{self, Taskbar};
use tinyworld_backend::update::Updater;
use tinyworld_backend::vitals::Vitals;
use tinyworld_backend::weather::Weather;
use tinyworld_backend::window_list::{self, Windows};
use tinyworld_backend::work::Work;
use tinyworld_backend::{backup, fullscreen, i18n, update, user_pets, weather};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateMutexW, CreateWaitableTimerExW, INFINITE, SetWaitableTimer,
    TIMER_ALL_ACCESS,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT, WM_QUIT,
};
use windows::core::PCWSTR;

/// Tần số mô phỏng. Có con chuyển động mà chọn 30 fps trong Cài đặt thì cũng là tần số vẽ; chọn cao hơn thì vẽ theo
/// nhịp màn hình (`App::sleep`).
const FPS: f64 = 30.0;
const FRAME: Duration = Duration::from_nanos(1_000_000_000 / 30);

/// Kiểu cần, kiểu hồ đang xem thử trong cửa hàng (`None`: loại đó đang hiện đồ đang dùng).
#[derive(Debug, Default, serde::Serialize)]
struct LookShown {
    rod: Option<String>,
    pond: Option<String>,
}
/// Cả nhóm đứng yên thì chỉ cần thức dậy lúc có con đổi frame, nhưng tối đa chừng này một lần để mô phỏng không dồn
/// quá `MAX_STEPS` bước một lượt.
const CALM_MAX: Duration = Duration::from_millis(250);
const MAX_STEPS: u32 = 10;
/// Đọc con trỏ chừng này một lần lúc overlay đang hiện, và lúc đang ẩn (chỉ để kịp biết lúc hiện lại).
const POLL: Duration = Duration::from_millis(16);
const HIDDEN_POLL: Duration = Duration::from_millis(250);
/// Đo lại màn hình chừng này một lần.
const WATCH: Duration = Duration::from_secs(1);
/// Chu kỳ lưu world.json (chỉ ghi khi có thay đổi).
const SAVE_INTERVAL: Duration = Duration::from_secs(30);
/// Góc nhạc đang hiện thì vẽ ít nhất chừng này khung mỗi giây (nốt nhạc, hiệu ứng, pet nhún).
const MUSIC_FRAME: f64 = 1.0 / 15.0;
/// Tên bài trên bảng điều khiển đang chạy chữ: vẽ nhịp này cho chữ trôi mượt.
const MARQUEE_FRAME: f64 = 1.0 / 30.0;
/// The clock of a focus session and the steam on it need no more than this.
const STUDY_FRAME: f64 = 1.0 / 5.0;
/// `DwmFlush` trả về nhanh hơn chừng này là không có gì chờ ghép hình: hẹn giờ như thường để khỏi quay vòng.
const FLUSH_MIN: Duration = Duration::from_millis(2);
/// Màn hình làm tươi sớm hơn lần vẽ kế (`App::smooth_due`) chừng này vẫn vẽ: nhịp làm tươi xê dịch đôi chút.
const FLUSH_SLACK: Duration = Duration::from_millis(2);

/// Những gì tiến trình overlay cần biết lúc chạy.
pub struct Config {
    /// Version của app (Cài đặt, log, cập nhật).
    pub version: String,
    /// Thư mục dữ liệu (`%APPDATA%\com.tinyworld.app`).
    pub data_dir: PathBuf,
    /// Exe chạy được `--ui` (tiến trình giao diện); `None` thì không mở được Cài đặt, khung chat.
    pub ui_exe: Option<PathBuf>,
}

/// Thư mục dữ liệu mặc định. Bản dev dùng thư mục riêng để chạy song song bản cài mà không đụng dữ liệu của nó.
pub fn default_data_dir() -> Option<PathBuf> {
    let name = if cfg!(debug_assertions) {
        "com.tinyworld.app.dev"
    } else {
        "com.tinyworld.app"
    };
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join(name))
}

/// Tin đưa vào vòng lặp chính từ các luồng khác.
pub enum Message {
    Backend(Event),
    /// Tên các màn hình đang có app toàn màn hình (`Display::name`).
    Fullscreen(Vec<String>),
    Ui(ipc::Message),
    /// Frame cho cỡ mới đã làm xong ở luồng nền (`App::resize_members`), theo `uid` của từng con.
    Resized {
        generation: u64,
        views: Vec<(u32, view::Prepared)>,
    },
    /// Pack của các nhân vật mới chọn đã nạp xong ở luồng nền (`App::sync_pets_later`); `reload`: pack vừa sửa, con
    /// đang dùng nó được thay bằng con mới nạp.
    PetsLoaded {
        generation: u64,
        packs: Vec<Option<String>>,
        loaded: Vec<(Option<String>, view::Prepared)>,
        reload: Option<String>,
    },
    /// Vừa lưu (`reload`: mã pet vừa lưu) hay xoá một pet nhập; danh sách pack đã đọc lại (`sprites::reload`).
    UserPetsChanged {
        reload: Option<String>,
    },
    /// Đã tìm xong chỗ icon cho việc giao `task` (luồng nền, `assistant::locate_icon`): giao cho pet chạy tới.
    IconLocated {
        task: u64,
        spot: IconSpot,
    },
    /// Việc giao chạy ở luồng nền (âm lượng, nhạc: `system::run`) đã xong: pet nói kết quả.
    TaskSaid(String),
    /// Pet báo chuyện tự xảy ra (Tự phát tiếp danh sách nhạc): Im lặng thì thôi.
    EventSaid(String),
    /// Bài sắp hết tên này đúng là video (có tab trình duyệt mang tên nó, không phải quảng cáo): tự phát tiếp danh sách.
    AutoNext(String),
    /// Người dùng vừa cắt xong ảnh màn hình của `/chup` (`snip::capture`): gửi khung chat, pet báo đã lưu.
    Screenshot(snip::Shot),
    /// Cửa sổ Ghi chú vừa lưu cả bộ: vẽ lại các tờ dán trên màn hình.
    NotesSaved,
    /// Luồng nền đọc xong ảnh của tờ dán (`None`: không đọc được): dàn lại tờ có ảnh đó.
    StickyImage {
        reference: String,
        image: Option<image::RgbaImage>,
    },
    /// Các hẹn của `/hen` vừa tới giờ (`alarm::watch`): pet nhắc.
    AlarmsDue(Vec<Alarm>),
    /// Bài đang phát trên máy vừa đổi (`media::spawn`); `None`: không có gì đang phát.
    Media(Option<NowPlaying>),
    /// New numbers for the strip (`vitals_panel`), from the threads of `vitals` and `ai_limits`.
    Vitals(Vitals),
    Limits(Vec<Limits>),
    /// The free room on the taskbar for the strip (`tinyworld_backend::taskbar`).
    Taskbar(Option<Taskbar>),
    /// Đọc xong âm lượng của app (`music_panel::Remote`): `None` là app không phát tiếng.
    MusicVolume(String, Option<f32>),
    /// From the worker of the errand with this number (`App::files_told`).
    Files(u64, Told),
    /// Tải xong bộ cài bản mới: thoát để chạy nó.
    Quit,
    /// A backup is ready to be restored: quit and start again.
    Restart,
}

/// Đang giữ chuột trên một tờ ghi chú dán (`App::press_sticky`).
struct StickyPress {
    id: String,
    part: stickies::Part,
    /// Chỗ bấm xuống, và góc trên trái của tờ lúc đó (CSS pixel).
    start: Point,
    origin: Point,
    /// Đã kéo quá `stickies::DRAG_SLOP`: thả ra là lưu chỗ mới, không phải bấm.
    moved: bool,
}

/// Kết quả của `App::execute_command`.
pub(crate) enum TaskRun {
    Done(CommandOutcome),
    /// Việc phải chờ Windows (`system::run`): làm ở luồng riêng rồi trả lời.
    Background(SysAction, i18n::Lang),
    /// Lệnh nhạc phải chờ (`music_list`): làm ở luồng riêng rồi trả lời.
    Later(music_list::Job),
}

/// Luồng nền gửi event vào vòng lặp chính.
struct NativeHost(Sender<Message>);

impl Host for NativeHost {
    fn emit(&self, event: Event) {
        let _ = self.0.send(Message::Backend(event));
        window::wake();
    }
}

/// Con trỏ theo CSS pixel của overlay, kèm phím Ctrl và nút chuột (`CursorInfo` của bản web).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cursor {
    x: f64,
    y: f64,
    /// Đang giữ Ctrl: click xuyên qua pet xuống app bên dưới.
    pass_through: bool,
    /// Đang giữ một nút chuột, ở bất kỳ đâu trên màn hình.
    pressed: bool,
}

/// Chạy overlay tới khi thoát. Đã có một bản đang chạy thì nhờ nó hiện lại pet rồi thoát luôn.
pub fn run(config: Config) -> Result<()> {
    // SAFETY: takes a plain value.
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let mutex_name: Vec<u16> = format!(
        "Local\\{}\0",
        if cfg!(debug_assertions) {
            "TinyWorld.Dev"
        } else {
            "TinyWorld"
        }
    )
    .encode_utf16()
    .collect();
    // SAFETY: `mutex_name` ends in 0 and outlives the call.
    let mutex = unsafe { CreateMutexW(None, true, PCWSTR(mutex_name.as_ptr()))? };
    // SAFETY: only reads the error code of this thread.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        window::signal_running();
        return Ok(());
    }
    std::fs::create_dir_all(&config.data_dir).context("tạo thư mục dữ liệu")?;
    tinyworld_backend::log::init(&config.data_dir, &config.version);
    if let Err(e) = backup::apply_pending(&config.data_dir) {
        log!("Could not restore the backup: {e}");
    }
    if App::new(config)?.run()? {
        // The new copy must not find this one still holding the mutex.
        // SAFETY: `mutex` came from `CreateMutexW` above and is not used again.
        unsafe {
            let _ = CloseHandle(mutex);
        }
        std::process::Command::new(std::env::current_exe()?)
            .spawn()
            .context("start again after restoring a backup")?;
    }
    Ok(())
}

pub struct App {
    hwnd: HWND,
    gfx: Gfx,
    world: World,
    members: Vec<Member>,
    ambience: Ambience,
    interaction: Interaction,
    step: FixedStep,
    blend: StepBlend,
    settings: Arc<SettingsStore>,
    activity: Arc<Activity>,
    weather: Arc<Weather>,
    updater: Arc<Updater>,
    windows: Arc<Windows>,
    overlay: Arc<Overlay>,
    storage: Storage,
    chat: Arc<Chat>,
    /// Ứng dụng trên máy cho việc giao kiểu "mở zalo" (quét ở luồng nền).
    apps: Arc<AppIndex>,
    /// Mã việc giao kế tiếp cho pet chạy tới icon.
    next_task: u64,
    /// Việc giao đang chờ pet chạy tới icon (mã việc, thứ cần mở).
    launches: HashMap<u64, LaunchTarget>,
    /// Danh sách pet của Petdex cho cửa sổ Nhập pet (giữ lại một lúc).
    petdex: Arc<Petdex>,
    notes: Arc<NotesStore>,
    /// Danh sách nhạc từ các link YouTube đã dán.
    playlist: Arc<Playlist>,
    /// Hẹn giờ của `/hen` (luồng `alarm::watch` lấy hẹn tới giờ).
    alarms: Arc<AlarmsStore>,
    /// Ghi chú dán lên màn hình.
    stickies: Stickies,
    /// Đang bấm giữ một tờ dán (kéo dời chỗ, hay bấm ô tích, nút ×).
    sticky_press: Option<StickyPress>,
    /// The strip with the load of the computer: whether its card is open, the readings, the mouse button down on it.
    vitals_panel: VitalsPanel,
    vitals_peek: Peek,
    readings: vitals::Readings,
    vitals_press: Option<vitals::VitalsPress>,
    /// Which limits of the AI tools a pet has told about.
    ai_alerts: Alerts,
    /// Ghi chú cửa sổ Ghi chú cần mở (bấm vào tờ dán), trang lấy bằng `take_notes_focus`.
    notes_focus: Option<String>,
    /// The tasks of the work site.
    work: Arc<Work>,
    /// The Work page should be shown, at this task if there is one; the page fetches it with `take_work_focus`.
    work_focus: Option<Option<u64>>,
    /// Pet nhập cửa sổ Nhập pet mở để sửa lần gần nhất (`open_import`).
    import_target: Option<String>,
    /// Thư mục dữ liệu (pet nhập nằm trong `pets/`).
    data_dir: PathBuf,
    preview: Preview,
    runtime: tokio::runtime::Handle,
    tx: Sender<Message>,
    rx: Receiver<Message>,
    tray: Tray,
    ipc: Ipc,
    /// Màn hình overlay đang phủ, và mép trên taskbar tự ẩn đang trồi lên (`WindowList::taskbar_top`).
    current: ScreenInfo,
    taskbar_top: Option<f64>,
    /// Các màn hình đang có app toàn màn hình (fullscreen.rs): overlay ở đó thì ẩn, pet không đi sang đó.
    fullscreen: Vec<String>,
    /// Góc câu cá (vẽ dưới các pet) và sổ cá.
    pond: Pond,
    tackle: Tackle,
    /// Đang xem thử kiểu cần, kiểu hồ trong cửa hàng tới lúc này; hết thì về đồ đang dùng.
    look_preview: Option<Instant>,
    /// Món đang xem thử (cần, hồ), báo Cài đặt để cửa hàng ghi đúng món nào đang hiện.
    look_shown: LookShown,
    /// Ao chỉ để ngắm lúc xem thử kiểu cần, kiểu hồ mà chưa ai câu (không pet, không cá); hết xem thì mờ dần.
    showcase: Option<Session>,
    /// Xem thử vừa hết: ao để ngắm mờ hết thì vẽ lại theo đồ đang dùng.
    look_restore: bool,
    /// Khay đang hiện Thôi câu cá (có pet đang câu hay đang đi ra ao).
    tray_fishing: bool,
    /// Cỡ nhân vật trong Settings.
    size: f64,
    /// Lần đổi cỡ (`resize_members`) và lần đổi nhân vật (`sync_pets_later`) gần nhất, để bỏ kết quả nạp xong muộn của
    /// lần đổi cũ hơn.
    resizing: u64,
    loading: u64,
    /// Nhịp vẽ lúc có con chuyển động (`Settings::fps`) và lúc tới lần vẽ kế khi vẽ theo nhịp màn hình (`sleep`).
    fps: u16,
    smooth_due: Instant,
    /// Chat với pet đang bật trong Cài đặt (Phase 6).
    chat_on: bool,
    shortcut: Shortcut,
    /// Start the app again once this copy has quit.
    restart: bool,
    /// Con trỏ nằm trên pet từ lúc nào, và đang dựng sẵn khung chat tới lúc nào (`prepare_chat`).
    hover_since: Option<Instant>,
    chat_warm_until: Option<Instant>,
    /// Con đang chat (`uid`): đứng yên cạnh khung chat tới khi đóng khung chat.
    listening: Option<u32>,
    /// Bedtime (`Reminder::Bedtime`), until it is over.
    bed: Option<bed::Bed>,
    /// Hàng nút cạnh pet (chat, ghi chú, hẹn giờ): của con nào, con trỏ rời đi từ lúc nào, có phải hàng nút bắt con đó
    /// đứng yên không (con đang chat thì vốn đã đứng yên).
    actions: PetActions,
    actions_pet: Option<u32>,
    actions_left: Option<Instant>,
    actions_hold: bool,
    /// Files for a pet: what takes them from other apps, the boxes while they are held over it, the work on those it got,
    /// how all of that looks, and how many times there were some.
    drop_target: Option<DropTarget>,
    offer: Option<files::Offer>,
    errand: Option<files::Errand>,
    file_scene: Option<FileScene>,
    errands: u64,
    /// Chữ gõ sẵn cho khung chat (nút hẹn giờ cạnh pet), trang chat lấy bằng `take_chat_prefill`.
    chat_prefill: Option<Value>,
    paused: bool,
    hidden: bool,
    /// Vòng lặp vẽ đang chạy (cả nhóm ngủ thì dừng), lần vẽ sau lúc nào và có phải là chờ lâu lúc đứng yên không.
    running: bool,
    next_frame: Instant,
    calm_wait: bool,
    last_frame: Instant,
    /// Đã báo cả nhóm đang ngủ (`Overlay::set_resting`).
    resting: bool,
    cursor: Option<Cursor>,
    /// Lần đọc con trỏ trước (pixel vật lý, Ctrl, nút chuột) và có đang giữ Ctrl+S không.
    last_cursor: Option<(i32, i32, bool, bool)>,
    saving: bool,
    click_through: bool,
    held: bool,
    last_move: Option<Instant>,
    /// Trạng thái đã lưu, chỉ dùng cho các con hiện ra lúc mở app (`sync_pets` lần đầu).
    restoring: HashMap<String, PetSnapshot>,
    saved: String,
    next_save: Instant,
    next_poll: Instant,
    next_watch: Instant,
    /// Im lặng đang bật (chỉ số trong `tray::QUIET`) và lúc tự tắt.
    quiet: Option<usize>,
    quiet_until: Option<Instant>,
    depth: u64,
    depths: HashMap<u32, u64>,
    /// Overlay vừa đổi chỗ: đổi toạ độ các điểm chuột đã ghi (`Interaction::remap`).
    remaps: Vec<tinyworld_backend::geometry::Remap>,
    timer: HANDLE,
    quitting: bool,
    /// Lỗi lần trước của vòng lặp, để không ghi log lặp lại mỗi lượt.
    last_error: Option<String>,
    /// Bài đang phát trên máy (`media::spawn`), góc nghe nhạc và lần bước gần nhất của nó.
    now_playing: Option<NowPlaying>,
    music: Corner,
    music_at: Instant,
    /// Focus sessions, their clock and how it was drawn last, and the buttons above it.
    focus: Focus,
    study: focus::Study,
    study_corner: StudyCorner,
    study_stop: CornerButton,
    study_skip: CornerButton,
    /// The tab Settings should show (`open_settings_at`), fetched by the page with `take_settings_tab`.
    settings_tab: Option<&'static str>,
    /// Lớp vẽ góc nhạc, độ to của app đang phát (luồng nền) và độ to đã làm mượt để vẽ.
    music_corner: MusicCorner,
    meter: Arc<Meter>,
    music_level: f32,
    rhythm: Rhythm,
    /// Con trỏ đang ở trên góc nhạc (0–1, làm mượt): góc mờ đi cho thấy cửa sổ phía sau.
    music_hover: f32,
    /// Bản dev: ép kiểu hiệu ứng của góc nhạc (`debug_music`).
    music_effect: Option<Effect>,
    /// The button on the room that opens the music panel.
    music_button: CornerButton,
    /// Leaves the corner while the music goes on.
    music_exit: CornerButton,
    /// Music panel above the corner: its layer, the command thread, whether it is open, when the cursor left it.
    music_panel: MusicPanel,
    music_input: Field,
    /// For the password of an archive.
    secret_input: Field,
    music_remote: Remote,
    music_panel_on: bool,
    music_panel_left: Option<Instant>,
    /// Âm lượng app đang phát (theo tên app) như đọc được hay vừa đặt.
    music_volume: Option<(String, Option<f32>)>,
    /// When the volume was last asked for because it was unknown.
    music_volume_asked: Option<Instant>,
    /// Title of the song when the drag on the seek bar began.
    music_drag_song: Option<String>,
    /// Đang kéo thanh tua hay thanh âm lượng; chỗ sẽ tua tới (giây) lúc kéo thanh tua.
    music_drag: Option<MusicPart>,
    music_seek: Option<f64>,
    /// Bản dev: giữ bảng điều khiển nhạc hiện như đang rê chuột (`debug_music` `"panel"`), để chụp soát.
    music_panel_pin: bool,
    /// Bài vừa phát trước lúc Windows báo không phát gì, và lúc đó (`MUSIC_GAP`).
    music_last: Option<(NowPlaying, Instant)>,
    /// Vừa mở bài `id` của danh sách nhạc lúc bài đang phát tên là thế này: tên mới Windows báo trong
    /// `MUSIC_EXPECT` là tên bài đó (`music_list::Planned::expect`).
    music_expect: Option<(String, String, Instant)>,
    /// Tên bài vừa tự phát tiếp danh sách khi sắp hết: mỗi bài chỉ một lần, tua lại cuối bài cũng không mở thêm tab.
    music_auto_fired: Option<String>,
}

impl App {
    fn new(config: Config) -> Result<Self> {
        let data_dir = config.data_dir.clone();
        let settings = Arc::new(SettingsStore::load(&data_dir));
        let current_settings = settings.get();
        i18n::set(current_settings.lang);
        let activity = Arc::new(Activity::load(&data_dir, &current_settings));
        let weather = Arc::new(Weather::load(&data_dir));
        let updater = Arc::new(Updater::new(config.version.clone()));
        let windows = Arc::new(Windows::default());
        let apps = Arc::new(AppIndex::with_usage(data_dir.join("task-usage.json")));
        if current_settings.assistant {
            apps.warm();
        }
        let storage = Storage::new(data_dir.clone());
        user_pets::clean_leftovers(&data_dir);
        sprites::set_user_dir(user_pets::dir(&data_dir));

        let all = screens::displays();
        let primary = all.first().cloned().context("không tìm thấy màn hình")?;
        let geometry = Geometry::new(&primary, &all);
        let overlay = Arc::new(Overlay::new(geometry.clone()));
        let hwnd = window::create(geometry.window)?;
        let gfx = Gfx::new(hwnd)?;

        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let handle = runtime.handle().clone();
        std::thread::spawn(move || runtime.block_on(std::future::pending::<()>()));

        let (tx, rx) = mpsc::channel();
        let host: Arc<dyn Host> = Arc::new(NativeHost(tx.clone()));
        let fullscreen_tx = tx.clone();
        let told = move |busy| {
            let _ = fullscreen_tx.send(Message::Fullscreen(busy));
            window::wake();
        };
        fullscreen::spawn(told, window::stay_on_top);
        window_list::spawn(overlay.clone(), windows.clone(), hwnd.0 as isize, host.clone());
        weather::spawn(&handle, weather.clone(), settings.clone(), host.clone());
        activity::spawn(activity.clone(), host.clone());
        update::spawn(&handle, updater.clone(), host.clone());
        let work = Arc::new(Work::load(&data_dir));
        tinyworld_backend::work::spawn(&handle, work.clone(), host);

        let (ui_tx, ui_rx) = mpsc::channel::<ipc::Message>();
        let forward = tx.clone();
        std::thread::spawn(move || {
            for message in ui_rx {
                if forward.send(Message::Ui(message)).is_err() {
                    break;
                }
            }
        });
        let debug = data_dir.join("ipc.json");
        let ipc =
            Ipc::start(ui_tx, window::wake, config.ui_exe, Some(&debug)).context("mở cổng cho cửa sổ giao diện")?;
        let launcher = ipc.launcher();
        let tray = Tray::new(current_settings.lang, window::wake, move || launcher.warm_settings())?;

        let screen = geometry.screen.clone();
        let bounds = bounds_of(&screen, None);
        let seed = jiff::Timestamp::now().as_millisecond() as u64;
        let mut world = World::new(bounds, seed);
        world.set_screen(bounds, screen.neighbors.clone(), None);
        world.speed = current_settings.speed;
        world.lang = current_settings.lang;
        world.chatter = current_settings.chatter;
        world.set_fishing(current_settings.fishing);
        world.music_on = current_settings.music_corner;
        world.set_music_side(current_settings.music_side.facing());
        world.set_pond_scale(current_settings.size);
        let saved = match storage.load() {
            Ok(saved) => saved,
            Err(e) => {
                log!("Không đọc được trạng thái đã lưu, bắt đầu lại: {}", e.message);
                None
            }
        };
        let restoring = saved
            .as_ref()
            .and_then(parse_world_snapshot)
            .map(|snapshot| snapshot.pets.into_iter().map(|p| (p.id.clone(), p)).collect())
            .unwrap_or_default();
        // Ao câu cá nằm dưới mọi thứ khác: các pet tạo sau nằm trên.
        let mut pond = Pond::new(gfx.layer(None)?)?;
        let music_corner = MusicCorner::new(gfx.layer(None)?)?;
        let study_corner = StudyCorner::new(gfx.layer(None)?)?;
        let focus = Focus::load(data_dir.join(crate::focus::FILE));
        let volume_tx = tx.clone();
        let music_remote = Remote::spawn(move |app, level| {
            let _ = volume_tx.send(Message::MusicVolume(app, level));
            window::wake();
        });
        #[allow(unused_mut, reason = "Only debug builds seed the tackle inventory")]
        let mut tackle = Tackle::load(data_dir.join("tackle.json"));
        // Bản dev: sổ cá đủ, nhiều xu, đủ đồ, mỗi lần mở (xoá file cũng đủ lại).
        #[cfg(debug_assertions)]
        {
            let now = jiff::Zoned::now();
            if let Err(e) = tackle.seed_dev(&now.date().to_string(), now.timestamp().as_millisecond()) {
                log!("Không dựng được dữ liệu câu cá cho bản dev: {}", e.message);
            }
        }
        (pond.rod, pond.style) = (tackle.rod(), tackle.pond());
        world.fish_env.pond = Some(tackle.pond().key());
        world.basket_full = tackle.full();
        let ghost = Ghost::new(gfx.layer(None)?)?;
        let tag = TemperatureTag::new(gfx.layer(None)?)?;
        let actions = PetActions::new(&gfx)?;
        let music_button = CornerButton::note(&gfx)?;
        let music_exit = CornerButton::exit(&gfx)?;
        let study_stop = CornerButton::exit(&gfx)?;
        let study_skip = CornerButton::skip(&gfx)?;
        let music_panel = MusicPanel::new(&gfx)?;
        let said = Said::load(data_dir.join("said.json"));
        let notes = Arc::new(NotesStore::load(&data_dir));
        let playlist = Arc::new(Playlist::load(&data_dir));
        let alarms = Arc::new(AlarmsStore::load(&data_dir));
        // Tạo trước các pet: tờ dán nằm dưới pet.
        let image_tx = tx.clone();
        let stickies = Stickies::new(
            &gfx,
            &data_dir,
            Arc::new(move |reference, image| {
                let _ = image_tx.send(Message::StickyImage { reference, image });
                window::wake();
            }),
        )?;
        // Above the notes and below the pets.
        let vitals_panel = VitalsPanel::new(&gfx, data_dir.join(vitals_panel::FILE))?;
        let (vitals_tx, limits_tx, taskbar_tx) = (tx.clone(), tx.clone(), tx.clone());
        let readings = vitals::Readings::new(
            tinyworld_backend::vitals::spawn(move |vitals| {
                let _ = vitals_tx.send(Message::Vitals(vitals));
                window::wake();
            }),
            ai_limits::spawn(move |limits| {
                let _ = limits_tx.send(Message::Limits(limits));
                window::wake();
            }),
            taskbar::spawn(move |taskbar| {
                let _ = taskbar_tx.send(Message::Taskbar(taskbar));
                window::wake();
            }),
        );
        alarm::watch(alarms.clone(), tx.clone(), Message::AlarmsDue);
        let media_tx = tx.clone();
        media::spawn(move |now| {
            let _ = media_tx.send(Message::Media(now));
            window::wake();
        });
        let ambience = Ambience::new(current_settings.clone(), said, tag, ghost);
        let ai_alerts = Alerts::load(data_dir.join(ai_alerts::FILE));
        ai::renew_hooks(current_settings.ai_news);
        // SAFETY: takes plain values and no name.
        let timer = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )?
        };
        let now = Instant::now();
        let mut app = Self {
            hwnd,
            gfx,
            world,
            members: Vec::new(),
            ambience,
            interaction: Interaction::default(),
            step: FixedStep::new(1.0 / FPS, MAX_STEPS),
            blend: StepBlend::default(),
            settings,
            activity,
            weather,
            updater,
            windows,
            overlay,
            storage,
            chat: Arc::new(Chat::default()),
            apps,
            next_task: 1,
            launches: HashMap::new(),
            petdex: Arc::new(Petdex::default()),
            notes,
            playlist,
            alarms,
            stickies,
            sticky_press: None,
            vitals_panel,
            vitals_peek: Peek::default(),
            readings,
            vitals_press: None,
            ai_alerts,
            notes_focus: None,
            work,
            work_focus: None,
            import_target: None,
            data_dir,
            preview: Preview::default(),
            runtime: handle,
            tx,
            rx,
            tray,
            ipc,
            current: screen,
            taskbar_top: None,
            fullscreen: Vec::new(),
            pond,
            tackle,
            look_preview: None,
            look_shown: LookShown::default(),
            showcase: None,
            look_restore: false,
            tray_fishing: false,
            size: current_settings.size,
            resizing: 0,
            loading: 0,
            fps: current_settings.fps,
            smooth_due: now,
            chat_on: current_settings.chat || current_settings.assistant,
            shortcut: Shortcut::new(hwnd),
            restart: false,
            hover_since: None,
            chat_warm_until: None,
            listening: None,
            bed: None,
            actions,
            actions_pet: None,
            actions_left: None,
            actions_hold: false,
            drop_target: None,
            offer: None,
            errand: None,
            file_scene: None,
            errands: 0,
            chat_prefill: None,
            paused: false,
            hidden: false,
            running: false,
            next_frame: now,
            calm_wait: false,
            last_frame: now,
            resting: false,
            cursor: None,
            last_cursor: None,
            saving: false,
            click_through: true,
            held: false,
            last_move: None,
            restoring,
            saved: String::new(),
            next_save: now + SAVE_INTERVAL,
            next_poll: now,
            next_watch: now + WATCH,
            quiet: None,
            quiet_until: None,
            depth: 0,
            depths: HashMap::new(),
            remaps: Vec::new(),
            timer,
            quitting: false,
            last_error: None,
            now_playing: None,
            music: Corner::default(),
            music_at: now,
            focus,
            study: focus::Study::new(now),
            study_corner,
            study_stop,
            study_skip,
            settings_tab: None,
            music_corner,
            meter: media::meter(),
            music_level: 0.0,
            rhythm: Rhythm::default(),
            music_hover: 0.0,
            music_effect: None,
            music_button,
            music_exit,
            music_panel,
            music_input: Default::default(),
            secret_input: Default::default(),
            music_remote,
            music_panel_on: false,
            music_panel_left: None,
            music_volume: None,
            music_volume_asked: None,
            music_drag_song: None,
            music_drag: None,
            music_seek: None,
            music_panel_pin: false,
            music_last: None,
            music_expect: None,
            music_auto_fired: None,
        };
        app.sync_pets(&sprites::resolve_packs(&current_settings.pets))?;
        app.restoring.clear();
        app.saved = serde_json::to_string(&app.world.snapshot())?;
        let windows = app.windows.current();
        app.apply_windows(&windows);
        let report = app.weather.current(current_settings.city.as_ref());
        app.with_ambience(|ambience, ctx| ambience.set_report(ctx, report));
        window::set_unseen(hwnd, current_settings.hide_from_share);
        app.stickies.set_through(current_settings.notes_through);
        window::set_visible(hwnd, true);
        app.sync_stickies();
        app.redraw()?;
        app.wake();
        app.update_shortcut();
        app.tray.set_vitals(current_settings.vitals);
        app.watch_vitals();
        app.set_file_drop(current_settings.file_drop);
        Ok(app)
    }

    fn px(&self) -> f64 {
        self.current.scale_factor
    }

    fn with_ambience<R>(&mut self, f: impl FnOnce(&mut Ambience, &mut ambience::Ctx) -> R) -> R {
        let live = !self.hidden && !self.paused;
        let px = self.px();
        let mut ctx = ambience::Ctx {
            gfx: &self.gfx,
            world: &mut self.world,
            members: &mut self.members,
            live,
            px,
        };
        f(&mut self.ambience, &mut ctx)
    }

    /// Runs until the app quits. `true`: start it again.
    fn run(mut self) -> Result<bool> {
        loop {
            if !pump(&mut self) {
                break;
            }
            // Lỗi vẽ (driver GPU, thiếu bộ nhớ) không làm tắt app: ghi log một lần, lượt sau thử lại.
            if let Err(e) = self.tick() {
                let message = format!("{e:#}");
                if self.last_error.as_deref() != Some(message.as_str()) {
                    log!("Overlay lỗi: {message}");
                    self.last_error = Some(message);
                }
                if crate::gfx::is_device_lost(&e)
                    && let Err(e) = self.recreate_graphics()
                {
                    log!("Không tạo lại được thiết bị GPU: {e:#}");
                }
                self.next_frame = Instant::now() + FRAME;
            }
            if self.quitting {
                // SAFETY: this thread made the window; `WM_DESTROY` ends the loop, so it is not destroyed again.
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
                continue;
            }
            self.sleep();
        }
        self.ipc.quit();
        self.updater.launch_pending();
        Ok(self.restart)
    }

    /// Một lượt của vòng lặp: tin từ luồng khác, chuột, khay, con trỏ, màn hình, vẽ, lưu.
    fn tick(&mut self) -> Result<()> {
        while let Ok(message) = self.rx.try_recv() {
            self.message(message)?;
        }
        for input in window::take_input() {
            self.input(input)?;
        }
        for news in window::take_news() {
            self.ai_told(news);
        }
        for event in drop_target::take_events() {
            self.file_drag(event)?;
        }
        for action in self.tray.take_events() {
            self.tray_action(action)?;
        }
        for remap in std::mem::take(&mut self.remaps) {
            self.interaction.remap(&remap);
        }
        let now = Instant::now();
        self.shortcut.tick(now);
        if self.quiet_until.is_some_and(|until| now >= until) {
            self.set_quiet(None);
        }
        if now >= self.next_poll {
            self.poll_cursor()?;
            self.next_poll = now + if self.overlay.is_visible() { POLL } else { HIDDEN_POLL };
            self.prepare_chat(now);
            self.step_files(now);
            self.update_actions(now);
            self.update_music_panel(now);
            self.update_study_buttons();
            self.update_vitals()?;
            self.check_autoplay();
        }
        if now >= self.next_watch {
            self.next_watch = now + WATCH;
            if let Err(e) = self.refit() {
                log!("Không đặt lại được overlay theo màn hình: {e}");
            }
            // The time until a limit starts again goes on without new readings.
            self.draw_vitals()?;
        }
        if now >= self.ambience.next_due() {
            self.with_ambience(|ambience, ctx| ambience.tick(ctx));
        }
        self.flush_ambience();
        self.step_focus(now);
        self.step_music(now);
        if now >= self.next_save {
            self.next_save = now + SAVE_INTERVAL;
            self.autosave();
        }
        if self.running && Instant::now() >= self.next_frame {
            self.frame()?;
        }
        Ok(())
    }

    /// Ngủ tới việc gần nhất phải làm; có message (chuột, tin từ luồng khác) thì thức sớm.
    fn sleep(&mut self) {
        // Có gì đang chuyển động mà chọn trên 30 fps: vẽ theo nhịp màn hình, ở vị trí nội suy giữa hai bước mô phỏng
        // (`StepBlend`); màn hình làm tươi nhanh hơn nhịp đã chọn thì bỏ bớt lần, trung bình vẫn đúng nhịp. Vẽ 30 fps
        // thì pet đi lại hơi giật, bị ném nhanh thì nhảy cóc từng đoạn dài.
        if self.running && (self.fps == 0 || f64::from(self.fps) > FPS) && self.fast() {
            let start = Instant::now();
            // SAFETY: takes nothing and only waits.
            let flushed = unsafe { DwmFlush() }.is_ok();
            let now = Instant::now();
            if flushed && now - start >= FLUSH_MIN {
                if now + FLUSH_SLACK >= self.smooth_due {
                    let gap = if self.fps == 0 {
                        Duration::ZERO
                    } else {
                        Duration::from_secs(1) / u32::from(self.fps)
                    };
                    // Không hẹn xa hơn một nhịp kể từ lần vẽ này (màn hình nhanh hơn nhịp đã chọn một chút thì vẫn vẽ mọi
                    // lần), cũng không hẹn về trước (vừa đứng yên một lúc thì không vẽ bù).
                    self.smooth_due = (self.smooth_due + gap).clamp(now, now + gap);
                    self.next_frame = now;
                }
                return;
            }
        }
        let mut due = self
            .next_poll
            .min(self.next_watch)
            .min(self.next_save)
            .min(self.ambience.next_due());
        if self.running {
            due = due.min(self.next_frame);
        }
        if let Some(until) = self.quiet_until {
            due = due.min(until);
        }
        let wait = due.saturating_duration_since(Instant::now());
        if wait.is_zero() {
            return;
        }
        let ticks = -((wait.as_nanos() / 100).max(1) as i64);
        // SAFETY: `ticks` outlives the call, there is no function to call back, and the timer is never closed.
        unsafe {
            if SetWaitableTimer(self.timer, &ticks, 0, None, None, false).is_ok() {
                MsgWaitForMultipleObjects(Some(&[self.timer]), false, INFINITE, QS_ALLINPUT);
            } else {
                std::thread::sleep(wait);
            }
        }
    }

    /// Có gì đang chuyển động: con nào không đứng yên (đi, chạy, leo, bay, bị kéo, lảo đảo...) hay con ma đang bay.
    /// Đứng yên, ngồi mép, ngủ thì chỉ đổi frame vài lần mỗi giây (`next_delay`).
    fn fast(&self) -> bool {
        self.ambience.flying()
            || self.world.session.is_some()
            || self.showcase.is_some()
            || self.files_move()
            || (self.world.pets.iter())
                .any(|p| !matches!(p.state(), PetState::Idle | PetState::Perch | PetState::Sleep))
    }

    fn message(&mut self, message: Message) -> Result<()> {
        match message {
            Message::Backend(event) => self.backend(event)?,
            Message::Fullscreen(displays) => {
                self.fullscreen = displays;
                self.apply_fullscreen();
            }
            Message::Ui(message) => self.ui(message)?,
            Message::Resized { generation, views } => self.resized(generation, views)?,
            Message::PetsLoaded {
                generation,
                packs,
                loaded,
                reload,
            } => {
                self.pets_loaded(generation, &packs, loaded, reload.as_deref())?;
            }
            Message::UserPetsChanged { reload } => self.user_pets_changed(reload.as_deref()),
            Message::IconLocated { task, spot } => self.icon_located(task, spot),
            Message::TaskSaid(reply) => self.say_and_hop(&reply),
            Message::AutoNext(title) => self.auto_next(&title),
            Message::EventSaid(reply) => {
                if !self.world.quiet {
                    self.say_and_hop(&reply);
                }
            }
            Message::Media(now) => {
                self.learn_title(now.as_ref());
                if self.music_auto_fired.as_deref() != now.as_ref().map(|n| n.title.as_str()) {
                    self.music_auto_fired = None;
                }
                if now.is_none() {
                    self.music_last = self.now_playing.take().map(|last| (last, Instant::now()));
                }
                self.now_playing = now;
            }
            Message::Vitals(vitals) => self.vitals_read(vitals)?,
            Message::Limits(limits) => self.limits_read(limits)?,
            Message::Taskbar(taskbar) => self.taskbar_read(taskbar)?,
            Message::MusicVolume(app, level) => {
                // Đang kéo thanh âm lượng thì giữ chỗ núm theo con trỏ, không nhảy về số đọc được.
                if self.music_drag != Some(MusicPart::Volume) {
                    self.music_volume = Some((app, level));
                    self.redraw_soon();
                }
            }
            Message::Screenshot(shot) => self.screenshot_saved(shot),
            Message::AlarmsDue(due) => self.alarms_due(due),
            Message::NotesSaved => self.sync_stickies(),
            Message::StickyImage { reference, image } => {
                if self.stickies.image_loaded(reference, image) {
                    self.redraw_soon();
                }
            }
            Message::Files(number, told) => self.files_told(number, told),
            Message::Quit => self.request_quit(),
            Message::Restart => {
                self.restart = true;
                self.request_quit();
            }
        }
        Ok(())
    }

    fn backend(&mut self, event: Event) -> Result<()> {
        if !event.overlay_only() {
            self.ipc.event(event.name(), event.payload(), None);
        }
        match event {
            Event::WindowsChanged(list) => self.apply_windows(&list),
            Event::WeatherChanged(report) => self.with_ambience(|ambience, ctx| ambience.set_report(ctx, report)),
            Event::WeatherFailed(failure) => self.with_ambience(|ambience, ctx| ambience.fail(ctx, failure)),
            Event::ActivityChanged(busy) => self.world.busy = busy,
            Event::Reminder(reminder) => {
                self.check_bed();
                let bedtime = reminder == activity::Reminder::Bedtime;
                if bedtime {
                    self.start_bed();
                }
                // Bedtime waits until the overlay is back; the other reminders are dropped.
                if bedtime || (!self.hidden && !self.paused) {
                    self.ambience.remind(&mut self.world, reminder);
                    self.follow_bed();
                }
            }
            Event::UpdateAvailable(info) => self.ambience.announce_update(&self.world, &info.version),
            Event::UpdateProgress(_) => {}
            Event::Work(news) => self.work_read(news),
        }
        self.flush_ambience();
        Ok(())
    }

    /// Báo Cài đặt thứ đang xem thử, chạy lại vòng lặp nếu ambience có gì đổi.
    fn flush_ambience(&mut self) {
        if let Some(state) = self.ambience.take_report() {
            self.ipc.event(
                tinyworld_backend::events::PREVIEW_CHANGED,
                json!(state),
                Some("settings"),
            );
            self.preview.set(state);
        }
        if self.ambience.take_wake() {
            self.wake();
        }
    }

    fn ui(&mut self, message: ipc::Message) -> Result<()> {
        match message {
            ipc::Message::Connected(writer) => self.ipc.connected(writer),
            ipc::Message::Disconnected => {
                self.ipc.disconnected();
                self.chat_closed();
            }
            ipc::Message::ChatClosed => self.chat_closed(),
            ipc::Message::Call { id, name, args, writer } => self.call(id, &name, args, writer)?,
        }
        Ok(())
    }

    // Mô phỏng và vẽ.

    /// Chạy lại vòng lặp; đang chờ lâu lúc cả nhóm đứng yên mà có chuyện (click, cửa sổ đổi) thì vẽ ngay lần sau.
    fn wake(&mut self) {
        if self.hidden || self.paused {
            return;
        }
        if self.running {
            if self.calm_wait {
                self.next_frame = Instant::now();
                self.calm_wait = false;
            }
            return;
        }
        self.running = true;
        self.set_resting(false);
        self.last_frame = Instant::now();
        self.next_frame = self.last_frame;
    }

    fn set_resting(&mut self, resting: bool) {
        if resting == self.resting {
            return;
        }
        self.resting = resting;
        // Luồng theo dõi cửa sổ đổi cách theo dõi (pet ngủ thì chỉ cần taskbar); thức dậy thì đọc lại ngay.
        if self.overlay.set_resting(resting) {
            window_list::refresh();
        }
    }

    fn frame(&mut self) -> Result<()> {
        if self.hidden || self.paused {
            self.running = false;
            return Ok(());
        }
        let now = Instant::now();
        let elapsed = (now - self.last_frame).as_secs_f64();
        self.last_frame = now;
        let (minute, weather) = self.ambience.pond_now();
        self.world.fish_env.hour = pond_hour(minute);
        self.world.fish_env.weather = weather;
        for _ in 0..self.step.advance(elapsed) {
            let from = self.positions();
            self.world.step(self.step.dt);
            let to = self.positions();
            self.blend.record(&from, &to);
        }
        self.fish_events();
        self.complete_icon_tasks();
        self.sync_tray_fishing();
        if self.look_preview.is_some_and(|until| now >= until) {
            self.look_preview = None;
            self.look_restore = true;
            self.look_shown = LookShown::default();
            self.ipc.event(
                tinyworld_backend::events::TACKLE_CHANGED,
                self.tackle(),
                Some("settings"),
            );
        }
        self.step_showcase(elapsed);
        let ms = now_ms();
        self.with_ambience(|ambience, ctx| ambience.act(ctx, ms))?;
        self.follow_bed();
        // Có con đang đi hoặc bay ra khỏi mép giáp màn hình khác: overlay sang bên đó, cả nhóm theo sang.
        let bounds = self.world.bounds();
        if let Some(leaving) = self.world.pets.iter().find_map(|p| p.leaving(&bounds)) {
            self.move_overlay(leaving)?;
        }
        self.redraw()?;
        self.flush_ambience();
        // Cả nhóm ngủ thì dừng hẳn vòng lặp (trừ lúc con ma còn đang bay, ao để ngắm hay góc học còn hiện); click hoặc kéo sẽ
        // chạy lại.
        let still = !self.ambience.flying() && self.showcase.is_none() && self.study.fade <= 0.0;
        if self.world.resting() && still {
            self.running = false;
            self.set_resting(true);
            return Ok(());
        }
        let delay = self.next_delay();
        self.calm_wait = delay > FRAME;
        self.next_frame = now + delay;
        Ok(())
    }

    /// Cả nhóm đứng yên thì chờ tới lúc có con đổi frame; có con đi lại thì vẽ 30 lần mỗi giây (chọn nhịp cao hơn thì
    /// `sleep` vẽ sớm hơn, theo nhịp màn hình).
    fn next_delay(&self) -> Duration {
        if self.world.session.is_some() || self.showcase.is_some() {
            return FRAME;
        }
        // Đang mưa, tuyết quanh pet hay con ma đang bay thì vẽ đủ nhịp của hiệu ứng.
        let mut wait = self.ambience.frame_ms(&self.members) / 1000.0;
        if self.music.visible() {
            wait = wait.min(if self.music_panel.scrolling() {
                MARQUEE_FRAME
            } else {
                MUSIC_FRAME
            });
        }
        if self.study.fade > 0.0 {
            let fading = self.study.fade < 1.0 || (0.01..0.99).contains(&self.study.hover);
            wait = wait.min(if fading { MUSIC_FRAME } else { STUDY_FRAME });
        }
        if self.errand.as_ref().is_some_and(files::Errand::works) {
            wait = wait.min(files::PACE);
        }
        let pace = self.world.pace();
        for member in &self.members {
            let Some(i) = self.world.index_of(member.uid) else {
                continue;
            };
            let pet = &self.world.pets[i];
            if !matches!(pet.state(), PetState::Idle | PetState::Perch | PetState::Sleep) {
                return FRAME;
            }
            wait = wait.min(member.view.next_frame_in(pet, pace));
        }
        Duration::from_secs_f64(wait.clamp(FRAME.as_secs_f64(), CALM_MAX.as_secs_f64()))
    }

    /// Vẽ lại cả nhóm; con đổi frame, bị cửa sổ che, hoặc đi dưới con trỏ đứng yên thì cũng tính lại click-through.
    fn redraw(&mut self) -> Result<()> {
        let ms = now_ms();
        let bounds = self.world.bounds();
        let pace = self.world.pace();
        let alpha = self.step.alpha();
        // Vẽ trễ mô phỏng một bước, nội suy theo `alpha` (`StepBlend`).
        let lag = (1.0 - alpha) * self.step.dt;
        let music_view = self.music_view(ms / 1000.0);
        let study_view = self.study_view(ms / 1000.0);
        let bobs: Vec<f64> = self
            .members
            .iter()
            .map(|m| self.music_bob(m.uid, ms / 1000.0))
            .collect();
        for (member, bob) in self.members.iter_mut().zip(bobs) {
            let Some(i) = self.world.index_of(member.uid) else {
                continue;
            };
            let pet = &self.world.pets[i];
            let occluders = self.world.occluders(i);
            let mut at = self.blend.at(member.uid, Point { x: pet.x, y: pet.y }, alpha);
            at.y -= bob;
            member.view.update(&self.gfx, pet, &bounds, &occluders, at, lag, pace)?;
        }
        self.music_corner.update(&self.gfx, music_view.as_ref(), self.px())?;
        self.study_corner.update(&self.gfx, study_view.as_ref(), self.px())?;
        let button_at = music_view.as_ref().and_then(|_| self.music_button_at());
        self.music_button
            .place(&self.gfx, button_at, self.music_panel_on, self.px())?;
        let exit_at = music_view.as_ref().and_then(|_| self.music_exit_at());
        self.music_exit.place(&self.gfx, exit_at, false, self.px())?;
        let (stop_at, skip_at) = self.study_buttons_at();
        self.study_stop.place(&self.gfx, stop_at, false, self.px())?;
        self.study_skip.place(&self.gfx, skip_at, false, self.px())?;
        let panel = match (&music_view, self.music_panel_on) {
            (Some(view), true) => self.music_state().map(|state| {
                let at = music_panel::spot(view.area.left, view.area.right, music_corner::roof(&view.area), &bounds);
                (state, at)
            }),
            _ => None,
        };
        let rows = if self.music_panel.list_open() {
            self.music_rows()
        } else {
            Vec::new()
        };
        let placed = panel.as_ref().map(|(state, at)| (state, *at));
        self.music_panel.set_editing(self.music_input.focused());
        self.music_panel.set_autoplay(self.ambience.music_autoplay());
        self.music_panel
            .place(&self.gfx, placed, &rows, &bounds, ms / 1000.0, self.px())?;
        if let Some(origin) = self.music_input_origin() {
            self.music_input.place(music_panel::link_area(origin), self.px());
        } else {
            self.music_input.close();
        }
        // Ao thật đang câu, không thì ao để ngắm (xem thử kiểu cần, kiểu hồ), không thì ao thật đang mờ dần.
        let session = (self.world.session.as_ref().filter(|s| s.phase != Phase::End))
            .or(self.showcase.as_ref())
            .or(self.world.session.as_ref());
        // Thời tiết kỳ ảo là đột biến của ao: nước đổi màu, hiệu ứng riêng.
        let (minute, weather) = self.ambience.pond_now();
        let mutation = weather.and_then(PondWeather::mutation);
        let light = pond_light(minute);
        let sky = pond::PondSky {
            light,
            mutation,
            weather,
        };
        self.pond.update(&self.gfx, session, ms / 1000.0, sky, self.px())?;
        self.ambience.untagged = self.actions_pet.or(self.files_pet());
        self.with_ambience(|ambience, ctx| ambience.place(ctx, ms))?;
        let actions_at = self.actions_pet.and_then(|uid| {
            self.world.index_of(uid)?;
            self.members.iter().find(|m| m.uid == uid)?.view.body()
        });
        let px = self.px();
        self.stickies.place(&self.gfx, &bounds, px)?;
        self.place_vitals()?;
        self.actions.place(&self.gfx, actions_at, &bounds, px)?;
        self.place_files()?;
        self.gfx.commit()?;
        self.refresh_click_through();
        Ok(())
    }

    /// Hàng nút vừa hiện, ẩn hay đổi nút sáng: vẽ lại ở lượt sau kể cả khi cả nhóm đang đứng yên.
    fn redraw_soon(&mut self) {
        self.wake();
        self.next_frame = Instant::now();
    }

    // Khay.

    fn tray_action(&mut self, action: tray::Action) -> Result<()> {
        match action {
            tray::Action::Pause => {
                let paused = self.overlay.toggle_paused();
                self.tray.set_paused(paused);
                self.set_paused(paused);
            }
            tray::Action::Quiet(index) => {
                // Đang bật đúng lựa chọn đó thì tắt, không thì bật nó (tính giờ lại từ đầu).
                self.set_quiet((self.quiet != Some(index)).then_some(index));
            }
            tray::Action::Fishing => {
                self.toggle_fishing();
            }
            tray::Action::Focus => {
                if self.focus.timer().is_some() {
                    self.stop_focus();
                } else {
                    self.start_focus();
                }
            }
            tray::Action::Vitals => self.toggle_vitals(),
            tray::Action::Toggle => {
                self.overlay.set_user_hidden(!self.overlay.is_user_hidden());
                self.apply_visibility();
            }
            tray::Action::Settings => self.open_settings(),
            tray::Action::Quit => self.request_quit(),
            // Bấm icon khay thì đã dựng sẵn Cài đặt (`Launcher`); menu đóng mà không chọn Cài đặt… thì thôi. Đã chọn
            // thì `open_settings` đã lấy cửa sổ dựng sẵn, `cool` không làm gì.
            tray::Action::Closed => self.ipc.cool(ipc::SETTINGS),
        }
        Ok(())
    }

    /// Tạm dừng: pet đứng yên và chuột đi xuyên qua pet, bỏ tạm dừng thì sống tiếp.
    fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if paused {
            self.cancel_interaction();
            self.shut_boxes(None);
        }
        self.refresh_click_through();
        if !paused {
            self.wake();
        }
    }

    /// Im lặng theo lựa chọn `choice` (`None` là tắt): đánh dấu menu, báo ambience, hẹn giờ tự tắt.
    fn set_quiet(&mut self, choice: Option<usize>) {
        self.quiet = choice;
        if choice.is_some() {
            self.ambience.drop_ai_news();
        }
        self.quiet_until = choice.and_then(|i| tray::QUIET[i].1).map(|d| Instant::now() + d);
        self.tray.set_quiet(choice);
        self.apply_quiet();
    }

    /// The pets are quiet when the tray says so and while the user works in a focus session.
    fn apply_quiet(&mut self) {
        let quiet = self.quiet.is_some() || self.focus_working();
        if quiet != self.world.quiet {
            self.ambience.set_quiet(&mut self.world, quiet);
        }
        self.flush_ambience();
    }

    /// Tray bấm Thoát: lưu trạng thái rồi thoát.
    fn request_quit(&mut self) {
        self.save_now();
        self.quitting = true;
    }

    /// Writes what is only saved now and then: the pets' positions and the screen time.
    pub(crate) fn save_now(&mut self) {
        self.autosave();
        self.activity.flush();
    }

    /// Lưu world.json nếu có gì đổi từ lần lưu trước.
    fn autosave(&mut self) {
        let snapshot = self.world.snapshot();
        let Ok(json) = serde_json::to_string(&snapshot) else {
            return;
        };
        if json == self.saved {
            return;
        }
        match serde_json::to_value(&snapshot)
            .map_err(|e| e.to_string())
            .and_then(|v| self.storage.save(&v).map_err(|e| e.message))
        {
            // Lần sau thử lại.
            Err(e) => log!("Không lưu được trạng thái pet: {e}"),
            Ok(()) => self.saved = json,
        }
    }

    fn redraw_logged(&mut self) {
        if let Err(e) = self.redraw() {
            log!("Không vẽ được overlay: {e}");
        }
    }

    // Command của cửa sổ giao diện.    // Command của cửa sổ giao diện.

    fn call(&mut self, id: u64, name: &str, args: Value, writer: Writer) -> Result<()> {
        crate::commands::call(self, id, name, args, writer);
        Ok(())
    }

    pub(crate) fn services(&self) -> crate::commands::Services {
        crate::commands::Services {
            settings: self.settings.clone(),
            weather: self.weather.clone(),
            activity: self.activity.clone(),
            updater: self.updater.clone(),
            chat: self.chat.clone(),
            petdex: self.petdex.clone(),
            notes: self.notes.clone(),
            work: self.work.clone(),
            data_dir: self.data_dir.clone(),
            runtime: self.runtime.clone(),
            tx: self.tx.clone(),
        }
    }

    pub(crate) fn settings_snapshot(&self) -> Settings {
        self.settings.get()
    }
}

/// Pet sống trong vùng làm việc; mặt đất là mép dưới, tức là mép trên taskbar. Taskbar tự ẩn đang trồi lên
/// (`taskbar_top`) thì mặt đất là mép trên của nó.
fn bounds_of(screen: &ScreenInfo, taskbar_top: Option<f64>) -> Bounds {
    let Rect { x, y, width, height } = screen.work_area;
    let floor = taskbar_top.map_or(y + height, |top| (y + height).min(top));
    Bounds {
        left: x,
        right: x + width,
        top: y,
        floor,
    }
}

/// Xử lý hết message đang chờ. `false` khi app phải thoát.
fn pump(app: &mut App) -> bool {
    let mut msg = MSG::default();
    // SAFETY: the message loop of this thread; `msg` has room for one message and is filled in before it is used.
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                return false;
            }
            if let Some(text) = app.music_input.handle(&msg) {
                app.add_track(&text);
                continue;
            }
            if let Some(text) = app.secret_input.handle(&msg) {
                app.send_secret(text);
                continue;
            }
            DispatchMessageW(&msg);
        }
    }
    true
}
