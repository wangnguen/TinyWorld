import {
  useCallback,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
} from 'react';

import {
  errorMessage,
  fill,
  fold,
  NOTE_COLORS,
  NOTE_LIMITS,
  type Lang,
  type Note,
  type NoteGroup,
  type NotesState,
} from '@tinyworld/core';

import { api } from '../api';
import { guessLang, LangContext, useMessages } from '../i18n';
import { NoteMarkdown } from './NoteMarkdown';
import { RichEditor } from './RichEditor';

/** Debounce saves while the user is typing. */
const SAVE_MS = 400;
/** Minimum card width, gap and right scroll padding must match notes.css. */
const CARD_MIN = 220;
const GAP = 12;
const SCROLL_PAD = 6;
const CREATE_GROUP_OPTION = 'create-group';
/** Show all notes, a single group or ungrouped notes. */
type Filter = 'all' | 'none' | string;

function createNote(group: Note['group']): Note {
  const now = Date.now();
  return { id: newId('n'), group, title: '', text: '', pinned: false, created: now, updated: now };
}
const newId = (prefix: string) => `${prefix}${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

const two = (n: number) => String(n).padStart(2, '0');

/** Use local day and month order. Include the year only for earlier years. */
function stamp(ms: number, lang: Lang): string {
  const d = new Date(ms);
  const day =
    lang === 'vi' ? `${two(d.getDate())}/${two(d.getMonth() + 1)}` : `${two(d.getMonth() + 1)}/${two(d.getDate())}`;
  const year = d.getFullYear() === new Date().getFullYear() ? '' : `/${d.getFullYear()}`;
  return `${day}${year} ${two(d.getHours())}:${two(d.getMinutes())}`;
}

/** Pinned first, then most recently edited. */
const byPin = (a: Note, b: Note) => Number(b.pinned) - Number(a.pinned) || b.updated - a.updated;

/** Grouped note cards support autosave, checklists, accent-insensitive search and Markdown export. */
export function NotesApp() {
  const [lang, setLang] = useState<Lang>(guessLang);
  useEffect(() => {
    api
      .getSettings()
      .then((settings) => setLang(settings.lang))
      .catch(() => {});
    const unlisten = api.onSettingsChanged((settings) => setLang(settings.lang));
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);
  return (
    <LangContext.Provider value={lang}>
      <Notes lang={lang} />
    </LangContext.Provider>
  );
}

function Notes({ lang }: { lang: Lang }) {
  const m = useMessages();
  const [state, setState] = useState<NotesState | null>(null);
  const [filter, setFilter] = useState<Filter>('all');
  const [query, setQuery] = useState('');
  const [editing, setEditing] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const saveTimer = useRef<number | null>(null);
  const latest = useRef<NotesState | null>(null);
  const removed = useRef(new Set<string>());
  const search = useRef<HTMLInputElement>(null);
  const scroller = useRef<HTMLDivElement>(null);

  const applyRemoved = useCallback((id: string) => {
    removed.current.add(id);
    setEditing((current) => (current === id ? null : current));
    const local = latest.current;
    if (!local?.notes.some((note) => note.id === id)) return;
    const next = { ...local, notes: local.notes.filter((note) => note.id !== id) };
    latest.current = next;
    setState(next);
  }, []);

  useEffect(() => {
    api
      .getNotes()
      .then((loaded) => {
        const next = { ...loaded, notes: loaded.notes.filter((note) => !removed.current.has(note.id)) };
        latest.current = next;
        setState(next);
      })
      .catch((e: unknown) => setError(errorMessage(e)));
    // Merge newer overlay edits and newly created notes or groups without losing the current draft.
    const unlisten = api.onNotesChanged((server) => {
      const local = latest.current;
      const notes = server.notes.filter((note) => !removed.current.has(note.id));
      if (!local) {
        latest.current = { ...server, notes };
        setState(latest.current);
        return;
      }
      const merged: NotesState = {
        groups: [...local.groups, ...server.groups.filter((g) => !local.groups.some((own) => own.id === g.id))],
        notes: [
          ...notes.filter((n) => !local.notes.some((own) => own.id === n.id)),
          ...local.notes.map((own) => {
            const theirs = notes.find((n) => n.id === own.id);
            return theirs && theirs.updated > own.updated ? theirs : own;
          }),
        ],
      };
      latest.current = merged;
      setState(merged);
    });
    const unlistenRemoved = api.onNoteRemoved(applyRemoved);
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
      unlistenRemoved.then((stop) => stop()).catch(() => {});
    };
  }, [applyRemoved]);

  // A sticky note can open the editor at launch or while the window is open.
  useEffect(() => {
    const focus = () => {
      api
        .takeNotesFocus()
        .then((id) => {
          if (!id || removed.current.has(id)) return;
          setFilter('all');
          setQuery('');
          setEditing(id);
        })
        .catch(() => {});
    };
    focus();
    const unlisten = api.onNotesFocus(focus);
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  // Flush pending edits before closing.
  useEffect(() => {
    const flush = () => {
      if (saveTimer.current !== null && latest.current) void api.saveNotes(latest.current);
    };
    window.addEventListener('beforeunload', flush);
    return () => window.removeEventListener('beforeunload', flush);
  }, []);

  // Reset scroll position when changing groups.
  useEffect(() => {
    scroller.current?.scrollTo({ top: 0 });
  }, [filter]);

  // Distribute cards across independent columns so short cards leave no vertical gaps.
  const [columns, setColumns] = useState(3);
  const loaded = state !== null;
  useLayoutEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const measure = () => {
      const width = el.clientWidth - SCROLL_PAD;
      setColumns(Math.max(1, Math.floor((width + GAP) / (CARD_MIN + GAP))));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [loaded]);

  /** Apply the change and schedule persistence. */
  const update = (change: (current: NotesState) => NotesState) => {
    const current = latest.current;
    if (!current) return;
    const next = change(current);
    latest.current = next;
    setState(next);
    if (saveTimer.current !== null) window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => {
      saveTimer.current = null;
      // Read the latest state to include overlay edits received during the debounce interval.
      api.saveNotes(latest.current ?? next).then(
        () => setError(null),
        (e: unknown) => setError(errorMessage(e)),
      );
    }, SAVE_MS);
  };

  /** Changing desktop visibility alone must preserve the timestamp and card order. */
  const patchNote = (id: string, patch: Partial<Note>) => {
    const edit = Object.keys(patch).some((key) => key !== 'sticky');
    update((s) => ({
      ...s,
      notes: s.notes.map((n) => (n.id === id ? { ...n, ...patch, ...(edit ? { updated: Date.now() } : {}) } : n)),
    }));
  };

  const removeNote = (id: string) => update((s) => ({ ...s, notes: s.notes.filter((n) => n.id !== id) }));

  const deleteNote = async (id: string) => {
    try {
      await api.removeNote(id);
      applyRemoved(id);
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  /** Discard empty notes when editing ends. */
  const stopEditing = (id: string) => {
    setEditing((current) => (current === id ? null : current));
    const note = latest.current?.notes.find((n) => n.id === id);
    if (note && !note.title.trim() && !note.text.trim()) removeNote(id);
  };

  const full = (state?.notes.length ?? 0) >= NOTE_LIMITS.notes;

  const addNote = () => {
    const current = latest.current;
    if (!current) return;
    if (editing) stopEditing(editing);
    if ((latest.current?.notes.length ?? 0) >= NOTE_LIMITS.notes) return;
    const group = filter !== 'all' && filter !== 'none' ? filter : null;
    const note = createNote(group);
    update((s) => ({ ...s, notes: [note, ...s.notes] }));
    setQuery('');
    setEditing(note.id);
  };

  // Use current handlers for the window-wide Ctrl+N and Ctrl+F shortcuts.
  const onNewNote = useEffectEvent(() => addNote());
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
      const key = event.key.toLowerCase();
      if (key === 'n') {
        event.preventDefault();
        onNewNote();
      } else if (key === 'f') {
        event.preventDefault();
        search.current?.focus();
        search.current?.select();
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const addGroup = (name: string, noteId?: string) => {
    const clean = name.trim().slice(0, NOTE_LIMITS.groupName);
    const current = latest.current;
    if (!clean || !current || (noteId && !current.notes.some((note) => note.id === noteId))) return false;
    const existing = current.groups.find((group) => fold(group.name) === fold(clean));
    if (!existing && current.groups.length >= NOTE_LIMITS.groups) return false;
    const group = existing ?? {
      id: newId('g'),
      name: clean,
      color: NOTE_COLORS[current.groups.length % NOTE_COLORS.length],
    };
    if (!existing || noteId) {
      update((s) => ({
        ...s,
        groups: existing ? s.groups : [...s.groups, group],
        notes: noteId
          ? s.notes.map((note) => (note.id === noteId ? { ...note, group: group.id, updated: Date.now() } : note))
          : s.notes,
      }));
    }
    if (!noteId) setFilter(group.id);
    return true;
  };

  const patchGroup = (id: string, patch: Partial<NoteGroup>) =>
    update((s) => ({ ...s, groups: s.groups.map((g) => (g.id === id ? { ...g, ...patch } : g)) }));

  /** Deleting a group moves its notes to the ungrouped list. */
  const removeGroup = (id: string) => {
    update((s) => ({
      groups: s.groups.filter((g) => g.id !== id),
      notes: s.notes.map((n) => (n.group === id ? { ...n, group: null } : n)),
    }));
    setFilter('all');
  };

  const exportNotes = async () => {
    try {
      if (saveTimer.current !== null && latest.current) {
        window.clearTimeout(saveTimer.current);
        saveTimer.current = null;
        await api.saveNotes(latest.current);
      }
      const path = await api.exportNotes();
      setNotice(fill(m.notes.exported, { path }));
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  };

  const shown = useMemo(() => {
    if (!state) return [];
    const q = fold(query);
    return state.notes
      .filter((n) => filter === 'all' || (filter === 'none' ? n.group === null : n.group === filter))
      .filter((n) => !q || fold(`${n.title} ${n.text}`).includes(q))
      .sort(byPin);
  }, [state, filter, query]);

  if (!state) {
    return <main className="notes">{error && <p className="notes__error">{error}</p>}</main>;
  }
  const groupOf = (note: Note) => state.groups.find((g) => g.id === note.group) ?? null;
  const ungrouped = state.notes.filter((n) => n.group === null).length;
  const open = editing ? (state.notes.find((n) => n.id === editing) ?? null) : null;
  // Use separate sections only when both pinned and unpinned notes exist.
  const pinned = shown.filter((n) => n.pinned);
  const sections: [string | null, Note[]][] =
    pinned.length > 0 && pinned.length < shown.length
      ? [
          [m.notes.pinned, pinned],
          [m.notes.others, shown.filter((n) => !n.pinned)],
        ]
      : [[null, shown]];

  return (
    <main className="notes">
      <header className="notes__head">
        <h1>{m.notes.title}</h1>
        <input
          ref={search}
          className="notes__search"
          type="search"
          placeholder={m.notes.search}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <button type="button" className="notes__export" title={m.notes.exportHint} onClick={() => void exportNotes()}>
          {m.notes.export}
        </button>
        <button
          type="button"
          className="notes__add"
          title={full ? fill(m.notes.full, { max: NOTE_LIMITS.notes }) : m.notes.addHint}
          disabled={full}
          onClick={addNote}
        >
          + {m.notes.add}
        </button>
      </header>
      <GroupBar
        groups={state.groups}
        notes={state.notes}
        ungrouped={ungrouped}
        filter={filter}
        onFilter={setFilter}
        onAdd={addGroup}
        onPatch={patchGroup}
        onRemove={removeGroup}
      />
      {(error || notice) && (
        <p className={error ? 'notes__error' : 'notes__notice'} onClick={() => setNotice(null)}>
          {error ?? notice}
        </p>
      )}
      <div className="notes__scroll" ref={scroller}>
        {shown.length === 0 && <p className="notes__empty">{query ? m.notes.emptySearch : m.notes.empty}</p>}
        {sections.map(([title, list]) => (
          <section key={title ?? 'all'} className="notes__section">
            {title && (
              <h2 className="notes__section-title">
                {title} <small>{list.length}</small>
              </h2>
            )}
            <div className="notes__grid" style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}>
              {Array.from({ length: columns }, (_, column) => (
                <div key={column} className="notes__column">
                  {list
                    .filter((_, i) => i % columns === column)
                    .map((note) => (
                      <NoteCard
                        key={note.id}
                        note={note}
                        group={groupOf(note)}
                        lang={lang}
                        active={editing === note.id}
                        onEdit={() => setEditing(note.id)}
                        onPatch={(patch) => patchNote(note.id, patch)}
                        onRemove={() => deleteNote(note.id)}
                      />
                    ))}
                </div>
              ))}
            </div>
          </section>
        ))}
      </div>
      {open && (
        <NoteEditor
          key={open.id}
          note={open}
          group={groupOf(open)}
          groups={state.groups}
          lang={lang}
          onDone={() => stopEditing(open.id)}
          onPatch={(patch) => patchNote(open.id, patch)}
          onRemove={() => deleteNote(open.id)}
          onCreateGroup={(name) => addGroup(name, open.id)}
        />
      )}
    </main>
  );
}

/** Scroll groups horizontally and expose deletion only for the selected group. */
function GroupBar({
  groups,
  notes,
  ungrouped,
  filter,
  onFilter,
  onAdd,
  onPatch,
  onRemove,
}: {
  groups: NoteGroup[];
  notes: Note[];
  ungrouped: number;
  filter: Filter;
  onFilter: (filter: Filter) => void;
  onAdd: (name: string) => void;
  onPatch: (id: string, patch: Partial<NoteGroup>) => void;
  onRemove: (id: string) => void;
}) {
  const m = useMessages();
  const [adding, setAdding] = useState(false);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<string | null>(null);
  const [fade, setFade] = useState({ left: false, right: false });
  const bar = useRef<HTMLElement>(null);
  const count = (id: string) => notes.filter((n) => n.group === id).length;

  // Fade the edges that hide additional groups.
  useLayoutEffect(() => {
    const el = bar.current;
    if (!el) return;
    const check = () => {
      const left = el.scrollLeft > 1;
      const right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
      setFade((old) => (old.left === left && old.right === right ? old : { left, right }));
    };
    check();
    el.addEventListener('scroll', check, { passive: true });
    const observer = new ResizeObserver(check);
    observer.observe(el);
    return () => {
      el.removeEventListener('scroll', check);
      observer.disconnect();
    };
  }, [groups, adding, renaming, ungrouped]);

  // Bring the selected or newly added group into view.
  useEffect(() => {
    bar.current?.querySelector('.group--active')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [filter, groups.length]);

  /** Enter confirms the name and Escape cancels. */
  const nameKeys = (done: (value: string) => void, cancel: () => void) => (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'Enter') done(event.currentTarget.value);
    if (event.key === 'Escape') cancel();
  };
  const className = ['groups', fade.left && 'groups--fade-left', fade.right && 'groups--fade-right']
    .filter(Boolean)
    .join(' ');
  return (
    <nav
      ref={bar}
      className={className}
      onWheel={(event) => {
        if (Math.abs(event.deltaY) > Math.abs(event.deltaX)) event.currentTarget.scrollLeft += event.deltaY;
      }}
    >
      <button
        type="button"
        className={filter === 'all' ? 'group group--active' : 'group'}
        onClick={() => onFilter('all')}
      >
        {m.notes.all} <small>{notes.length}</small>
      </button>
      {groups.map((group) => (
        <span key={group.id} className={filter === group.id ? 'group group--active' : 'group'}>
          <button
            type="button"
            className="group__dot"
            style={{ background: group.color }}
            title={m.notes.groupColor}
            aria-label={m.notes.groupColor}
            onClick={() => {
              const at = NOTE_COLORS.indexOf(group.color as (typeof NOTE_COLORS)[number]);
              onPatch(group.id, { color: NOTE_COLORS[(at + 1) % NOTE_COLORS.length] });
            }}
          />
          {renaming === group.id ? (
            <input
              className="group__input"
              defaultValue={group.name}
              maxLength={NOTE_LIMITS.groupName}
              autoFocus
              onBlur={(event) => {
                if (event.currentTarget.value.trim()) onPatch(group.id, { name: event.currentTarget.value.trim() });
                setRenaming(null);
              }}
              onKeyDown={nameKeys(
                (value) => {
                  if (value.trim()) onPatch(group.id, { name: value.trim() });
                  setRenaming(null);
                },
                () => setRenaming(null),
              )}
            />
          ) : (
            <button
              type="button"
              className="group__name"
              title={`${group.name} · ${m.notes.renameGroup}`}
              onClick={() => onFilter(group.id)}
              onDoubleClick={() => setRenaming(group.id)}
            >
              <span className="group__label">{group.name}</span> <small>{count(group.id)}</small>
            </button>
          )}
          {filter === group.id && (
            <button
              type="button"
              className={confirm === group.id ? 'group__x group__x--confirm' : 'group__x'}
              title={confirm === group.id ? m.notes.deleteGroupConfirm : m.notes.deleteGroup}
              aria-label={m.notes.deleteGroup}
              onBlur={() => setConfirm(null)}
              onClick={() => {
                if (confirm === group.id) {
                  setConfirm(null);
                  onRemove(group.id);
                } else {
                  setConfirm(group.id);
                }
              }}
            >
              <CloseIcon />
              {confirm === group.id && <span>{m.notes.deleteGroupAsk}</span>}
            </button>
          )}
        </span>
      ))}
      {ungrouped > 0 && groups.length > 0 && (
        <button
          type="button"
          className={filter === 'none' ? 'group group--active' : 'group'}
          onClick={() => onFilter('none')}
        >
          {m.notes.ungrouped} <small>{ungrouped}</small>
        </button>
      )}
      {adding ? (
        <input
          className="group__input group__input--new"
          placeholder={m.notes.groupName}
          maxLength={NOTE_LIMITS.groupName}
          autoFocus
          onBlur={(event) => {
            onAdd(event.currentTarget.value);
            setAdding(false);
          }}
          onKeyDown={nameKeys(
            (value) => {
              onAdd(value);
              setAdding(false);
            },
            () => setAdding(false),
          )}
        />
      ) : (
        groups.length < NOTE_LIMITS.groups && (
          <button type="button" className="group group--add" onClick={() => setAdding(true)}>
            + {m.notes.addGroup}
          </button>
        )
      )}
    </nav>
  );
}

function CloseIcon() {
  return (
    <svg viewBox="0 0 10 10" aria-hidden="true">
      <path d="M2 2l6 6M8 2l-6 6" />
    </svg>
  );
}

/** Folded-corner sticky note icon. */
function StickIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.5 2.5h11v7l-4 4h-7zM13.5 9.5h-4v4" />
    </svg>
  );
}

/** Toggle desktop visibility from either the grid or editor. */
function StickButton({ note, tool, onPatch }: { note: Note; tool?: boolean; onPatch: (patch: Partial<Note>) => void }) {
  const m = useMessages();
  const on = Boolean(note.sticky);
  const className = ['note__pin', 'note__pin--stick', on && 'note__pin--on', tool && 'note__pin--tool']
    .filter(Boolean)
    .join(' ');
  return (
    <button
      type="button"
      className={className}
      title={on ? m.notes.unstick : m.notes.stick}
      aria-label={on ? m.notes.unstick : m.notes.stick}
      aria-pressed={on}
      onClick={() => onPatch({ sticky: !on })}
    >
      <StickIcon />
    </button>
  );
}

function PinIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M6 2h4l-.6 4 2.6 2.4H4L6.6 6zM8 8.4V14" />
    </svg>
  );
}

function DeleteNoteButton({ card = false, onRemove }: { card?: boolean; onRemove: () => Promise<void> }) {
  const m = useMessages();
  const [confirm, setConfirm] = useState(false);
  const [pending, setPending] = useState(false);
  const label = confirm ? m.notes.deleteConfirm : m.notes.delete;
  return (
    <button
      type="button"
      className={['note__delete', card && 'note__delete--card', confirm && 'note__delete--confirm']
        .filter(Boolean)
        .join(' ')}
      aria-label={label}
      title={label}
      disabled={pending}
      onBlur={() => setConfirm(false)}
      onClick={async () => {
        if (!confirm) {
          setConfirm(true);
          return;
        }
        setPending(true);
        await onRemove();
        setPending(false);
        setConfirm(false);
      }}
    >
      {confirm ? (
        label
      ) : (
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path d="M2.5 4.5h11M6 4.5V2.8h4v1.7M4 4.5l.6 8.7h6.8l.6-8.7M6.6 7v3.7M9.4 7v3.7" />
        </svg>
      )}
    </button>
  );
}

/** Open a card to edit. Checkboxes and pin controls also work directly in the grid. */
function NoteCard({
  note,
  group,
  lang,
  active,
  onEdit,
  onPatch,
  onRemove,
}: {
  note: Note;
  group: NoteGroup | null;
  lang: Lang;
  active: boolean;
  onEdit: () => void;
  onPatch: (patch: Partial<Note>) => void;
  onRemove: () => Promise<void>;
}) {
  const m = useMessages();
  const body = useRef<HTMLDivElement>(null);
  const [clipped, setClipped] = useState(false);

  useLayoutEffect(() => {
    const el = body.current;
    if (!el) return;
    const check = () => setClipped(el.scrollHeight > el.clientHeight + 1);
    check();
    const observer = new ResizeObserver(check);
    observer.observe(el);
    const content = el.querySelector('.md');
    if (content) observer.observe(content);
    return () => observer.disconnect();
  }, [note.title, note.text]);

  const style = { '--group': group?.color ?? '#3f5f9f' } as React.CSSProperties;
  return (
    <article className={active ? 'note note--active' : 'note'} style={style}>
      <button
        type="button"
        className={note.pinned ? 'note__pin note__pin--on' : 'note__pin'}
        title={note.pinned ? m.notes.unpin : m.notes.pin}
        aria-label={note.pinned ? m.notes.unpin : m.notes.pin}
        onClick={() => onPatch({ pinned: !note.pinned })}
      >
        <PinIcon />
      </button>
      <StickButton note={note} onPatch={onPatch} />
      <div
        ref={body}
        className={clipped ? 'note__body note__body--clipped' : 'note__body'}
        role="button"
        tabIndex={0}
        onClick={onEdit}
        onKeyDown={(e) => e.key === 'Enter' && e.target === e.currentTarget && onEdit()}
      >
        {note.title.trim() && <h2 className="note__title">{note.title}</h2>}
        <NoteMarkdown text={note.text} onChange={(text) => onPatch({ text })} />
      </div>
      <footer className="note__meta">
        {group && <span className="note__tag">{group.name}</span>}
        <time>{stamp(note.updated, lang)}</time>
        <DeleteNoteButton card onRemove={onRemove} />
      </footer>
    </article>
  );
}

/** Finish editing with Escape, Ctrl+Enter, Done or an outside click. */
function NoteEditor({
  note,
  group,
  groups,
  lang,
  onDone,
  onPatch,
  onRemove,
  onCreateGroup,
}: {
  note: Note;
  group: NoteGroup | null;
  groups: NoteGroup[];
  lang: Lang;
  onDone: () => void;
  onPatch: (patch: Partial<Note>) => void;
  onRemove: () => Promise<void>;
  onCreateGroup: (name: string) => boolean;
}) {
  const m = useMessages();
  const [newGroupName, setNewGroupName] = useState<string | null>(null);
  const groupSelect = useRef<HTMLSelectElement>(null);
  const canCreateGroup = groups.length < NOTE_LIMITS.groups;
  const closeGroupForm = () => {
    setNewGroupName(null);
    groupSelect.current?.focus();
  };

  const style = { '--group': group?.color ?? '#3f5f9f' } as React.CSSProperties;
  return (
    <div
      className="editor-backdrop"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onDone();
      }}
      onKeyDown={(event) => {
        if (event.key === 'Escape' && newGroupName !== null) {
          event.preventDefault();
          closeGroupForm();
          return;
        }
        if (event.key === 'Escape' || (event.key === 'Enter' && (event.ctrlKey || event.metaKey))) {
          event.preventDefault();
          onDone();
        }
      }}
    >
      <article
        className="editor"
        style={style}
        role="dialog"
        aria-modal="true"
        aria-label={note.title || m.notes.title}
      >
        <RichEditor
          value={note.text}
          placeholder={m.notes.textPlaceholder}
          onChange={(text) => onPatch({ text: Array.from(text).slice(0, NOTE_LIMITS.text).join('') })}
          title={
            <input
              className="note__title-input"
              aria-label={m.notes.titlePlaceholder}
              placeholder={m.notes.titlePlaceholder}
              value={note.title}
              maxLength={NOTE_LIMITS.title}
              onChange={(event) => onPatch({ title: event.target.value })}
            />
          }
        />
        {newGroupName !== null && (
          <form
            className="note__group-form"
            onSubmit={(event) => {
              event.preventDefault();
              if (onCreateGroup(newGroupName)) closeGroupForm();
            }}
          >
            <input
              className="group__input"
              aria-label={m.notes.groupName}
              placeholder={m.notes.groupName}
              value={newGroupName}
              maxLength={NOTE_LIMITS.groupName}
              onChange={(event) => setNewGroupName(event.target.value)}
              autoFocus
            />
            <button type="button" className="note__cancel-group" onClick={closeGroupForm}>
              {m.notes.cancelGroup}
            </button>
            <button type="submit" className="note__done" disabled={!newGroupName.trim() || !canCreateGroup}>
              {m.notes.createGroup}
            </button>
          </form>
        )}
        <footer className="note__tools">
          <select
            ref={groupSelect}
            className="note__group"
            value={newGroupName === null ? (note.group ?? '') : CREATE_GROUP_OPTION}
            aria-label={m.notes.group}
            onChange={(event) => {
              const selected = event.target.value;
              if (selected === CREATE_GROUP_OPTION) {
                setNewGroupName('');
              } else {
                setNewGroupName(null);
                onPatch({ group: selected || null });
              }
            }}
          >
            <option value="">{m.notes.noGroup}</option>
            {groups.map((g) => (
              <option key={g.id} value={g.id}>
                {g.name}
              </option>
            ))}
            {(canCreateGroup || newGroupName !== null) && (
              <option value={CREATE_GROUP_OPTION}>+ {m.notes.newGroup}</option>
            )}
          </select>
          <button
            type="button"
            className={note.pinned ? 'note__pin note__pin--on note__pin--tool' : 'note__pin note__pin--tool'}
            title={note.pinned ? m.notes.unpin : m.notes.pin}
            aria-label={note.pinned ? m.notes.unpin : m.notes.pin}
            aria-pressed={note.pinned}
            onClick={() => onPatch({ pinned: !note.pinned })}
          >
            <PinIcon />
          </button>
          <StickButton note={note} tool onPatch={onPatch} />
          <time className="note__edited">{fill(m.notes.edited, { time: stamp(note.updated, lang) })}</time>
          <DeleteNoteButton onRemove={onRemove} />
          <button type="button" className="note__done" title={m.notes.doneHint} onClick={onDone}>
            {m.notes.done}
          </button>
        </footer>
      </article>
    </div>
  );
}
