// Pixel art of the decorations that focus sessions earn. They stand on the clock and beside it. It is written to
// crates/overlay/src/study_corner/art.rs for the overlay and to decorations.json for Settings. Change the art here, not in
// those files (rules: .claude/skills/music-art).
//
//   node scripts/study-art.mjs                 write both files
//   node scripts/study-art.mjs --check         do both files match this script?
//   node scripts/study-art.mjs --show          print the art, one letter per color
//   node scripts/study-art.mjs --sheet <png> [color] [from] [to]   the pieces at real size beside Boggo, by day and by
//                                              night, and enlarged
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { format, resolveConfig } from 'prettier';

import { drawSheet, Grid } from './pixel-art.mjs';

const OUT = join(process.cwd(), 'crates/overlay/src/study_corner/art.rs');
const OUT_JSON = join(process.cwd(), 'apps/desktop/src/features/focus/decorations.json');
const LINE = 0x2b2633;
const WOOD = { k: LINE, l: 0xb08661, m: 0x8c6649, d: 0x6a4b37 };

/** name → { g, doc, palettes }: each palette is one color of the piece. */
const sprites = {};
const add = (name, doc, g, ...palettes) => {
  // Empty rows at the bottom would leave the piece floating.
  while (g.c.at(-1).every((ch) => ch === ' ')) g.c.pop();
  while (g.c[0].every((ch) => ch === ' ')) g.c.shift();
  g.h = g.c.length;
  sprites[name] = { g, doc, palettes };
};

// --- Lamps ----------------------------------------------------------------------------------------------------------

