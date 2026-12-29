//! User settings: the types sent to the UI and saved to disk, their defaults and valid ranges.
//! `tinyworld-backend` reads and writes `settings.json`. "Start with Windows" lives in the registry instead.

use crate::i18n::{Lang, Language};
use serde::{Deserialize, Serialize};

const SIZE_RANGE: (f64, f64) = (0.5, 2.0);
const SPEED_RANGE: (f64, f64) = (0.5, 2.0);
/// Nhịp vẽ chọn được, trừ 0 (theo màn hình): thấp nhất là nhịp mô phỏng.
const FPS_RANGE: (u16, u16) = (30, 240);
const PET_ID_MAX_LEN: usize = 64;
/// Số nhân vật tối đa cùng sống trên màn hình, khớp `MAX_PETS` trong packages/core.
pub const MAX_PETS: usize = 3;
const CITY_NAME_MAX_LEN: usize = 120;
const TIMEZONE_MAX_LEN: usize = 64;
/// Tối đa chừng này sự kiện trong lịch; tên, câu nói dài tối đa chừng này ký tự; kéo dài 1–10 ngày.
const MAX_OCCASIONS: usize = 30;
const STAMP_MAX_LEN: usize = 60;
const OCCASION_NAME_MAX_LEN: usize = 40;
const OCCASION_MESSAGE_MAX_LEN: usize = 80;
const OCCASION_DAYS: (u8, u8) = (1, 10);
const PRESET_MAX_LEN: usize = 24;
/// Nhắc nghỉ sau chừng này phút ngồi liền (mặc định 50).
const BREAK_MINUTES: (u16, u16) = (15, 120);
/// Nhắc uống nước sau chừng này phút ngồi máy (mặc định 60).
const WATER_MINUTES: (u16, u16) = (20, 180);
/// Phút trong ngày, 0–1439.
const MINUTES_PER_DAY: u16 = 24 * 60;

/// Thành phố người dùng chọn để lấy thời tiết thật (weather.rs), khớp `City` trong packages/core. Chỉ
/// lưu tên, toạ độ và múi giờ.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct City {
    /// Tên để hiện, ví dụ "Hà Nội, Việt Nam".
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    /// Múi giờ IANA, ví dụ "Asia/Ho_Chi_Minh": giờ của pet (ngày/đêm, sự kiện, bấm đúp) theo múi giờ này.
    /// `None` là giờ máy.
    #[serde(default)]
    pub timezone: Option<String>,
}

impl City {
    fn is_valid(&self) -> bool {
        let name = self.name.trim();
        !name.is_empty()
            && name.chars().count() <= CITY_NAME_MAX_LEN
            && self.latitude.is_finite()
            && self.longitude.is_finite()
            && (-90.0..=90.0).contains(&self.latitude)
            && (-180.0..=180.0).contains(&self.longitude)
    }
}

/// Tên múi giờ IANA: chữ, số, `/`, `_`, `+`, `-`.
fn is_timezone(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= TIMEZONE_MAX_LEN
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '+' | '-'))
}

/// Một dịp trong lịch sự kiện (Tết, Noel, sinh nhật...), khớp `Occasion` trong packages/core. Lặp lại
/// mỗi năm vào ngày `day/month` (dương lịch, hoặc âm lịch Việt Nam nếu `lunar`) trong `days` ngày.
/// File của bản cũ còn trường `hat` (mũ, đã bỏ) thì bỏ qua lúc đọc, lần lưu sau không ghi nữa.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Occasion {
    pub name: String,
    pub day: u8,
    pub month: u8,
    #[serde(default)]
    pub lunar: bool,
    #[serde(default = "one_day")]
    pub days: u8,
    /// Câu một con nói (mỗi ngày một lần) trong dịp đó; rỗng là không nói.
    #[serde(default)]
    pub message: String,
    #[serde(default = "enabled")]
    pub enabled: bool,
    /// Dịp có sẵn (`presets`) mà người dùng chưa sửa tên hay câu nói: tên và câu hiện theo ngôn ngữ đang
    /// dùng (mục `occasions` trong file chữ), `name`/`message` giữ bản tiếng Việt. Sửa rồi thì bỏ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}

fn one_day() -> u8 {
    1
}

fn enabled() -> bool {
    true
}

impl Occasion {
    fn new(name: &str, day: u8, month: u8, lunar: bool, days: u8, message: &str) -> Self {
        Self {
            name: name.into(),
            day,
            month,
            lunar,
            days,
            message: message.into(),
            enabled: true,
            preset: None,
        }
    }

