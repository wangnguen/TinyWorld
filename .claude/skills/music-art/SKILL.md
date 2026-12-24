---
name: music-art
description: Vẽ và sửa hình pixel của góc nghe nhạc TinyWorld (máy phát nhạc, loa to, thảm, nốt nhạc, màng loa phập phồng, hiệu ứng bay lên xuống), thêm món đồ hay hiệu ứng mới cho góc nhạc. Dùng khi thêm, sửa, soát đồ vật hay hiệu ứng của góc nghe nhạc, hoặc cần vẽ đồ vật pixel nhỏ đứng cạnh pet theo cùng kiểu với góc câu cá.
---

# Vẽ góc nghe nhạc

Góc nhạc vẽ bằng Direct2D trong overlay, không dùng ảnh. Đồ vật là **hình pixel dạng hàng chữ** (mỗi chữ một màu),
dựng bằng script; hiệu ứng (nốt nhạc, đom đóm, cánh hoa...) vẽ bằng code theo thời gian. Luật vẽ chung lấy từ skill
`pond-art` (đọc phần "Luật vẽ pixel", "Ban đêm" ở đó); file này ghi những gì riêng của góc nhạc.

Chủ repo duyệt bằng mắt ở **cỡ thật**. Không báo "ổn", "rõ" khi mới xem ảnh phóng to.

## Chỗ nào ở đâu

- `scripts/music-art.mjs`: dựng mọi món đồ (máy cát-sét, mâm đĩa than, radio gỗ; loa thùng đứng, loa chồng kiểu ampli,
  loa sân khấu) (`Grid`: `rect`, `box`, `ellipse`, `line`, `outline`), ghi ra
  `crates/overlay/src/music_corner/art.rs`. **Sửa hình ở script, không sửa file Rust** (`--check` bắt lệch).
- `scripts/pixel-art.mjs`: `Grid`, `drawSheet` dùng chung. Đồng hồ tập trung (`study_corner.rs`) dùng cùng lưới
  vẽ (`Easel` ở `crates/overlay/src/room.rs`), không có phòng; đồ trang trí của nó dựng ở `scripts/study-art.mjs`, ghi ra
  `study_corner/art.rs` và `features/focus/decorations.json`.
- `crates/overlay/src/music_corner.rs`: lớp vẽ của góc (dưới các pet), đặt đồ theo chỗ pet ngồi, lật khi góc ở mép trái, vẽ
  thảm, vệt sáng đĩa than, màng loa phập phồng (`*_CONES`), nốt nhạc, hiệu ứng.
- `crates/sim/src/music.rs`: luật không vẽ: lúc góc mở, tắt (`Corner`), chỗ góc và chỗ ngồi (`layout`, `WIDTH`,
  `PLAYER_ROOM`), bốc đồ ngẫu nhiên mỗi lần mở (`Props`: máy, loa, thảm), lịch hiệu ứng riêng của góc (`effect_at`).
- `crates/sim/src/world/corners.rs`, `pet.rs`: pet được gọi ra góc (`Goal::Music`), ngồi nghe (`Pet::music`), không nói
  chuyện (`World::chat`).

## Bố cục và cỡ chuẩn (pet 100%, màn 100%)

Góc rộng `WIDTH` 180 px, sát mép trái hay phải màn hình. Từ mép vào: máy phát nhạc (trong `PLAYER_ROOM` 62 px), pet
ngồi quay mặt ra máy, rồi loa to phía trong sát cạnh pet. Chủ repo muốn góc ra chất nhạc: **không** đặt đèn,
chậu cây (đã bỏ). Góc ở mép trái thì cả cảnh lật ngang (vẽ cho mép phải).

| Thứ           | Cỡ                                                                       |
| ------------- | ------------------------------------------------------------------------ |
| Pet (Boggo)   | rộng thân ~60 px, cao ~64 px                                             |
| Cả cảnh       | 180 × 110 px trên mặt đất (nốt nhạc, hiệu ứng bay trong khung này)       |
| Máy phát nhạc | cao 25–28 px, rộng tối đa ~40 px (vừa `PLAYER_ROOM` trừ lề 4 px mỗi bên) |
| Loa to        | cao 44–48 px (ngang vai pet), rộng 24–30 px                              |
| Thảm          | dày 3 px trên mặt đất, từ trước mặt pet tới sát máy                      |

Cỡ cả góc theo cỡ pet (`Area::scale`, như `Pond::scale` của góc câu): code vẽ ở cỡ gốc rồi phóng, `pixel_art(true)`
luôn bật. Đồ nhỏ hơn ~20 px chiều cao thì ở cỡ thật trông như chấm: máy phát nhạc bản đầu cao 19–22 px đã phải vẽ lại.

