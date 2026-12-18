// Hình pixel của góc nghe nhạc (máy phát nhạc, loa): dựng bằng vài phép vẽ (khối, elip, đường, viền) rồi
// ghi ra crates/overlay/src/music_corner/art.rs. Sửa hình ở đây, không sửa file Rust (xem .claude/skills/music-art).
//
//   node scripts/music-art.mjs                 ghi lại art.rs
//   node scripts/music-art.mjs --check         art.rs khớp script chưa
//   node scripts/music-art.mjs --show          in hình ra terminal (mỗi chữ một màu)
//   node scripts/music-art.mjs --sheet <png>   ảnh soát: mọi món ở cỡ thật trên nền ngày, đêm cạnh Boggo, kèm bản phóng
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join } from 'node:path';

const ROOT = process.cwd();
const OUT = join(ROOT, 'crates/overlay/src/music_corner/art.rs');

class Grid {
  constructor(w, h) {
    this.w = w;
    this.h = h;
    this.c = Array.from({ length: h }, () => Array(w).fill(' '));
  }
  set(x, y, ch) {
    x = Math.round(x);
    y = Math.round(y);
    if (x >= 0 && y >= 0 && x < this.w && y < this.h) this.c[y][x] = ch;
  }
  get(x, y) {
    return x >= 0 && y >= 0 && x < this.w && y < this.h ? this.c[y][x] : ' ';
  }
  rect(x, y, w, h, ch) {
    for (let j = y; j < y + h; j++) for (let i = x; i < x + w; i++) this.set(i, j, ch);
  }
  /** Khối có viền k, sáng trên trái, tối dưới phải. */
  box(x, y, w, h, { light, mid, dark, line = 'k' }) {
    this.rect(x, y, w, h, line);
    this.rect(x + 1, y + 1, w - 2, h - 2, mid);
    this.rect(x + 1, y + 1, w - 2, 1, light);
    this.rect(x + 1, y + 1, 1, h - 2, light);
    this.rect(x + 1, y + h - 2, w - 2, 1, dark);
    this.rect(x + w - 2, y + 1, 1, h - 2, dark);
  }
  ellipse(cx, cy, rx, ry, ch) {
    for (let y = 0; y < this.h; y++)
      for (let x = 0; x < this.w; x++) {
        const dx = (x + 0.5 - cx) / rx,
          dy = (y + 0.5 - cy) / ry;
        if (dx * dx + dy * dy <= 1) this.set(x, y, ch);
      }
  }
  /** Viền k quanh mọi ô đã tô (ô trống sát cạnh thành k). */
  outline(line = 'k') {
    const add = [];
    for (let y = 0; y < this.h; y++)
      for (let x = 0; x < this.w; x++) {
        if (this.get(x, y) !== ' ') continue;
        const near = [
          [1, 0],
          [-1, 0],
          [0, 1],
          [0, -1],
        ].some(([dx, dy]) => {
          const v = this.get(x + dx, y + dy);
          return v !== ' ' && v !== line;
        });
        if (near) add.push([x, y]);
      }
    for (const [x, y] of add) this.set(x, y, line);
  }
  line(x0, y0, x1, y1, ch) {
    const n = Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0));
    for (let i = 0; i <= n; i++) this.set(x0 + ((x1 - x0) * i) / n, y0 + ((y1 - y0) * i) / n, ch);
  }
  rows() {
    return this.c.map((r) => r.join(''));
  }
}

const sprites = {};

