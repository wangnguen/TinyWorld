import { useCallback, useEffect, useRef, useState } from 'react';

import { DEFAULT_QUICK_KEY, errorMessage } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

import { assistantApi } from '../api';
import { capsOf, readShortcut } from '../utils/shortcut';

/** Stop waiting for keys after this long. Shorter than `PAUSE` in quick_key.rs. */
const WAIT_MS = 10_000;

/** Shows the shortcut as key caps. Click it, then press the new keys. */
export function ShortcutField({
  value,
  taken,
  onChange,
}: {
  value: string | null;
  /** Another app already uses the shortcut. */
  taken: boolean;
  onChange: (value: string | null) => void;
}) {
  const m = useMessages().assistant.shortcut;
  /** Modifiers held so far, or null when not waiting for keys. */
  const [held, setHeld] = useState<string | null>(null);
  const [problem, setProblem] = useState<'weak' | 'common' | null>(null);
  const waiting = held !== null;
  const button = useRef<HTMLButtonElement>(null);

  const stop = useCallback(() => {
    setHeld(null);
    setProblem(null);
  }, []);

  // While it waits, the overlay must let the current shortcut through to this window.
  useEffect(() => {
    if (!waiting) return;
    const pause = (paused: boolean) =>
      assistantApi
        .pauseQuickKey(paused)
        .catch((e: unknown) => console.warn('Could not pause the shortcut:', errorMessage(e)));
    void pause(true);
    const timer = window.setTimeout(stop, WAIT_MS);
    return () => {
      window.clearTimeout(timer);
      void pause(false);
    };
  }, [waiting, stop]);

  useEffect(() => {
    if (!waiting) return;
    const down = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.repeat) return;
      if (event.code === 'Escape') return stop();
      const reading = readShortcut(event);
      if (reading.kind === 'held') {
        setHeld(reading.text);
        setProblem(null);
      } else if (reading.kind === 'keys') {
        stop();
        onChange(reading.text);
      } else {
        setProblem(reading.kind);
      }
    };
    const up = (event: KeyboardEvent) => {
      event.preventDefault();
      const reading = readShortcut(event);
      if (reading.kind === 'held') setHeld(reading.text);
    };
    window.addEventListener('keydown', down, true);
    window.addEventListener('keyup', up, true);
    window.addEventListener('blur', stop);
    return () => {
      window.removeEventListener('keydown', down, true);
      window.removeEventListener('keyup', up, true);
      window.removeEventListener('blur', stop);
    };
  }, [waiting, stop, onChange]);

  const caps = capsOf(held ?? value ?? '');
  return (
    <div className="shortcut">
      <div className="shortcut__row">
        <span className="shortcut__text">
          <strong>{m.title}</strong>
          <small>{waiting ? m.press : m.hint}</small>
        </span>
        <button
          ref={button}
          type="button"
          className={waiting ? 'shortcut__keys shortcut__keys--waiting' : 'shortcut__keys'}
          title={m.change}
          aria-label={`${m.title}: ${value ?? m.none}. ${m.change}`}
          onClick={() => (waiting ? stop() : setHeld(''))}
          onBlur={stop}
        >
          {caps.map((cap) => (
            <kbd key={cap}>{cap}</kbd>
          ))}
          {waiting ? <span>...</span> : caps.length === 0 && <span>{m.none}</span>}
        </button>
      </div>
      {(problem || (taken && !waiting)) && (
        <p className="shortcut__problem" role="alert">
          {problem ? m[problem] : m.taken}
        </p>
      )}
      <div className="shortcut__links">
        {value !== DEFAULT_QUICK_KEY && (
          <button type="button" onClick={() => onChange(DEFAULT_QUICK_KEY)}>
            {m.reset}
          </button>
        )}
        {value !== null && (
          <button type="button" onClick={() => onChange(null)}>
            {m.off}
          </button>
        )}
      </div>
    </div>
  );
}
