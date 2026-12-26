// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { FISH, gradeOf, messages, type FishGrade, type Kept, type TackleState } from '@tinyworld/core';

import { fishingApi } from '../api';
import { nameOf } from '../utils/fishList';
import { Basket } from './Fishing';

vi.mock('../api', () => ({ fishingApi: { sellFish: vi.fn(async () => undefined) } }));

const first = (grade: FishGrade) => FISH.find((species) => gradeOf(species) === grade)!.id;
const fish = (key: number, id: string, extra: Partial<Kept> = {}): Kept => ({
  key,
  id,
  size: 10,
  variant: null,
  record: false,
  at: null,
  value: 10,
  ...extra,
});
const rareName = nameOf(messages('en'), first('rare'));
const basket = [
  fish(1, first('common')),
  fish(2, first('common'), { variant: 'gold' }),
  fish(3, first('rare')),
  fish(4, first('legend'), { record: true }),
  fish(5, first('junk'), { size: null }),
];

let host: HTMLElement;
let root: Root;

const render = (list: Kept[]) =>
  act(async () =>
    root.render(<Basket state={{ basket: list, basketMax: 300 } as TackleState} run={async (task) => void task()} />),
  );
const button = (text: string) =>
  [...host.querySelectorAll<HTMLButtonElement>('button')].find((b) => b.textContent?.startsWith(text))!;
const click = (text: string) => act(async () => button(text).click());
const chip = (label: string) => host.querySelector<HTMLButtonElement>(`[aria-haspopup][aria-label="${label}"]`)!;
const items = () => [...host.querySelectorAll<HTMLButtonElement>('[role^="menuitem"]')];
const item = (name: string) =>
  items().find((option) => option.querySelector('.basket-item__name')?.textContent === name)!;
/** Opens a menu, unless it is open, and picks something there. */
const pick = async (menu: string, name: string) => {
  if (chip(menu).getAttribute('aria-expanded') === 'false') await act(async () => chip(menu).click());
  await act(async () => item(name).click());
};
const COLORS = 'Filter by color (rarity)';
const SPECIES = 'Filter by species';
const rows = () => host.querySelectorAll('.basket-row').length;
const sold = () => [...(vi.mocked(fishingApi.sellFish).mock.calls.at(-1)?.[0] ?? [])].sort((a, b) => a - b);

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  // happy-dom draws nothing.
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
  localStorage.clear();
  host = document.createElement('div');
  root = createRoot(host);
});

afterEach(async () => {
  await act(async () => root.unmount());
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

test('selling everything leaves out variants, rare fish and giants once they are kept', async () => {
  await render(basket);
  expect(rows()).toBe(5);
  await click('Sell all');
  expect(sold()).toEqual([1, 2, 3, 4, 5]);

  await pick('Keep', 'Variants');
  await pick('Keep', 'Rare and up');
  expect(rows()).toBe(2);
  expect(chip('Keep').textContent).toBe('Keep 3');
  expect(item('Variants').textContent).toBe('Variants1');
  await click('Sell shown (2) · 20 coins');
  expect(sold()).toEqual([1, 5]);

  // With nothing left there is nothing to press.
  await render(basket.filter((kept) => kept.variant !== null || kept.record));
  expect(button('Sell')).toBeUndefined();
  expect(host.textContent).toContain('No fish to sell with these filters.');

  // The choice is still there the next time the basket opens.
  await act(async () => root.unmount());
  root = createRoot(host);
  await render(basket);
  expect(rows()).toBe(2);
});

test('colors combine, and a species narrows them further', async () => {
  await render([...basket, fish(6, FISH.filter((species) => gradeOf(species) === 'rare')[1]!.id)]);
  await pick(COLORS, 'Rare');
  expect(rows()).toBe(2);
  expect(chip(COLORS).textContent).toBe('Rare');
  await pick(COLORS, 'Junk');
  expect(rows()).toBe(3);
  expect(chip(COLORS).textContent).toBe('2 colors');
  expect(item('Mythic').disabled).toBe(true);

  // Only what has the chosen colors is on offer.
  await act(async () => chip(SPECIES).click());
  expect(items()).toHaveLength(4);
  await pick(SPECIES, rareName);
  expect(items()).toHaveLength(0);
  expect(chip(SPECIES).textContent).toBe(rareName);
  expect(rows()).toBe(1);
  await click('Sell shown (1)');
  expect(sold()).toEqual([3]);

  await click('Clear');
  expect(rows()).toBe(6);
});

test('the menus work with the keyboard and close by themselves', async () => {
  document.body.append(host);
  await render(basket);
  const press = (key: string) =>
    act(async () => document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true })));
  await act(async () => {
    chip(SPECIES).focus();
    chip(SPECIES).click();
  });
  await press('ArrowDown');
  expect(document.activeElement).toBe(items()[0]);
  await press('ArrowDown');
  expect(document.activeElement).toBe(items()[1]);
  await press('End');
  expect(document.activeElement).toBe(items().at(-1));
  await press('Escape');
  expect(items()).toHaveLength(0);
  expect(document.activeElement).toBe(chip(SPECIES));
  await act(async () => chip('Keep').click());
  expect(items()).toHaveLength(3);
  await act(async () => button('Sell all').focus());
  expect(items()).toHaveLength(0);
  host.remove();
});

test('a fish selected earlier is not sold while the filters hide it', async () => {
  await render(basket);
  await click('Select all');
  await pick('Keep', 'Variants');
  await click('Sell selected (4)');
  expect(sold()).toEqual([1, 3, 4, 5]);
});

test('the color filter ends with the last fish of that color', async () => {
  await render(basket);
  await pick(COLORS, 'Legendary');
  expect(rows()).toBe(1);
  await render(basket.filter((kept) => kept.key !== 4));
  expect(rows()).toBe(4);
});