    /// Ngày lễ Việt Nam có sẵn trong lịch lúc mới cài; người dùng tắt, sửa, xoá hay thêm dịp riêng được. Tên
    /// và câu nói lấy ở mục `occasions.<preset>` của file chữ: lưu bản tiếng Việt (như các bản trước), hiện
    /// theo ngôn ngữ đang dùng.
    pub fn presets() -> Vec<Self> {
        [
            ("tet", 1, 1, true, 5),
            ("new-year", 1, 1, false, 1),
            ("hung-kings", 10, 3, true, 1),
            ("reunification", 30, 4, false, 1),
            ("labour", 1, 5, false, 1),
            ("national-day", 2, 9, false, 1),
            ("mid-autumn", 15, 8, true, 1),
            ("christmas", 24, 12, false, 2),
        ]
        .into_iter()
        .map(|(id, day, month, lunar, days)| {
            let name = Lang::Vi.t(&format!("occasions.{id}.name"));
            let message = Lang::Vi.t(&format!("occasions.{id}.message"));
            Self {
                preset: Some(id.into()),
                ..Self::new(&name, day, month, lunar, days, &message)
            }
        })
        .collect()
    }

    /// Mã dịp có sẵn: giữ nếu hợp lệ; file của bản trước chưa có mã thì nhận ra dịp có sẵn chưa sửa (đúng tên,
    /// câu nói, ngày) để dịp đó cũng đổi theo ngôn ngữ.
    fn preset_id(&self) -> Option<String> {
        if let Some(id) = &self.preset {
            let valid =
                !id.is_empty() && id.len() <= PRESET_MAX_LEN && id.chars().all(|c| c.is_ascii_lowercase() || c == '-');
            return valid.then(|| id.clone());
        }
        Self::presets()
            .into_iter()
            .find(|p| {
                (p.name.as_str(), p.message.as_str(), p.day, p.month, p.lunar)
                    == (
                        self.name.as_str(),
                        self.message.as_str(),
                        self.day,
                        self.month,
                        self.lunar,
                    )
            })
            .and_then(|p| p.preset)
    }

    /// Ngày có thật (âm lịch tối đa 30 ngày), tên không rỗng; cắt bớt chữ quá dài, kẹp số ngày kéo dài.
    /// Sai hẳn thì bỏ.
    fn sanitized(self) -> Option<Self> {
        let name: String = self.name.trim().chars().take(OCCASION_NAME_MAX_LEN).collect();
        let max_day = if self.lunar {
            30
        } else {
            match self.month {
                2 => 29,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            }
        };
        let valid = !name.is_empty() && (1..=12).contains(&self.month) && (1..=max_day).contains(&self.day);
        valid.then(|| Self {
            preset: self.preset_id(),
            name,
            message: self.message.trim().chars().take(OCCASION_MESSAGE_MAX_LEN).collect(),
            days: self.days.clamp(OCCASION_DAYS.0, OCCASION_DAYS.1),
            ..self
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MusicIntensity {
    #[default]
    Low,
    High,
    #[serde(other)]
    Medium,
}

/// Hệ số tốc độ bay, lưu cùng lựa chọn hiệu ứng nhạc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum FlightSpeed {
    #[serde(rename = "0.5")]
    Half,
    #[serde(rename = "1.5")]
    Fast,
    #[serde(rename = "2")]
    Double,
    #[default]
    #[serde(rename = "1", other)]
    Normal,
}

impl FlightSpeed {
    pub fn factor(self) -> f64 {
        match self {
            Self::Half => 0.5,
            Self::Normal => 1.0,
            Self::Fast => 1.5,
            Self::Double => 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicEffects {
    pub notes: bool,
    pub bars: bool,
    pub lights: bool,
    pub waves: bool,
    pub hearts: bool,
    pub stars: bool,
    pub speed: FlightSpeed,
    pub intensity: MusicIntensity,
}

impl Default for MusicEffects {
    fn default() -> Self {
        Self {
            notes: true,
            bars: false,
            lights: true,
            waves: false,
            hearts: false,
            stars: false,
            speed: FlightSpeed::Normal,
            intensity: MusicIntensity::Low,
        }
    }
}

/// Góc nghe nhạc nằm bên nào, khớp `MusicSide` trong packages/core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MusicSide {
    /// Mỗi lần mở bốc một bên (góc câu cá đang dùng thì bên phải).
    #[default]
    Auto,
    Left,
    Right,
}

impl MusicSide {
    /// -1 trái, 1 phải, 0 ngẫu nhiên.
    pub fn facing(self) -> i8 {
        match self {
            Self::Auto => 0,
            Self::Left => -1,
            Self::Right => 1,
        }
    }
}

impl<'de> Deserialize<'de> for MusicSide {
    /// Giá trị lạ thì về mặc định, không làm hỏng cả file cài đặt.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(deserializer)?.as_str() {
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Auto,
        })
    }
}

/// When the music corner opens, matching `MusicShow` in packages/core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MusicShow {
    /// Only from the music button beside a pet.
    #[default]
    Call,
    /// Also by itself once music has played for a while.
    Auto,
}

impl<'de> Deserialize<'de> for MusicShow {
    /// An unknown value falls back to the default instead of failing the whole settings file.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(deserializer)?.as_str() {
            "auto" => Self::Auto,
            _ => Self::Call,
        })
    }
}

/// One value on the strip with the load of the computer, in the order they stand there; matches `VitalsItem` in
/// packages/core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VitalsItem {
    Cpu,
    Ram,
    Gpu,
    /// Temperature of the graphics card.
    Heat,
    Vram,
    Fps,
    Network,
    /// What is left of the plan of Claude Code.
    Claude,
    Codex,
    Antigravity,
    /// The open tasks of the work site.
    Work,
}