// Máy cát-sét: quai xách, hai loa tròn, ô băng giữa, nút trên nắp. 40×25.
{
  const g = new Grid(40, 25);
  g.rect(10, 0, 20, 1, 'k');
  g.rect(10, 1, 1, 2, 'k');
  g.rect(29, 1, 1, 2, 'k');
  g.rect(11, 1, 18, 1, 'y');
  g.rect(11, 1, 18, 1, 'h');
  g.box(1, 3, 38, 20, { light: 'l', mid: 'm', dark: 'd' });
  for (const x of [4, 7, 10, 13]) {
    g.set(x, 4, 'r');
    g.set(x + 1, 4, 'd');
  }
  g.rect(30, 4, 3, 1, 'y');
  g.set(34, 4, 'a');
  for (const cx of [9, 30]) {
    g.ellipse(cx + 0.5, 13.5, 6.2, 6.2, 'k');
    g.ellipse(cx + 0.5, 13.5, 5.2, 5.2, 'g');
    g.ellipse(cx + 0.5, 13.5, 3.4, 3.4, 's');
    g.ellipse(cx + 0.5, 13.5, 1.4, 1.4, 'm');
    g.set(cx - 1, 12, 'l');
  }
  g.rect(16, 8, 8, 8, 'k');
  g.rect(17, 9, 6, 6, 'c');
  g.rect(17, 9, 6, 1, 'C');
  g.set(18, 11, 'd');
  g.set(21, 11, 'd');
  g.rect(18, 13, 4, 1, 'a');
  for (const x of [16, 19, 22]) g.rect(x, 18, 2, 1, 'd');
  g.rect(4, 23, 4, 2, 'k');
  g.rect(32, 23, 4, 2, 'k');
  sprites.BOOMBOX = {
    g,
    palette: {
      k: 0x2b2633,
      d: 0x4a4458,
      m: 0x6b6480,
      l: 0x8e86a3,
      s: 0x332d3f,
      g: 0x575068,
      c: 0xa7c4c2,
      C: 0xc6dedb,
      a: 0x7fa09e,
      r: 0xc0605a,
      y: 0xd9b45a,
      h: 0x4a4458,
    },
  };
}

// Mâm đĩa than trên tủ gỗ thấp. 40×26 (đĩa vẽ thêm vệt sáng quay bằng code ở `RECORD`).
{
  const g = new Grid(40, 26);
  g.box(0, 0, 40, 9, { light: 'l', mid: 'm', dark: 'd' });
  g.ellipse(14, 4.5, 12, 3.4, 'v');
  g.ellipse(14, 4.5, 8, 2.2, 'u');
  g.ellipse(14, 4.5, 2.8, 1.2, 'r');
  g.set(14, 4, 'y');
  g.line(33, 2, 24, 4, 'a');
  g.rect(32, 1, 3, 3, 'a');
  g.set(33, 2, 'l');
  g.set(36, 6, 'r');
  g.set(37, 6, 'd');
  g.box(1, 9, 38, 14, { light: 'W', mid: 'w', dark: 'x' });
  g.rect(3, 11, 34, 1, 'x');
  g.rect(3, 16, 34, 1, 'x');
  g.rect(19, 13, 2, 1, 'y');
  g.rect(19, 18, 2, 1, 'y');
  g.rect(2, 23, 3, 3, 'k');
  g.rect(35, 23, 3, 3, 'k');
  sprites.TURNTABLE = {
    g,
    palette: {
      k: 0x2b2633,
      d: 0x4f4a5c,
      m: 0x777089,
      l: 0x9a93ac,
      v: 0x1f1c26,
      u: 0x34303d,
      r: 0xc0605a,
      y: 0xd9b45a,
      a: 0xc8c3d4,
      W: 0xb08661,
      w: 0x8c6649,
      x: 0x6a4b37,
    },
  };
  sprites.RECORD = { center: [14, 4.5], rx: 10, ry: 2.6 };
}

