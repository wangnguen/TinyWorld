import type { PetImportInfo } from './petImport';
import type { OpenMode } from './tasks';

export interface Point {
  x: number;
  y: number;
}

/** Event `cursor-moved`: vị trí con trỏ theo CSS pixel của overlay. */
export interface CursorInfo extends Point {
  /** Đang giữ Ctrl: click xuyên qua pet xuống app bên dưới. */
  passThrough: boolean;
  /** Đang giữ một nút chuột, ở bất kỳ đâu trên màn hình (click ra ngoài cũng làm pet đang ngủ thức dậy). */
  pressed: boolean;
}

/** Hình chữ nhật theo CSS pixel, gốc toạ độ là góc trên trái của overlay. */
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/**
 * Màn hình overlay đang nằm (command `screen_info`), đã đổi sang CSS pixel. Overlay phủ vùng làm
 * việc chứ không phủ cả màn hình, nên gốc toạ độ là góc trên trái vùng làm việc.
 */
export interface ScreenInfo {
  /** Tỉ lệ DPI của màn hình: 1 là 100%, 1.5 là 150%. */
  scaleFactor: number;
  /** Toàn bộ màn hình, kể cả taskbar (taskbar ở trên/trái thì `x`/`y` âm). */
  bounds: Rect;
  /** Vùng làm việc (trừ taskbar), trùng với kích thước overlay. Mép dưới là chỗ pet đứng. */
  workArea: Rect;
  /**
   * Vùng làm việc của các màn hình khác, tính theo toạ độ của overlay này. Màn hình nào giáp mép trái/phải
   * của `workArea` thì pet đi hoặc bay sang được bên đó.
   */
  neighbors: Rect[];
}

/** Đổi toạ độ CSS pixel của overlay cũ sang overlay mới: `p * scale + (x, y)`. */
export interface Remap {
  scale: number;
  x: number;
  y: number;
}

/**
 * Event `screen-changed`: overlay vừa sang màn hình khác, hoặc màn hình đang ở đổi độ phân giải, DPI,
 * taskbar. `remap` đổi toạ độ cũ (pet, cửa sổ) sang toạ độ mới.
 */
export interface ScreenChange {
  screen: ScreenInfo;
  remap: Remap;
}

/** Một cửa sổ thật trên màn hình, khớp `WindowInfo` trong windows.rs. */
export interface WindowInfo {
  /** HWND, không đổi trong suốt đời cửa sổ. */
  id: number;
  /** Khung nhìn thấy (không tính viền kéo giãn trong suốt), CSS pixel; có thể thò ra ngoài overlay. */
  rect: Rect;
}

/**
 * Event `windows-changed` và command `list_windows`: các cửa sổ đang hiện (không tính cửa sổ thu
 * nhỏ, ẩn, ở desktop ảo khác), xếp từ trên xuống dưới theo thứ tự chồng.
 */
export interface WindowList {
  windows: WindowInfo[];
  /** Cửa sổ vừa bị đóng hẳn (không phải thu nhỏ hay ẩn) kể từ lần gửi trước, kèm khung lúc còn hiện. */
  closed: WindowInfo[];
  /** Taskbar tự ẩn đang trồi lên che mép dưới overlay: mép trên của nó (CSS pixel), pet đứng trên đó. */
  taskbarTop: number | null;
}

/** Số nhân vật tối đa cùng sống trên màn hình, khớp `MAX_PETS` trong settings.rs. */
export const MAX_PETS = 3;

/** Giới hạn của lịch sự kiện, khớp `MAX_OCCASIONS`, `OCCASION_*` trong settings.rs. */
export const MAX_OCCASIONS = 30;
export const OCCASION_NAME_MAX = 40;
export const OCCASION_MESSAGE_MAX = 80;
export const OCCASION_DAYS_MAX = 10;

/**
 * Thời tiết quanh pet, khớp `Sky` trong preview.rs. Trời không mây: ban ngày là `sunny` (mùa xuân thì
 * `petals`), ban đêm là `clear` (sao), xem `daySky` trong packages/sim.
 */
export type Sky = 'sunny' | 'clear' | 'cloudy' | 'fog' | 'rain' | 'snow' | 'storm' | 'petals';

/**
 * Xem thử thời tiết, nhiệt độ (mục Xem thử trong Cài đặt), khớp `WeatherPreview` trong preview.rs: `null` là
 * theo trời thật, cả hai `null` là thôi xem thử. Xem thử kéo dài `PREVIEW_SECONDS` giây.
 */
export interface WeatherPreview {
  sky: Sky | null;
  /** °C. */
  temperature: number | null;
}

