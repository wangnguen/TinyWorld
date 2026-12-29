import { useRef, useState } from 'react';

import { fill, NOTE_LIMITS, type Lang, type Note, type NoteGroup } from '@tinyworld/core';

import { RichEditor } from '@/components/editor/RichEditor';
import { useMessages } from '@/shared/i18n';

import { notesApi } from '../api';
import { DeleteNoteButton, PinIcon, StickButton } from './NoteActions';
import { NoteImageView } from './NoteImage';
import { stamp } from './stamp';

const CREATE_GROUP_OPTION = 'create-group';
const PICTURES = { store: notesApi.storeNoteImage, View: NoteImageView };

/** Finish editing with Escape, Ctrl+Enter, Done or an outside click. */
export function NoteEditor({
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
          autoFocus
          pictures={PICTURES}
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