{
  const g = new Grid(18, 21);
  g.rect(9, 18, 8, 2, 'd');
  g.rect(10, 17, 6, 1, 'm');
  g.line(13, 17, 15, 10, 'm');
  g.line(15, 10, 9, 4, 'm');
  g.line(14, 17, 16, 10, 'd');
  for (let i = 0; i < 5; i++) g.rect(6 - i, 3 + i, 5 + i, 1, i < 2 ? 'l' : 'c');
  g.rect(2, 8, 8, 1, 'd');
  g.rect(3, 9, 6, 1, 'g');
  g.outline();
  const arm = { k: LINE, m: 0x8e86a3, d: 0x57506a, g: 0xffe7a0 };
  add(
    'READING',
    'Desk lamp with a bent arm.',
    g,
    { ...arm, l: 0x8fb5a8, c: 0x5f8d80 },
    { ...arm, l: 0xe8968a, c: 0xc05f54 },
    { ...arm, l: 0xf2d27c, c: 0xd2a53e },
  );
}
{
  const g = new Grid(14, 20);
  g.rect(4, 7, 6, 9, 'w');
  g.rect(4, 7, 2, 9, 'W');
  g.rect(9, 7, 1, 9, 's');
  g.rect(8, 8, 1, 4, 'W');
  g.rect(6, 5, 1, 2, 'k');
  g.rect(6, 2, 2, 3, 'f');
  g.set(6, 1, 'f');
  g.set(7, 4, 'F');
  g.set(6, 4, 'F');
  g.rect(1, 16, 12, 1, 'l');
  g.rect(2, 17, 10, 1, 'm');
  g.rect(4, 18, 6, 1, 'd');
  g.outline();
  const flame = { k: LINE, f: 0xf6a83e, F: 0xfff0b0 };
  const dish = { l: 0xd9b45a, m: 0xb08f45, d: 0x846a32 };
  add(
    'CANDLE',
    'Candle on a brass dish.',
    g,
    { ...flame, ...dish, W: 0xfffaf0, w: 0xf0e4cc, s: 0xcdbd9f },
    { ...flame, ...dish, W: 0xf4b6b0, w: 0xd98a86, s: 0xae6562 },
    { ...flame, ...dish, W: 0xc9d8b4, w: 0xa0b886, s: 0x788f62 },
  );
}
{
  const g = new Grid(12, 22);
  g.rect(4, 1, 4, 2, 'm');
  for (const [y, x, w] of [
    [3, 4, 4],
    [4, 3, 6],
    [6, 3, 6],
    [8, 2, 8],
    [10, 2, 8],
    [12, 2, 8],
    [14, 3, 6],
  ])
    g.rect(x, y, w, 2, 'b');
  g.rect(3, 6, 1, 7, 'B');
  g.ellipse(6.5, 6, 1.6, 1.6, 'o');
  g.ellipse(5.5, 10.5, 2, 2.2, 'o');
  g.rect(7, 13, 2, 1, 'o');
  g.rect(3, 15, 6, 1, 'o');
  g.set(5, 9, 'O');
  g.set(6, 5, 'O');
  g.rect(3, 16, 6, 1, 'l');
  g.rect(3, 17, 6, 1, 'm');
  g.rect(2, 18, 8, 2, 'm');
  g.rect(2, 19, 8, 1, 'd');
  g.outline();
  const metal = { k: LINE, l: 0xc4bdd6, m: 0x8e86a3, d: 0x57506a };
  add(
    'LAVA',
    'Lava lamp.',
    g,
    { ...metal, b: 0x7a4a8c, B: 0xa678b8, o: 0xf08a5c, O: 0xffc79a },
    { ...metal, b: 0x2f6a80, B: 0x5f9fb4, o: 0x8fe0a0, O: 0xd8f8d4 },
    { ...metal, b: 0xa04a58, B: 0xcf7c86, o: 0xf6cf5c, O: 0xfff0b0 },
  );
}
{
  const g = new Grid(14, 18);
  g.rect(3, 1, 8, 2, 'm');
  g.rect(3, 1, 8, 1, 'l');
  g.rect(3, 3, 8, 1, 'b');
  g.rect(2, 4, 10, 11, 'b');
  g.rect(3, 15, 8, 1, 'b');
  g.rect(3, 5, 1, 8, 'B');
  for (const [x, y] of [
    [6, 6],
    [9, 8],
    [5, 10],
    [8, 12],
  ]) {
    g.set(x - 1, y, 'g');
    g.set(x + 1, y, 'g');
    g.set(x, y - 1, 'g');
    g.set(x, y + 1, 'g');
    g.set(x, y, 'G');
  }
  g.rect(3, 14, 8, 1, 'e');
  g.rect(4, 13, 2, 1, 'e');
  g.outline();
  const glass = { k: LINE, l: 0xb08661, m: 0x8c6649, e: 0x5f8a58 };
  add(
    'JAR',
    'Jar of fireflies.',
    g,
    { ...glass, b: 0x3d5a78, B: 0x8fb4cc, g: 0xc9b75a, G: 0xfff6b0 },
    { ...glass, b: 0x4a4472, B: 0x978fc4, g: 0xb07ac0, G: 0xffd8f4 },
    { ...glass, b: 0x2f5f5a, B: 0x86bfb4, g: 0x6cba8e, G: 0xdcffd8 },
  );
}
{
  const g = new Grid(18, 19);
  g.ellipse(9, 9, 8, 7.4, 'c');
  g.rect(0, 10, 18, 9, ' ');
  g.rect(2, 9, 14, 1, 'd');
  g.rect(4, 3, 4, 1, 'l');
  g.rect(3, 4, 3, 2, 'l');
  for (const [x, y] of [
    [8, 5],
    [12, 7],
    [5, 7],
  ])
    g.rect(x, y, 2, 2, 'w');
  g.rect(6, 10, 6, 7, 's');
  g.rect(6, 10, 2, 7, 'w');
  g.rect(11, 10, 1, 7, 'S');
  g.rect(5, 17, 8, 1, 'S');
  g.outline();
  const stem = { k: LINE, w: 0xfaf0dc, s: 0xecdcbd, S: 0xcbb692 };
  add(
    'MUSHROOM',
    'Mushroom lamp.',
    g,
    { ...stem, c: 0xd06a5e, d: 0xa44c45, l: 0xe8968a },
    { ...stem, c: 0x8b7fc0, d: 0x675c98, l: 0xb0a6da },
    { ...stem, c: 0x6fa88a, d: 0x4f8268, l: 0x9dcab0 },
  );
}
{
  const g = new Grid(16, 22);
  g.rect(6, 1, 4, 1, 'm');
  g.rect(5, 2, 1, 2, 'm');
  g.rect(10, 2, 1, 2, 'm');
  g.rect(4, 4, 8, 1, 'l');
  g.rect(3, 5, 10, 2, 'm');
  g.rect(3, 7, 10, 10, 'g');
  g.rect(3, 7, 1, 10, 'm');
  g.rect(12, 7, 1, 10, 'd');
  g.rect(5, 8, 2, 7, 'G');
  g.rect(7, 11, 3, 4, 'f');
  g.rect(8, 9, 1, 2, 'f');
  g.rect(8, 13, 1, 2, 'w');
  g.rect(3, 17, 10, 1, 'm');
  g.rect(2, 18, 12, 2, 'd');
  g.outline();
  const flame = { k: LINE, g: 0xf6dc96, G: 0xfff0c4, f: 0xec9a3e, w: 0xfff8e0 };
  add(
    'LANTERN',
    'Lantern with a candle.',
    g,
    { ...flame, l: 0xb7a26a, m: 0x8f7a48, d: 0x685732 },
    { ...flame, l: 0xd58a80, m: 0xb05c55, d: 0x83403c },
    { ...flame, l: 0x8fa6c4, m: 0x64799a, d: 0x475872 },
  );
}
{
  const g = new Grid(18, 21);
  g.ellipse(9, 8.5, 7.5, 7.5, 'm');
  g.ellipse(7.6, 7, 5.4, 5.4, 'l');
  for (const [x, y, w] of [
    [10, 4, 2],
    [5, 9, 3],
    [11, 10, 3],
    [8, 13, 2],
  ])
    g.rect(x, y, w, 2, 'd');
  g.rect(6, 16, 6, 1, 'w');
  g.rect(4, 17, 10, 2, 'W');
  g.outline();
  const stand = { k: LINE, w: 0xb08661, W: 0x8c6649 };
  add(
    'MOON',
    'Moon lamp on a wooden stand.',
    g,
    { ...stand, l: 0xfff2c8, m: 0xf0d993, d: 0xd2b56c },
    { ...stand, l: 0xeaf2ff, m: 0xbdd0ee, d: 0x93aacf },
    { ...stand, l: 0xffe3e0, m: 0xf0b8b4, d: 0xd0918f },
  );
}

// --- Small things for the desk --------------------------------------------------------------------------------------

