import { useCallback, useEffect, useEffectEvent, useLayoutEffect, useMemo, useRef, useState } from 'react';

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

import { useMessages } from '@/shared/i18n';

import { notesApi } from '../api';
import { GroupBar, type Filter } from './GroupBar';
import { NoteCard } from './NoteCard';
import { NoteEditor } from './NoteEditor';

/** Debounce saves while the user is typing. */
const SAVE_MS = 400;
/** Minimum card width, gap and right scroll padding must match notes.css. */
const CARD_MIN = 220;
const GAP = 12;
const SCROLL_PAD = 6;

function createNote(group: Note['group']): Note {
  const now = Date.now();
  return { id: newId('n'), group, title: '', text: '', pinned: false, created: now, updated: now };
}
const newId = (prefix: string) => `${prefix}${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;

/** Pinned first, then most recently edited. */
const byPin = (a: Note, b: Note) => Number(b.pinned) - Number(a.pinned) || b.updated - a.updated;

/** `hidden`: another page of the window is in sight. `onFocus`: a note on the screen asks for this one. */
export function Notes({ lang, hidden, onFocus }: { lang: Lang; hidden: boolean; onFocus: () => void }) {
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
    notesApi
      .getNotes()
      .then((loaded) => {
        const next = { ...loaded, notes: loaded.notes.filter((note) => !removed.current.has(note.id)) };
        latest.current = next;
        setState(next);
      })
      .catch((e: unknown) => setError(errorMessage(e)));
    // Merge newer overlay edits and newly created notes or groups without losing the current draft.
    const unlisten = notesApi.onNotesChanged((server) => {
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
    const unlistenRemoved = notesApi.onNoteRemoved(applyRemoved);
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
      unlistenRemoved.then((stop) => stop()).catch(() => {});
    };
  }, [applyRemoved]);

  const onAsked = useEffectEvent(() => onFocus());
  // A sticky note can open the editor at launch or while the window is open.
  useEffect(() => {
    const focus = () => {
      notesApi
        .takeNotesFocus()
        .then((id) => {
          if (!id || removed.current.has(id)) return;
          setFilter('all');
          setQuery('');
          setEditing(id);
          onAsked();
        })
        .catch(() => {});
    };
    focus();
    const unlisten = notesApi.onNotesFocus(focus);
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  // Flush pending edits before closing.
  useEffect(() => {
    const flush = () => {
      if (saveTimer.current !== null && latest.current) void notesApi.saveNotes(latest.current);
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
      notesApi.saveNotes(latest.current ?? next).then(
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
      await notesApi.removeNote(id);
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
  const isHidden = useEffectEvent(() => hidden);
  useEffect(() => {
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey || isHidden()) return;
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
        await notesApi.saveNotes(latest.current);
      }
      const path = await notesApi.exportNotes();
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
    return (
      <main className="notes" hidden={hidden}>
        {error && <p className="notes__error">{error}</p>}
      </main>
    );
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
    <main className="notes" hidden={hidden}>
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
