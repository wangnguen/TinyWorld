// @vitest-environment happy-dom
import { act, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, test, vi } from 'vitest';

import type { Settings } from '@tinyworld/core';

import { VitalsSettings } from './VitalsSettings';

test('the choices open once the strip is on, and something always stays on it', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  const root = createRoot(host);
  let saved = {
    vitals: false,
    vitalsItems: ['cpu', 'codex'],
    vitalsLayout: 'line',
    vitalsPlace: 'custom',
    vitalsBack: 'soft',
  } as Settings;
  function Panel() {
    const [settings, update] = useState(saved);
    return (
      <VitalsSettings
        settings={settings}
        onChange={(patch) => {
          saved = { ...settings, ...patch };
          update(saved);
        }}
      />
    );
  }
  const button = (text: string) => [...host.querySelectorAll('button')].find((b) => b.textContent === text)!;
  const click = (text: string) => act(async () => button(text).click());
  await act(async () => root.render(<Panel />));
  const closed = () => host.querySelector('.fold')!.hasAttribute('inert');
  expect(closed()).toBe(true);
  await act(async () => host.querySelector('input')!.click());
  expect(saved.vitals).toBe(true);
  expect(closed()).toBe(false);

  // Dragged somewhere: no corner is chosen until the user picks one.
  expect([...host.querySelectorAll('[aria-checked="true"]')].map((b) => b.textContent)).toEqual(['One line', 'Soft']);
  await click('Bottom left');
  await click('Column');
  await click('None');
  expect(saved).toMatchObject({ vitalsPlace: 'bottomLeft', vitalsLayout: 'column', vitalsBack: 'clear' });

  // On the taskbar there is nothing to choose about the look, but the choices stay in their place.
  await click('Taskbar');
  expect(saved.vitalsPlace).toBe('taskbar');
  expect(button('Column').disabled).toBe(true);
  expect(button('Soft').disabled).toBe(true);

  await click('GPU temperature');
  expect(saved.vitalsItems).toEqual(['cpu', 'heat', 'codex']);
  await click('Antigravity');
  expect(saved.vitalsItems).toEqual(['cpu', 'heat', 'codex', 'antigravity']);
  await click('Antigravity');
  await click('CPU');
  await click('Codex');
  expect(saved.vitalsItems).toEqual(['heat']);
  expect(button('GPU temperature').disabled).toBe(true);
  await click('Tasks');
  expect(saved.vitalsItems).toEqual(['heat', 'work']);
  expect(button('GPU temperature').disabled).toBe(true);

  // The tasks stay on the strip without the rest, and so does the choice of its place.
  await act(async () => host.querySelector('input')!.click());
  expect(saved.vitals).toBe(false);
  expect(closed()).toBe(false);
  expect(button('CPU').disabled).toBe(true);
  expect(button('Top left').disabled).toBe(false);
  await click('Tasks');
  expect(saved.vitalsItems).toEqual(['heat']);
  expect(closed()).toBe(true);

  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});
