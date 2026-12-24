// Drawing tools shared by the scripts that make the pixel art of the corners (music-art.mjs, study-art.mjs).
import { createRequire } from 'node:module';
import { join } from 'node:path';

const ROOT = process.cwd();

export class Grid {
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

/** Mọi món đứng trên mặt đất cạnh Boggo, cỡ thật, hàng trên nền ngày, hàng dưới nền đêm; bên phải phóng 4 lần. */
export async function drawSheet(file, list) {
  if (!file) throw new Error('thiếu đường dẫn ảnh: --sheet <out.png>');
  const sharp = createRequire(join(ROOT, 'scripts/x.js'))('sharp');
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
