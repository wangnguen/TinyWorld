#!/usr/bin/env node
// Build the shared fish tables in packages/core/src/fish. Run node scripts/fish.mjs to write or --check to verify.
// Use --preview <file.png> with optional --only=a,b and --variants=moon,snow to inspect artwork.
// Species live in scripts/fish/<group>.mjs. See draw.mjs for parameterized art and hand-drawn shapes.
// Each id has a tier and a size range in cm that controls its underwater silhouette.
// Conditions in only restrict spawns. Each matching more condition multiplies the weight by RATES.boost.
// Time periods start at 05:00, 07:00, 17:00 and 19:00. Weather and mutations follow the current pond.
// Set art.seed to fix spot placement, otherwise the id determines it. Names and hints live in core i18n.
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

import { fish, refine, variant } from './fish/draw.mjs';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const OUT = join(ROOT, 'packages/core/src/fish');

/** Keep the Rust and TypeScript readers in fish book order. The check below verifies both. */
const GROUPS = ['common', 'rare', 'epic', 'legend', 'seasons', 'ponds', 'junk'];

/**
 * Roll junk first, then tier and species. Mutation odds follow the legendary tier.
 * Gold and albino are always eligible. Each catch gets at most one variant, including pond weather.
 * Ramps hold dark, middle and light tones. Missing eye colors preserve the original eyes.
 */
const RATES = {
  junk: 0.08,
  tiers: { common: 58, rare: 27, epic: 9.5, legend: 5.5 },
  boost: 3,
  variants: { albino: 0.015, gold: 0.005, weather: 0.08 },
  ramps: {
    albino: ['#a8807c', '#e6c3bc', '#fff7f1'],
    gold: ['#6e4108', '#cf9420', '#ffeaa2'],
    moon: ['#26305e', '#8a9ad8', '#f2f4ff'],
    snow: ['#4e6e90', '#bcd8ee', '#ffffff'],
    aurora: ['#173f52', '#36d6a0', '#d8a8ff'],
    thunder: ['#2a1a5a', '#7a68e8', '#fff27a'],
    heat: ['#5a1006', '#e4501a', '#ffd25a'],
    fog: ['#5e5e6e', '#b4b4c2', '#eeeef4'],
    wind: ['#1e5a4e', '#7ccfb6', '#effff8'],
    sun: ['#7a3a1e', '#f4a05a', '#fff2d0'],
    cloud: ['#2c3a56', '#8a9cc0', '#eef3fb'],
    rain: ['#0e2e52', '#3a86c8', '#cfeaff'],
    rainbow: ['#4a2a7a', '#e8607a', '#ffe680'],
    meteor: ['#1a1030', '#9a4ac0', '#ffe6b0'],
    mist: ['#36285a', '#9a7ce0', '#f2ecff'],
    bubbles: ['#0c4452', '#46c4d6', '#e6ffff'],
  },
  eyes: { albino: '#b8322a', thunder: '#fff27a', heat: '#ffe060' },
  /** Fraction of the size range at which a catch qualifies as huge. */
  record: 0.9,
};

/** Derive missing seeds from IDs so inserting species leaves existing patterns intact. */
function idSeed(id) {
  let h = 2166136261;
  for (const ch of id) h = Math.imul(h ^ ch.codePointAt(0), 16777619);
  return 1000 + ((h >>> 0) % 100000);
}

function entry(s) {
  const art = s.hand ?? fish(s.art, s.art.seed ?? idSeed(s.id));
  const out = { id: s.id, tier: s.tier };
  if (s.size) out.size = s.size;
  if (s.only) out.only = s.only;
  if (s.more) out.more = s.more;
  out.rows = art.rows;
  // Draw the refined image at twice the resolution. Avoid rounding the thin corners of hand-drawn junk.
  if (s.tier === 'junk') {
    out.palette = art.palette;
    return out;
  }
  const detail = s.hand ? s.hand.fine : fish(s.art, s.art.seed ?? idSeed(s.id), 2);
  const colors = { ...art.palette, ...detail?.palette, ...art.palette };
  out.fine = refine(art.rows, detail?.rows, 'W' in colors);
  out.palette = Object.fromEntries(
    Object.entries(colors).filter(([k]) => [...out.rows, ...out.fine].some((r) => r.includes(k))),
  );
  return out;
}

async function build() {
  const groups = {};
  const seen = new Set();
  for (const g of GROUPS) {
    const { default: species } = await import(`./fish/${g}.mjs`);
    groups[g] = species.map((s) => {
      if (seen.has(s.id)) throw new Error(`Trùng mã loài: ${s.id}`);
      seen.add(s.id);
      return entry(s);
    });
  }
  return { rates: RATES, groups };
}

/** Keep one block per species and one line per pixel row. */
function format(data) {
  return JSON.stringify(data, null, 2).replace(/\[\n\s+(\d+|"[^"]*"),\n\s+(\d+|"[^"]*")\n\s+\]/g, '[$1, $2]') + '\n';
}

/** Map output file names to expected contents. */
async function files() {
  const { rates, groups } = await build();
  const out = { 'rates.json': format(rates) };
  for (const g of GROUPS) out[`${g}.json`] = format(groups[g]);
  return out;
}

// Preview rendering.

