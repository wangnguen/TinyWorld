import { useEffect, useRef, useState } from 'react';

import { errorMessage, fill, type BackupInfo } from '@tinyworld/core';

import { BoxIcon } from '@/components/ui/icons';
import { useLang, useMessages } from '@/shared/i18n';

import { backupApi } from '../api';

type Step =
  | { kind: 'menu'; message?: string; failed?: boolean }
  | { kind: 'creating' | 'restarting' }
  | { kind: 'asking'; path: string; info: BackupInfo };

const MENU: Step = { kind: 'menu' };

/** Icon in the corner of Settings. Its menu saves everything to one file, or replaces everything with such a file. */
export function BackupMenu() {
  const m = useMessages().backup;
  const locale = useLang() === 'vi' ? 'vi-VN' : 'en-US';
  const [open, setOpen] = useState(false);
  const [step, setStep] = useState<Step>(MENU);
  const box = useRef<HTMLDivElement>(null);
  const busy = step.kind === 'creating' || step.kind === 'restarting';

  useEffect(() => {
    if (!open || busy) return;
    const close = () => {
      setOpen(false);
      setStep(MENU);
    };
    const outside = (event: PointerEvent) => {
      if (!box.current?.contains(event.target as Node)) close();
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') close();
    };
    window.addEventListener('pointerdown', outside);
    window.addEventListener('keydown', escape);
    return () => {
      window.removeEventListener('pointerdown', outside);
      window.removeEventListener('keydown', escape);
    };
  }, [open, busy]);

  const attempt = async (work: () => Promise<Step>) => {
    try {
      setStep(await work());
    } catch (e) {
      setStep({ kind: 'menu', message: errorMessage(e), failed: true });
    }
  };
  const create = () => {
    setStep({ kind: 'creating' });
    void attempt(async () => {
      const file = (await backupApi.create()).split('\\').at(-1) ?? '';
      return { kind: 'menu', message: fill(m.created, { file }) };
    });
  };
  const pick = () =>
    void attempt(async () => {
      const path = await backupApi.pick(m.pick);
      return path ? { kind: 'asking', path, info: await backupApi.inspect(path) } : MENU;
    });
  const restore = (path: string) => {
    setStep({ kind: 'restarting' });
    void attempt(async () => {
      await backupApi.restore(path);
      return { kind: 'restarting' };
    });
  };

  return (
    <div ref={box} className="backup">
      <button
        type="button"
        className="backup__icon"
        title={m.title}
        aria-label={m.title}
        aria-expanded={open}
        disabled={busy}
        onClick={() => {
          setOpen(!open);
          setStep(MENU);
        }}
      >
        <BoxIcon />
      </button>
      {open && (
        <div className="backup__menu">
          {step.kind === 'asking' ? (
            <>
              <p>
                {fill(m.question, {
                  date: new Date(step.info.created).toLocaleString(locale, { dateStyle: 'short', timeStyle: 'short' }),
                  notes: step.info.notes,
                  pets: step.info.pets,
                })}
              </p>
              <small>{m.warning}</small>
              <div className="backup__answer">
                <button type="button" className="button button--quiet" autoFocus onClick={() => setStep(MENU)}>
                  {m.cancel}
                </button>
                <button type="button" className="button button--primary" onClick={() => restore(step.path)}>
                  {m.restore}
                </button>
              </div>
            </>
          ) : (
            <>
              <button type="button" className="backup__item" disabled={busy} onClick={create}>
                {step.kind === 'creating' ? m.creating : m.create}
              </button>
              <button type="button" className="backup__item" disabled={busy} onClick={pick}>
                {step.kind === 'restarting' ? m.restarting : m.restore}
              </button>
              {step.kind === 'menu' && step.message && (
                <small className={step.failed ? 'backup__failed' : undefined} role="status">
                  {step.message}
                </small>
              )}
            </>
          )}
        </div>
      )}
    </div>
  );
}
