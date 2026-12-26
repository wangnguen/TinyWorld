// @vitest-environment happy-dom
import { act, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, test, vi } from 'vitest';

import type { Settings } from '@tinyworld/core';

import { WorldSettings } from './WorldSettings';

vi.mock('../api', () => {
  const listen = async () => () => {};
  return {
    worldApi: {
      onWeatherChanged: listen,
      onWeatherFailed: listen,
      getWeather: async () => null,
      getPreview: async () => ({ until: null, mutationUntil: null }),
    },
  };
});

vi.mock('@/shared/settings/api', () => ({ settingsApi: { onPreviewChanged: async () => () => {} } }));

test('music effects combine, turn off together and remember the intensity', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  const root = createRoot(host);
  const initial = {
    musicCorner: true,
    musicShow: 'call',
    musicSide: 'auto',
    occasions: [],
    musicEffects: {
      notes: true,
      lights: true,
      bars: false,
      waves: false,
      hearts: false,
      stars: false,
      speed: '1',
      intensity: 'low',
    },
    musicAutoplay: false,
  } as unknown as Settings;
  function Panel() {
    const [settings, update] = useState(initial);
    return <WorldSettings settings={settings} onChange={(patch) => update({ ...settings, ...patch })} />;
  }
  const options = (label: string) =>
    Array.from(
      host.querySelectorAll<HTMLButtonElement>(`.music-effects [aria-label="${label}"] .segment[aria-pressed]`),
    );
  const active = (label: string) =>
    options(label)
      .filter((b) => b.getAttribute('aria-pressed') === 'true')
      .map((b) => b.textContent);
  try {
    await act(async () => root.render(<Panel />));
    expect(active('Music effects')).toEqual(['Notes', 'Disco lights']);
    for (const button of options('Music effects')) {
      if (button.getAttribute('aria-pressed') === 'false') await act(async () => button.click());
    }
    expect(active('Music effects')).toHaveLength(6);
    await act(async () => options('Intensity')[2]!.click());
    await act(async () => options('Flight rate')[3]!.click());
    expect(active('Flight rate')).toEqual(['2×']);
    await act(async () => host.querySelector<HTMLButtonElement>('.music-effects__options button:last-child')!.click());
    expect(active('Music effects')).toEqual([]);
    // The row stays in its place while it does nothing.
    expect(options('Intensity').map((b) => b.disabled)).toEqual([true, true, true]);
    await act(async () => options('Music effects')[0]!.click());
    expect(active('Intensity')).toEqual(['High']);
    expect(options('Intensity')[0]!.disabled).toBe(false);
    expect(active('Flight rate')).toEqual(['2×']);

    const shows = () =>
      Array.from(host.querySelectorAll<HTMLButtonElement>('[aria-label="Music corner"] [role="radio"]'));
    const closed = () => host.querySelector('.music-effects')!.closest('.fold')!.hasAttribute('inert');
    const chosen = () => shows().map((b) => b.getAttribute('aria-checked'));
    expect(chosen()).toEqual(['true', 'false', 'false']);
    await act(async () => shows()[2]!.click());
    expect(chosen()).toEqual(['false', 'false', 'true']);
    expect(closed()).toBe(true);
    await act(async () => shows()[1]!.click());
    expect(chosen()).toEqual(['false', 'true', 'false']);
    expect(closed()).toBe(false);
    expect(active('Flight rate')).toEqual(['2×']);
  } finally {
    await act(async () => root.unmount());
    vi.unstubAllGlobals();
  }
});