impl VitalsItem {
    const FIRST: [Self; 7] = [
        Self::Cpu,
        Self::Ram,
        Self::Gpu,
        Self::Fps,
        Self::Claude,
        Self::Codex,
        Self::Antigravity,
    ];

    /// About the computer.
    pub fn is_machine(self) -> bool {
        self < Self::Claude
    }

    /// What is left of the plan of a tool.
    pub fn is_limit(self) -> bool {
        !self.is_machine() && self != Self::Work
    }
}

/// How the values stand; matches `VitalsLayout` in packages/core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VitalsLayout {
    #[default]
    Line,
    Column,
}

/// Where the strip stands; matches `VitalsPlace` in packages/core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VitalsPlace {
    /// In the free room of the taskbar, where it covers nothing. Without such room it stands at the top right.
    #[default]
    Taskbar,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    /// Where the user dragged it.
    Custom,
}

/// Background of the strip; matches `VitalsBack` in packages/core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VitalsBack {
    Clear,
    #[default]
    Soft,
    Solid,
}

/// An unknown value falls back to the default instead of failing the whole settings file.
fn or_default<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned + Default>(
    deserializer: D,
) -> Result<T, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Leaves out the items this version does not know.
fn read_vitals_items<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Vec<VitalsItem>, D::Error> {
    let values: Vec<serde_json::Value> = or_default(deserializer)?;
    Ok(values
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

/// Shortcut that opens the Tasks box from any app, written as "Ctrl+Alt+K". The same rules as `readShortcut` in
/// apps/desktop keep out keys that other apps need, such as Ctrl+C.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuickKey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Virtual-key code: Space, a letter, a digit or F1 to F12.
    pub code: u8,
}

const VK_SPACE: u8 = 0x20;
const VK_F1: u8 = 0x70;

impl QuickKey {
    pub const DEFAULT: Self = Self {
        ctrl: false,
        alt: true,
        shift: false,
        win: false,
        code: VK_SPACE,
    };

    fn parse(text: &str) -> Option<Self> {
        let (modifiers, key) = text.rsplit_once('+')?;
        let code = match key.as_bytes() {
            b"Space" => VK_SPACE,
            [c] if c.is_ascii_uppercase() || c.is_ascii_digit() => *c,
            [b'F', ..] => {
                let n: u8 = key[1..].parse().ok()?;
                (1..=12).contains(&n).then(|| VK_F1 + n - 1)?
            }
            _ => return None,
        };
        let mut out = Self {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            code,
        };
        for modifier in modifiers.split('+') {
            let held = match modifier {
                "Ctrl" => &mut out.ctrl,
                "Alt" => &mut out.alt,
                "Shift" => &mut out.shift,
                "Win" => &mut out.win,
                _ => return None,
            };
            if std::mem::replace(held, true) {
                return None;
            }
        }
        let only = |held: bool| held && [out.ctrl, out.alt, out.shift, out.win].iter().filter(|h| **h).count() == 1;
        let common = (only(out.ctrl) && code.is_ascii_alphanumeric() && code < VK_F1) || (only(out.alt) && key == "F4");
        ((out.ctrl || out.alt || out.win) && !common).then_some(out)
    }
}

impl std::fmt::Display for QuickKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (held, name) in [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
            (self.win, "Win"),
        ] {
            if held {
                write!(f, "{name}+")?;
            }
        }
        match self.code {
            VK_SPACE => write!(f, "Space"),
            code if code >= VK_F1 => write!(f, "F{}", code - VK_F1 + 1),
            code => write!(f, "{}", char::from(code)),
        }
    }
}

impl Serialize for QuickKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// `null` turns the shortcut off. Anything unknown falls back to the default instead of rejecting the whole file.
fn read_quick_key<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<QuickKey>, D::Error> {
    let text = Option::<String>::deserialize(deserializer)?;
    Ok(text.map(|text| QuickKey::parse(&text).unwrap_or(QuickKey::DEFAULT)))
}

/// How a task opens a website or app; matches `OpenMode` in packages/core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenMode {
    /// Opens right away and the pet hops in place.
    #[default]
    Fast,
    /// The pet first runs or jumps to the icon on the desktop or taskbar.
    Walk,
}

impl<'de> Deserialize<'de> for OpenMode {
    /// Unknown values fall back to the default instead of rejecting the whole settings file.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match String::deserialize(deserializer)?.as_str() {
            "walk" => Self::Walk,
            _ => Self::Fast,
        })
    }
}