{
  const g = new Grid(16, 14);
  g.rect(2, 2, 9, 10, 'm');
  g.rect(2, 2, 2, 10, 'l');
  g.rect(10, 2, 1, 10, 'd');
  g.rect(2, 11, 9, 1, 'd');
  g.rect(3, 2, 7, 1, 'c');
  g.rect(11, 4, 3, 1, 'm');
  g.rect(13, 4, 1, 5, 'd');
  g.rect(11, 8, 3, 1, 'd');
  g.rect(5, 6, 1, 2, 'h');
  g.rect(6, 7, 1, 2, 'h');
  g.rect(7, 6, 1, 2, 'h');
  g.outline();
  add(
    'MUG',
    'Mug with a heart, the steam is drawn in code.',
    g,
    { k: LINE, l: 0xfaf3e4, m: 0xe6d8bf, d: 0xbfae90, c: 0x7a5238, h: 0xc8635e },
    { k: LINE, l: 0xa9c7e0, m: 0x7fa3c4, d: 0x5d7f9f, c: 0x7a5238, h: 0xf4ecd8 },
    { k: LINE, l: 0xf0b9c0, m: 0xd98e99, d: 0xb06a76, c: 0x6d8a4c, h: 0xfaf3e4 },
  );
}
{
  const g = new Grid(14, 20);
  g.ellipse(7, 7.5, 4.6, 6, 'm');
  g.rect(4, 4, 2, 6, 'l');
  g.rect(9, 5, 1, 6, 'd');
  for (const [x, y] of [
    [7, 4],
    [6, 8],
    [8, 10],
    [4, 10],
  ])
    g.set(x, y, 'w');
  g.rect(6, 1, 3, 2, 'f');
  g.rect(2, 12, 10, 2, 'P');
  g.rect(3, 14, 8, 4, 'p');
  g.rect(3, 14, 2, 4, 'P');
  g.rect(10, 14, 1, 4, 'q');
  g.outline();
  const green = { k: LINE, l: 0x9cc58a, m: 0x6f9f66, d: 0x4f7a4c, w: 0xf0f4dc };
  add(
    'CACTUS',
    'Cactus with a flower.',
    g,
    { ...green, f: 0xec8fa6, P: 0xd08a62, p: 0xb56f4a, q: 0x8c5236 },
    { ...green, f: 0xf2c14e, P: 0xe6dcca, p: 0xcabda6, q: 0xa2957e },
    { ...green, f: 0xb79be0, P: 0x8aa8c8, p: 0x6a89ab, q: 0x4e6a88 },
  );
}
{
  const g = new Grid(18, 16);
  g.ellipse(9, 8.5, 7.5, 6.5, 'w');
  g.rect(0, 0, 18, 3, ' ');
  g.rect(4, 3, 10, 1, 'g');
  g.rect(3, 4, 12, 1, 'g');
  g.rect(3, 6, 1, 4, 'g');
  g.rect(5, 12, 8, 2, 's');
  g.rect(12, 9, 1, 4, 'v');
  g.rect(13, 8, 1, 2, 'v');
  g.rect(6, 7, 4, 3, 'f');
  g.rect(10, 6, 1, 1, 'F');
  g.rect(10, 8, 1, 1, 'f');
  g.rect(10, 9, 1, 2, 'F');
  g.set(6, 8, 'k');
  g.outline();
  const bowl = { k: LINE, g: 0xe2f3fa, w: 0x8fc4dc, s: 0xd9c08c, v: 0x5f9a68 };
  add(
    'FISHBOWL',
    'Goldfish bowl.',
    g,
    { ...bowl, f: 0xf08a3c, F: 0xd0662a },
    { ...bowl, f: 0xe85f6a, F: 0xbf4450 },
    { ...bowl, f: 0xf6f0e4, F: 0xe08a5a },
  );
}