async function preview(file, { cell = 6, only = null, kinds = null } = {}) {
  const { default: sharp } = await import('sharp');
  const text = JSON.parse(readFileSync(join(ROOT, 'packages/core/src/i18n/vi.json'), 'utf8')).fish;
  const names = text?.names ?? {};
  const tiers = text?.tiers ?? {};
  const { groups } = await build();
  let all = GROUPS.flatMap((g) => groups[g]);
  if (only) all = only.map((id) => all.find((f) => f.id === id)).filter(Boolean);
  // Each original cell splits in two on each axis. Keep the subcells an integer number of pixels wide.
  const detailCell = Math.max(1, Math.round(cell / 2));
  cell = detailCell * 2;
  const widest = Math.max(...all.map((f) => f.rows[0].length));
  const colWidth = 40 + (1 + (kinds ?? ['albino', 'gold']).length) * (widest * cell + 40);
  const tierColor = { common: '#8a8f96', rare: '#3f7fbf', epic: '#9b59b6', legend: '#d4a017', junk: '#7a6a5a' };
  let y = 20;
  const parts = [];
  for (const f of all) {
    const w = f.rows[0].length;
    const h = f.rows.length;
    const rows = f.fine ?? f.rows;
    const pixel = f.fine ? detailCell : cell;
    parts.push(
      `<text x="20" y="${y + 18}" font-family="Segoe UI, Arial" font-size="20" fill="${tierColor[f.tier]}">` +
        `${names[f.id] ?? f.id} · ${tiers[f.tier] ?? f.tier}${f.size ? ` · ${f.size[0]}–${f.size[1]} cm` : ''}</text>`,
    );
    const tint = (k) => variant(f.palette, RATES.ramps[k], RATES.eyes[k]);
    const palettes = [f.palette, ...(f.tier === 'junk' ? [] : (kinds ?? ['albino', 'gold']).map(tint))];
    palettes.forEach((palette, k) => {
      const ox = 20 + k * (w * cell + 40);
      const oy = y + 30;
      rows.forEach((row, r) => {
        [...row].forEach((ch, c) => {
          if (ch !== '.')
            parts.push(
              `<rect x="${ox + c * pixel}" y="${oy + r * pixel}" width="${pixel}" height="${pixel}" fill="${palette[ch]}"/>`,
            );
        });
      });
    });
    y += 30 + h * cell + 24;
  }
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${colWidth}" height="${y}"><rect width="100%" height="100%" fill="#f6f3ea"/>${parts.join('')}</svg>`;
  await sharp(Buffer.from(svg)).png().toFile(file);
  console.log(`Đã ghi ${file}`);
}

/** Verify the complete group order in both consumers. */
function checkReaders() {
  const errors = [];
  for (const file of ['crates/sim/src/fishing.rs', 'packages/core/src/fish.ts']) {
    const text = readFileSync(join(ROOT, file), 'utf8');
    // TypeScript imports are sorted by Prettier. The array determines the order in the fish book.
    if (file.endsWith('.ts')) {
      const imports = new Map(
        [...text.matchAll(/^import\s+(\w+)\s+from\s+['"]\.\/fish\/(\w+)\.json['"]/gm)].map(([, binding, group]) => [
          binding,
          group,
        ]),
      );
      const array = text.match(/export const FISH\s*:[^=]+=\s*\[([^\]]*)\]\.flat\(\)/)?.[1];
      const order = array
        ?.split(',')
        .map((name) => name.trim())
        .filter(Boolean)
        .map((name) => imports.get(name));
      if (order?.join(',') !== GROUPS.join(','))
        errors.push(file + ' must combine fish groups in this order: ' + GROUPS.join(', '));
      continue;
    }
    const at = GROUPS.map((g) => text.indexOf(`fish/${g}.json`));
    if (at.some((i) => i < 0)) errors.push(`${file} chưa nhúng đủ: ${GROUPS.filter((_, k) => at[k] < 0).join(', ')}`);
    else if (at.some((i, k) => k > 0 && i < at[k - 1]))
      errors.push(`${file} nhúng sai thứ tự, phải là ${GROUPS.join(', ')}`);
  }
  return errors;
}

const args = process.argv.slice(2);
if (args[0] === '--preview') {
  const opt = (name) => args.find((a) => a.startsWith(`--${name}=`))?.split('=')[1];
  await preview(args[1] ?? 'fish-preview.png', {
    cell: Number(opt('cell') ?? 6),
    only: opt('only')?.split(',') ?? null,
    kinds: opt('variants')?.split(',') ?? null,
  });
} else if (args[0] === '--check') {
  const want = await files();
  const errors = checkReaders();
  for (const [name, text] of Object.entries(want)) {
    let have = '';
    try {
      have = readFileSync(join(OUT, name), 'utf8').replace(/\r\n/g, '\n');
    } catch {
      // Missing output is reported by the comparison below.
    }
    if (have !== text)
      errors.push(`packages/core/src/fish/${name} chưa khớp scripts/fish.mjs: chạy node scripts/fish.mjs`);
  }
  const extra = existsSync(OUT) ? readdirSync(OUT).filter((f) => !(f in want)) : [];
  for (const f of extra) errors.push(`packages/core/src/fish/${f} thừa (không có trong GROUPS)`);
  if (errors.length) {
    for (const e of errors) console.error(e);
    process.exit(1);
  }
  console.log('Bảng cá khớp.');
} else {
  mkdirSync(OUT, { recursive: true });
  for (const [name, text] of Object.entries(await files())) writeFileSync(join(OUT, name), text);
  console.log(`Đã ghi ${OUT}`);
}
