import { expect, test } from 'vitest';

import { capsOf, readShortcut, type KeyPress } from './shortcut';

const press = (code: string, held = ''): KeyPress => ({
  code,
  ctrlKey: held.includes('c'),
  altKey: held.includes('a'),
  shiftKey: held.includes('s'),
  metaKey: held.includes('w'),
});

test('reads a shortcut with its modifiers in a fixed order', () => {
  expect(readShortcut(press('Space', 'a'))).toEqual({ kind: 'keys', text: 'Alt+Space' });
  expect(readShortcut(press('KeyK', 'sac'))).toEqual({ kind: 'keys', text: 'Ctrl+Alt+Shift+K' });
  expect(readShortcut(press('Digit1', 'w'))).toEqual({ kind: 'keys', text: 'Win+1' });
  expect(readShortcut(press('F12', 'c'))).toEqual({ kind: 'keys', text: 'Ctrl+F12' });
  expect(capsOf('Ctrl+Alt+K')).toEqual(['Ctrl', 'Alt', 'K']);
});

test('waits while only modifiers are held', () => {
  expect(readShortcut(press('AltLeft', 'ca'))).toEqual({ kind: 'held', text: 'Ctrl+Alt' });
});

test('refuses keys that would get in the way of other apps', () => {
  for (const [code, held] of [
    ['KeyA', ''],
    ['KeyA', 's'],
    ['F5', ''],
    ['Tab', 'a'],
    ['F13', 'c'],
  ])
    expect(readShortcut(press(code, held)), code).toEqual({ kind: 'weak' });
  expect(readShortcut(press('KeyC', 'c'))).toEqual({ kind: 'common' });
  expect(readShortcut(press('F4', 'a'))).toEqual({ kind: 'common' });
  expect(readShortcut(press('KeyC', 'cs')).kind).toBe('keys');
});