// Radio gỗ đỉnh vòm: mặt vải sọc, mặt số vàng, hai núm. 30×28.
{
  const g = new Grid(30, 28);
  g.ellipse(15, 12, 14, 11.5, 'w');
  g.rect(1, 12, 28, 13, 'w');
  g.outline();
  for (let y = 0; y < 28; y++)
    for (let x = 0; x < 30; x++) {
      if (g.get(x, y) !== 'w') continue;
      if (g.get(x - 1, y) === 'k' || g.get(x, y - 1) === 'k') g.set(x, y, 'W');
      else if (g.get(x + 1, y) === 'k' || g.get(x, y + 1) === 'k') g.set(x, y, 'x');
    }
  g.ellipse(15, 11.5, 9, 7.5, 'k');
  g.ellipse(15, 11.5, 8, 6.5, 'c');
  for (let x = 8; x <= 22; x += 2) for (let y = 4; y <= 18; y++) if (g.get(x, y) === 'c') g.set(x, y, 'C');
  g.rect(7, 20, 16, 3, 'k');
  g.rect(8, 21, 14, 1, 'y');
  g.set(15, 21, 'r');
  g.rect(4, 20, 2, 2, 'k');
  g.rect(24, 20, 2, 2, 'k');
  g.set(4, 20, 'd');
  g.set(24, 20, 'd');
  g.rect(4, 26, 4, 2, 'k');
  g.rect(22, 26, 4, 2, 'k');
  sprites.RADIO = {
    g,
    palette: {
      k: 0x2b2633,
      d: 0x4a4458,
      W: 0xb08661,
      w: 0x8c6649,
      x: 0x6a4b37,
      c: 0xcbb48c,
      C: 0xae9670,
      y: 0xe2c46e,
      r: 0xc0605a,
    },
  };
}

/** Một loa tròn: viền, màng, nắp giữa; ghi tâm và bán kính vào `cones` cho code vẽ màng phập phồng. */
function driver(g, cx, cy, r, cones) {
  g.ellipse(cx, cy, r, r, 'k');
  g.ellipse(cx, cy, r - 1, r - 1, 's');
  if (r >= 4) g.ellipse(cx, cy, r - 2, r - 2, 'c');
  g.ellipse(cx, cy, Math.max(1, r * 0.35), Math.max(1, r * 0.35), 'k');
  g.set(Math.floor(cx - r * 0.45), Math.floor(cy - r * 0.45), 'l');
  cones.push([cx, cy, r]);
}

// Loa thùng đứng: một loa nhỏ, một loa vừa, một loa trầm to. 24×46.
{
  const g = new Grid(24, 46),
    cones = [];
  g.box(0, 0, 24, 44, { light: 'l', mid: 'm', dark: 'd' });
  driver(g, 12, 7, 3, cones);
  driver(g, 12, 17, 5.5, cones);
  driver(g, 12, 32, 8.5, cones);
  g.rect(3, 41, 18, 1, 'd');
  g.set(19, 41, 'a');
  g.rect(2, 44, 4, 2, 'k');
  g.rect(18, 44, 4, 2, 'k');
  sprites.TOWER = {
    g,
    cones,
    palette: { k: 0x2b2633, l: 0x6e6680, m: 0x4f4860, d: 0x3a3448, s: 0x252130, c: 0x3d3850, a: 0x7fd18a },
  };
}

// Loa chồng kiểu ampli: đầu ampli có núm vặn, thùng dưới bốn loa sau mặt vải. 30×44.
{
  const g = new Grid(30, 44),
    cones = [];
  g.box(0, 0, 30, 10, { light: 'l', mid: 'm', dark: 'd' });
  g.rect(2, 2, 26, 1, 'y');
  for (const x of [4, 9, 14, 19]) {
    g.rect(x, 5, 2, 2, 'k');
    g.set(x, 5, 'a');
  }
  g.rect(24, 5, 3, 2, 'r');
  g.box(0, 9, 30, 33, { light: 'l', mid: 'm', dark: 'd' });
  g.rect(2, 11, 26, 29, 'g');
  for (let y = 11; y < 40; y += 2) g.rect(2, y, 26, 1, 'G');
  for (const [cx, cy] of [
    [8.5, 18.5],
    [21.5, 18.5],
    [8.5, 32],
    [21.5, 32],
  ])
    driver(g, cx, cy, 5.5, cones);
  g.rect(1, 42, 4, 2, 'k');
  g.rect(25, 42, 4, 2, 'k');
  sprites.STACK = {
    g,
    cones,
    palette: {
      k: 0x2b2633,
      l: 0x8e86a3,
      m: 0x6b6480,
      d: 0x4a4458,
      y: 0xd9b45a,
      a: 0xc8c3d4,
      r: 0xc0605a,
      g: 0x3a3448,
      G: 0x332d3f,
      s: 0x252130,
      c: 0x3d3850,
    },
  };
}