/** Overlay đang xem thử gì (nút đang bật trong Cài đặt), khớp `PreviewState` trong preview.rs. */
export interface PreviewState extends WeatherPreview {
  /** Hết xem thử thời tiết, nhiệt độ lúc này (ms từ 1970); `null` là không xem thử. */
  until: number | null;
  /** Con ma đang bay. */
  ghost: boolean;
  /** Đột biến của ao đang xem thử, tới lúc `mutationUntil` (ms từ 1970). */
  mutation: Mutation | null;
  mutationUntil: number | null;
}

/** Đột biến của ao câu (crates/sim/src/mutation.rs): sáu kiểu thời tiết kỳ ảo của ao (cùng tên trong `PondWeather`). */
export type Mutation = 'mist' | 'rainbow' | 'meteor' | 'aurora' | 'bubbles' | 'gold';
export const MUTATIONS: Mutation[] = ['mist', 'rainbow', 'meteor', 'aurora', 'bubbles', 'gold'];

/** Một quãng thời tiết kỳ ảo trong lịch (command `pond_schedule`); `start`, `end`: ms từ 1970; `preview`: đang xem thử. */
export interface PondSpell {
  mutation: Mutation;
  start: number;
  end: number;
  preview: boolean;
}

/**
 * Thời tiết riêng của ao câu (crates/sim/src/pond_weather.rs), không theo trời thật: đổi theo quãng ngày đêm của ao.
 * Sáu kiểu cuối là thời tiết kỳ ảo, cũng là đột biến của ao (`Mutation`).
 */
export type PondWeather = 'sunny' | 'cloudy' | 'rain' | 'clear' | 'snow' | 'storm' | 'fog' | 'heat' | 'wind' | Mutation;
export const POND_WEATHERS: PondWeather[] = [
  'sunny',
  'cloudy',
  'rain',
  'clear',
  'snow',
  'storm',
  'fog',
  'heat',
  'wind',
  ...MUTATIONS,
];

/** Một quãng thời tiết của ao; `start`, `end`: ms từ 1970; `preview`: đang xem thử. */
export interface PondStretch {
  /** `calm`: no weather. */
  weather: PondWeather | 'calm';
  start: number;
  end: number;
  preview: boolean;
}

/** Lịch của ao (command `pond_schedule`): thời tiết bây giờ cùng vài quãng sắp tới, và các quãng kỳ ảo trong 24 giờ tới. */
export interface PondSchedule {
  spells: PondSpell[];
  weather: PondStretch[];
}

export const PREVIEW_SECONDS = 30;
/** Xem thử đột biến của ao, khớp `MUTATION_PREVIEW_SECONDS` trong preview.rs. */
export const MUTATION_PREVIEW_SECONDS = 180;
/** Nút Nóng, Lạnh trong mục Xem thử (°C). */
export const PREVIEW_HOT = 36;
export const PREVIEW_COLD = 8;

/** Ngôn ngữ chọn trong Cài đặt, khớp `Language` trong i18n.rs: theo Windows, tiếng Việt, tiếng Anh. */
export type Language = 'auto' | 'vi' | 'en';

/** Ngôn ngữ đang dùng, khớp `Lang` trong i18n.rs. */
export type Lang = 'vi' | 'en';

/** Cài đặt người dùng (command `get_settings` / `set_settings`), khớp `Settings` trong settings.rs. */
/** Góc nghe nhạc nằm bên nào: `auto` mỗi lần mở bốc một bên (góc câu cá đang dùng thì bên phải). */
export type MusicSide = 'auto' | 'left' | 'right';

/** When the music corner opens: from the music button beside a pet, or also by itself while music plays. */
export type MusicShow = 'call' | 'auto';

/** A value on the strip with the load of the computer, in the order they stand there. */
export type VitalsItem =
  'cpu' | 'ram' | 'gpu' | 'heat' | 'vram' | 'fps' | 'network' | 'claude' | 'codex' | 'antigravity' | 'work';
export type VitalsLayout = 'line' | 'column';
/** The free room of the taskbar, a corner of the screen, or where the user dragged the strip. */
export type VitalsPlace = 'taskbar' | 'topLeft' | 'topRight' | 'bottomLeft' | 'bottomRight' | 'custom';
export type VitalsBack = 'clear' | 'soft' | 'solid';

