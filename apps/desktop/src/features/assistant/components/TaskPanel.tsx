import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from 'react';

import { errorMessage, type Lang, type TaskOption, type TaskTargets } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

import { assistantApi } from '../api';
import { isClearCommand } from '../utils/clearCommand';
import { MESSAGE_MAX } from '../utils/prompt';
import { loadRecent, pushRecent, saveRecent } from '../utils/taskHistory';
import { pngBlob } from '../utils/taskImage';
import { asksReminder, completion, recentRow, taskRows, type TaskRow } from '../utils/taskRows';
import { OptionList } from './OptionList';
import { ReminderForm } from './ReminderForm';

/** Refresh the local app list after this many milliseconds. */
const TARGETS_MS = 60_000;
/** Duration of the copy confirmation in milliseconds. */
const COPIED_MS = 1500;

/** What is left to show after a task. Finished tasks close the window and the pet answers instead. */
interface TaskResult {
  text: string;
  /** Offer one launch button per ambiguous match. */
  choices?: string[];
  /** Each button runs its command immediately, including reminder cancellation. */
  options?: TaskOption[];
  /** Commands of the buttons already used. */
  used?: string[];
  /** Saved screenshot: its path and PNG data URL. */
  image?: { path: string; src: string };
}

/** Search box for tasks: type a name, pick a row and the pet does it. An empty box shows the recent tasks. */
export function TaskPanel({
  name,
  lang,
  active,
  ready,
  filled,
}: {
  name: string;
  lang: Lang;
  active: boolean;
  ready: boolean;
  /** Changing the key reapplies the timer prefill, even for identical text. */
  filled?: { text: string; key: number } | null;
}) {
  const m = useMessages();
  const [input, setInput] = useState('');
  const [result, setResult] = useState<TaskResult | null>(null);
  const [busy, setBusy] = useState(false);
  const [recent, setRecent] = useState(loadRecent);
  const [targets, setTargets] = useState<TaskTargets | null>(null);
  /** Whether the pet can do `text` as typed. Stale answers are ignored. */
  const [answer, setAnswer] = useState({ text: '', understood: false });
  /** Null keeps the default row: the first result, or none while the box is empty or the reminder form is open. */
  const [picked, setPicked] = useState<number | null>(null);
  const [copied, setCopied] = useState<'done' | 'failed' | null>(null);
  /** Clearing the box drops the outcome of a task that is still running. */
  const session = useRef(0);
  const targetsAt = useRef(0);
  const box = useRef<HTMLInputElement>(null);
  const hourField = useRef<HTMLDivElement>(null);
  const rowNodes = useRef<(HTMLElement | null)[]>([]);
  const listId = useId();

  const typed = input.trim();
  const understood = answer.text === typed && answer.understood;
  const rows = useMemo(
    () => (typed ? taskRows(input, { lang, name, m, targets, understood }) : recent.map((task) => recentRow(task, m))),
    [typed, input, lang, name, m, targets, understood, recent],
  );
  const asking = asksReminder(input);
  const highlight = Math.min(picked ?? (typed && !asking ? 0 : -1), rows.length - 1);

  const edit = (text: string) => {
    setInput(text);
    setPicked(null);
    setResult(null);
  };

  const [lastFill, setLastFill] = useState<typeof filled>(null);
  if (filled !== lastFill) {
    setLastFill(filled);
    if (filled) edit(filled.text);
  }

  /** Wait until React commits the new value before positioning the caret. The reminder form takes the focus itself. */
  const focusEnd = (text: string) => {
    requestAnimationFrame(() => {
      if (asksReminder(text) && hourField.current) {
        hourField.current.focus();
        return;
      }
      const el = box.current;
      if (!el) return;
      el.focus();
      el.setSelectionRange(text.length, text.length);
    });
  };
  useEffect(() => {
    if (filled) focusEnd(filled.text);
  }, [filled]);

  useEffect(() => {
    if (active) box.current?.focus();
  }, [active]);

  useEffect(() => {
    const stop = assistantApi.onTaskImage((image) => {
      setCopied(null);
      setResult({ text: '', image });
    });
    return () => {
      stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  // The window is only hidden when it closes, so start over for the next time it opens. A picture taken with the button
  // beside the pet arrives while it is hidden and is still there then.
  useEffect(() => {
    const reset = () => {
      if (document.visibilityState !== 'hidden') return;
      session.current++;
      setInput('');
      setPicked(null);
      setResult(null);
    };
    document.addEventListener('visibilitychange', reset);
    return () => document.removeEventListener('visibilitychange', reset);
  }, []);

  // Load the apps and websites when the tab opens and again while typing once the list is old.
  useEffect(() => {
    if (!active || Date.now() - targetsAt.current < TARGETS_MS) return;
    targetsAt.current = Date.now();
    assistantApi
      .taskTargets()
      .then((next) => {
        setTargets(next);
        // Retry on the next keystroke while the app scan is still running.
        if (!next.ready) targetsAt.current = 0;
      })
      .catch((e: unknown) => console.warn('Could not read the app list:', errorMessage(e)));
  }, [active, input]);

  useEffect(() => {
    if (!typed || typed.startsWith('/')) return;
    let alive = true;
    assistantApi
      .understandsTask(typed)
      .then((ok) => {
        if (alive) setAnswer({ text: typed, understood: ok });
      })
      .catch((e: unknown) => console.warn('Could not check the task:', errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [typed]);

  // Keep the highlighted row visible during keyboard navigation.
  useEffect(() => {
    rowNodes.current[highlight]?.scrollIntoView({ block: 'nearest' });
  }, [highlight]);

  const keepRecent = (next: string[]) => {
    saveRecent(next);
    setRecent(next);
  };

  const clear = () => {
    session.current++;
    edit('');
    box.current?.focus();
  };

  const close = () => {
    assistantApi.closeChat().catch((e: unknown) => console.warn('Could not close the chat:', errorMessage(e)));
  };

  /** `keep` leaves the reminder list on screen after one of its buttons. */
  const run = async (raw: string, keep = false) => {
    const text = raw.trim().slice(0, MESSAGE_MAX);
    if (!text || busy || !ready) return;
    const started = session.current;
    setBusy(true);
    try {
      const outcome = await assistantApi.runCommand(text);
      if (outcome.handled && !outcome.failed) keepRecent(pushRecent(loadRecent(), text));
      if (started !== session.current) return;
      if (keep) {
        setResult((shown) => ({ ...shown, text: outcome.reply }));
        return;
      }
      if (!outcome.handled) {
        setResult({ text: m.tasks.notUnderstood });
        return;
      }
      const asks = outcome.choices.length > 0 || outcome.options.length > 0;
      if (asks || !outcome.failed) edit('');
      if (!asks && !outcome.failed && !outcome.stay) {
        close();
        return;
      }
      setResult({ text: outcome.reply, choices: outcome.choices, options: outcome.options });
    } catch (e) {
      if (started === session.current) setResult({ text: errorMessage(e) });
    } finally {
      setBusy(false);
      if (started === session.current) box.current?.focus();
    }
  };

  const copyAnswer = async (text: string) => {
    const started = session.current;
    try {
      await navigator.clipboard.writeText(text);
    } catch (e) {
      console.warn('Could not copy the result:', errorMessage(e));
      if (started === session.current) setResult({ text: m.tasks.copyFailed });
      return;
    }
    assistantApi.answerCopied(text).catch((e: unknown) => console.warn('The pet could not say it:', errorMessage(e)));
    if (started === session.current) close();
  };

  const pick = (row: TaskRow) => {
    if (row.copy !== undefined) {
      void copyAnswer(row.copy);
    } else if (row.fill !== undefined) {
      edit(row.fill);
      focusEnd(row.fill);
    } else if (row.run) {
      void run(row.run);
    }
  };

  const submit = async () => {
    if (isClearCommand(typed)) return clear();
    if (asking && picked === null) {
      hourField.current?.focus();
      return;
    }
    // Typing and pressing Enter at once can outrun the check of the last text.
    if (picked === null && typed && !typed.startsWith('/') && answer.text !== typed) {
      const started = session.current;
      const ok = await assistantApi.understandsTask(typed).catch(() => false);
      if (started !== session.current) return;
      const first = taskRows(input, { lang, name, m, targets, understood: ok })[0];
      if (first) pick(first);
      return;
    }
    const row = rows[highlight];
    if (row) pick(row);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.nativeEvent.isComposing) return;
    const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0;
    if (step !== 0) {
      event.preventDefault();
      if (rows.length > 0)
        setPicked(highlight < 0 && step < 0 ? rows.length - 1 : (highlight + step + rows.length) % rows.length);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      void submit();
    } else if (event.key === 'Tab' && !event.shiftKey) {
      // Finishes the name being typed without running it. The focus stays in the box while there is text; with an empty
      // box or the reminder form open, Tab moves on as usual.
      if (!typed || asking) return;
      event.preventDefault();
      const text = completion(rows[highlight], input, { lang, name, m, targets, understood });
      if (text === null) return;
      edit(text);
      focusEnd(text);
    } else if (event.key === 'Escape') {
      event.preventDefault();
      if (input || result) clear();
      else close();
    }
  };

  const copyImage = async (src: string) => {
    try {
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': pngBlob(src) })]);
      setCopied('done');
    } catch (e) {
      console.warn('Could not copy the picture:', errorMessage(e));
      setCopied('failed');
    }
    window.setTimeout(() => setCopied(null), COPIED_MS);
  };

  const blocked = busy || !ready;
  const image = result?.image;
  return (
    <div className="chat__pane" hidden={!active}>
      <div className="tasks__search">
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="7" cy="7" r="4.5" />
          <path d="M10.5 10.5 14 14" />
        </svg>
        <input
          ref={box}
          type="text"
          role="combobox"
          aria-expanded={rows.length > 0}
          aria-controls={listId}
          aria-activedescendant={highlight >= 0 ? `${listId}-${highlight}` : undefined}
          aria-label={m.tasks.placeholder}
          autoComplete="off"
          spellCheck={false}
          maxLength={MESSAGE_MAX}
          placeholder={m.tasks.placeholder}
          value={input}
          onChange={(event) => edit(event.target.value)}
          onKeyDown={onKeyDown}
        />
      </div>
      <div className="tasks__body">
        {result && (
          <section className="tasks__result" aria-live="polite">
            {result.text && <p>{result.text}</p>}
            {result.choices && result.choices.length > 0 && (
              <div className="tasks__suggest">
                {result.choices.map((app) => (
                  <button
                    key={app}
                    type="button"
                    className="chip chip--small"
                    disabled={blocked}
                    onClick={() => void run(`/app ${app}`)}
                  >
                    {app}
                  </button>
                ))}
              </div>
            )}
            {result.options && (
              <OptionList
                options={result.options}
                used={result.used ?? []}
                disabled={blocked}
                cancelLabel={m.tasks.cancel}
                onPick={(option, all) => {
                  // Without reminder rows the buttons answer a question, so the chosen task runs like a typed one.
                  if (all.length === 0) {
                    void run(option.command);
                    return;
                  }
                  // Cancel all removes every reminder row.
                  const done = option.clock ? [option.command] : [option.command, ...all.map((r) => r.command)];
                  setResult({ ...result, used: [...(result.used ?? []), ...done] });
                  void run(option.command, true);
                }}
              />
            )}
            {image && (
              <div className="shot">
                <button
                  type="button"
                  className="shot__image"
                  title={m.tasks.copyImage}
                  onClick={() => void copyImage(image.src)}
                >
                  <img src={image.src} alt={image.path} />
                </button>
                <div className="shot__actions">
                  <button type="button" className="chip chip--small" onClick={() => void copyImage(image.src)}>
                    {copied === 'done' ? m.tasks.copied : copied === 'failed' ? m.tasks.copyFailed : m.tasks.copyImage}
                  </button>
                  <button
                    type="button"
                    className="chip chip--small"
                    title={image.path}
                    onClick={() =>
                      assistantApi
                        .openScreenshots()
                        .catch((e: unknown) => setResult({ ...result, text: errorMessage(e) }))
                    }
                  >
                    {m.tasks.openFolder}
                  </button>
                </div>
              </div>
            )}
          </section>
        )}
        {asking && (
          <ReminderForm
            hourField={hourField}
            disabled={blocked}
            onSet={(reminder) => void run(`${typed} ${reminder}`)}
            onEscape={clear}
          />
        )}
        {rows.length > 0 && !typed && (
          <div className="tasks__head">
            <strong className="tasks__title">{m.tasks.recent}</strong>
            <button
              type="button"
              className="tasks__clear"
              onClick={() => {
                setPicked(null);
                keepRecent([]);
                box.current?.focus();
              }}
            >
              {m.tasks.forgetAll}
            </button>
          </div>
        )}
        <ul
          id={listId}
          className="tasks__rows"
          role="listbox"
          aria-label={typed ? m.tasks.results : m.tasks.recent}
          hidden={rows.length === 0}
        >
          {rows.map((row, i) => (
            <li
              key={row.key}
              id={`${listId}-${i}`}
              ref={(node) => {
                rowNodes.current[i] = node;
              }}
              role="option"
              aria-selected={i === highlight}
              aria-disabled={blocked}
              className={i === highlight ? 'tasks__row tasks__row--active' : 'tasks__row'}
              onMouseMove={() => setPicked(i)}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => pick(row)}
            >
              <span className="tasks__label" title={row.label}>
                {row.label}
              </span>
              <span className="tasks__detail">{row.detail}</span>
              {!typed && (
                <button
                  type="button"
                  className="tasks__forget"
                  tabIndex={-1}
                  aria-label={`${m.tasks.forget}: ${row.label}`}
                  title={m.tasks.forget}
                  onClick={(event) => {
                    event.stopPropagation();
                    setPicked(null);
                    keepRecent(recent.filter((task) => task !== row.run));
                  }}
                >
                  <svg viewBox="0 0 12 12" aria-hidden="true">
                    <path d="M3 3l6 6M9 3l-6 6" />
                  </svg>
                </button>
              )}
            </li>
          ))}
        </ul>
        {typed && rows.length === 0 && !result && <p className="tasks__hint">{m.tasks.notUnderstood}</p>}
        {!typed && !result && <p className="tasks__hint">{m.tasks.hint}</p>}
      </div>
    </div>
  );
}
