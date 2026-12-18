import { useCallback, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type WheelEvent } from 'react';

import {
  errorMessage,
  fold,
  TASK_COMMANDS,
  taskNames,
  type Lang,
  type TaskCommand,
  type TaskOption,
  type TaskTargets,
} from '@tinyworld/core';

import { api } from '../api';
import { useMessages } from '../i18n';
import { isClearCommand } from './clearCommand';
import { ClearScreen } from './ClearScreen';
import { MESSAGE_MAX } from './prompt';

/** Recent successful tasks stored in the chat WebView. */
const RECENT_KEY = 'tinyworld.tasks.recent';
/** Maximum number of distinct recent tasks. */
const RECENT_MAX = 12;
/** Up and Down recall all typed entries, including unrecognized commands. */
const HISTORY_KEY = 'tinyworld.tasks.history';
/** Maximum number of entries in the input history. */
const HISTORY_MAX = 50;
/** Maximum number of app and website matches. */
const MENU_MAX = 8;
const QUICK_COMMANDS = TASK_COMMANDS.filter((c) =>
  ['yt', 'web', 'app', 'vol', 'music', 'screenshot', 'note', 'remind'].includes(c.id),
);
/** Minimum slash query length before including apps and websites. */
const MENU_TARGET_QUERY = 2;
/** Refresh the local app list after this many milliseconds. */
const TARGETS_MS = 60_000;
/** Duration of the copy confirmation in milliseconds. */
const COPIED_MS = 1500;

interface TaskEntry {
  id: number;
  kind: 'user' | 'pet' | 'note' | 'image';
  text: string;
  /** Fallback commands for an unrecognized task. */
  suggest?: TaskCommand[];
  /** Offer one launch button per ambiguous match. */
  choices?: string[];
  /** Each reply button runs its command immediately, including reminder cancellation. */
  options?: TaskOption[];
  /** Hide rows for actions already taken. */
  used?: string[];
  /** Screenshots use PNG data URLs. */
  src?: string;
}

/** One slash command, application or site in the suggestion menu. */
type MenuItem = {
  key: string;
  label: string;
  detail: string;
} & ({ command: TaskCommand } | { run: string });

function loadList(key: string): string[] {
  try {
    const list: unknown = JSON.parse(localStorage.getItem(key) ?? '[]');
    return Array.isArray(list) ? list.filter((t): t is string => typeof t === 'string') : [];
  } catch {
    return [];
  }
}

function saveList(key: string, list: string[]) {
  try {
    localStorage.setItem(key, JSON.stringify(list));
  } catch (e) {
    console.warn('Không lưu được việc đã giao:', e);
  }
}

/** Move the text to the front, deduplicate and trim to the limit. */
const pushFront = (list: string[], text: string, max: number) =>
  [text, ...list.filter((t) => t !== text)].slice(0, max);