export interface Settings {
  /** Cỡ nhân vật so với cỡ gốc của sprite pack, 0.5–2. */
  size: number;
  /** Hệ số tốc độ đi/chạy, 0.5–2. */
  speed: number;
  /** Nhịp vẽ lúc pet chuyển động (đi, chạy, bay, bị kéo...), 30–240; `0` là theo nhịp màn hình. */
  fps: number;
  /**
   * Các nhân vật đang hiện (tối đa `MAX_PETS`, không trùng), theo thứ tự chọn: tên thư mục sprite pack
   * trong `assets/sprites/`. Rỗng (hoặc không pack nào còn) là nhân vật mặc định Boggo (`c-boggo`).
   */
  pets: string[];
  /** Thành phố để lấy thời tiết thật; `null` là thời tiết giả lập, không gọi mạng. */
  city: City | null;
  /** Hiệu ứng thời tiết quanh pet (nắng, mây, sao, mưa, tuyết, sương mù, sấm, cánh hoa; nóng, lạnh). */
  weather: boolean;
  /** Nhãn nhiệt độ cạnh pet (cần chọn thành phố). */
  temperatureTag: boolean;
  /** Pet nói câu cho vui (chào nhau, thời tiết). */
  chatter: boolean;
  /** Lịch sự kiện: đúng dịp thì một con nói câu của dịp đó. */
  events: boolean;
  /** Các dịp trong lịch sự kiện; mặc định là các ngày lễ Việt Nam. */
  occasions: Occasion[];
  /** Sự kiện hiếm: ma bay qua lúc 2 giờ sáng. */
  ghost: boolean;
  /** Góc câu cá: thỉnh thoảng pet ra góc trái mặt đất ngồi câu, cá câu được ghi vào sổ cá. */
  fishing: boolean;
  /** Music corner: a small room on the ground where a pet sits and listens to what is playing. */
  musicCorner: boolean;
  /** When the corner opens while it is on. */
  musicShow: MusicShow;
  /** Góc nghe nhạc ở mép trái, mép phải hay mỗi lần mở bốc một bên. */
  musicSide: MusicSide;
  musicEffects: {
    notes: boolean;
    bars: boolean;
    lights: boolean;
    waves: boolean;
    hearts: boolean;
    stars: boolean;
    speed: '0.5' | '1' | '1.5' | '2';
    intensity: 'low' | 'medium' | 'high';
  };
  /** Tự phát tiếp: bài trên trình duyệt sắp hết thì mở danh sách nhạc (nút trên thẻ danh sách của overlay). */
  musicAutoplay: boolean;
  /** Phase 5, mặc định tắt hết. Đếm giờ ngồi máy theo ngày (`stats.json`). */
  screenTime: boolean;
  /** Ngồi liền `breakMinutes` phút (`BREAK_MINUTES`) thì pet nhắc nghỉ. */
  breakReminder: boolean;
  breakMinutes: number;
  /** Cứ ngồi máy đủ `waterMinutes` phút (`WATER_MINUTES`) thì pet nhắc uống nước. */
  waterReminder: boolean;
  waterMinutes: number;
  /** At `bedtime` (minute of the day, local time) a pet says so once and they all go to sleep. */
  bedtimeReminder: boolean;
  bedtime: number;
  /** Bấm Ctrl+S dồn dập (5 lần trong 10 giây) thì pet kêu. */
  saveSpam: boolean;
  /** Phase 6, mặc định tắt: click chuột phải vào pet để chat (gửi câu hỏi tới Gemini). */
  chat: boolean;
  /** Mặc định bật: tab Giao việc trong khung chat (mở trang web, ứng dụng, chỉnh âm lượng, nhạc...). */
  assistant: boolean;
  /** Cách mở trang web, ứng dụng khi giao việc: pet chạy tới icon (`walk`) hay mở ngay (`fast`). */
  openMode: OpenMode;
  /** Shortcut that opens the Tasks box from any app while `assistant` is on, such as "Ctrl+Alt+K". Null turns it off. */
  quickKey: string | null;
  /** Strip on the screen with the load of the computer and the limits of Claude Code, Codex and Antigravity. */
  vitals: boolean;
  vitalsItems: VitalsItem[];
  vitalsLayout: VitalsLayout;
  vitalsPlace: VitalsPlace;
  vitalsBack: VitalsBack;
  /** A pet tells when Claude Code or Codex is done or waits for the user, through hooks in their settings. */
  aiNews: boolean;
  /** A pet tells when a limit of Claude Code, Codex or Antigravity is almost used up, and when it starts again. */
  aiLimitNews: boolean;
  /** Shared, recorded and captured pictures of the screen are without the pets, pinned notes and the strip. */
  hideFromShare: boolean;
  /** Notes on the screen let the mouse through, except for their title. */
  notesThrough: boolean;
  /** Files held near a pet bring up boxes with what it can do with them. */
  fileDrop: boolean;
  /** What a pet writes on a picture when asked to. */
  stamp: string;
  /** Ngôn ngữ chọn trong Cài đặt; mặc định theo Windows. */
  language: Language;
  /** Ngôn ngữ đang dùng, Rust tính từ `language` (và ngôn ngữ Windows); gửi lại Rust thì bị bỏ qua. */
  lang: Lang;
}