{
  const g = new Grid(17, 11);
  g.box(1, 7, 16, 4, { light: 'r', mid: 'r', dark: 'R' });
  g.box(0, 4, 15, 4, { light: 'b', mid: 'b', dark: 'B' });
  g.box(2, 1, 14, 4, { light: 'y', mid: 'y', dark: 'Y' });
  for (const [x, y] of [
    [12, 9],
    [10, 6],
    [11, 3],
  ])
    g.rect(x, y - 1, 2, 2, 'w');
  add(
    'BOOKS',
    'A pile of three books.',
    g,
    { k: LINE, r: 0xb8625c, R: 0x8e4843, b: 0x6d8fb5, B: 0x4f6d90, y: 0xd0a855, Y: 0xa68341, w: 0xf0e4cc },
    { k: LINE, r: 0x6a9a72, R: 0x4c7454, b: 0xd9b98a, B: 0xb08f60, y: 0xc77f5c, Y: 0x9c5c3f, w: 0xf0e4cc },
    { k: LINE, r: 0x7a6fb0, R: 0x594f88, b: 0xe0a0b4, B: 0xb87488, y: 0x7fb8b0, Y: 0x568c85, w: 0xf0e4cc },
  );
}
{
  const g = new Grid(12, 21);
  g.line(7, 6, 9, 0, 's');
  g.line(8, 6, 10, 0, 's');
  g.rect(2, 5, 8, 1, 'w');
  g.rect(1, 6, 10, 2, 'w');
  g.rect(2, 8, 8, 6, 't');
  g.rect(2, 8, 2, 6, 'T');
  g.rect(9, 8, 1, 6, 'd');
  g.rect(3, 14, 6, 4, 't');
  g.rect(3, 14, 1, 4, 'T');
  g.rect(3, 18, 6, 1, 'd');
  for (const [x, y] of [
    [3, 17],
    [5, 16],
    [7, 17],
    [4, 14],
    [7, 14],
  ])
    g.rect(x, y, 1, 1, 'p');
  g.rect(5, 18, 1, 1, 'p');
  g.rect(7, 18, 1, 1, 'p');
  g.outline();
  const cup = { k: LINE, w: 0xf6f0e4, p: 0x4a3038 };
  add(
    'BOBA',
    'Cup of bubble tea.',
    g,
    { ...cup, s: 0xd8646a, T: 0xe8c9a0, t: 0xd0a676, d: 0xa87f52 },
    { ...cup, s: 0x5a9a78, T: 0xcfe0aa, t: 0xa8c47e, d: 0x7f9a5a },
    { ...cup, s: 0x7a6fc0, T: 0xe0c8ec, t: 0xc0a0d6, d: 0x9678b0 },
  );
}
{
  const g = new Grid(14, 19);
  g.rect(1, 1, 12, 2, 'm');
  g.rect(1, 1, 12, 1, 'l');
  g.rect(1, 16, 12, 2, 'm');
  g.rect(1, 17, 12, 1, 'd');
  for (let i = 0; i < 6; i++) {
    g.rect(3 + Math.floor(i * 0.7), 3 + i, 8 - 2 * Math.floor(i * 0.7), 1, 'b');
    g.rect(3 + Math.floor(i * 0.7), 15 - i, 8 - 2 * Math.floor(i * 0.7), 1, 'b');
  }
  g.rect(6, 9, 2, 1, 's');
  g.rect(4, 5, 6, 1, 's');
  g.rect(5, 6, 4, 1, 's');
  g.rect(5, 7, 4, 1, 's');
  g.rect(6, 8, 2, 1, 's');
  g.rect(6, 10, 1, 3, 's');
  g.rect(5, 13, 4, 1, 's');
  g.rect(4, 14, 6, 1, 's');
  g.rect(3, 15, 8, 1, 'S');
  g.outline();
  const frame = { ...WOOD, b: 0xdcecf4 };
  add(
    'HOURGLASS',
    'Hourglass.',
    g,
    { ...frame, s: 0xe8b85c, S: 0xc8943c },
    { ...frame, s: 0xe88fa4, S: 0xc46a80 },
    { ...frame, s: 0x7fa8dc, S: 0x5a82b8 },
  );
}
{
  const g = new Grid(14, 21);
  const pencil = (x, y, ch) => {
    g.rect(x, y + 2, 2, 11 - y, ch);
    g.set(x, y + 1, 'w');
    g.set(x + 1, y + 1, 'w');
    g.set(x, y, 'k');
  };
  pencil(3, 4, 'a');
  pencil(6, 1, 'b');
  pencil(9, 3, 'c');
  g.rect(2, 11, 10, 8, 'm');
  g.rect(2, 11, 10, 1, 'l');
  g.rect(2, 11, 2, 8, 'l');
  g.rect(11, 12, 1, 7, 'd');
  g.rect(2, 18, 10, 1, 'd');
  g.rect(5, 14, 5, 2, 'w');
  g.outline();
  const pens = { k: LINE, w: 0xf4e4c4, a: 0xe0b03e, b: 0xc8635e, c: 0x5f9a68 };
  add(
    'PENCILS',
    'Cup of pencils.',
    g,
    { ...pens, l: 0x9db4d6, m: 0x7590b8, d: 0x546d92 },
    { ...pens, l: 0xf0b9c0, m: 0xd98e99, d: 0xb06a76 },
    { ...pens, l: 0xe6dcca, m: 0xcabda6, d: 0xa2957e },
  );
}

// --- Toys -----------------------------------------------------------------------------------------------------------