/** Match names or descriptions and fall back to common commands. */
function suggestFor(text: string, lang: Lang, titleOf: (c: TaskCommand) => string): TaskCommand[] {
  const words = fold(text.replace(/^\//, ''))
    .split(' ')
    .filter((w) => w.length >= 2);
  const scored = TASK_COMMANDS.map((command) => {
    const haystack = fold(`${taskNames(command).join(' ')} ${titleOf(command)} ${command.names[lang]}`);
    return { command, score: words.filter((w) => haystack.includes(w) || w.includes(command.names[lang])).length };
  }).filter((s) => s.score > 0);
  scored.sort((a, b) => b.score - a.score);
  const picked = scored.slice(0, 4).map((s) => s.command);
  return picked.length > 0 ? picked : TASK_COMMANDS.filter((c) => ['yt', 'app', 'web', 'vol'].includes(c.id));
}

/** Decode the PNG locally because the content security policy restricts fetch to IPC. */
function pngBlob(src: string): Blob {
  const bytes = atob(src.slice(src.indexOf(',') + 1));
  const data = new Uint8Array(bytes.length);
  for (let i = 0; i < bytes.length; i++) data[i] = bytes.charCodeAt(i);
  return new Blob([data], { type: 'image/png' });
}

/** Map vertical wheel input to horizontal scrolling in the recent row. */
function scrollSideways(event: WheelEvent<HTMLDivElement>) {
  if (Math.abs(event.deltaY) > Math.abs(event.deltaX)) event.currentTarget.scrollLeft += event.deltaY;
}

/** Run tasks locally through run_command. Recent items repeat tasks, arrows recall drafts and screenshots can be copied. */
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
  const [entries, setEntries] = useState<TaskEntry[]>([]);
  const [input, changeInput] = useState('');
  function setInput(value: string) {
    changeInput(value);
    setHighlight(0);
  }
  const [showAll, setShowAll] = useState(false);
  const screen = useRef(0);
  const [busy, setBusy] = useState(false);
  const [recent, setRecent] = useState(() => loadList(RECENT_KEY));
  const [targets, setTargets] = useState<TaskTargets | null>(null);
  const [highlight, setHighlight] = useState(0);
  /** Suppress suggestions for this exact text after Escape or while browsing history. */
  const [dismissed, setDismissed] = useState<string | null>(null);
  /** A negative screenshot ID indicates a failed copy. */
  const [copied, setCopied] = useState<number | null>(null);
  const history = useRef(loadList(HISTORY_KEY));
  /** Keep the draft while browsing history. A null index means the user is editing the draft. */
  const browsing = useRef<number | null>(null);
  const draft = useRef('');
  const targetsAt = useRef(0);
  const nextId = useRef(1);
  const box = useRef<HTMLTextAreaElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const options = useRef<(HTMLButtonElement | null)[]>([]);
  const argumentHintId = useId();
  const titleOf = useCallback(
    (command: TaskCommand) => m.tasks.commands[command.id as keyof typeof m.tasks.commands]?.title ?? command.id,
    [m],
  );
  /** Argument hint, empty for commands without arguments. */
  const argsOf = (command: TaskCommand) => {
    const text = m.tasks.commands[command.id as keyof typeof m.tasks.commands];
    return text && 'args' in text ? text.args : '';
  };
  const slash = useCallback((command: TaskCommand) => `/${command.names[lang]}`, [lang]);
  const argumentSyntax = (command: TaskCommand) => {
    const args = argsOf(command);
    if (!args || command.arg === 'none') return '';
    return command.arg === 'required' ? `<${args}>` : `[${args}]`;
  };
  const commandSyntax = (command: TaskCommand) => [slash(command), argumentSyntax(command)].filter(Boolean).join(' ');
  const commandNamed = (typed: string) => TASK_COMMANDS.find((c) => taskNames(c).includes(fold(typed)));
  const bareName = /^\/(\S+)$/.exec(input.trim())?.[1];
  const bareCommand = bareName ? commandNamed(bareName) : undefined;
  const argumentHint = bareCommand ? argumentSyntax(bareCommand) : '';
  const argumentRequired = bareCommand?.arg === 'required';

  useEffect(() => {
    if (active) box.current?.focus();
  }, [active]);

  const [lastFill, setLastFill] = useState<typeof filled>(null);
  if (filled !== lastFill) {
    setLastFill(filled);
    if (filled) {
      setDismissed(null);
      setInput(filled.text);
    }
  }
  useEffect(() => {
    if (!filled) return;
    browsing.current = null;
    // Wait until React commits the new input value before positioning the caret.
    requestAnimationFrame(() => {
      const el = box.current;
      if (!el) return;
      el.focus();
      el.setSelectionRange(filled.text.length, filled.text.length);
    });
  }, [filled]);

  useEffect(() => {
    end.current?.scrollIntoView({ block: 'end' });
  }, [entries, busy]);

  const add = (entry: Omit<TaskEntry, 'id'>) => setEntries((list) => [...list, { id: nextId.current++, ...entry }]);

  useEffect(() => {
    let alive = true;
    const stop = api.onTaskImage((image) => {
      if (alive) add({ kind: 'image', text: image.path, src: image.src });
    });
    return () => {
      alive = false;
      stop.then((unlisten) => unlisten()).catch(() => {});
    };
  }, []);

  /** Refresh cached targets on demand for app, web and natural language commands. */
  const wantTargets = () => {
    if (Date.now() - targetsAt.current < TARGETS_MS) return;
    targetsAt.current = Date.now();
    api
      .taskTargets()
      .then((next) => {
        setTargets(next);
        // Retry on the next keystroke while the app scan is still running.
        if (!next.ready) targetsAt.current = 0;
      })
      .catch((e: unknown) => console.warn('Không đọc được danh sách ứng dụng:', errorMessage(e)));
  };

  /** Prefer name prefixes, then word prefixes. Allow substring matches for longer queries. */
  const matching = (pool: { name: string; group: string }[], query: string, prefix: (group: string) => string) => {
    const q = fold(query);
    const hit = (name: string) => {
      const f = fold(name);
      return (
        !q || f.startsWith(q) || f.split(/[^a-z0-9]+/).some((w) => w.startsWith(q)) || (q.length >= 4 && f.includes(q))
      );
    };
    return pool
      .filter((p) => hit(p.name))
      .sort((a, b) => Number(!fold(a.name).startsWith(q)) - Number(!fold(b.name).startsWith(q)))
      .slice(0, MENU_MAX)
      .map((p): MenuItem => ({
        key: `${p.group}:${p.name}`,
        label: p.name,
        detail: p.group,
        run: `${prefix(p.group)}${p.name}`,
      }));
  };

  const menu = useMemo((): { title: string; items: MenuItem[] } | null => {
    if (dismissed === input) return null;
    const apps = (targets?.apps ?? []).map((n) => ({ name: n, group: m.tasks.apps }));
    const sites = (targets?.sites ?? []).map((n) => ({ name: n, group: m.tasks.sites }));
    const opener = (group: string) => (group === m.tasks.apps ? '/app ' : '/web ');
    // Include app and website matches once a slash query is long enough.
    const naming = /^\/(\S*)$/.exec(input);
    if (naming) {
      const query = fold(naming[1] ?? '');
      const commands = TASK_COMMANDS.filter(
        (c) => !query || taskNames(c).some((n) => n.startsWith(query)) || fold(titleOf(c)).includes(query),
      ).map((c): MenuItem => ({ key: c.id, label: slash(c), detail: titleOf(c), command: c }));
      const others = query.length >= MENU_TARGET_QUERY ? matching([...sites, ...apps], query, opener) : [];
      const items = [...commands, ...others];
      if ('clear'.startsWith(query) || 'cls'.startsWith(query)) {
        const label = query === 'cls' ? '/cls' : '/clear';
        const clear = { key: 'clear', label, detail: m.chat.clearScreen, run: label };
        if (query.startsWith('cl')) items.unshift(clear);
        else items.push(clear);
      }
      return items.length > 0 ? { title: m.tasks.menuHint, items } : null;
    }
    // Match the text following an explicit or natural language open command.
    const argument = /^\/(\S+)\s+(.*)$/.exec(input);
    const command = argument && commandNamed(argument[1] ?? '');
    const natural = /^(mở|mo|open|bật|bat)\s+(.*)$/i.exec(input);
    let items: MenuItem[];
    if (argument && (command?.id === 'app' || command?.id === 'web')) {
      const prefix = `/${argument[1]} `;
      items = matching(command.id === 'app' ? apps : sites, argument[2] ?? '', () => prefix);
    } else if (natural && (natural[2] ?? '').trim().length > 0) {
      const prefix = `${natural[1]} `;
      items = matching([...sites, ...apps], natural[2] ?? '', () => prefix);
    } else {
      return null;
    }
    return items.length > 0 ? { title: m.tasks.typeMore, items } : null;
  }, [input, targets, dismissed, m, titleOf, slash]);

  useEffect(() => {
    const named = /^\/(\S+)/.exec(input);
    const command = named && commandNamed(named[1] ?? '');
    if (
      (named &&
        (command?.id === 'app' ||
          command?.id === 'web' ||
          (!command && (named[1] ?? '').length >= MENU_TARGET_QUERY))) ||
      /^(mở|mo|open|bật|bat)\s+\S/i.test(input)
    ) {
      wantTargets();
    }
  }, [input]);

  // Keep the highlighted option visible during keyboard navigation.
  useEffect(() => {
    options.current[highlight]?.scrollIntoView({ block: 'nearest' });
  }, [highlight, menu]);

  const saveRecent = (next: string[]) => {
    saveList(RECENT_KEY, next);
    setRecent(next);
  };

  const clearScreen = () => {
    screen.current++;
    setEntries([]);
    setInput('');
    setShowAll(false);
    setDismissed(null);
    browsing.current = null;
    box.current?.focus();
  };

  /** Button actions can display a friendly label and stay out of the typed history. */
  const run = async (raw: string, shown?: string) => {
    const text = raw.trim().slice(0, MESSAGE_MAX);
    if (isClearCommand(text)) return clearScreen();
    if (!text || busy || !ready) return;
    const started = screen.current;
    setInput('');
    setDismissed(null);
    browsing.current = null;
    if (shown === undefined) {
      history.current = pushFront(history.current, text, HISTORY_MAX);
      saveList(HISTORY_KEY, history.current);
    }
    add({ kind: 'user', text: shown ?? text });
    setBusy(true);
    try {
      const outcome = await api.runCommand(text);
      if (outcome.handled && !outcome.failed) saveRecent(pushFront(loadList(RECENT_KEY), text, RECENT_MAX));
      if (started !== screen.current) return;
      if (outcome.handled) {
        add({
          kind: 'pet',
          text: outcome.reply,
          ...(outcome.choices.length > 0 ? { choices: outcome.choices } : {}),
          ...(outcome.options.length > 0 ? { options: outcome.options } : {}),
        });
      } else {
        add({ kind: 'pet', text: m.tasks.notUnderstood, suggest: suggestFor(text, lang, titleOf) });
      }
    } catch (e) {
      if (started === screen.current) add({ kind: 'note', text: errorMessage(e) });
    } finally {
      setBusy(false);
      if (started === screen.current) box.current?.focus();
    }
  };

  const fillDraft = (text: string) => {
    browsing.current = null;
    setDismissed(null);
    setInput(text);
    requestAnimationFrame(() => {
      const el = box.current;
      if (el?.value !== text) return;
      el.focus();
      el.setSelectionRange(text.length, text.length);
    });
  };

  const selectCommand = (command: TaskCommand) => {
    if (command.arg === 'none') void run(slash(command));
    else fillDraft(`${slash(command)} `);
  };

  const pick = (item: MenuItem) => {
    if ('command' in item) selectCommand(item.command);
    else void run(item.run);
  };

  const submitInput = () => {
    if (argumentRequired) {
      if (!/\s$/.test(input)) fillDraft(`${input} `);
      return;
    }
    void run(input);
  };

  /** Recall an older or newer entry and restore the draft past the newest entry. */
  const recall = (step: 1 | -1) => {
    const list = history.current;
    const at = browsing.current;
    const next = (at ?? -1) + step;
    if (next >= list.length || (at === null && step < 0)) return false;
    if (at === null) draft.current = input;
    const text = next < 0 ? draft.current : (list[next] ?? '');
    browsing.current = next < 0 ? null : next;
    // Keep suggestions closed while browsing old commands.
    setDismissed(next < 0 ? null : text);
    setInput(text);
    return true;
  };

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return;
    const items = menu?.items ?? [];
    const arrow = event.key === 'ArrowUp' ? 1 : event.key === 'ArrowDown' ? -1 : 0;
    if (arrow !== 0 && !input.includes('\n') && (browsing.current !== null || items.length === 0)) {
      if (recall(arrow)) event.preventDefault();
      return;
    }
    if (arrow !== 0 && items.length > 0) {
      event.preventDefault();
      setHighlight((h) => (h - arrow + items.length) % items.length);
      return;
    }
    if (items.length > 0 && event.key === 'Escape') {
      event.preventDefault();
      setDismissed(input);
      return;
    }
    if ((event.key === 'Enter' && !event.shiftKey) || (event.key === 'Tab' && items.length > 0)) {
      event.preventDefault();
      const item = items[Math.min(highlight, items.length - 1)];
      // Enter runs a complete command when arguments are optional.
      if (event.key === 'Enter' && highlight === 0 && bareCommand && !argumentRequired) {
        submitInput();
        return;
      }
      // Enter accepts a highlighted command. Target suggestions require explicit selection with arrows or Tab.
      if (item && (event.key === 'Tab' || (input.startsWith('/') && !/\s/.test(input)) || highlight > 0)) {
        pick(item);
      } else {
        submitInput();
      }
    }
  };

  const copyImage = async (entry: TaskEntry) => {
    if (!entry.src) return;
    try {
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': pngBlob(entry.src) })]);
      setCopied(entry.id);
    } catch (e) {
      console.warn('Không chép được ảnh:', errorMessage(e));
      setCopied(-entry.id);
    }
    window.setTimeout(() => setCopied((shown) => (Math.abs(shown ?? 0) === entry.id ? null : shown)), COPIED_MS);
  };

  return (
    <div className="chat__pane" hidden={!active}>
      {recent.length > 0 && (
        <div className="recent">
          <span className="recent__title">{m.tasks.recent}</span>
          <div className="recent__list" onWheel={scrollSideways}>
            {recent.map((text) => (
              <span key={text} className="recent__item">
                <button
                  type="button"
                  className="recent__run"
                  disabled={busy || !ready}
                  title={text}
                  onClick={() => void run(text)}
                >
                  {text}
                </button>
                <button
                  type="button"
                  className="recent__x"
                  aria-label={`${m.tasks.forget}: ${text}`}
                  title={m.tasks.forget}
                  onClick={() => saveRecent(recent.filter((t) => t !== text))}
                >
                  <svg viewBox="0 0 12 12" aria-hidden="true">
                    <path d="M3 3l6 6M9 3l-6 6" />
                  </svg>
                </button>
              </span>
            ))}
          </div>
          <button
            type="button"
            className="recent__clear"
            aria-label={m.tasks.clearRecent}
            title={m.tasks.clearRecent}
            onClick={() => saveRecent([])}
          >
            <svg viewBox="0 0 16 16" aria-hidden="true">
              <path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5" />
            </svg>
          </button>
        </div>
      )}
      <section className="chat__list" aria-live="polite">
        {entries.length === 0 && (
          <div className="chat__empty tasks__empty">
            <div className="tasks__heading">
              <strong>{showAll ? m.tasks.all : m.tasks.can}</strong>
              <button type="button" aria-expanded={showAll} onClick={() => setShowAll(!showAll)}>
                {showAll ? m.tasks.less : m.tasks.all}
              </button>
            </div>
            <ul className="tasks__commands">
              {(showAll ? TASK_COMMANDS : QUICK_COMMANDS).map((command) => (
                <li key={command.id}>
                  <button
                    type="button"
                    className="tasks__command"
                    title={commandSyntax(command)}
                    disabled={command.arg === 'none' && (busy || !ready)}
                    onClick={() => selectCommand(command)}
                  >
                    <span>{titleOf(command)}</span>
                    <code>{slash(command)}</code>
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}
        {entries.map((entry) =>
          entry.kind === 'note' ? (
            <p key={entry.id} className="note">
              {entry.text}
            </p>
          ) : entry.kind === 'user' ? (
            <div key={entry.id} className="msg msg--user">
              {entry.text}
            </div>
          ) : entry.kind === 'image' ? (
            <div key={entry.id} className="msg msg--pet shot">
              <span className="msg__name">{name}</span>
              <button
                type="button"
                className="shot__image"
                title={m.tasks.copyImage}
                onClick={() => void copyImage(entry)}
              >
                <img src={entry.src} alt={entry.text} />
              </button>
              <div className="shot__actions">
                <button type="button" className="chip chip--small" onClick={() => void copyImage(entry)}>
                  {copied === entry.id ? m.tasks.copied : copied === -entry.id ? m.tasks.copyFailed : m.tasks.copyImage}
                </button>
                <button
                  type="button"
                  className="chip chip--small"
                  title={entry.text}
                  onClick={() =>
                    api.openScreenshots().catch((e: unknown) => add({ kind: 'note', text: errorMessage(e) }))
                  }
                >
                  {m.tasks.openFolder}
                </button>
              </div>
            </div>
          ) : (
            <div key={entry.id} className="msg msg--pet">
              <span className="msg__name">{name}</span>
              <p>{entry.text}</p>
              {entry.choices && (
                <div className="tasks__suggest">
                  {entry.choices.map((app) => (
                    <button
                      key={app}
                      type="button"
                      className="chip chip--small"
                      disabled={busy || !ready}
                      onClick={() => void run(`/app ${app}`)}
                    >
                      {app}
                    </button>
                  ))}
                </div>
              )}
              {entry.options && (
                <OptionList
                  options={entry.options}
                  used={entry.used ?? []}
                  disabled={busy || !ready}
                  cancelLabel={m.tasks.cancel}
                  onPick={(option, rows) => {
                    // Cancel all removes every reminder row.
                    const done = option.clock ? [option.command] : [option.command, ...rows.map((r) => r.command)];
                    setEntries((list) =>
                      list.map((e) => (e.id === entry.id ? { ...e, used: [...(e.used ?? []), ...done] } : e)),
                    );
                    void run(
                      option.command,
                      option.clock ? `${m.tasks.cancel}: ${option.clock} · ${option.label}` : option.label,
                    );
                  }}
                />
              )}
              {entry.suggest && (
                <div className="tasks__suggest">
                  {entry.suggest.map((command) => (
                    <button
                      key={command.id}
                      type="button"
                      className="chip chip--small tasks__suggest-command"
                      title={commandSyntax(command)}
                      disabled={command.arg === 'none' && (busy || !ready)}
                      onClick={() => selectCommand(command)}
                    >
                      {titleOf(command)}
                    </button>
                  ))}
                </div>
              )}
            </div>
          ),
        )}
        {entries.length > 0 && <div ref={end} />}
      </section>
      <form
        className="composer composer--task"
        onSubmit={(event) => {
          event.preventDefault();
          submitInput();
        }}
      >
        {menu && (
          <div className="tasks__menu" role="listbox" aria-label={menu.title}>
            <ul>
              {menu.items.map((item, i) => (
                <li key={item.key}>
                  <button
                    ref={(node) => {
                      options.current[i] = node;
                    }}
                    type="button"
                    role="option"
                    aria-selected={i === highlight}
                    className={i === highlight ? 'tasks__option tasks__option--active' : 'tasks__option'}
                    onMouseEnter={() => setHighlight(i)}
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => pick(item)}
                  >
                    <span className="tasks__option-label">{item.label}</span>
                    <span className="tasks__option-detail">{item.detail}</span>
                  </button>
                </li>
              ))}
            </ul>
            <small className="tasks__menu-hint">{menu.title}</small>
          </div>
        )}
        {bareCommand && argumentHint && (
          <small className="tasks__arg-hint" id={argumentHintId}>
            <code>{slash(bareCommand)}</code> {argumentHint}
          </small>
        )}
        <ClearScreen onClear={clearScreen} />
        <textarea
          ref={box}
          className="composer__input"
          rows={1}
          maxLength={MESSAGE_MAX}
          placeholder={m.tasks.placeholder}
          aria-describedby={argumentHint ? argumentHintId : undefined}
          value={input}
          onChange={(event) => {
            browsing.current = null;
            setInput(event.target.value);
          }}
          onKeyDown={onKeyDown}
        />
        <button
          type="submit"
          className="composer__send"
          aria-label={m.tasks.send}
          title={m.tasks.sendTitle}
          disabled={!isClearCommand(input) && (!ready || busy || !input.trim() || argumentRequired)}
        >
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path d="M5 12.5l4.5 4.5L19 7.5" />
          </svg>
        </button>
      </form>
    </div>
  );
}

/** Show times, reminders, countdowns and cancel buttons in a table. Hide cancelled rows. */
function OptionList({
  options,
  used,
  disabled,
  cancelLabel,
  onPick,
}: {
  options: TaskOption[];
  used: string[];
  disabled: boolean;
  cancelLabel: string;
  onPick: (option: TaskOption, rows: TaskOption[]) => void;
}) {
  const all = options.filter((o) => o.clock);
  const rows = all.filter((r) => !used.includes(r.command));
  // Only offer bulk cancellation for multiple reminders. Always show unrelated actions.
  const others = options.filter((o) => !o.clock && !used.includes(o.command) && (all.length === 0 || rows.length > 1));
  if (rows.length === 0 && others.length === 0) return null;
  return (
    <div className="options">
      {rows.length > 0 && (
        <ul className="alarms">
          {rows.map((row) => {
            return (
              <li key={row.command} className="alarm">
                <span className="alarm__clock">{row.clock}</span>
                <span className="alarm__body">
                  <span className="alarm__text" title={row.label}>
                    {row.label}
                  </span>
                  {row.detail && <span className="alarm__left">{row.detail}</span>}
                </span>
                <button
                  type="button"
                  className="alarm__x"
                  disabled={disabled}
                  title={`${cancelLabel}: ${row.clock} · ${row.label}`}
                  aria-label={`${cancelLabel}: ${row.clock} · ${row.label}`}
                  onClick={() => onPick(row, all)}
                >
                  <svg viewBox="0 0 10 10" aria-hidden="true">
                    <path d="M2 2l6 6M8 2l-6 6" />
                  </svg>
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {others.length > 0 && (
        <div className="tasks__suggest">
          {others.map((option) => (
            <button
              key={option.command}
              type="button"
              className="chip chip--small"
              disabled={disabled}
              onClick={() => onPick(option, all)}
            >
              {option.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
