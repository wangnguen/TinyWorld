/** The parts of a key press a shortcut needs. */
export type KeyPress = Pick<KeyboardEvent, 'code' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>;

/**
 * `keys`: a shortcut such as "Ctrl+Alt+K". `held`: only modifiers so far. `weak`: no Ctrl, Alt or Win, or a key that
 * cannot be used. `common`: every app uses it, such as Ctrl+C.
 */
export type Reading = { kind: 'keys' | 'held'; text: string } | { kind: 'weak' | 'common' };

const MODIFIER = /^(?:Control|Alt|Shift|Meta|OS)(?:Left|Right)?$/;

function keyName(code: string): string | null {
  if (code === 'Space') return 'Space';
  return /^(?:Key([A-Z])|Digit(\d)|(F(?:[1-9]|1[0-2])))$/.exec(code)?.slice(1).find(Boolean) ?? null;
}

/** Reads a key press as a shortcut. Same rules as `QuickKey` in settings.rs. */
export function readShortcut(event: KeyPress): Reading {
  const modifiers = [
    event.ctrlKey && 'Ctrl',
    event.altKey && 'Alt',
    event.shiftKey && 'Shift',
    event.metaKey && 'Win',
  ].filter((name) => name !== false);
  if (MODIFIER.test(event.code)) return { kind: 'held', text: modifiers.join('+') };
  const key = keyName(event.code);
  if (!key || !(event.ctrlKey || event.altKey || event.metaKey)) return { kind: 'weak' };
  const plainCtrl = modifiers.length === 1 && event.ctrlKey && /^[A-Z\d]$/.test(key);
  const closesWindow = modifiers.length === 1 && event.altKey && key === 'F4';
  if (plainCtrl || closesWindow) return { kind: 'common' };
  return { kind: 'keys', text: [...modifiers, key].join('+') };
}

/** Keys of a shortcut, one per key cap. */
export const capsOf = (shortcut: string) => shortcut.split('+').filter(Boolean);
