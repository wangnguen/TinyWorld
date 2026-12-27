import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type RefObject } from 'react';

import { useMessages } from '@/shared/i18n';

import { dayName, firstClock, hasDay, NO_DAYS, reminderText, ringText, toggleDay } from '../utils/reminder';
import { ClockWheel } from './ClockWheel';

/** Matches `MAX_TEXT` in alarms.rs. */
const TEXT_MAX = 200;
/** Refresh the "in 2 h 5 min" line this often, in milliseconds. */
const TICK_MS = 5000;
const WEEK = [0, 1, 2, 3, 4, 5, 6];

/** Time picker for one reminder. `onSet` gets the text of the reminder command, such as "09:00 Mon–Fri standup". */
export function ReminderForm({
  hourField,
  disabled,
  onSet,
  onEscape,
}: {
  hourField: RefObject<HTMLDivElement | null>;
  disabled: boolean;
  onSet: (reminder: string) => void;
  onEscape: () => void;
}) {
  const m = useMessages();
  const text = m.tasks.reminder;
  const [now, setNow] = useState(() => new Date());
  const [first] = useState(() => firstClock(now));
  const [clock, setClock] = useState(first);
  const [days, setDays] = useState(NO_DAYS);
  const [note, setNote] = useState('');
  const minuteField = useRef<HTMLDivElement>(null);
  const noteField = useRef<HTMLInputElement>(null);
  const setHour = useCallback((hour: number) => setClock((old) => ({ ...old, hour })), []);
  const setMinute = useCallback((minute: number) => setClock((old) => ({ ...old, minute })), []);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), TICK_MS);
    return () => window.clearInterval(timer);
  }, []);

  const set = () => {
    if (!disabled) onSet(reminderText(clock, days, note, m));
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      onEscape();
    } else if (event.key === 'Enter' && (event.target as HTMLElement).role === 'spinbutton') {
      // The wheels are not form fields, so Enter does not submit from them by itself.
      event.preventDefault();
      set();
    }
  };
  return (
    <form
      className="reminder"
      onKeyDown={onKeyDown}
      onSubmit={(event) => {
        event.preventDefault();
        set();
      }}
    >
      <div className="reminder__wheels">
        <ClockWheel
          label={text.hour}
          initial={first.hour}
          max={23}
          field={hourField}
          onChange={setHour}
          onFull={() => minuteField.current?.focus()}
        />
        <span className="reminder__colon" aria-hidden="true">
          :
        </span>
        <ClockWheel
          label={text.minute}
          initial={first.minute}
          max={59}
          field={minuteField}
          onChange={setMinute}
          onFull={() => noteField.current?.focus()}
        />
      </div>
      <div className="reminder__days" role="group" aria-label={text.days}>
        <span>{text.days}</span>
        {WEEK.map((day) => (
          <button
            key={day}
            type="button"
            className="reminder__day"
            aria-pressed={hasDay(days, day)}
            onClick={() => setDays((old) => toggleDay(old, day))}
          >
            {dayName(day, m)}
          </button>
        ))}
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
        {ringText(clock, now, m, days)}
      </p>
      <button type="submit" className="reminder__set" disabled={disabled}>
        {text.set}
      </button>
    </form>
  );
}