// Loa sân khấu trên chân ba càng. 24×48.
{
  const g = new Grid(24, 48),
    cones = [];
  g.box(1, 0, 22, 28, { light: 'l', mid: 'm', dark: 'd' });
  g.rect(3, 2, 18, 4, 'k');
  g.rect(4, 3, 16, 2, 'h');
  g.rect(5, 3, 14, 1, 'H');
  driver(g, 12, 17, 7.5, cones);
  g.rect(3, 26, 18, 1, 'd');
  g.rect(10, 28, 4, 2, 'k');
  g.rect(11, 28, 2, 2, 'p');
  g.rect(11, 30, 2, 12, 'p');
  g.rect(12, 30, 1, 12, 'q');
  g.line(11, 40, 3, 47, 'p');
  g.line(12, 40, 20, 47, 'p');
  g.rect(11, 42, 2, 6, 'p');
  g.outline();
  sprites.PA = {
    g,
    cones,
    palette: {
      k: 0x2b2633,
      l: 0x8e86a3,
      m: 0x6b6480,
      d: 0x4a4458,
      h: 0x575068,
      H: 0x8e86a3,
      s: 0x252130,
      c: 0x3d3850,
      p: 0x4a4458,
      q: 0x332d3f,
    },
  };
}

if (process.argv.includes('--show')) {
  for (const [name, s] of Object.entries(sprites)) {
    if (!s.g) continue;
    console.log(`${name} ${s.g.w}x${s.g.h}`);
    for (const r of s.g.rows()) console.log('|' + r + '|');
  }
  process.exit(0);
}

const hex = (n) => '0x' + n.toString(16).padStart(6, '0');
let out = `//! Hình pixel của góc nghe nhạc: mỗi hình là các hàng chữ, mỗi chữ một màu trong bảng màu (dấu cách: trong suốt).
//! Ánh sáng từ trên bên trái, viền tối \`k\`, màu dịu như đồ ở góc câu cá.

/// Một hình: các hàng (cùng độ dài), bảng màu chữ → màu.
pub struct Art {
    pub rows: &'static [&'static str],
    pub colors: &'static [(char, u32)],
}

impl Art {
    pub fn width(&self) -> f32 {
        self.rows.first().map_or(0, |r| r.chars().count()) as f32
    }

    pub fn height(&self) -> f32 {
        self.rows.len() as f32
    }

    pub fn color(&self, ch: char) -> Option<u32> {
        self.colors.iter().find(|(c, _)| *c == ch).map(|(_, color)| *color)
    }
}
`;
const docs = {
  BOOMBOX: 'Máy cát-sét: quai xách, hai loa tròn, ô băng giữa.',
  TURNTABLE: 'Mâm đĩa than trên tủ gỗ thấp (vệt sáng trên đĩa vẽ thêm bằng code, `RECORD`).',
  RADIO: 'Radio gỗ đỉnh vòm: mặt vải sọc, mặt số vàng.',
  TOWER: 'Loa thùng đứng: loa nhỏ, loa vừa, loa trầm to (màng loa phập phồng vẽ bằng code ở `TOWER_CONES`).',
  STACK: 'Loa chồng kiểu ampli: đầu ampli có núm, thùng bốn loa sau mặt vải (`STACK_CONES`).',
  PA: 'Loa sân khấu trên chân ba càng (`PA_CONES`).',
};
for (const [name, s] of Object.entries(sprites)) {
  if (!s.g) continue;
  const rows = s.g.rows();
  const used = new Set(rows.join('').replace(/ /g, ''));
  for (const ch of used) if (!(ch in s.palette)) throw new Error(`${name}: thiếu màu cho "${ch}"`);
  if (rows.some((r) => r.length !== rows[0].length)) throw new Error(`${name}: hàng lệch`);
  out += `\n/// ${docs[name]} ${s.g.w}×${s.g.h}.\npub const ${name}: Art = Art {\n    rows: &[\n`;
  for (const r of rows) out += `        "${r}",\n`;
  out += `    ],\n    colors: &[${Object.entries(s.palette)
    .filter(([c]) => used.has(c))
    .map(([c, v]) => `('${c}', ${hex(v)})`)
    .join(', ')}],\n};\n`;
  if (s.cones)
    out += `pub const ${name}_CONES: &[(f32, f32, f32)] = &[${s.cones.map(([x, y, r]) => `(${x.toFixed(1)}, ${y.toFixed(1)}, ${r.toFixed(1)})`).join(', ')}];\n`;
}
out += `\n/// Đĩa trên mâm \`TURNTABLE\`: tâm và bán kính (ô) cho vệt sáng quay.\npub const RECORD: ((f32, f32), (f32, f32)) = ((${sprites.RECORD.center[0].toFixed(1)}, ${sprites.RECORD.center[1].toFixed(1)}), (${sprites.RECORD.rx.toFixed(1)}, ${sprites.RECORD.ry.toFixed(1)}));\n`;
out = out.replace(/\r?\n/g, '\r\n');
const sheet = process.argv.indexOf('--sheet');
if (process.argv.includes('--check')) {
  const now = readFileSync(OUT, 'utf8').replace(/\r?\n/g, '\r\n');
  if (now !== out) {
    console.error('art.rs không khớp scripts/music-art.mjs: chạy node scripts/music-art.mjs');
    process.exit(1);
  }
  console.log('art.rs khớp script');
} else if (sheet > 0) {
  await drawSheet(process.argv[sheet + 1]);
} else {
  writeFileSync(OUT, out);
  console.log(`Đã ghi ${OUT}`);
}