{
  const g = new Grid(18, 16);
  g.ellipse(8, 11, 6.6, 4, 'y');
  g.rect(1, 7, 3, 2, 'y');
  g.ellipse(11.5, 5, 4, 4, 'y');
  g.rect(9, 2, 3, 2, 'Y');
  g.rect(4, 8, 4, 1, 'Y');
  g.rect(5, 10, 5, 2, 'd');
  g.rect(5, 10, 4, 1, 'Y');
  g.rect(3, 14, 10, 1, 'd');
  g.rect(12, 4, 1, 2, 'k');
  g.rect(15, 5, 2, 2, 'o');
  g.rect(15, 6, 2, 1, 'O');
  g.outline();
  add(
    'DUCK',
    'Rubber duck.',
    g,
    { k: LINE, Y: 0xfff0a0, y: 0xf6cf4c, d: 0xd2a332, o: 0xf08a3c, O: 0xc8662a },
    { k: LINE, Y: 0xffe0e6, y: 0xf0aab8, d: 0xc87f90, o: 0xf0b04c, O: 0xc8862a },
    { k: LINE, Y: 0xd4f0f4, y: 0x98cede, d: 0x6ca2b8, o: 0xf08a3c, O: 0xc8662a },
  );
}
{
  // Asleep, rolled up with its head on its paws.
  const g = new Grid(18, 13);
  g.ellipse(10, 8, 7, 4.4, 'c');
  g.ellipse(5.5, 7.5, 4.2, 3.6, 'c');
  g.rect(2, 2, 2, 3, 'c');
  g.rect(7, 2, 2, 3, 'c');
  g.rect(3, 4, 5, 1, 'c');
  g.rect(3, 7, 2, 1, 'k');
  g.rect(7, 7, 2, 1, 'k');
  g.set(5, 8, 'n');
  for (const x of [11, 13, 15]) g.rect(x, 4, 1, 3, 'C');
  g.rect(9, 10, 7, 1, 'C');
  g.rect(8, 11, 7, 1, 'C');
  g.outline();
  add(
    'KITTEN',
    'Sleeping kitten.',
    g,
    { k: LINE, c: 0xe8a860, C: 0xc07f3c, n: 0xd0706a },
    { k: LINE, c: 0xf2ece0, C: 0xcfc4b0, n: 0xd0706a },
    { k: LINE, c: 0x8a849a, C: 0x625c74, n: 0xe09a94 },
  );
}
{
  const g = new Grid(16, 20);
  g.ellipse(4, 3.5, 2.4, 2.4, 'm');
  g.ellipse(12, 3.5, 2.4, 2.4, 'm');
  g.ellipse(8, 6.5, 5.4, 4.8, 'm');
  g.ellipse(8, 14, 4.8, 4.6, 'm');
  g.ellipse(8, 14.5, 2.8, 3, 'l');
  g.ellipse(3, 13, 1.8, 2.6, 'm');
  g.ellipse(13, 13, 1.8, 2.6, 'm');
  g.ellipse(4, 17.4, 2.4, 1.7, 'm');
  g.ellipse(12, 17.4, 2.4, 1.7, 'm');
  g.rect(6, 7, 4, 3, 'l');
  g.rect(7, 7, 2, 1, 'k');
  g.rect(5, 5, 1, 2, 'k');
  g.rect(10, 5, 1, 2, 'k');
  g.rect(5, 11, 6, 1, 'r');
  g.rect(7, 11, 2, 2, 'r');
  g.outline();
  add(
    'TEDDY',
    'Teddy bear with a scarf.',
    g,
    { k: LINE, m: 0xb98658, l: 0xead0a4, r: 0xc8544e },
    { k: LINE, m: 0xe6dccb, l: 0xfaf4e6, r: 0x5f8fc0 },
    { k: LINE, m: 0xd99aa8, l: 0xf8dce0, r: 0x8b7fc0 },
  );
}
{
  const g = new Grid(16, 18);
  g.ellipse(8, 7.5, 6.6, 6.6, 'b');
  g.rect(2, 10, 12, 3, 'w');
  g.rect(3, 13, 10, 1, 'w');
  g.rect(7, 4, 2, 1, 't');
  g.rect(6, 5, 4, 2, 't');
  g.rect(5, 7, 6, 2, 't');
  g.rect(4, 9, 8, 1, 't');
  g.rect(7, 10, 2, 1, 'm');
  g.rect(3, 4, 1, 3, 'B');
  g.rect(4, 3, 1, 1, 'B');
  for (const [x, y] of [
    [10, 3],
    [12, 6],
    [4, 6],
    [6, 2],
  ])
    g.set(x, y, 'w');
  g.rect(2, 14, 12, 1, 'l');
  g.rect(2, 15, 12, 2, 'm');
  g.rect(2, 16, 12, 1, 'd');
  g.outline();
  add(
    'SNOWGLOBE',
    'Snow globe with a tree.',
    g,
    { ...WOOD, b: 0x8fc0de, B: 0xd8eef8, w: 0xf8fbff, t: 0x4f8a60 },
    { ...WOOD, b: 0x4c5688, B: 0x98a2d0, w: 0xf8fbff, t: 0x6fae90 },
    { ...WOOD, b: 0xe8b0a4, B: 0xf8ddd4, w: 0xfffaf4, t: 0xc0605a },
  );
}
{
  const g = new Grid(18, 17);
  g.line(12, 5, 16, 0, 'a');
  g.rect(1, 5, 16, 10, 'm');
  g.rect(1, 5, 16, 1, 'l');
  g.rect(1, 5, 1, 10, 'l');
  g.rect(1, 14, 16, 1, 'd');
  g.rect(16, 6, 1, 9, 'd');
  g.ellipse(6, 10, 3, 3, 'k');
  for (const [x, y] of [
    [5, 8],
    [7, 8],
    [4, 10],
    [6, 10],
    [5, 12],
    [7, 12],
  ])
    g.set(x, y, 'g');
  g.rect(10, 7, 6, 3, 'w');
  g.rect(13, 7, 1, 3, 'r');
  g.rect(10, 11, 2, 2, 'k');
  g.rect(14, 11, 2, 2, 'k');
  g.outline();
  const parts = { k: LINE, a: 0xb8b2c8, g: 0x8e86a3, w: 0xf6ecc8, r: 0xc8544e };
  add(
    'RADIO',
    'Little radio.',
    g,
    { ...parts, l: 0xe8968a, m: 0xc8635e, d: 0x974540 },
    { ...parts, l: 0x9dcab0, m: 0x6fa88a, d: 0x4f8268 },
    { ...parts, l: 0xf0dcb4, m: 0xd6b87e, d: 0xa88c56 },
  );
}
{
  const g = new Grid(18, 19);
  // On a stand: the band goes over it, the cups hang on both sides.
  g.rect(8, 4, 2, 12, 'W');
  g.rect(5, 16, 8, 2, 'W');
  g.rect(5, 16, 8, 1, 'w');
  for (let a = 0; a <= 180; a += 4) {
    const r = (a * Math.PI) / 180;
    g.set(8.5 + 5.6 * Math.cos(r), 8 - 6 * Math.sin(r), 'm');
    g.set(8.5 + 4.8 * Math.cos(r), 8 - 5 * Math.sin(r), 'd');
  }
  g.rect(1, 7, 4, 7, 'm');
  g.rect(1, 7, 1, 7, 'l');
  g.rect(4, 8, 2, 5, 'c');
  g.rect(13, 7, 4, 7, 'm');
  g.rect(16, 7, 1, 7, 'd');
  g.rect(12, 8, 2, 5, 'c');
  g.outline();
  const stand = { k: LINE, w: 0xb08661, W: 0x8c6649, c: 0x57506a };
  add(
    'HEADPHONES',
    'Headphones on a stand.',
    g,
    { ...stand, l: 0xf0b9c0, m: 0xe08a9a, d: 0xb4637a },
    { ...stand, l: 0xb8dcf0, m: 0x7fb4d8, d: 0x5688ac },
    { ...stand, l: 0xfaf4e6, m: 0xe0d4bc, d: 0xb0a288 },
  );
}
{
  const g = new Grid(16, 20);
  g.rect(7, 1, 2, 1, 'r');
  g.rect(7, 2, 1, 2, 'd');
  g.rect(3, 4, 10, 6, 'm');
  g.rect(3, 4, 10, 1, 'l');
  g.rect(3, 4, 1, 6, 'l');
  g.rect(12, 5, 1, 5, 'd');
  g.rect(5, 6, 2, 2, 'e');
  g.rect(9, 6, 2, 2, 'e');
  g.rect(6, 9, 4, 1, 'd');
  g.rect(4, 11, 8, 5, 'm');
  g.rect(4, 11, 1, 5, 'l');
  g.rect(11, 11, 1, 5, 'd');
  g.rect(6, 12, 4, 2, 'r');
  g.rect(2, 11, 1, 4, 'd');
  g.rect(13, 11, 1, 4, 'd');
  g.rect(4, 17, 3, 2, 'd');
  g.rect(9, 17, 3, 2, 'd');
  g.outline();
  const bulbs = { k: LINE, e: 0xfff0a0, r: 0xe0705c };
  add(
    'ROBOT',
    'Tin robot.',
    g,
    { ...bulbs, l: 0xcfdae6, m: 0x9fb2c6, d: 0x6e8298 },
    { ...bulbs, l: 0xf4dc9c, m: 0xdcb45c, d: 0xa88238 },
    { ...bulbs, l: 0xb6e0d0, m: 0x7fbca6, d: 0x558c7a },
  );
}

