// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, test, vi } from 'vitest';

import type { TackleState } from '@tinyworld/core';

import { Shop } from './Fishing';

vi.mock('../api', () => ({ fishingApi: {} }));

const CARD = 100;

test('the shop starts from the equipped items every time it is opened', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  // happy-dom has no layout: a hidden track has no width, and cards are CARD wide.
  let width = 0;
  const resized: (() => void)[] = [];
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(callback: () => void) {
        resized.push(callback);
      }
      observe() {}
      disconnect() {}
    },
  );
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockImplementation(() => (width === 0 ? 0 : CARD));
  vi.spyOn(HTMLElement.prototype, 'offsetLeft', 'get').mockImplementation(function (this: HTMLElement) {
    return width === 0 ? 0 : [...(this.parentElement?.children ?? [])].indexOf(this) * CARD;
  });
  const show = (next: number) =>
    act(async () => {
      width = next;
      resized.forEach((callback) => callback());
    });

  const items = (ids: string[]) => ids.map((id, i) => ({ id, price: i * 1000, owned: true }));
  const state = {
    revision: 1,
    coins: 0,
    earned: 0,
    basket: [],
    basketMax: 300,
    quests: [],
    rod: 'pro',
    pond: 'swamp',
    rods: items(['wood', 'bamboo', 'lantern', 'pro', 'gold']),
    ponds: items(['lotus', 'stone', 'swamp', 'sea']),
  } as TackleState;
  const host = document.createElement('div');
  const root = createRoot(host);
  await act(async () => root.render(<Shop state={state} run={async () => {}} />));
  const tracks = [...host.querySelectorAll<HTMLElement>('.look-track')];
  const at = () => tracks.map((track) => track.scrollLeft / CARD);

  await show(CARD);
  expect(at()).toEqual([3, 2]);

  // Look at something else, leave, and come back.
  await act(async () => tracks.forEach((track) => track.scrollTo({ left: 0 })));
  await show(0);
  await show(CARD);
  expect(at()).toEqual([3, 2]);

  // A tier without the equipped item is dropped on the way back in.
  const tiers = host.querySelector('.look-tiers');
  await act(async () => (tiers?.lastElementChild as HTMLElement).click());
  await show(0);
  await show(CARD);
  expect(tiers?.firstElementChild?.getAttribute('aria-pressed')).toBe('true');
  expect(at()).toEqual([3, 2]);
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});
