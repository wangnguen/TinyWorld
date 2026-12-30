import { fill } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

import { useCopy } from '../hooks/useCopy';

/** The number of a task. A click copies it with the letters from Settings in front, as in `ABC-1234`. */
export function CopyNumber({ id, prefix }: { id: number; prefix: string }) {
  const m = useMessages().work;
  const { done, copy } = useCopy();
  const text = `${prefix}${id}`;
  return (
    <button
      type="button"
      className={done ? 'work-number work-number--done' : 'work-number'}
      title={done ? m.copied : fill(m.copy, { number: text })}
      onClick={() => copy(text)}
    >
      #{id}
      <svg viewBox="0 0 16 16" aria-hidden="true">
        {done ? <path d="M3 8.5l3.2 3.2L13 5" /> : <path d="M6 5.5h6.5V14H6zM3.5 10.5V2h6.5" />}
      </svg>
    </button>
  );
}
