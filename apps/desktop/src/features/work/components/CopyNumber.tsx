import { useEffect, useRef, useState } from 'react';

import { fill } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

/** How long the button tells that it was heard. */
const DONE_MS = 1500;

/** The number of a task. A click copies it with the letters from Settings in front, as in `ABC-1234`. */
export function CopyNumber({ id, prefix }: { id: number; prefix: string }) {
  const m = useMessages().work;
  const [done, setDone] = useState(false);
  const timer = useRef<number | null>(null);
  useEffect(
    () => () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    },
    [],
  );

  const text = `${prefix}${id}`;
  const copy = () => {
    navigator.clipboard.writeText(text).then(
      () => {
        setDone(true);
        if (timer.current !== null) window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => setDone(false), DONE_MS);
      },
      (e: unknown) => console.warn('Could not copy the number:', e),
    );
  };
  return (
    <button
      type="button"
      className={done ? 'work-number work-number--done' : 'work-number'}
      title={done ? m.copied : fill(m.copy, { number: text })}
      onClick={copy}
    >
      #{id}
      <svg viewBox="0 0 16 16" aria-hidden="true">
        {done ? <path d="M3 8.5l3.2 3.2L13 5" /> : <path d="M6 5.5h6.5V14H6zM3.5 10.5V2h6.5" />}
      </svg>
    </button>
  );
}