// --- On the ground between the clock and the pet ----------------------------------------------------------------------

{
  const g = new Grid(36, 44);
  const leaf = (cx, cy, rx, ry, tip) => {
    g.ellipse(cx, cy, rx, ry, 'm');
    g.ellipse(cx - rx * 0.25, cy - ry * 0.3, rx * 0.6, ry * 0.5, 'l');
    g.line(cx, cy, tip[0], tip[1], 'd');
  };
  g.line(17, 31, 10, 18, 'd');
  g.line(18, 31, 18, 12, 'd');
  g.line(19, 31, 27, 17, 'd');
  leaf(8.5, 21, 6.5, 4.6, [13, 25]);
  leaf(28, 20.5, 6.4, 4.6, [23, 25]);
  leaf(10.5, 10.5, 6.6, 5, [16, 16]);
  leaf(26, 9.5, 6.4, 5, [20, 16]);
  leaf(18, 6.5, 5.4, 5, [18, 14]);
  g.rect(9, 30, 18, 3, 'P');
  g.rect(10, 33, 16, 9, 'p');
  g.rect(10, 33, 3, 9, 'P');
  g.rect(24, 33, 2, 9, 'q');
  g.rect(12, 41, 12, 2, 'q');
  g.outline();
  const green = { k: LINE, l: 0x93be78, m: 0x6f9a5a, d: 0x4f7444 };
  add(
    'PLANT',
    'Big potted plant.',
    g,
    { ...green, P: 0xe6dcca, p: 0xcabda6, q: 0xa2957e },
    { ...green, P: 0xd08a62, p: 0xb56f4a, q: 0x8c5236 },
    { ...green, P: 0x8aa8c8, p: 0x6a89ab, q: 0x4e6a88 },
  );
}
{
  const g = new Grid(32, 42);
  g.ellipse(15.5, 15.5, 12, 12, 'w');
  g.ellipse(13, 12, 7.5, 7, 'W');
  g.rect(7, 9, 7, 4, 'e');
  g.rect(8, 13, 5, 4, 'e');
  g.rect(10, 17, 3, 5, 'e');
  g.rect(17, 7, 7, 4, 'e');
  g.rect(18, 11, 6, 4, 'e');
  g.rect(19, 15, 3, 4, 'e');
  g.rect(22, 20, 3, 2, 'e');
  g.rect(7, 9, 5, 1, 'E');
  g.rect(17, 7, 5, 1, 'E');
  for (let a = -70; a <= 110; a += 4) {
    const r = (a * Math.PI) / 180;
    g.set(15 + 14.2 * Math.cos(r), 15 + 14.2 * Math.sin(r), 'y');
  }
  g.rect(14, 29, 4, 7, 'm');
  g.rect(14, 29, 1, 7, 'l');
  g.rect(10, 36, 12, 2, 'm');
  g.rect(8, 38, 16, 3, 'd');
  g.rect(8, 38, 16, 1, 'l');
  g.outline();
  add(
    'GLOBE',
    'Globe on a stand.',
    g,
    { ...WOOD, w: 0x6e9fc6, W: 0x92bcdc, e: 0x8fb56e, E: 0xb2d090, y: 0xd9b45a },
    { ...WOOD, w: 0xcdb58a, W: 0xe2cfa8, e: 0x9b7a50, E: 0xb8986a, y: 0x8f7a48 },
    { ...WOOD, w: 0x4c5688, W: 0x6b77ad, e: 0xb59bd8, E: 0xd2bfec, y: 0xc4cbe0 },
  );
}
{
  const g = new Grid(44, 30);
  g.ellipse(22, 19, 20, 9.6, 'm');
  g.ellipse(18, 15.5, 13, 5, 'l');
  g.rect(3, 26, 38, 2, 'd');
  g.ellipse(23, 12, 10.5, 5.6, 'c');
  g.ellipse(13.5, 11, 5.6, 5, 'c');
  g.rect(9, 4, 2, 3, 'c');
  g.rect(15, 4, 2, 3, 'c');
  g.rect(10, 12, 2, 1, 'k');
  g.rect(14, 12, 2, 1, 'k');
  g.set(13, 13, 'n');
  for (const x of [20, 24, 28]) g.rect(x, 7, 2, 4, 'C');
  g.rect(28, 15, 8, 2, 'C');
  g.rect(26, 16, 4, 1, 'C');
  g.outline();
  const seat = (l, m, d) => ({ k: LINE, l, m, d });
  add(
    'BEANBAG',
    'Beanbag with a sleeping cat.',
    g,
    { ...seat(0x9db4d6, 0x7590b8, 0x546d92), c: 0xe8a860, C: 0xc07f3c, n: 0xd0706a },
    { ...seat(0xdba0a0, 0xbd7878, 0x935757), c: 0xf2ece0, C: 0xcfc4b0, n: 0xd0706a },
    { ...seat(0xa9c496, 0x809f6c, 0x5e7a4e), c: 0x7a7488, C: 0x575068, n: 0xe09a94 },
  );
}

