import { type Messages } from '@tinyworld/core';

export interface Clock {
  hour: number;
  minute: number;
}

const MINUTE_MS = 60_000;
/** The form starts at least this many minutes from now, on a multiple of `STEP`. */
const LEAD = 5;
const STEP = 5;

export const pad = (value: number) => String(value).padStart(2, '0');

export const clockText = ({ hour, minute }: Clock) => `${pad(hour)}:${pad(minute)}`;

/** Time shown when the form opens. */
export function firstClock(now: Date): Clock {
  const at = new Date(now.getTime() + LEAD * MINUTE_MS);
  at.setMinutes(Math.ceil(at.getMinutes() / STEP) * STEP);
  return { hour: at.getHours(), minute: at.getMinutes() };
}

/** Value shown on row `row` of an endless wheel with `size` values. */
export const wrap = (row: number, size: number) => ((row % size) + size) % size;

/** Row closest to `from` that shows `value`. */
export function nearest(from: number, value: number, size: number): number {
  const ahead = wrap(value - from, size);
  return from + (ahead > size / 2 ? ahead - size : ahead);
}

/**
 * Rows to roll for one wheel event, one per notch. `deltaY` grows with the "lines to scroll" setting of Windows (100 for
 * 3 lines, 200 for 6), while `wheelDeltaY` is 120 per notch on every machine.
 */
export function wheelRows(event: { deltaY: number; wheelDeltaY?: number }): number {
  return event.wheelDeltaY === undefined ? event.deltaY / 100 : -event.wheelDeltaY / 120;
}

/** Digits typed into a field: the last two, or only the last one when both together are out of range. */
export function typedValue(text: string, max: number): number | null {
  const digits = text.replace(/\D/g, '').slice(-2);
  if (!digits) return null;
  const value = Number(digits);
  return value <= max ? value : Number(digits.slice(-1));
}

/** Same rule as `due_at` in alarm.rs: a time that has passed today rings tomorrow. */
export function nextRing({ hour, minute }: Clock, now: Date): Date {
  const at = new Date(now.getFullYear(), now.getMonth(), now.getDate(), hour, minute);
  if (at <= now) at.setDate(at.getDate() + 1);
  return at;
}

/** "Rings at 17:30 today, in 2 h 5 min". */
export function ringText(clock: Clock, now: Date, m: Messages): string {
  const at = nextRing(clock, now);
  const total = Math.ceil((at.getTime() - now.getTime()) / MINUTE_MS);
  const [h, min] = [Math.floor(total / 60), total % 60];
  const replies = m.assistant.replies;
  const left = h === 0 ? replies.alarmLeftMinutes : min === 0 ? replies.alarmLeftHours : replies.alarmLeftBoth;
  const day = at.getDate() === now.getDate() ? m.tasks.reminder.today : m.tasks.reminder.tomorrow;
  return day
    .replace('{clock}', clockText(clock))
    .replace('{left}', left.replace('{h}', String(h)).replace('{m}', String(min)));
}