/** Chữ gõ sẵn khi mở khung chat (nút hẹn giờ cạnh pet): mở tab nào, ô nhập có sẵn chữ gì. */
export interface ChatPrefill {
  mode: 'chat' | 'tasks';
  text: string;
}

/** Đang chat với con nào, khớp `ChatTarget` trong chat.rs. */
export interface ChatTarget {
  /** Tên thư mục sprite pack ("placeholder" là pet tạm). */
  pet: string;
  /** Tên ngắn để hiện, ví dụ "Momo". */
  name: string;
}

/** Câu hỏi tiếp Gemini gợi ý, khớp `FollowUp` trong gemini.rs: nút ghi `label`, bấm thì gửi `query`. */
export interface FollowUp {
  label: string;
  query: string;
}

/** Ảnh Google tìm được kèm câu trả lời, khớp `ChatImage` trong chat.rs. */
export interface ChatImage {
  /** Ảnh thu nhỏ dạng `data:` và cỡ của nó. */
  src: string;
  width: number;
  height: number;
  title: string;
  /** Trang có ảnh (bấm vào ảnh thì mở) và tên trang ("wikiHow"). */
  page: string;
  site: string;
}

/** Câu trả lời của pet, khớp `ChatReply` trong chat.rs. */
export interface ChatReply {
  text: string;
  /** Câu hỏi tiếp gợi ý, thường rỗng. */
  followUps: FollowUp[];
  /** Ảnh kèm theo, thường rỗng. */
  images: ChatImage[];
}

/** Khoảng chọn được của `Settings.breakMinutes`, khớp `BREAK_MINUTES` trong settings.rs. */
export const BREAK_MINUTES = { min: 15, max: 120 } as const;
/** Khoảng chọn được của `Settings.waterMinutes`, khớp `WATER_MINUTES` trong settings.rs. */
export const WATER_MINUTES = { min: 20, max: 180 } as const;

/** Event `reminder`, khớp `Reminder` trong activity.rs. */
export type Reminder =
  { kind: 'break'; minutes: number } | { kind: 'water' } | { kind: 'bedtime' } | { kind: 'saveSpam' };

/** Giờ ngồi máy một ngày (giờ máy), khớp `Day` trong activity.rs. */
export interface DayStats {
  activeMs: number;
  /** Lượt ngồi liền lâu nhất trong ngày (ms). */
  longestMs: number;
  /** Số lần đứng dậy nghỉ (vắng từ 5 phút) sau một lượt ngồi. */
  breaks: number;
}

/** Command `get_stats`, khớp `StatsView` trong activity.rs. */
export interface ScreenStats {
  /** Hôm nay theo giờ máy, "2026-10-01". */
  today: string;
  /** Đang ngồi liền bao lâu (ms). */
  sessionMs: number;
  /** Tối đa 30 ngày gần nhất, theo ngày "2026-10-01". */
  days: Record<string, DayStats>;
}

/**
 * Một dịp trong lịch sự kiện, khớp `Occasion` trong settings.rs: lặp lại mỗi năm vào ngày `day/month`
 * (dương lịch, hoặc âm lịch Việt Nam nếu `lunar`) trong `days` ngày.
 */
export interface Occasion {
  name: string;
  day: number;
  month: number;
  lunar: boolean;
  /** Kéo dài 1–10 ngày kể từ ngày đó. */
  days: number;
  /** Câu một con nói (mỗi ngày một lần) trong dịp đó; rỗng là không nói. */
  message: string;
  enabled: boolean;
  /**
   * Dịp có sẵn chưa sửa tên hay câu nói (mục trong `occasions` của file chữ): tên và câu hiện theo ngôn ngữ
   * đang dùng (`occasionText`), `name`/`message` giữ bản tiếng Việt. Sửa rồi thì bỏ.
   */
  preset?: string;
}

/** Thành phố đã chọn trong Cài đặt, khớp `City` trong settings.rs. */
export interface City {
  /** Tên để hiện, ví dụ "Hà Nội, Việt Nam". */
  name: string;
  latitude: number;
  longitude: number;
  /** Múi giờ IANA, ví dụ "Asia/Bangkok": giờ của pet theo múi giờ này; `null` là giờ máy. */
  timezone: string | null;
}