{
  const g = new Grid(32, 44);
  // The legs stand behind the picture.
  g.line(9, 26, 5, 42, 'm');
  g.line(10, 26, 6, 42, 'd');
  g.line(22, 26, 26, 42, 'm');
  g.line(21, 26, 25, 42, 'd');
  g.rect(15, 1, 2, 4, 'm');
  g.rect(15, 28, 2, 12, 'd');
  g.box(2, 5, 28, 23, { light: 'W', mid: 'W', dark: 'w' });
  g.rect(4, 7, 24, 18, 's');
  g.rect(4, 13, 24, 5, 'S');
  g.ellipse(21, 11, 2.6, 2.6, 'y');
  for (let i = 0; i < 8; i++) g.rect(11 - i, 11 + i, 1 + 2 * i, 1, 'h');
  for (let i = 0; i < 6; i++) g.rect(20 - i, 14 + i, 1 + 2 * i, 1, 'H');
  for (let i = 0; i < 3; i++) g.rect(11 - i, 11 + i, 1 + 2 * i, 1, 'c');
  g.rect(4, 20, 24, 5, 'f');
  g.rect(4, 20, 24, 1, 'F');
  g.rect(4, 28, 24, 2, 'l');
  g.outline();
  const wood = { ...WOOD, W: 0xf6efe0, w: 0xd8ccb4 };
  add(
    'EASEL',
    'Mountain painting on an easel.',
    g,
    {
      ...wood,
      s: 0x8fb9dc,
      S: 0xb5d3e8,
      y: 0xfbeebc,
      h: 0x6d86a8,
      H: 0x57708f,
      c: 0xf4f8fc,
      f: 0x6f9a5a,
      F: 0x93be78,
    },
    {
      ...wood,
      s: 0xe89a78,
      S: 0xf4c08a,
      y: 0xfff0b8,
      h: 0x8a5a78,
      H: 0x6d4664,
      c: 0xf6d6c4,
      f: 0x5a4a6a,
      F: 0x7a658a,
    },
    {
      ...wood,
      s: 0x36427a,
      S: 0x505e9a,
      y: 0xf6ecc4,
      h: 0x5d6aa0,
      H: 0x47538a,
      c: 0xd8e0f8,
      f: 0x2f4a5a,
      F: 0x4a6c78,
    },
  );
}
{
  const g = new Grid(38, 43);
  // The tripod.
  for (const [x, ch] of [
    [7, 'm'],
    [18, 'd'],
    [29, 'm'],
  ]) {
    g.line(18, 20, x, 41, ch);
    g.line(19, 20, x + 1, 41, ch);
  }
  g.rect(12, 32, 13, 1, 'l');
  // The tube points up to the left, thick at the front.
  for (let i = 0; i <= 26; i++) {
    const x = 5 + i;
    const y = 5 + i * 0.5;
    const thick = i < 5 ? 8 : i < 17 ? 6 : 4;
    const top = Math.round(y - thick / 2 + 2);
    for (let j = 0; j < thick; j++) {
      const ring = i < 2 || i === 5 || i === 17;
      g.set(x, top + j, ring ? 'y' : j === 0 ? 'B' : j >= thick - 2 ? 'D' : 'b');
    }
  }
  g.rect(3, 4, 2, 6, 'g');
  g.rect(32, 18, 3, 3, 'k');
  g.rect(17, 17, 4, 4, 'y');
  g.outline();
  const brass = { ...WOOD, y: 0xd9b45a, g: 0xcfeaf4 };
  add(
    'TELESCOPE',
    'Telescope on a tripod.',
    g,
    { ...brass, B: 0x8fa6c4, b: 0x64799a, D: 0x475872 },
    { ...brass, B: 0xf6efe0, b: 0xdccfb6, D: 0xaea084 },
    { ...brass, B: 0xd58a80, b: 0xb05c55, D: 0x83403c },
  );
}
{
  const g = new Grid(22, 46);
  g.rect(9, 1, 4, 5, 'd');
  for (const y of [2, 4]) {
    g.set(8, y, 'y');
    g.set(13, y, 'y');
  }
  g.rect(10, 6, 2, 18, 'n');
  for (const y of [9, 13, 17, 21]) g.rect(10, y, 2, 1, 'y');
  g.ellipse(11, 27, 6.4, 5.2, 'm');
  g.ellipse(11, 36.5, 9, 7.4, 'm');
  g.ellipse(9.5, 26, 3.6, 3, 'l');
  g.ellipse(8.5, 35, 4.6, 4.4, 'l');
  g.rect(10, 22, 2, 5, 'n');
  g.ellipse(11, 31, 2.8, 2.8, 'k');
  g.rect(8, 38, 6, 2, 'n');
  g.rect(10, 28, 1, 10, 's');
  g.rect(12, 28, 1, 10, 's');
  g.outline();
  const parts = { k: LINE, d: 0x6a4b37, n: 0x4f3a30, y: 0xd9b45a, s: 0xf0e4cc };
  add(
    'GUITAR',
    'Guitar.',
    g,
    { ...parts, m: 0xd0914c, l: 0xecbc78 },
    { ...parts, m: 0xb05048, l: 0xdc8478 },
    { ...parts, m: 0x5d86a8, l: 0x94b8d2 },
  );
}
{
  const g = new Grid(34, 32);
  g.box(1, 13, 20, 18, { light: 'A', mid: 'a', dark: 'q' });
  g.rect(9, 14, 4, 16, 'w');
  g.box(18, 18, 15, 13, { light: 'B', mid: 'b', dark: 'D' });
  g.rect(24, 19, 3, 11, 'y');
  g.rect(19, 23, 13, 2, 'y');
  g.box(5, 4, 12, 10, { light: 'C', mid: 'c', dark: 'e' });
  g.rect(10, 5, 2, 8, 'y');
  // Bows.
  g.rect(7, 2, 3, 2, 'y');
  g.rect(12, 2, 3, 2, 'y');
  g.rect(10, 3, 2, 1, 'y');
  g.rect(21, 16, 3, 2, 'w');
  g.rect(27, 16, 3, 2, 'w');
  g.rect(24, 17, 3, 1, 'w');
  g.outline();
  const ribbon = { k: LINE, w: 0xfaf4e6, y: 0xf0cc6a };
  const box = (l, m, d) => [l, m, d];
  const pile = ([A, a, q], [B, b, D], [C, c, e]) => ({ ...ribbon, A, a, q, B, b, D, C, c, e });
  const red = box(0xe8968a, 0xc8635e, 0x974540);
  const green = box(0x9dcab0, 0x6fa88a, 0x4f8268);
  const blue = box(0x9db4d6, 0x7590b8, 0x546d92);
  const violet = box(0xc2b4e4, 0x9a88cc, 0x7264a4);
  const pink = box(0xf4c4cc, 0xe09aa8, 0xb46e7e);
  add('GIFTS', 'Pile of presents.', g, pile(red, green, blue), pile(violet, pink, green), pile(blue, violet, red));
}

