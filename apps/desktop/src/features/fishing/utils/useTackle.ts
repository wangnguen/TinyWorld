import { useCallback, useEffect, useState } from 'react';

import { errorMessage, type TackleState } from '@tinyworld/core';

import { settle } from '@/shared/state/settle';

import { fishingApi } from '../api';

const newest = (current: TackleState | null, next: TackleState) =>
  current && current.revision > next.revision ? current : settle(current, next);

/** The basket, wallet and quests, kept up to date. `run` performs an action that may return the new state. */
export function useTackle() {
  const [state, setState] = useState<TackleState | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    const load = () =>
      fishingApi
        .tackle()
        .then((loaded) => alive && setState((current) => newest(current, loaded)))
        .catch((e: unknown) => alive && setError(errorMessage(e)));
    const unlisten = fishingApi.onTackleChanged((next) => alive && setState((current) => newest(current, next)));
    void unlisten.then(load, load);
    // Coming back to the window after midnight shows the quests of the new day.
    window.addEventListener('focus', load);
    return () => {
      alive = false;
      window.removeEventListener('focus', load);
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  const run = useCallback(async (task: () => Promise<TackleState | void>) => {
    try {
      const next = await task();
      if (next) setState((current) => newest(current, next));
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, []);

  return { state, error, run };
}