/** Một kết quả tìm thành phố (command `search_city`), khớp `CityResult` trong weather.rs. */
export interface CityResult {
  label: string;
  latitude: number;
  longitude: number;
  timezone: string | null;
}

/** Thời tiết hiện tại ở thành phố đã chọn (Open-Meteo), khớp `Report` trong weather.rs. */
export interface WeatherReport {
  latitude: number;
  longitude: number;
  /** Mã thời tiết WMO. */
  code: number;
  /** Mặt trời đang mọc ở chỗ đó. */
  isDay: boolean;
  /** °C. */
  temperature: number;
  /** km/h. */
  windSpeed: number;
  /** Lúc lấy về, số giây từ 1970 (UTC). */
  fetchedAt: number;
}

/** Event `weather-failed`: không lấy được thời tiết, khớp `Failure` trong weather.rs. */
export interface WeatherFailure {
  /** Mất mạng hoặc máy chủ không trả lời; `false` là máy chủ trả lỗi. */
  offline: boolean;
}

/** Event `update-available` và command `get_update`/`check_update`, khớp `UpdateInfo` trong update.rs. */
export interface UpdateInfo {
  /** Bản mới, ví dụ "1.6.0". */
  version: string;
  /** Bản đang chạy. */
  current: string;
  /** Trang release trên GitHub (có gì mới). */
  page: string;
  /** Cỡ bộ cài (byte). */
  size: number;
}

/** Event `update-progress`: đang tải bộ cài, khớp `UpdateProgress` trong update.rs. */
export interface UpdateProgress {
  /** Byte đã tải. */
  received: number;
  total: number;
}

/** Commands `inspect_backup` and `restore_backup`: what a backup file holds, matches `Info` in backup.rs. */
export interface BackupInfo {
  /** App version that made it. */
  version: string;
  /** Unix time in milliseconds. */
  created: number;
  notes: number;
  pets: number;
}

/** Command `list_user_pets`: một pet người dùng nhập, khớp `UserPet` trong user_pets.rs. */
export interface UserPet {
  id: string;
  /** `pet.json` (chưa kiểm tra, đọc bằng `parseSpriteManifest`). */
  manifest: unknown;
  /** `atlas.webp`, base64. */
  atlas: string;
  /** `import.json`; `null` nếu thiếu hay hỏng. */
  info: PetImportInfo | null;
}

/** Command `get_user_pet`: sheet gốc của pet nhập (mở lại để sửa), khớp `Source` trong user_pets.rs. */
export interface UserPetSource {
  /** Base64. */
  data: string;
  ext: 'webp' | 'png';
  info: PetImportInfo | null;
}

/** Command `save_user_pet`. */
export interface SaveUserPet {
  /** Mã pet đang sửa; không có là pet mới. */
  pet?: string;
  /** Gợi ý để tạo mã cho pet mới (slug Petdex, tên). */
  hint?: string;
  manifest: unknown;
  /** `atlas.webp`, base64. */
  atlas: string;
  /** Sheet gốc; bỏ trống khi sửa pet mà không đổi sheet. */
  source?: { data: string; ext: 'webp' | 'png' };
  info: PetImportInfo;
}

/** Command `fetch_petdex`: pet lấy từ Petdex, khớp `PetdexPet` trong petdex.rs. */
export interface PetdexPet {
  slug: string;
  name: string;
  author: string;
  page: string;
  description: string;
  /** Link sheet trên Petdex. */
  image: string;
  /** Sheet, base64. */
  sheet: string;
  ext: 'webp' | 'png';
}

export interface AppError {
  code: ErrorCode;
  message: string;
}

/** `OFFLINE`: mất mạng hoặc máy chủ không trả lời (thời tiết, chat). */
/** `BUSY`: app tự chặn để không gửi dồn dập; `UNAVAILABLE`: dịch vụ bên ngoài lỗi hay đang chặn. */
/** `TIMEOUT`: dịch vụ bên ngoài không trả lời kịp (chat). */
export type ErrorCode = 'BAD_REQUEST' | 'NO_WINDOW' | 'INTERNAL' | 'OFFLINE' | 'BUSY' | 'UNAVAILABLE' | 'TIMEOUT';

export function isAppError(value: unknown): value is AppError {
  return typeof value === 'object' && value !== null && 'code' in value && 'message' in value;
}

export function errorMessage(value: unknown): string {
  if (isAppError(value)) return value.message;
  if (value instanceof Error) return value.message;
  return String(value);
}