Phòng (khung): tường giấy cao `WALL` 64 px, nẹp gỗ mảnh không viền đen, cửa sổ 22×16, kệ, poster 12×15, dây đèn bóng
2×2 nháy chậm. Giữ đủ đồ nhưng **dịu**: màu nhạt, không quầng sáng, không viền đen dày. Tường **đục** (tường trong suốt
để nền màn hình lộ qua thì cả phòng trông nhoè).

Mọi ô vẽ qua `rect_abs`: mép ô làm tròn theo điểm ảnh thật, ô co mất thì giữ một điểm ảnh ở tâm ô. Nhờ vậy ở 50% nét
1 px không lúc có lúc mất, ở 75%, 150% dày đều. Hệ quả: ở dưới 100% nét 1 px dày gấp đôi so với cảnh, nên hoa văn dày
đặc (sọc tường) bỏ đi khi `pixel_scale < 1`. Đừng vẽ bằng `canvas.fill_rect` trực tiếp.

## Luật vẽ đồ vật

1. **Bốn tông + viền**: viền `k` (0x2b2633), tối, giữa, sáng. Sáng ở mép trên, mép trái; tối ở mép dưới, mép phải
   (`box` làm sẵn; hình tròn thì tô `W`/`x` theo ô kề viền như radio).
2. **Màu dịu**, cùng bảng với góc câu: gỗ `0xb08661 / 0x8c6649 / 0x6a4b37`, kim loại tím xám
   `0x8e86a3 / 0x6b6480 / 0x4a4458`, vàng ấm `0xd9b45a`, đỏ nhấn `0xc0605a`, lá `0x93be78 / 0x6f9a5a / 0x4f7444`.
3. **Hình chạm mép lưới mất viền**: chừa 1 ô quanh hình rồi `outline()`, hoặc tự vẽ viền. Đỉnh radio từng thiếu viền
   vì elip chạm hàng 0.
4. **Không vẽ viền đôi**: đáy chậu từng có hai hàng `k` liền nhau (một từ khối, một vẽ thêm). Soát bằng `--show`.
5. **Chi tiết phải đọc được ở cỡ thật**: thanh chắn giữa đèn lồng 2 ô tối biến nó thành chữ "H"; chi tiết bên trong
   nên là mảng màu (ngọn lửa, mặt số) hơn là nét chia.
6. **Đứng trên mặt đất**: hàng cuối là chân, đế (viền `k`), không lơ lửng; đồ đặt cạnh nhau không chồng lên nhau.
7. **Ban đêm**: thân đồ phải sáng hơn nền tối; viền `k` có thể chìm, nên khối giữa không dùng màu gần đen.
8. **Loa**: vẽ bằng `driver(g, cx, cy, r, cones)` (viền, màng, nắp giữa, chấm sáng); hàm ghi tâm, bán kính vào
   `*_CONES` để code vẽ màng phập phồng cho loa `r ≥ 5`.

## Thêm hay sửa một món

1. `scripts/music-art.mjs`: thêm một khối `{ const g = new Grid(w, h); ...; sprites.TÊN = { g, palette, glow? } }`
   và một dòng mô tả trong `docs`. Mọi chữ dùng trong hình phải có trong `palette` (script báo thiếu).
2. `node scripts/music-art.mjs --show` soát từng hàng (viền đôi, ô rác, hàng trống), rồi
   `node scripts/music-art.mjs` ghi `art.rs`.
3. Món mới thì thêm vào danh sách bốc ngẫu nhiên trong `sim/music.rs` (`Player`, `Speaker`) và nhánh vẽ tương ứng
   trong `music_corner.rs` (`player_art`, `speaker_art`); test `may_va_loa_vua_goc` kiểm món mới vừa góc.
4. Soát (bắt buộc, xem dưới), rồi `cargo test -p tinyworld-overlay` (test kiểm mọi hình cùng độ rộng hàng, đủ màu).

## Hiệu ứng

- Nốt nhạc ♪ ♫ bay lên từ máy phát nhạc khi đang phát, rõ hay mờ theo độ to (`media::Meter`), lượn vào phía trong (bay
  sát mép thì bị cắt); màu đậm vừa (`NOTE_COLORS`) và bóng `LINE` 1 px lệch xuống phải để đọc được cả trên nền trắng;
  không lật hình nốt khi góc ở mép trái.
- Pet ngồi nghe nhún 0–2 px theo nhịp (`App::music_bob`), không cần frame mới.
- Hiệu ứng nền theo **lịch riêng của góc** (`effect_at`, 5 phút một kiểu, hàm băm của giờ, như thời tiết ao câu): không
  theo trời, giờ thật. Kiểu: đom đóm, cánh hoa, bong bóng, lấp lánh, lá rơi, tuyết.
