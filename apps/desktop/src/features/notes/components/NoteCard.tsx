import { useLayoutEffect, useRef, useState } from 'react';

import { type Lang, type Note, type NoteGroup } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

import { DeleteNoteButton, PinIcon, StickButton } from './NoteActions';
import { NoteMarkdown } from './NoteMarkdown';
import { stamp } from './stamp';

/** Open a card to edit. Checkboxes and pin controls also work directly in the grid. */
export function NoteCard({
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