if (process.argv.includes('--show')) {
  for (const [name, { g }] of Object.entries(sprites)) {
    console.log(`${name} ${g.w}x${g.h}`);
    for (const row of g.rows()) console.log(`|${row}|`);
  }
  process.exit(0);
}

const hex = (n) => `0x${n.toString(16).padStart(6, '0')}`;
let out = `//! Pixel art of the decorations for the study corner, written by scripts/study-art.mjs: change it there.

/// One picture: its rows, one letter per cell (a space is empty), and what the letters mean in each of its colors.
pub struct Art {
    pub rows: &'static [&'static str],
    pub palettes: &'static [&'static [(char, u32)]],
}

impl Art {
    pub fn width(&self) -> f32 {
        self.rows.first().map_or(0, |r| r.len()) as f32
    }

    pub fn height(&self) -> f32 {
        self.rows.len() as f32
    }
}
`;
for (const [name, { g, doc, palettes }] of Object.entries(sprites)) {
  const rows = g.rows();
  const used = [...new Set(rows.join('').replaceAll(' ', ''))].sort();
  out += `\n/// ${doc} ${g.w}×${g.h}.\npub const ${name}: Art = Art {\n    rows: &[\n${rows.map((r) => `        "${r}",\n`).join('')}    ],\n    palettes: &[\n`;
  for (const palette of palettes) {
    for (const ch of used) if (!(ch in palette)) throw new Error(`${name}: no color for "${ch}"`);
    out += `        &[\n${used.map((ch) => `            ('${ch}', ${hex(palette[ch])}),\n`).join('')}        ],\n`;
  }
  out += '    ],\n};\n';
}
// The same for Settings, in the order of the Rust file.
const decorations = Object.fromEntries(
  Object.entries(sprites).map(([name, { g, palettes }]) => {
    const used = [...new Set(g.rows().join('').replaceAll(' ', ''))].sort();
    const css = (n) => `#${n.toString(16).padStart(6, '0')}`;
    const colors = palettes.map((palette) => Object.fromEntries(used.map((ch) => [ch, css(palette[ch])])));
    return [name.toLowerCase(), { rows: g.rows(), colors }];
  }),
);
const json = await format(JSON.stringify(decorations), { ...(await resolveConfig(OUT_JSON)), parser: 'json' });
const sheet = process.argv.indexOf('--sheet');
if (process.argv.includes('--check')) {
  // rustfmt breaks the lines its own way.
  const bare = (text) => text.replace(/\s+/g, '').replace(/,(?=[\])}])/g, '');
  if (bare(readFileSync(OUT, 'utf8')) !== bare(out) || bare(readFileSync(OUT_JSON, 'utf8')) !== bare(json)) {
    console.error('art.rs or decorations.json does not match: run node scripts/study-art.mjs');
    process.exit(1);
  }
  console.log('art.rs and decorations.json match the script');
} else if (sheet > 0) {
  const [file, color = 0, from = 0, to] = process.argv.slice(sheet + 1);
  const shown = Object.values(sprites).slice(Number(from), to && Number(to));
  await drawSheet(
    file,
    shown.map(({ g, palettes }) => ({ g, palette: palettes[Number(color)] })),
  );
} else {
  writeFileSync(OUT, out);
  writeFileSync(OUT_JSON, json);
  console.log(`Wrote ${OUT} and ${OUT_JSON}`);
}