- Như `pond-art`: vị trí làm tròn ô nguyên, ngẫu nhiên cố định bằng hàm băm theo chỉ số hạt (không bốc số mới mỗi
  khung), biên độ lắc 1–2 ô, quầng sáng (đom đóm, đèn) được phép mềm.

## Soát bằng mắt (bắt buộc)

1. `node scripts/music-art.mjs --sheet <scratchpad>\music-sheet.png`: mọi món đứng cạnh Boggo, cỡ thật (hình nhỏ bên
   trái) trên nền ngày và nền đêm, bên phải phóng 4 lần chỉ để tìm lỗi. **Kết luận ở hình nhỏ 1:1.**
2. Trên app thật: chạy overlay dev (`cargo run -p tinyworld-overlay`, kiểm tra trước xem chủ repo có đang chạy bản dev
   không), mở góc bằng lệnh debug `debug_music` qua `ipc.json` (`{"open": true, "seed": n, "side": -1, "effect":
"snow"}`; `seed` đổi bộ đồ, `side` -1 mép trái, `"effect": null` thôi ép), đợi pet ngồi (`debug_state` → `music.
listener`), rồi chụp vùng góc: `powershell -File .claude/skills/music-art/shot.ps1 -X <x> -Y <y> -W 220 -H 144
-Out <png>` (pixel vật lý; ra bản 1:1 và bản phóng 3 lần). Chụp cả mép trái lẫn mép phải.
3. Cỡ pet: `node .claude/skills/music-art/sizes.mjs <thư mục> [1|-1]` đổi cỡ pet bản dev lần lượt 50, 75, 100, 150,
   200% (`set_settings`), mở góc, chờ pet ngồi, chụp từng cỡ, xong trả cài đặt cũ (`SIZES=0.5,1.5` chỉ chụp vài cỡ).
   Rê chuột vào góc thì góc mờ còn 20%: ảnh mờ thì xem `debug_state` → `cursor` và hàng nút cạnh pet trước khi kết
   luận là lỗi, chụp lại lúc chuột ở chỗ khác.
4. Soát: đồ cân với pet, không chồng nhau, không lơ lửng; ban đêm còn thấy rõ; nốt nhạc, hiệu ứng không ra ngoài khung
   (bị cắt thẳng); nét sắc ở mọi cỡ pet.
5. Gửi chủ repo ảnh 1:1 (ngày, đêm, hai mép) để duyệt.

## Lỗi đã gặp

- Pet 50% nhoè: frame 192 px thu về 48 px bằng trung bình màu, viền đen trộn nhạt với thân. `view::shrink_inked`
  (pack pixel art): vùng có từ 1/4 nét viền tối thì lấy màu viền, mép hình alpha 0 hoặc 255. Pet ngồi nghe nhún, nâng
  lên thảm: làm tròn theo điểm ảnh thật (`App::music_bob`), dời nửa điểm ảnh cũng nhoè.
- Phòng ở 50% "mờ": tường trong suốt để lộ nền sau, sọc tường dày gấp đôi. Tường đục, bỏ sọc dưới 100%.
- Phòng bản đầu quá bắt mắt (viền đen dày, màu đậm, đèn có quầng): chủ repo muốn đơn giản như góc câu nhưng **vẫn đủ đồ**;
  đừng bỏ đồ, làm dịu màu và nét.
- Pet 50%: dây đèn nét 1 px đứt từng khúc. Nét mảnh quan trọng dày ít nhất một điểm ảnh thật (`1 / pixel_scale`).
- `Pet::width` là khung sprite (rộng hơn thân): loa đặt theo nó bị đẩy ra lấn cột khung; giữ đồ trong `FRAME_IN`.
- Đồ trên thảm phải đứng trên thảm (`RUG_LIFT`), không để chân ngang mép dưới thảm; pet ngồi nghe cũng nâng lên.
- Phòng cao 80 px bị chê vướng: hạ còn 64 px (đầu pet nhô trên tường), rê chuột vào thì mờ.
- Đèn, chậu cây phía trong góc: chủ repo hỏi "để làm gì", muốn loa to. Đã thay bằng ba kiểu loa.
- Nốt nhạc màu nhạt trên nền trắng gần như không thấy; nốt bay sát mép bị cắt.
- Loa chồng có hai hàng viền giữa đầu ampli và thùng (hai khối không dùng chung hàng viền).

- Máy phát nhạc cao 19–22 px: ở cỡ thật nhỏ như đồ chơi cạnh pet 64 px. Đã vẽ lại 25–28 px.
- Đèn lồng có thanh chắn giữa: đọc thành chữ "H".
- Loa máy cát-sét to quá đè lên viền thân máy.
- Đỉnh radio vòm thiếu viền (hình chạm mép lưới); hàng trống giữa thân và chân radio.
- Đáy chậu cây, chậu xương rồng có hai hàng viền.
