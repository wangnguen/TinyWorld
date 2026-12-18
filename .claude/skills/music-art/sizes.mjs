// Chụp góc nhạc ở các cỡ pet trên overlay dev: node sizes.mjs <outDir> [side]
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import net from 'node:net';
import path from 'node:path';

const [, , outDir, sideArg = '1'] = process.argv;
const side = Number(sideArg);
const { port, token } = JSON.parse(
  fs.readFileSync(path.join(process.env.APPDATA, 'com.tinyworld.app.dev', 'ipc.json'), 'utf8'),
);
const here = path.dirname(new URL(import.meta.url).pathname).replace(/^\/([A-Z]:)/, '$1');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const socket = net.connect(port, '127.0.0.1');
socket.on('error', () => {});
await new Promise((r) => socket.once('connect', r));
socket.write(JSON.stringify({ hello: token, debug: true }) + '\n');
let id = 0,
  buffer = '';
const waiting = new Map();
socket.on('data', (chunk) => {
  buffer += chunk;
  const lines = buffer.split('\n');
  buffer = lines.pop();
  for (const line of lines) {
    const m = JSON.parse(line);
    if (waiting.has(m.id)) {
      waiting.get(m.id)(m);
      waiting.delete(m.id);
    }
  }
});
const call = (name, args = {}) =>
  new Promise((resolve, reject) => {
    const n = ++id;
    waiting.set(n, (m) => (m.err ? reject(new Error(JSON.stringify(m.err))) : resolve(m.ok)));
    socket.write(JSON.stringify({ id: n, call: name, args }) + '\n');
  });

const original = await call('get_settings');
fs.mkdirSync(outDir, { recursive: true });
try {
  for (const size of (process.env.SIZES ?? '0.5,0.75,1,1.5,2').split(',').map(Number)) {
    await call('set_settings', { settings: { ...original, size } });
    await sleep(2500);
    await call('debug_music', { open: false });
    await call('debug_music', { open: true, seed: 5, side, effect: 'snow' });
    let state;
    for (let i = 0; i < 40; i++) {
      await sleep(500);
      state = await call('debug_state');
      const pet = state.pets.find((p) => p.uid === state.music.listener);
      if (pet && pet.state === 'perch' && state.music.fade >= 1) break;
    }
    await sleep(1200);
    const [, , right, floor] = state.bounds;
    const w = Math.ceil(180 * size + 40),
      h = Math.ceil(110 * size + 30);
    const x = side > 0 ? right - w : 0;
    const out = path.join(outDir, `size-${Math.round(size * 100)}${side < 0 ? '-left' : ''}.png`);
    execFileSync('powershell', [
      '-NoProfile',
      '-File',
      path.join(here, 'shot.ps1'),
      '-X',
      String(x),
      '-Y',
      String(floor - h + 4),
      '-W',
      String(w),
      '-H',
      String(h),
      '-Out',
      out,
      '-Zoom',
      size < 1 ? '4' : '2',
    ]);
    console.log(`${size}: listener ${state.music.listener}, ${out}`);
  }
} finally {
  await call('set_settings', { settings: original });
  await call('debug_music', { open: false });
  socket.destroy();
}
