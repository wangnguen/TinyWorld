import { useEffect, useEffectEvent, useRef, useState } from 'react';

import { errorMessage, type WorkLabel, type WorkStatus } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

import { Mark } from './Mark';

/** The status of a task, and what the server lets the user change it to. */
export function StatusMenu({
  status,
  version,
  disabled,
  onAsk,
  onPick,
}: {
  status: WorkLabel;
  /** Of the task: the server may allow something else after a change. */
  version: number;
  disabled: boolean;
  /** Asks the server, which takes it most of a second. */
  onAsk: () => Promise<WorkStatus[]>;
  onPick: (id: number) => Promise<void>;
}) {
  const m = useMessages().work;
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [found, setFound] = useState<WorkStatus[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  /** Only the answer to the last question counts. */
  const asked = useRef(0);

  useEffect(() => {
    if (!open) return;
    const close = (event: PointerEvent) => {
      if (!box.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', close);
    return () => document.removeEventListener('pointerdown', close);
  }, [open]);

  const ask = () => {
    asked.current += 1;
    const turn = asked.current;
    onAsk().then(
      (statuses) => {
        if (asked.current !== turn) return;
        setFound(statuses);
        setProblem(null);
      },
      (e: unknown) => {
        if (asked.current === turn) setProblem(errorMessage(e));
      },
    );
  };
  // Before the user opens the menu, so that nobody has to wait for it.
  const prepare = useEffectEvent(() => {
    if (!disabled) ask();
  });
  useEffect(() => prepare(), [version]);

  const toggle = () => {
    setOpen(!open);
    setProblem(null);
    if (!open) ask();
  };
  const pick = (id: number) => {
    setBusy(true);
    setProblem(null);
    onPick(id).then(
      () => {
        setBusy(false);
        setOpen(false);
      },
      (e: unknown) => {
        setBusy(false);
        setProblem(errorMessage(e));
      },
    );
  };

  const hint = found ? (found.length === 0 ? m.statusFixed : null) : m.statusLoading;
  return (
    <div
      ref={box}
      className="work-status"
      onKeyDown={(event) => {
        if (!open || event.key !== 'Escape') return;
        event.stopPropagation();
        setOpen(false);
        button.current?.focus();
      }}
    >
      <button
        ref={button}
        type="button"
        className="work-status__now"
        title={m.status}
        aria-haspopup="menu"
        aria-expanded={open}
        disabled={disabled || busy}
        onClick={toggle}
      >
        <Mark label={status} />
        <svg viewBox="0 0 10 6" aria-hidden="true">
          <path d="m1 1 4 4 4-4" />
        </svg>
      </button>
      {open && (
        <div className="work-status__menu" role="menu" aria-label={m.status} aria-busy={busy}>
          <div className="work-status__list">
            {hint && !problem && <p>{hint}</p>}
            {found?.map((one) => (
              <button
                key={one.id}
                type="button"
                role="menuitemradio"
                aria-checked={one.name === status.name}
                disabled={busy || one.name === status.name}
                onClick={() => pick(one.id)}
              >
                <Mark label={one} />
                {one.closed && <small>{m.statusCloses}</small>}
              </button>
            ))}
          </div>
          {/* Below, so that nothing moves under the mouse. */}
          {problem && (
            <p className="work-status__problem" role="alert">
              {problem}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
