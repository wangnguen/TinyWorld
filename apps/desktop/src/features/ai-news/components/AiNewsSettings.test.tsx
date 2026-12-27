// @vitest-environment happy-dom
import { act, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, test, vi } from 'vitest';

import type { Settings } from '@tinyworld/core';

import { AiNewsSettings } from './AiNewsSettings';

const found = vi.hoisted(() => ({ news: true, limits: true, codexHooks: true }));
vi.mock('../api', () => ({ aiNewsApi: { tools: async () => ({ ...found }) } }));

test('both kinds of news are separate, and Codex gets its note only while the hooks are there', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  const root = createRoot(host);
  let saved = { aiNews: false, aiLimitNews: false } as Settings;
  function Panel() {
    const [settings, update] = useState(saved);
    return (
      <AiNewsSettings
        settings={settings}
        onChange={(patch) => {
          saved = { ...settings, ...patch };
          update(saved);
        }}
      />
    );
  }
  await act(async () => root.render(<Panel />));
  const [news, limits] = [...host.querySelectorAll('input')];
  const noted = () => !host.querySelector('.fold')!.hasAttribute('inert');
  expect(noted()).toBe(false);
  await act(async () => news!.click());
  expect(saved).toMatchObject({ aiNews: true, aiLimitNews: false });
  expect(noted()).toBe(true);
  expect(host.textContent).toContain('/hooks');
  await act(async () => limits!.click());
  await act(async () => news!.click());
  expect(saved).toMatchObject({ aiNews: false, aiLimitNews: true });
  expect(noted()).toBe(false);

  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

test('without the tools there is nothing to turn on, but what is on can be turned off', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  Object.assign(found, { news: false, limits: false, codexHooks: false });
  const host = document.createElement('div');
  const root = createRoot(host);
  const change = vi.fn();
  const show = (aiNews: boolean) =>
    act(async () =>
      root.render(<AiNewsSettings settings={{ aiNews, aiLimitNews: false } as Settings} onChange={change} />),
    );
  await show(false);
  const inputs = () => [...host.querySelectorAll('input')].map((input) => input.disabled);
  expect(inputs()).toEqual([true, true]);
  await show(true);
  expect(inputs()).toEqual([false, true]);
  await act(async () => host.querySelector('input')!.click());
  expect(change).toHaveBeenCalledWith({ aiNews: false });

  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

test('with Antigravity alone only its limits can be told', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  Object.assign(found, { news: false, limits: true, codexHooks: false });
  const host = document.createElement('div');
  const root = createRoot(host);
  await act(async () =>
    root.render(<AiNewsSettings settings={{ aiNews: false, aiLimitNews: false } as Settings} onChange={vi.fn()} />),
  );
  expect([...host.querySelectorAll('input')].map((input) => input.disabled)).toEqual([true, false]);

  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});