/** Mọi món đứng trên mặt đất cạnh Boggo, cỡ thật, hàng trên nền ngày, hàng dưới nền đêm; bên phải phóng 4 lần. */
async function drawSheet(file) {
  if (!file) throw new Error('thiếu đường dẫn ảnh: --sheet <out.png>');
  const sharp = createRequire(join(ROOT, 'scripts/x.js'))('sharp');
  const list = Object.values(sprites).filter((s) => s.g);
  const gap = 10,
    H = 70;
  const W = 96 + list.reduce((sum, s) => sum + s.g.w + gap, 0) + gap;
  const raw = Buffer.alloc(W * H * 2 * 4);
  const put = (x, y, rgb) => {
    const i = (y * W + x) * 4;
    raw[i] = rgb >> 16;
    raw[i + 1] = (rgb >> 8) & 255;
    raw[i + 2] = rgb & 255;
    raw[i + 3] = 255;
  };
  for (const [row, bg] of [
    [0, 0x5a96d8],
    [1, 0x0e1430],
  ]) {
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) put(x, row * H + y, bg);
    let x0 = 96 + gap;
    for (const s of list) {
      const rows = s.g.rows();
      rows.forEach((r, y) =>
        [...r].forEach((ch, x) => {
          if (ch !== ' ') put(x0 + x, row * H + H - rows.length + y, s.palette[ch]);
        }),
      );
      x0 += s.g.w + gap;
    }
  }
  const pet = await sharp(join(ROOT, 'assets/sprites/c-boggo/idle.webp'))
    .extract({ left: 0, top: 0, width: 192, height: 192 })
    .resize(96, 96, { kernel: 'nearest' })
    .png()
    .toBuffer();
  const real = await sharp(raw, { raw: { width: W, height: H * 2, channels: 4 } })
    .composite([
      { input: pet, left: 0, top: H - 90 },
      { input: pet, left: 0, top: 2 * H - 90 },
    ])
    .png()
    .toBuffer();
  const big = await sharp(real)
    .resize(W * 4, H * 8, { kernel: 'nearest' })
    .png()
    .toBuffer();
  await sharp({ create: { width: W * 5 + 8, height: H * 8, channels: 4, background: '#ffffff' } })
    .composite([
      { input: real, left: 0, top: 0 },
      { input: big, left: W + 8, top: 0 },
    ])
    .png()
    .toFile(file);
  console.log(`Đã ghi ${file}`);
}
