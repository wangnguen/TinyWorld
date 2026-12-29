import { useCallback, useEffect, useEffectEvent, useRef, useState } from 'react';

import { errorMessage, type WorkState, type WorkTask } from '@tinyworld/core';

import { workApi } from '../api';
import { lastReady, rememberReady } from '../utils/lastReady';

/** A note is saved when the user stops typing for this long. */
const SAVE_MS = 400;

/** The Work page is there once the user turned it on and connected. */
const isReady = (state: WorkState) => state.options.on && state.address !== '';

/** The tasks for the Notes window. `onFocus`: a sheet on the screen or a pet asks for the page. */
export function useWork(onFocus: () => void) {
  const [state, setState] = useState<WorkState | null>(null);
  const [wasReady] = useState(lastReady);
  const [picked, setPicked] = useState<number | null>(null);
  const [reading, setReading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  /** Answers that are typed but not sent, by task. */
  const [drafts, setDrafts] = useState<Record<number, string>>({});
  const [sending, setSending] = useState<number | null>(null);
  const [unsent, setUnsent] = useState<{ id: number; message: string } | null>(null);
  /** Notes that are typed but not saved yet. */
  const unsaved = useRef(new Map<number, string>());
  const timer = useRef<number | null>(null);

  const show = useCallback((next: WorkState) => {
    // What the user is typing is newer than what comes from the app.
    const typed = (task: WorkTask) => ({ ...task, note: unsaved.current.get(task.id) ?? task.note });
    rememberReady(isReady(next));
    setState({ ...next, tasks: next.tasks.map(typed), done: next.done.map(typed) });
  }, []);
  const load = useCallback(() => {
    workApi.get().then(show, (e: unknown) => setError(errorMessage(e)));
  }, [show]);

  const focus = useEffectEvent(() => {
    workApi.takeFocus().then(
      (wanted) => {
        if (!wanted) return;
        if (wanted.task !== null) setPicked(wanted.task);
        onFocus();
      },
      () => {},
    );
  });

  useEffect(() => {
    load();
    focus();
    const unlisten = [
      workApi.onChanged(() => {
        setReading(false);
        load();
      }),
      workApi.onFocus(() => focus()),
    ];
    return () => {
      for (const promise of unlisten) promise.then((stop) => stop()).catch(() => {});
    };
  }, [load]);

  const save = useCallback(() => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
    for (const [id, note] of unsaved.current) {
      workApi.saveNote(id, note).then(
        () => {
          // Typed on meanwhile: the next turn saves that.
          if (unsaved.current.get(id) === note) unsaved.current.delete(id);
          setError(null);
        },
        (e: unknown) => setError(errorMessage(e)),
      );
    }
  }, []);

  useEffect(() => {
    window.addEventListener('beforeunload', save);
    return () => window.removeEventListener('beforeunload', save);
  }, [save]);

  const setNote = (id: number, note: string) => {
    unsaved.current.set(id, note);
    const write = (task: WorkTask) => (task.id === id ? { ...task, note } : task);
    setState((now) => now && { ...now, tasks: now.tasks.map(write), done: now.done.map(write) });
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(save, SAVE_MS);
  };

  const send = (id: number) => {
    const text = drafts[id] ?? '';
    if (sending !== null || !text.trim()) return;
    setSending(id);
    setUnsent(null);
    workApi.reply(id, text).then(
      (next) => {
        setSending(null);
        setDrafts((now) => ({ ...now, [id]: '' }));
        show(next);
      },
      (e: unknown) => {
        setSending(null);
        // The text stays, for another try.
        setUnsent({ id, message: errorMessage(e) });
      },
    );
  };

  const run = (action: Promise<void>) => {
    action.then(
      () => setError(null),
      (e: unknown) => setError(errorMessage(e)),
    );
  };

  return {
    state,
    ready: state ? isReady(state) : wasReady,
    /** Something in the tasks was not looked at yet. */
    news: state?.tasks.some((task) => task.fresh || task.unread > 0) ?? false,
    error,
    reading,
    picked,
    pick: setPicked,
    setNote,
    drafts,
    setDraft: (id: number, text: string) => setDrafts((now) => ({ ...now, [id]: text })),
    /** The task whose answer is on its way. */
    sending,
    /** Why an answer was not sent. */
    unsent,
    send,
    see: (id: number) => run(workApi.see(id)),
    pin: (id: number, pinned: boolean) => run(workApi.pin(id, pinned)),
    read: () => {
      setReading(true);
      run(workApi.read());
    },
  };
}

export type WorkBook = ReturnType<typeof useWork>;
