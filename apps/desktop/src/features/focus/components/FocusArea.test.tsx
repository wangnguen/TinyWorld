// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { DECORATION_COLORS, FOCUS_SLOTS, type FocusState } from '@tinyworld/core';

import { mainColor, pictures } from '../utils/pictures';
import { endOf } from '../utils/plan';
import { FocusArea } from './FocusArea';

const { api } = vi.hoisted(() => ({
  api: {
    state: vi.fn(),
    start: vi.fn(),
    stop: vi.fn(),
    skipRest: vi.fn(),
    setPlan: vi.fn(),
    place: vi.fn(),
    onChanged: vi.fn(),
  },
}));
vi.mock('../api', () => ({ focusApi: api }));

const idle: FocusState = {
  plan: { work: 25, rest: 5, rounds: 4 },
  timer: null,
  today: 2,
  rounds: 14,
  minutes: 350,
  owned: ['plant-0', 'mug-1', 'plant-2'],
  placed: ['mug-1'],
};
const working: FocusState = { ...idle, timer: { working: true, left: 1500, total: 1500, round: 2, rounds: 4 } };

let send: (state: FocusState) => void;
let root: Root | undefined;

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  for (const mock of Object.values(api)) mock.mockReset();
  api.onChanged.mockImplementation((callback: typeof send) => {
    send = callback;
    return Promise.resolve(() => {});
  });
});

// A plan that was just set is saved a moment later, which must not outlive the test and its window.
afterEach(async () => {
  await act(async () => root?.unmount());
  root = undefined;
});

async function open(state: FocusState) {
  for (const name of ['state', 'start', 'stop', 'skipRest', 'setPlan', 'place'] as const) {
    api[name].mockResolvedValue(state);
  }
  const host = document.createElement('div');
  const opened = createRoot(host);
  root = opened;
  await act(async () => opened.render(<FocusArea />));
  const press = (label: string) =>
    act(async () => {
      const button = [...host.querySelectorAll('button')].find(
        (b) => b.getAttribute('aria-label') === label || b.textContent?.startsWith(label),
      );
      if (!button) throw new Error(`no button "${label}"`);
      button.click();
    });
  return { host, press, clock: () => host.querySelector('.ring__clock')?.textContent };
}

function dial(host: HTMLElement) {
  const element = host.querySelector<HTMLElement>('[role="slider"]');
  if (!element) throw new Error('no dial');
  const keys = (...names: string[]) =>
    act(async () => {
      for (const key of names) element.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
    });
  return { keys, value: () => element.getAttribute('aria-valuetext') };
}

test('one dial sets all three numbers, and a session starts with what it shows', async () => {
  vi.useFakeTimers();
  try {
    const { host, press } = await open(idle);
    expect(dial(host).value()).toBe('25 min');
    await dial(host).keys('ArrowUp');
    expect(dial(host).value()).toBe('26 min');
    await press('Break');
    expect(dial(host).value()).toBe('5 min');
    await dial(host).keys('ArrowDown');
    await press('Rounds');
    await dial(host).keys('End');
    expect(dial(host).value()).toBe('8');
    // It is saved once, after the last change.
    expect(api.setPlan).not.toHaveBeenCalled();
    await act(async () => vi.advanceTimersByTime(600));
    expect(api.setPlan.mock.calls).toEqual([[{ work: 26, rest: 4, rounds: 8 }]]);

    await dial(host).keys('Home');
    await press('Start');
    expect(api.setPlan).toHaveBeenLastCalledWith({ work: 26, rest: 4, rounds: 1 });
    expect(api.start).toHaveBeenCalledOnce();
    expect(api.setPlan.mock.invocationCallOrder[1]).toBeLessThan(api.start.mock.invocationCallOrder[0]);
  } finally {
    vi.useRealTimers();
  }
});

test('typed digits set the number, a first digit that is too small waits for the next', async () => {
  const { host, press } = await open(idle);
  await dial(host).keys('5');
  expect(dial(host).value()).toBe('25 min');
  await dial(host).keys('0');
  expect(dial(host).value()).toBe('50 min');
  await press('Break');
  await dial(host).keys('1', '2');
  expect(dial(host).value()).toBe('12 min');
});

test('the clock runs on by itself and follows the overlay', async () => {
  vi.useFakeTimers();
  try {
    const { host, press, clock } = await open(working);
    expect(clock()).toBe('25:00');
    await act(async () => vi.advanceTimersByTime(61_000));
    expect(clock()).toBe('23:59');
    expect(host.textContent).not.toContain('Skip break');
    await act(async () => send({ ...idle, timer: { working: false, left: 300, total: 300, round: 2, rounds: 4 } }));
    expect(clock()).toBe('05:00');
    expect(host.querySelectorAll('.focus-card__round--done')).toHaveLength(2);
    await press('Skip break');
    expect(api.skipRest).toHaveBeenCalledOnce();
  } finally {
    vi.useRealTimers();
  }
});

test('earned decorations go up and away, the others cannot be pressed', async () => {
  const { host, press } = await open(idle);
  expect(host.querySelector<HTMLButtonElement>('[aria-label="globe"]')?.disabled).toBe(true);
  // The newest color is the one offered.
  await press('potted plant');
  expect(api.place).toHaveBeenLastCalledWith('plant-2');
  await press('potted plant, color 1');
  expect(api.place).toHaveBeenLastCalledWith('plant-0');
  await press('mug of cocoa');
  expect(api.place).toHaveBeenLastCalledWith('mug-1');
  expect(host.querySelector<HTMLButtonElement>('[aria-label="potted plant, color 2"]')?.disabled).toBe(true);
});

test('the end counts every round and the rests between them', () => {
  const at = new Date(2026, 11, 24, 21, 30);
  expect(endOf({ work: 25, rest: 5, rounds: 4 }, at)).toEqual(new Date(2026, 11, 24, 23, 25));
  expect(endOf({ work: 50, rest: 10, rounds: 1 }, at)).toEqual(new Date(2026, 11, 24, 22, 20));
});

test('every decoration has its picture in every color', () => {
  const names = Object.values(FOCUS_SLOTS).flat();
  expect(Object.keys(pictures).sort()).toEqual([...names].sort());
  for (const name of names) {
    const picture = pictures[name];
    expect(picture.colors).toHaveLength(DECORATION_COLORS);
    const main = picture.colors.map((_, color) => mainColor(picture, color));
    expect(new Set(main).size, name).toBe(DECORATION_COLORS);
  }
});
