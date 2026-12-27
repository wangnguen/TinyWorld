// @vitest-environment happy-dom
import { act, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, test, vi } from 'vitest';

import type { Settings } from '@tinyworld/core';

import { FilesSettings } from './FilesSettings';

test('the words for the stamp are saved as typed and out of reach while files are not taken', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.createElement('div');
  document.body.append(host);
  const root = createRoot(host);
  let saved = { fileDrop: true, stamp: '' } as Settings;
  function Panel({ calls }: { calls: number }) {
    const [settings, update] = useState(saved);
    return (
      <FilesSettings
        settings={settings}
        calls={calls}
        onChange={(patch) => {
          saved = { ...settings, ...patch };
          update(saved);
        }}
      />
    );
  }
  await act(async () => root.render(<Panel calls={0} />));
  const [toggle, words] = [...host.querySelectorAll('input')];
  expect(document.activeElement).not.toBe(words);
  // A pet was asked to stamp a picture and has no words for it.
  await act(async () => root.render(<Panel calls={1} />));
  expect(document.activeElement).toBe(words);
  const type = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
  await act(async () => {
    type.call(words, 'Ảnh của Bống');
    words!.dispatchEvent(new Event('input', { bubbles: true }));
  });
  expect(saved.stamp).toBe('Ảnh của Bống');
  await act(async () => toggle!.click());
  expect(saved).toMatchObject({ fileDrop: false, stamp: 'Ảnh của Bống' });
  expect(host.querySelector('.fold')!.hasAttribute('inert')).toBe(true);

  await act(async () => root.unmount());
  host.remove();
  vi.unstubAllGlobals();
});