/// Khớp `Settings` trong packages/core.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Cỡ nhân vật so với cỡ gốc của sprite pack (`scale` trong pet.json).
    pub size: f64,
    /// Hệ số tốc độ đi/chạy.
    pub speed: f64,
    /// Nhịp vẽ lúc có con chuyển động (đi, chạy, bay, bị kéo...), 0 là theo nhịp màn hình. Đứng yên, ngủ thì vẫn chỉ vẽ
    /// lúc đổi frame.
    pub fps: u16,
    /// Các nhân vật đang hiện (tối đa `MAX_PETS`, không trùng), theo thứ tự chọn: tên thư mục sprite
    /// pack trong `assets/sprites/`. Rỗng là nhân vật mặc định (`c-boggo`). Pack không còn trong bản build thì overlay tự
    /// bỏ qua, nên ở đây chỉ kiểm tra dạng tên.
    pub pets: Vec<String>,
    /// Bản cũ chỉ có một nhân vật: đọc vào `pets` khi `pets` rỗng (`sanitized`). Vẫn ghi ra (con đầu tiên)
    /// để mở lại bản cũ không bị mất nhân vật đã chọn.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pet: Option<String>,
    /// Thành phố để lấy thời tiết thật; `None` là thời tiết giả lập, không gọi mạng.
    pub city: Option<City>,
    /// Hiệu ứng thời tiết quanh pet (nắng, mây, sao, mưa, tuyết, sương mù, sấm, cánh hoa; nóng, lạnh).
    pub weather: bool,
    /// Nhãn nhiệt độ cạnh pet (cần chọn thành phố).
    pub temperature_tag: bool,
    /// Pet nói câu cho vui (chào nhau, thời tiết).
    pub chatter: bool,
    /// Lịch sự kiện: đúng dịp thì một con nói câu của dịp đó.
    pub events: bool,
    /// Các dịp trong lịch sự kiện (mặc định: ngày lễ Việt Nam, `Occasion::presets`).
    pub occasions: Vec<Occasion>,
    /// Sự kiện hiếm: ma bay qua lúc 2 giờ sáng.
    pub ghost: bool,
    /// Góc câu cá: thỉnh thoảng pet ra góc trái mặt đất ngồi câu, cá câu được ghi vào sổ cá.
    pub fishing: bool,
    /// Music corner: a small room on the ground where a pet sits and listens to what is playing.
    pub music_corner: bool,
    /// When the corner opens while it is on.
    pub music_show: MusicShow,
    /// Góc nghe nhạc ở mép trái, mép phải hay ngẫu nhiên.
    pub music_side: MusicSide,
    pub music_effects: MusicEffects,
    /// Tự phát tiếp: bài trên trình duyệt sắp hết thì mở danh sách nhạc (nút trên thẻ danh sách, `playlist::ending`).
    pub music_autoplay: bool,
    /// Phase 5, mặc định tắt hết. Đếm giờ ngồi máy theo ngày (`stats.json`, activity.rs).
    pub screen_time: bool,
    /// Ngồi liền `break_minutes` phút thì pet nhắc nghỉ.
    pub break_reminder: bool,
    pub break_minutes: u16,
    /// Cứ ngồi máy đủ `water_minutes` phút thì pet nhắc uống nước.
    pub water_reminder: bool,
    pub water_minutes: u16,
    /// At `bedtime` (minute of the day, local time) a pet says so once and they all go to sleep.
    pub bedtime_reminder: bool,
    pub bedtime: u16,
    /// Bấm Ctrl+S dồn dập thì pet kêu. Chỉ đọc thêm phím S lúc đang giữ Ctrl.
    pub save_spam: bool,
    /// Phase 6, mặc định tắt: click chuột phải vào pet để chat (gửi câu hỏi tới Gemini, chat.rs).
    pub chat: bool,
    /// Mặc định bật: tab Giao việc trong khung chat, gõ lệnh mở trang web, ứng dụng, chỉnh âm lượng, nhạc... (assistant.rs).
    pub assistant: bool,
    /// How tasks open websites and apps: right away, or after the pet runs to the icon.
    pub open_mode: OpenMode,
    /// Shortcut for the Tasks box while `assistant` is on; `None` is off.
    #[serde(deserialize_with = "read_quick_key")]
    pub quick_key: Option<QuickKey>,
    /// Strip on the screen with the load of the computer and the limits of the AI tools. The tasks among `vitals_items`
    /// stand there also without them.
    pub vitals: bool,
    #[serde(deserialize_with = "read_vitals_items")]
    pub vitals_items: Vec<VitalsItem>,
    #[serde(deserialize_with = "or_default")]
    pub vitals_layout: VitalsLayout,
    #[serde(deserialize_with = "or_default")]
    pub vitals_place: VitalsPlace,
    #[serde(deserialize_with = "or_default")]
    pub vitals_back: VitalsBack,
    /// A pet tells when Claude Code or Codex is done or waits for the user. Turning it on adds hooks to their settings.
    pub ai_news: bool,
    /// A pet tells when a limit of an AI tool is almost used up, and when it starts again.
    pub ai_limit_news: bool,
    /// Shared, recorded and captured pictures of the screen are without the overlay.
    pub hide_from_share: bool,
    /// Notes on the screen let the mouse through, except for their title.
    pub notes_through: bool,
    /// Files held near a pet bring up boxes with what it can do with them.
    pub file_drop: bool,
    /// What a pet writes on pictures (`Job::Stamp` of the files).
    pub stamp: String,
    /// Ngôn ngữ chọn trong Cài đặt; mặc định theo Windows (i18n.rs).
    pub language: Language,
    /// Ngôn ngữ đang dùng, tính từ `language` lúc kẹp lại (`sanitized`) để frontend khỏi tự đoán. Chỉ để gửi
    /// đi: đọc file hay nhận từ frontend thì bỏ qua.
    #[serde(skip_deserializing)]
    pub lang: Lang,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            size: 1.0,
            speed: 1.0,
            fps: 60,
            pets: Vec::new(),
            pet: None,
            city: None,
            weather: true,
            temperature_tag: true,
            chatter: true,
            events: true,
            occasions: Occasion::presets(),
            ghost: true,
            fishing: true,
            music_corner: true,
            music_show: MusicShow::Call,
            music_side: MusicSide::Auto,
            music_effects: MusicEffects::default(),
            music_autoplay: false,
            screen_time: false,
            break_reminder: false,
            break_minutes: 50,
            water_reminder: false,
            water_minutes: 60,
            bedtime_reminder: false,
            bedtime: 23 * 60,
            save_spam: false,
            chat: false,
            assistant: true,
            open_mode: OpenMode::Fast,
            quick_key: Some(QuickKey::DEFAULT),
            vitals: false,
            vitals_items: VitalsItem::FIRST.to_vec(),
            vitals_layout: VitalsLayout::default(),
            vitals_place: VitalsPlace::default(),
            vitals_back: VitalsBack::default(),
            ai_news: false,
            ai_limit_news: false,
            hide_from_share: false,
            notes_through: true,
            file_drop: true,
            stamp: String::new(),
            language: Language::Auto,
            lang: Language::Auto.resolve(),
        }
    }
}

