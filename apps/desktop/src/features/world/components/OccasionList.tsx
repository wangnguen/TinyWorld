import { useState } from 'react';

import {
  fill,
  MAX_OCCASIONS,
  OCCASION_DAYS_MAX,
  OCCASION_MESSAGE_MAX,
  OCCASION_NAME_MAX,
  type Messages,
  type Occasion,
} from '@tinyworld/core';
import { activeOccasions, occasionText, toLunar, wallClock } from '@tinyworld/sim';

import { CalendarIcon } from '@/components/ui/icons';
import { useLang, useMessages } from '@/shared/i18n';

/** Default new events to today in the solar calendar. */
function blankOccasion(): Occasion {
  const today = new Date();
  return {
    name: '',
    day: today.getDate(),
    month: today.getMonth() + 1,
    lunar: false,
    days: 1,
    message: '',
    enabled: true,
  };
}

/** Last valid day of the chosen month. */
function maxDay(month: number, lunar: boolean): number {
  if (lunar) return 30;
  if (month === 2) return 29;
  return [4, 6, 9, 11].includes(month) ? 30 : 31;
}

function describe(occasion: Occasion, m: Messages): string {
  const date = { day: occasion.day, month: occasion.month, shortMonth: m.calendar.shortMonths[occasion.month - 1] };
  const parts = [fill(occasion.lunar ? m.world.lunarDate : m.world.solarDate, date)];
  if (occasion.days > 1) parts.push(fill(m.world.days, { n: occasion.days }));
  return parts.join(' · ');
}

/** Manage calendar events. */
export function OccasionList({
  occasions,
  timezone,
  disabled,
  onChange,
}: {
  occasions: Occasion[];
  /** Use the selected city time zone. */
  timezone: string | null;
  disabled: boolean;
  onChange: (occasions: Occasion[]) => void;
}) {
  const m = useMessages();
  const lang = useLang();
  const today = wallClock(new Date(), timezone);
  const lunar = toLunar(today);
  const active = activeOccasions(occasions, today);
  const todayText = fill(m.world.today, {
    day: today.getDate(),
    month: today.getMonth() + 1,
    shortMonth: m.calendar.shortMonths[today.getMonth()],
    lunarDay: lunar.day,
    lunarMonth: lunar.month,
    leap: lunar.leap ? m.world.leap : '',
  });
  /** Index of the event being edited. */
  const [editing, setEditing] = useState<number | null>(null);
  const save = (index: number, occasion: Occasion) => {
    onChange(index < 0 ? [...occasions, occasion] : occasions.map((o, i) => (i === index ? occasion : o)));
    setEditing(null);
  };
  const remove = (index: number) => {
    onChange(occasions.filter((_, i) => i !== index));
    setEditing(null);
  };
  const toggle = (index: number, enabled: boolean) =>
    onChange(occasions.map((o, i) => (i === index ? { ...o, enabled } : o)));
  const nameOf = (occasion: Occasion) => occasionText(occasion, lang).name;

  return (
    <section className={disabled ? 'field field--off' : 'field'}>
      <div className="field__head">
        <h2 className="field__label">
          <CalendarIcon />
          {m.world.calendar}
          <span className="field__count">
            {occasions.length}/{MAX_OCCASIONS}
          </span>
        </h2>
        <button
          type="button"
          className="button"
          disabled={editing !== null || occasions.length >= MAX_OCCASIONS}
          onClick={() => setEditing(-1)}
        >
          {m.world.add}
        </button>
      </div>
      {editing === -1 && (
        <OccasionEditor initial={blankOccasion()} onSave={(o) => save(-1, o)} onCancel={() => setEditing(null)} />
      )}
      <p className="hint">
        {active.length
          ? fill(m.world.todayWith, { today: todayText, names: active.map(nameOf).join(', ') })
          : fill(m.world.todayNone, { today: todayText })}
      </p>
      {occasions.length === 0 && editing !== -1 && <p className="hint">{m.world.empty}</p>}
      <ul className="occasions">
        {occasions.map((occasion, index) =>
          editing === index ? (
            <li key={index}>
              <OccasionEditor
                initial={occasion}
                onSave={(o) => save(index, o)}
                onCancel={() => setEditing(null)}
                onDelete={() => remove(index)}
              />
            </li>
          ) : (
            <li key={index} className="occasion">
              <input
                className="checkbox"
                type="checkbox"
                aria-label={fill(m.world.enable, { name: nameOf(occasion) })}
                checked={occasion.enabled}
                onChange={(event) => toggle(index, event.target.checked)}
              />
              <span className="occasion__text">
                <strong>
                  {nameOf(occasion)}
                  {active.includes(occasion) && <span className="badge">{m.world.todayBadge}</span>}
                </strong>
                <small>{describe(occasion, m)}</small>
              </span>
              <button
                type="button"
                className="button button--quiet"
                disabled={editing !== null}
                onClick={() => setEditing(index)}
              >
                {m.world.edit}
              </button>
            </li>
          ),
        )}
      </ul>
    </section>
  );
}

