import { useEffect, useRef, useState, type KeyboardEvent, type RefObject } from 'react';

import { useMessages } from '@/shared/i18n';

import { clockText, firstClock, pad, ringText, stepped, typedValue } from '../utils/reminder';

/** Matches `MAX_TEXT` in alarms.rs. */
const TEXT_MAX = 200;
/** Refresh the "in 2 h 5 min" line this often, in milliseconds. */
const TICK_MS = 5000;

/** One field of the clock: type two digits, or use the arrows, the wheel or the buttons. */
function ClockField({
  label,
  value,
  max,
  step,
  field,
  onChange,
  onFull,
}: {
  label: string;
  value: number;
  max: number;
  /** Step of the buttons and the wheel. The arrow keys move by one. */
  step: number;
  field: RefObject<HTMLInputElement | null>;
  onChange: (value: number) => void;
  /** Two digits were typed. */
  onFull: () => void;
}) {
  const { more, less } = useMessages().tasks.reminder;
  /** Digits typed since the field got focus. */
  const typed = useRef('');
  const move = (direction: 1 | -1, by: number) => {
    typed.current = '';
    onChange(stepped(value, direction, by, max));
  };
  const moveRef = useRef(move);
  useEffect(() => {
    moveRef.current = move;
  });
  // React listens to the wheel passively, which would also scroll the tab.
  useEffect(() => {
    const el = field.current;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      if (event.deltaY !== 0) moveRef.current(event.deltaY < 0 ? 1 : -1, step);
    };
    el?.addEventListener('wheel', wheel, { passive: false });
    return () => el?.removeEventListener('wheel', wheel);
  }, [field, step]);

  const arrow = (direction: 1 | -1) => (
    <button
      type="button"
      className="reminder__step"
      tabIndex={-1}
      aria-label={`${direction > 0 ? more : less}: ${label}`}
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => move(direction, step)}
    >
      <svg viewBox="0 0 12 8" aria-hidden="true">
        <path d={direction > 0 ? 'M2 6l4-4 4 4' : 'M2 2l4 4 4-4'} />
      </svg>
    </button>
  );
  return (
    <div className="reminder__part">
      {arrow(1)}
      <input
        ref={field}
        type="text"
        inputMode="numeric"
        role="spinbutton"
        aria-label={label}
        aria-valuenow={value}
        aria-valuemin={0}
        aria-valuemax={max}
        autoComplete="off"
        value={pad(value)}
        onFocus={(event) => {
          typed.current = '';
          event.target.select();
        }}
        onChange={() => {
          // Digits are read in onKeyDown; this only keeps the field controlled.
        }}
        onPaste={(event) => event.preventDefault()}
        onKeyDown={(event) => {
          if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
            event.preventDefault();
            move(event.key === 'ArrowUp' ? 1 : -1, 1);
          } else if (/^\d$/.test(event.key)) {
            event.preventDefault();
            typed.current = (typed.current + event.key).slice(-2);
            const next = typedValue(typed.current, max);
            if (next !== null) onChange(next);
            if (typed.current.length === 2) {
              typed.current = '';
              onFull();
            }
          }
        }}
      />
      {arrow(-1)}
    </div>
  );
}

/** Alarm clock style form for one reminder. `onSet` gets the text of the reminder command, such as "17:30 meeting". */
export function ReminderForm({
  hourField,
  disabled,
  onSet,
  onEscape,
}: {
  hourField: RefObject<HTMLInputElement | null>;
  disabled: boolean;
  onSet: (reminder: string) => void;
  onEscape: () => void;
}) {
  const m = useMessages();
  const text = m.tasks.reminder;
  const [now, setNow] = useState(() => new Date());
  const [clock, setClock] = useState(() => firstClock(now));
  const [note, setNote] = useState('');
  const minuteField = useRef<HTMLInputElement>(null);
  const noteField = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), TICK_MS);
    return () => window.clearInterval(timer);
  }, []);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || event.nativeEvent.isComposing) return;
    event.preventDefault();
    onEscape();
  };
  return (
    <form
      className="reminder"
      onKeyDown={onKeyDown}
      onSubmit={(event) => {
        event.preventDefault();
        if (!disabled) onSet(`${clockText(clock)} ${note.trim()}`.trim());
      }}
    >
      <div className="reminder__clock">
        <ClockField
          label={text.hour}
          value={clock.hour}
          max={23}
          step={1}
          field={hourField}
          onChange={(hour) => setClock({ ...clock, hour })}
          onFull={() => minuteField.current?.focus()}
        />
        <span className="reminder__colon" aria-hidden="true">
          :
        </span>
        <ClockField
          label={text.minute}
          value={clock.minute}
          max={59}
          step={5}
          field={minuteField}
          onChange={(minute) => setClock({ ...clock, minute })}
          onFull={() => noteField.current?.focus()}
        />
      </div>
      <label className="reminder__note">
        <span>{text.text}</span>
        <input
          ref={noteField}
          type="text"
          maxLength={TEXT_MAX}
          autoComplete="off"
          placeholder={text.textExample}
          value={note}
          onChange={(event) => setNote(event.target.value)}
        />
      </label>
      <p className="reminder__when" aria-live="polite">
        {ringText(clock, now, m)}
      </p>
      <button type="submit" className="reminder__set" disabled={disabled}>
        {text.set}
      </button>
    </form>
  );
}