impl Settings {
    /// Giá trị ngoài khoảng (file bị sửa tay) thì kẹp lại.
    pub fn sanitized(self) -> Self {
        let clamp = |value: f64, (min, max): (f64, f64), fallback: f64| {
            if value.is_finite() {
                value.clamp(min, max)
            } else {
                fallback
            }
        };
        let default = Self::default();
        let mut pets = self.pets;
        if pets.is_empty() {
            pets.extend(self.pet);
        }
        let mut seen = Vec::new();
        for id in pets {
            if is_pet_id(&id) && !seen.contains(&id) && seen.len() < MAX_PETS {
                seen.push(id);
            }
        }
        let mut vitals_items = self.vitals_items;
        // The tasks do not count: turned on, the strip has to tell something else too.
        if vitals_items.iter().all(|item| *item == VitalsItem::Work) {
            vitals_items.extend(VitalsItem::FIRST);
        }
        vitals_items.sort_unstable();
        vitals_items.dedup();
        Self {
            size: clamp(self.size, SIZE_RANGE, default.size),
            speed: clamp(self.speed, SPEED_RANGE, default.speed),
            fps: if self.fps == 0 {
                0
            } else {
                self.fps.clamp(FPS_RANGE.0, FPS_RANGE.1)
            },
            pet: seen.first().cloned(),
            pets: seen,
            city: self.city.filter(City::is_valid).map(|c| City {
                name: c.name.trim().to_string(),
                timezone: c.timezone.filter(|tz| is_timezone(tz)),
                ..c
            }),
            occasions: self
                .occasions
                .into_iter()
                .filter_map(Occasion::sanitized)
                .take(MAX_OCCASIONS)
                .collect(),
            stamp: self.stamp.chars().take(STAMP_MAX_LEN).collect(),
            break_minutes: self.break_minutes.clamp(BREAK_MINUTES.0, BREAK_MINUTES.1),
            water_minutes: self.water_minutes.clamp(WATER_MINUTES.0, WATER_MINUTES.1),
            bedtime: if self.bedtime < MINUTES_PER_DAY {
                self.bedtime
            } else {
                default.bedtime
            },
            vitals_items,
            lang: self.language.resolve(),
            ..self
        }
    }
}

