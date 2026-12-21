import { useState } from 'react';

import { type Note } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

/** Folded-corner sticky note icon. */
function StickIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M2.5 2.5h11v7l-4 4h-7zM13.5 9.5h-4v4" />
    </svg>
  );
}

/** Toggle desktop visibility from either the grid or editor. */
export function StickButton({
  note,
  tool,
  onPatch,
}: {
  note: Note;
  tool?: boolean;
  onPatch: (patch: Partial<Note>) => void;
}) {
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

export function PinIcon() {
  return (
    <svg viewBox="0 0 16 16" aria-hidden="true">
      <path d="M6 2h4l-.6 4 2.6 2.4H4L6.6 6zM8 8.4V14" />
    </svg>
  );
}

export function DeleteNoteButton({ card = false, onRemove }: { card?: boolean; onRemove: () => Promise<void> }) {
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
