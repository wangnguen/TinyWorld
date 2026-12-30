import { useEffect, useRef, useState } from 'react';

/** How long a button tells that it was heard. */
const DONE_MS = 1500;

/** For a button that copies: `done` for a moment after the text is in the clipboard. */
export function useCopy() {
  const [done, setDone] = useState(false);
  const timer = useRef<number | null>(null);
  useEffect(
    () => () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    },
    [],
  );

  const copy = (text: string) => {
    navigator.clipboard.writeText(text).then(
      () => {
        setDone(true);
        if (timer.current !== null) window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => setDone(false), DONE_MS);
      },
      (e: unknown) => console.warn('Could not copy:', e),
    );
  };
  return { done, copy };
}