/// Tên thư mục pack: chữ, số, `-`, `_`, `.`, không bắt đầu bằng `.` (không chứa đường dẫn).
fn is_pet_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= PET_ID_MAX_LEN
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn music_corner_waits_for_a_call_by_default() {
        // A file from an older version has only `musicCorner`.
        let old: Settings = serde_json::from_str(r#"{"musicCorner":true}"#).unwrap();
        assert!(old.music_corner && old.music_show == MusicShow::Call);
        let auto: Settings = serde_json::from_str(r#"{"musicShow":"auto"}"#).unwrap();
        assert_eq!(auto.music_show, MusicShow::Auto);
        assert_eq!(serde_json::to_value(&auto).unwrap()["musicShow"], "auto");
        let odd: Settings = serde_json::from_str(r#"{"musicShow":"later"}"#).unwrap();
        assert_eq!(odd.music_show, MusicShow::Call);
    }

    #[test]
    fn the_vitals_strip_starts_off_and_survives_odd_values() {
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(!old.vitals && !old.ai_news && !old.ai_limit_news && !old.hide_from_share && old.file_drop);
        assert_eq!(old.vitals_items, VitalsItem::FIRST);
        let chosen = r#"{"vitalsItems":["codex","heat","weather",3,"cpu","codex"],"vitalsLayout":"column",
            "vitalsPlace":"bottomLeft","vitalsBack":"clear"}"#;
        let chosen = serde_json::from_str::<Settings>(chosen).unwrap().sanitized();
        assert_eq!(
            chosen.vitals_items,
            [VitalsItem::Cpu, VitalsItem::Heat, VitalsItem::Codex],
            "in order, once each"
        );
        let saved = serde_json::to_value(&chosen).unwrap();
        assert_eq!(saved["vitalsItems"], serde_json::json!(["cpu", "heat", "codex"]));
        assert_eq!(saved["vitalsLayout"], "column");
        assert_eq!(saved["vitalsPlace"], "bottomLeft");
        assert_eq!(saved["vitalsBack"], "clear");
        let odd = r#"{"vitalsItems":[],"vitalsLayout":"circle","vitalsPlace":7,"vitalsBack":null}"#;
        let odd = serde_json::from_str::<Settings>(odd).unwrap().sanitized();
        assert_eq!(odd.vitals_items, VitalsItem::FIRST, "an empty strip tells nothing");
        let tasks = serde_json::from_str::<Settings>(r#"{"vitalsItems":["work"]}"#).unwrap();
        let (tasks, first) = (tasks.sanitized().vitals_items, VitalsItem::FIRST.len());
        assert_eq!(
            (&tasks[..first], &tasks[first..]),
            (&VitalsItem::FIRST[..], &[VitalsItem::Work][..])
        );
        assert_eq!(
            (odd.vitals_layout, odd.vitals_place, odd.vitals_back),
            Default::default()
        );
    }

    #[test]
    fn music_effects_default_and_round_trip() {
        let mut settings: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(settings.music_effects, MusicEffects::default());
        assert!(!settings.music_autoplay, "tự phát tiếp mặc định tắt");
        settings.music_effects = MusicEffects {
            notes: false,
            bars: true,
            lights: false,
            waves: true,
            intensity: MusicIntensity::High,
            hearts: true,
            stars: true,
            speed: FlightSpeed::Fast,
        };
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(value["musicEffects"]["intensity"], "high");
        assert_eq!(value["musicEffects"]["speed"], "1.5");
        let old: MusicEffects = serde_json::from_str(r#"{"notes":false,"bars":true}"#).unwrap();
        assert!(old.bars && !old.notes && !old.hearts && !old.stars);
        assert_eq!(old.speed.factor(), 1.0);
        assert_eq!(
            serde_json::from_value::<Settings>(value).unwrap().music_effects,
            settings.music_effects
        );
    }

    #[test]
    fn nhip_ve_theo_man_hinh_hoac_kep_trong_khoang() {
        let fps = |fps: u16| {
            Settings {
                fps,
                ..Settings::default()
            }
            .sanitized()
            .fps
        };
        assert_eq!((fps(0), fps(10), fps(60), fps(1000)), (0, 30, 60, 240));
        // File bản trước chưa có nhịp vẽ: 60.
        let old: Settings = serde_json::from_str(r#"{ "pet": "a-momo" }"#).unwrap();
        assert_eq!(old.sanitized().fps, 60);
    }

    #[test]
    fn danh_sach_nhan_vat_bo_trung_bo_ten_sai_toi_da_3() {
        let pets = |ids: &[&str]| {
            Settings {
                pets: ids.iter().map(|id| id.to_string()).collect(),
                ..Settings::default()
            }
            .sanitized()
            .pets
        };
        assert_eq!(pets(&["c-lumi", "a/b", "c-lumi", "b-bong"]), ["c-lumi", "b-bong"]);
        assert_eq!(pets(&["a", "b", "c", "d", "e"]), ["a", "b", "c"]);
        assert!(pets(&[]).is_empty());
    }

    #[test]
    fn thanh_pho_sai_thi_bo_mui_gio_sai_thi_dung_gio_may() {
        let city = |name: &str, latitude: f64, longitude: f64, timezone: Option<&str>| {
            Settings {
                city: Some(City {
                    name: name.into(),
                    latitude,
                    longitude,
                    timezone: timezone.map(Into::into),
                }),
                ..Settings::default()
            }
            .sanitized()
            .city
        };
        let hanoi = city("  Hà Nội, Việt Nam ", 21.02, 105.84, Some("Asia/Bangkok")).unwrap();
        assert_eq!(hanoi.name, "Hà Nội, Việt Nam");
        assert_eq!(hanoi.timezone.as_deref(), Some("Asia/Bangkok"));
        assert_eq!(city("X", 0.0, 0.0, Some("../etc")).unwrap().timezone, None);
        assert_eq!(city("X", 0.0, 0.0, Some("")).unwrap().timezone, None);
        assert_eq!(city("", 21.0, 105.0, None), None);
        assert_eq!(city("X", 91.0, 0.0, None), None);
        assert_eq!(city("X", 0.0, f64::NAN, None), None);
        assert_eq!(city(&"x".repeat(CITY_NAME_MAX_LEN + 1), 0.0, 0.0, None), None);
        // File bản trước chưa có múi giờ vẫn đọc được.
        let old: City = serde_json::from_str(r#"{"name":"Huế","latitude":16.46,"longitude":107.59}"#).unwrap();
        assert_eq!(old.timezone, None);
    }

    #[test]
    fn lich_su_kien_bo_dip_sai_kep_so_ngay_cat_chu_dai() {
        let one = |o: Occasion| {
            Settings {
                occasions: vec![o],
                ..Settings::default()
            }
            .sanitized()
            .occasions
            .pop()
        };
        let birthday = Occasion::new(" Sinh nhật ", 29, 2, false, 0, "Chúc mừng sinh nhật");
        let saved = one(birthday).unwrap();
        assert_eq!(saved.name, "Sinh nhật");
        assert_eq!(saved.days, 1);
        // Ngày không có thật, tên rỗng thì bỏ.
        assert_eq!(one(Occasion::new("A", 31, 4, false, 1, "")), None);
        assert_eq!(one(Occasion::new("A", 31, 1, true, 1, "")), None);
        assert_eq!(one(Occasion::new("A", 1, 13, false, 1, "")), None);
        assert_eq!(one(Occasion::new("  ", 1, 1, false, 1, "")), None);
        // Âm lịch có ngày 30; kéo dài quá thì kẹp lại; chữ dài thì cắt.
        let long = one(Occasion::new(&"x".repeat(60), 30, 12, true, 99, &"y".repeat(200))).unwrap();
        assert_eq!(long.days, 10);
        assert_eq!(long.name.chars().count(), OCCASION_NAME_MAX_LEN);
        assert_eq!(long.message.chars().count(), OCCASION_MESSAGE_MAX_LEN);
        // Tối đa 30 dịp.
        let many = Settings {
            occasions: (0..40)
                .map(|i| Occasion::new(&format!("D{i}"), 1, 1, false, 1, ""))
                .collect(),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(many.occasions.len(), MAX_OCCASIONS);
    }

    #[test]
    fn file_cu_con_mu_trong_lich_su_kien_van_doc_duoc_va_khong_ghi_lai() {
        let settings: Settings = serde_json::from_str(
            r#"{ "occasions": [{ "name": "Tết", "day": 1, "month": 1, "lunar": true, "hat": "tet" }] }"#,
        )
        .unwrap();
        let settings = settings.sanitized();
        assert_eq!(settings.occasions.len(), 1);
        assert!(!serde_json::to_string(&settings).unwrap().contains(r#""hat""#));
    }

    #[test]
    fn file_cu_chua_co_cong_tac_thi_bat_san_va_co_san_ngay_le() {
        let settings: Settings = serde_json::from_str(r#"{ "pet": "a-momo" }"#).unwrap();
        let settings = settings.sanitized();
        assert!(settings.weather && settings.temperature_tag && settings.chatter);
        assert!(settings.events && settings.ghost);
        assert_eq!(settings.city, None);
        assert_eq!(settings.occasions, Occasion::presets());
        // Ngày lễ có sẵn đều hợp lệ.
        assert_eq!(settings.occasions.len(), 8);
        // Người dùng xoá hết dịp thì giữ nguyên là rỗng, không tự thêm lại.
        let empty: Settings = serde_json::from_str(r#"{ "occasions": [] }"#).unwrap();
        assert!(empty.sanitized().occasions.is_empty());
    }

    #[test]
    fn suc_khoe_mac_dinh_tat_het_gia_tri_sai_thi_kep_lai() {
        // File cũ còn "appTime" (đã bỏ đếm theo từng app) vẫn đọc được.
        let settings: Settings = serde_json::from_str(r#"{ "pet": "a-momo", "appTime": true }"#).unwrap();
        let settings = settings.sanitized();
        assert!(
            !(settings.screen_time
                || settings.break_reminder
                || settings.water_reminder
                || settings.bedtime_reminder
                || settings.save_spam)
        );
        assert_eq!(
            (settings.break_minutes, settings.water_minutes, settings.bedtime),
            (50, 60, 23 * 60)
        );
        let odd: Settings =
            serde_json::from_str(r#"{ "breakMinutes": 2, "waterMinutes": 999, "bedtime": 5000 }"#).unwrap();
        let odd = odd.sanitized();
        assert_eq!(
            (odd.break_minutes, odd.water_minutes, odd.bedtime),
            (BREAK_MINUTES.0, WATER_MINUTES.1, 23 * 60)
        );
    }

    #[test]
    fn ten_pack_khong_hop_le_thi_bo() {
        let valid = |id: &str| {
            Settings {
                pets: vec![id.into()],
                ..Settings::default()
            }
            .sanitized()
            .pets
            .len()
                == 1
        };
        assert!(valid("c-lumi"));
        assert!(valid("Cat_v2.1"));
        let long = "x".repeat(PET_ID_MAX_LEN + 1);
        let bad: [&str; 7] = ["", "../world", "a/b", "a\\b", ".hidden", "mèo", &long];
        for id in bad {
            assert!(!valid(id), "{id}");
        }
    }

    #[test]
    fn ngon_ngu_mac_dinh_theo_windows_chon_tay_thi_theo_lua_chon() {
        let settings: Settings = serde_json::from_str(r#"{ "pet": "a-momo" }"#).unwrap();
        let settings = settings.sanitized();
        assert_eq!(settings.language, Language::Auto);
        assert_eq!(settings.lang, Language::Auto.resolve());
        // `lang` chỉ để gửi đi: frontend gửi lại giá trị cũ thì vẫn tính theo `language`.
        let english: Settings = serde_json::from_str(r#"{ "language": "en", "lang": "vi" }"#).unwrap();
        assert_eq!(english.sanitized().lang, Lang::En);
        let odd: Settings = serde_json::from_str(r#"{ "language": "klingon", "speed": 1.5 }"#).unwrap();
        assert_eq!((odd.language, odd.speed), (Language::Auto, 1.5));
    }

    #[test]
    fn dip_co_san_chua_sua_doi_theo_ngon_ngu_sua_roi_thi_thoi() {
        let sanitized = |occasions: Vec<Occasion>| {
            Settings {
                occasions,
                ..Settings::default()
            }
            .sanitized()
            .occasions
        };
        // File bản trước: dịp có sẵn chưa có mã thì nhận ra theo tên, câu nói, ngày.
        let old: Vec<Occasion> = Occasion::presets()
            .into_iter()
            .map(|o| Occasion { preset: None, ..o })
            .collect();
        assert_eq!(sanitized(old), Occasion::presets());
        // Đã sửa câu nói, hay dịp riêng: không có mã.
        let edited = Occasion {
            message: "Tết rồi".into(),
            preset: None,
            ..Occasion::presets()[0].clone()
        };
        assert_eq!(sanitized(vec![edited])[0].preset, None);
        assert_eq!(
            sanitized(vec![Occasion::new("Sinh nhật", 1, 2, false, 1, "")])[0].preset,
            None
        );
        // Mã lạ thì bỏ.
        let odd = Occasion {
            preset: Some("../x".into()),
            ..Occasion::new("A", 1, 1, false, 1, "")
        };
        assert_eq!(sanitized(vec![odd])[0].preset, None);
        // Dịp riêng không ghi `preset` ra file.
        let json = serde_json::to_string(&Occasion::new("A", 1, 1, false, 1, "")).unwrap();
        assert!(!json.contains("preset"));
    }

    #[test]
    fn cai_dat_giao_viec_doc_ghi_chuan() {
        let parsed: Settings = serde_json::from_str(r#"{ "assistant": false, "openMode": "fast" }"#).unwrap();
        assert!(!parsed.assistant);
        assert_eq!(parsed.open_mode, OpenMode::Fast);

        let odd: Settings = serde_json::from_str(r#"{ "openMode": "teleport" }"#).unwrap();
        assert!(odd.assistant, "file cũ chưa có thì mặc định bật");
        assert_eq!(odd.open_mode, OpenMode::Fast);

        let walk: Settings = serde_json::from_str(r#"{ "openMode": "walk" }"#).unwrap();
        assert_eq!(walk.open_mode, OpenMode::Walk);
    }

    #[test]
    fn quick_key_defaults_to_alt_space() {
        let read = |json: &str| serde_json::from_str::<Settings>(json).unwrap().quick_key;
        assert_eq!(read("{}"), Some(QuickKey::DEFAULT), "files from before the shortcut");
        assert_eq!(QuickKey::DEFAULT.to_string(), "Alt+Space");
        assert_eq!(read(r#"{ "quickKey": null }"#), None);
        assert_eq!(read(r#"{ "quickKey": "Alt+Banana" }"#), Some(QuickKey::DEFAULT));
    }

    #[test]
    fn quick_key_takes_what_the_user_pressed() {
        for text in [
            "Alt+Space",
            "Ctrl+Alt+Shift+K",
            "Win+1",
            "Ctrl+F12",
            "Ctrl+Space",
            "Ctrl+Shift+C",
        ] {
            let key = QuickKey::parse(text).unwrap_or_else(|| panic!("{text}"));
            assert_eq!(key.to_string(), text);
            assert_eq!(serde_json::to_value(key).unwrap(), text);
        }
        assert_eq!(QuickKey::parse("Ctrl+Alt+K").unwrap().code, b'K');
        assert_eq!(QuickKey::parse("Alt+F1").unwrap().code, 0x70);
        for text in [
            "",
            "Space",
            "K",
            "Shift+K",
            "Ctrl+C",
            "Alt+F4",
            "Alt+Tab",
            "Ctrl+F13",
            "Ctrl+F0",
            "Alt+Alt+K",
            "Alt+k",
            "+K",
            "Ctrl+",
        ] {
            assert_eq!(QuickKey::parse(text), None, "{text}");
        }
    }
}
