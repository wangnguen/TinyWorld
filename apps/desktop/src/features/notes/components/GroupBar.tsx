import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react';

import { NOTE_COLORS, NOTE_LIMITS, type Note, type NoteGroup } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

/** Show all notes, a single group or ungrouped notes. */
export type Filter = 'all' | 'none' | string;

/** Scroll groups horizontally and expose deletion only for the selected group. */
export function GroupBar({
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
