import { useEffect, useState } from 'react';

import { errorMessage, type UpdateInfo, type UpdateProgress } from '@tinyworld/core';

import { updateApi } from '../api';

/** The answer of the check button is shown for this many milliseconds. */
const CHECK_MESSAGE_MS = 5_000;

type Phase = 'idle' | 'checking' | 'downloading' | 'restarting';

export interface Update {
  /** The new version as last heard, null when there is none. */
  info: UpdateInfo | null;
  /** Whether the first question for a new version was answered. */
  known: boolean;
  phase: Phase;
  progress: UpdateProgress | null;
  /** Why the check or the download failed. */
  message: string | null;
  /** The user just checked and has the newest version. */
  upToDate: boolean;
  check: () => void;
  install: () => void;
}

/** Updates for the Settings window: hears of a new version and how far its download is (update.rs). */
export function useUpdate(): Update {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [known, setKnown] = useState(false);
  const [phase, setPhase] = useState<Phase>('idle');
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [upToDate, setUpToDate] = useState(false);

  useEffect(() => {
    let alive = true;
    const unlisten = [updateApi.onUpdateAvailable(setInfo), updateApi.onUpdateProgress(setProgress)];
    updateApi
      .getUpdate()
      .then((next) => alive && next && setInfo(next))
      .catch((e: unknown) => console.warn('Could not read the new version:', errorMessage(e)))
      .finally(() => alive && setKnown(true));
    return () => {
      alive = false;
      for (const promise of unlisten) promise.then((stop) => stop()).catch(() => {});
    };
  }, []);

  // The answer beside the check button goes by itself, a failure on the card stays until the next press.
  useEffect(() => {
    if (!(message || upToDate) || phase !== 'idle' || info) return;
    const timer = window.setTimeout(() => {
      setMessage(null);
      setUpToDate(false);
    }, CHECK_MESSAGE_MS);
    return () => window.clearTimeout(timer);
  }, [message, upToDate, phase, info]);

  const check = () => {
    setPhase('checking');
    setMessage(null);
    setUpToDate(false);
    updateApi
      .checkUpdate()
      .then((next) => {
        setInfo(next);
        setUpToDate(!next);
      })
      .catch((e: unknown) => setMessage(errorMessage(e)))
      .finally(() => setPhase('idle'));
  };

  const install = () => {
    setPhase('downloading');
    setProgress(null);
    setMessage(null);
    updateApi
      .installUpdate()
      // Downloaded: the app ends, the installer runs and opens TinyWorld again.
      .then(() => setPhase('restarting'))
      .catch((e: unknown) => {
        setPhase('idle');
        setMessage(errorMessage(e));
      });
  };

  return { info, known, phase, progress, message, upToDate, check, install };
}