/** Edit an event while preserving built-in event constraints. */
function OccasionEditor({
  initial,
  onSave,
  onCancel,
  onDelete,
}: {
  initial: Occasion;
  onSave: (occasion: Occasion) => void;
  onCancel: () => void;
  onDelete?: () => void;
}) {
  const m = useMessages();
  const lang = useLang();
  const shown = occasionText(initial, lang);
  const [draft, setDraft] = useState<Occasion>(() => ({ ...initial, ...shown }));
  const [problem, setProblem] = useState<string | null>(null);
  const set = (patch: Partial<Occasion>) => setDraft((d) => ({ ...d, ...patch }));
  const number = (value: string) => Math.trunc(Number(value)) || 0;

  const submit = () => {
    const name = draft.name.trim();
    const message = draft.message.trim();
    if (!name) return setProblem(m.world.needName);
    if (draft.month < 1 || draft.month > 12) return setProblem(m.world.badMonth);
    const last = maxDay(draft.month, draft.lunar);
    if (draft.day < 1 || draft.day > last) return setProblem(fill(m.world.badDay, { month: draft.month, last }));
    if (draft.days < 1 || draft.days > OCCASION_DAYS_MAX)
      return setProblem(fill(m.world.badLength, { max: OCCASION_DAYS_MAX }));
    const untouched = initial.preset !== undefined && name === shown.name && message === shown.message;
    onSave(
      untouched
        ? { ...draft, name: initial.name, message: initial.message }
        : { ...draft, name, message, preset: undefined },
    );
  };

  return (
    <form
      className="editor"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <label className="editor__row">
        <span>{m.world.name}</span>
        <input
          className="input"
          value={draft.name}
          maxLength={OCCASION_NAME_MAX}
          placeholder={m.world.namePlaceholder}
          autoFocus
          onChange={(event) => set({ name: event.target.value })}
        />
      </label>
      <div className="editor__row">
        <span>{m.world.date}</span>
        <div className="editor__date">
          <input
            className="input input--number"
            type="number"
            min={1}
            max={maxDay(draft.month, draft.lunar)}
            aria-label={m.world.day}
            value={draft.day}
            onChange={(event) => set({ day: number(event.target.value) })}
          />
          <span className="muted">/</span>
          <input
            className="input input--number"
            type="number"
            min={1}
            max={12}
            aria-label={m.world.month}
            value={draft.month}
            onChange={(event) => set({ month: number(event.target.value) })}
          />
          <div className="segments" role="radiogroup" aria-label={m.world.calendarKind}>
            {[false, true].map((lunar) => (
              <button
                key={String(lunar)}
                type="button"
                role="radio"
                aria-checked={draft.lunar === lunar}
                className={draft.lunar === lunar ? 'segment segment--active' : 'segment'}
                onClick={() => set({ lunar })}
              >
                {lunar ? m.world.lunar : m.world.solar}
              </button>
            ))}
          </div>
        </div>
      </div>
      <label className="editor__row">
        <span>{m.world.length}</span>
        <input
          className="input input--number"
          type="number"
          min={1}
          max={OCCASION_DAYS_MAX}
          value={draft.days}
          onChange={(event) => set({ days: number(event.target.value) })}
        />
      </label>
      <label className="editor__row">
        <span>{m.world.message}</span>
        <input
          className="input"
          value={draft.message}
          maxLength={OCCASION_MESSAGE_MAX}
          placeholder={m.world.messagePlaceholder}
          onChange={(event) => set({ message: event.target.value })}
        />
      </label>
      {problem && <p className="error editor__problem">{problem}</p>}
      <div className="editor__actions">
        {onDelete && (
          <button type="button" className="button button--danger" onClick={onDelete}>
            {m.world.delete}
          </button>
        )}
        <button type="button" className="button button--quiet" onClick={onCancel}>
          {m.world.cancel}
        </button>
        <button type="submit" className="button button--primary">
          {m.world.save}
        </button>
      </div>
    </form>
  );
}
