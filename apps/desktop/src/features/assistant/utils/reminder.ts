import { fill, fold, type Messages } from '@tinyworld/core';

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

/** Days of the week as one bit each from Monday on, like `Days` in alarm_days.rs. */
export const NO_DAYS = 0;
const ALL_DAYS = 0b1111111;

export const hasDay = (days: number, day: number) => (days & (1 << day)) !== 0;

export const toggleDay = (days: number, day: number) => days ^ (1 << day);

/** Name of `day`, counted from Monday. The names in the calendar start on Sunday. */
export const dayName = (day: number, m: Messages) => m.calendar.shortWeekdays[(day + 1) % 7]!;

/** The same words as `Days::label` in alarm_days.rs, which reads them back from the command: "T2–T6", "every Fri". */
export function daysLabel(days: number, m: Messages): string {
  const replies = m.assistant.replies;
  if (days === ALL_DAYS) return replies.alarmEveryDay;
  const parts: string[] = [];
  for (let first = 0; first < 7; first++) {
    if (!hasDay(days, first)) continue;
    let last = first;
    while (last < 6 && hasDay(days, last + 1)) last++;
    if (last - first >= 2) {
      parts.push(`${dayName(first, m)}–${dayName(last, m)}`);
      first = last;
    } else {
      parts.push(dayName(first, m));
    }
  }
  const [only] = parts;
  const single = (days & (days - 1)) === 0;
  return single ? fill(replies.alarmEveryWeek, { day: only ?? '' }) : parts.join(', ');
}

/** Same rule as alarm.rs: a time that has passed today rings tomorrow, or on the next of `days`. */
export function nextRing({ hour, minute }: Clock, now: Date, days = NO_DAYS): Date {
  for (let ahead = 0; ; ahead++) {
    // Made anew for each day: an hour that summer time skips on one of them is there on the next.
    const at = new Date(now.getFullYear(), now.getMonth(), now.getDate() + ahead, hour, minute);
    if (at > now && (days === NO_DAYS || hasDay(days, (at.getDay() + 6) % 7))) return at;
  }
}

/** Marks, days, "tối", "mai", "pm" and such at the start of a text, which the command reads (alarm_days.rs, alarms.rs). */
const READ_WORD =
  /^([^a-z0-9]|(t[2-7]|cn|thu|chu|moi|hang|cac|ngay|cuoi|vao|tu|sang|trua|chieu|toi|dem|nua|hom|nay|mai|mot|[ap]\.?m\.?|this|next|to(day|night|morrow)|on|from|every|each|everyday|mornings?|noon|afternoons?|evenings?|nights?|week(day|end)s?|(mon|tues|wednes|thurs|fri|satur|sun)days?|mon|tues?|wed|thur?s?|fri|sat|sun)(?![a-z0-9]))/;

/** Text of the reminder command. After a colon nothing is read as the days, so the note stays as it was typed. */
export function reminderText(clock: Clock, days: number, note: string, m: Messages): string {
  const text = note.trim();
  if (days !== NO_DAYS) return `${clockText(clock)} ${daysLabel(days, m)}${text && `: ${text}`}`;
  return `${clockText(clock)} ${READ_WORD.test(fold(text)) ? ': ' : ''}${text}`.trim();
}

/** "in 2 h 5 min", "in 3 days 4 h", like `left_label` in alarm.rs. */
function leftText(minutes: number, m: Messages): string {
  const [h, min] = [Math.floor(minutes / 60), minutes % 60];
  const replies = m.assistant.replies;
  if (h >= 48) {
    const [d, rest] = [Math.floor(h / 24), h % 24];
    return fill(rest === 0 ? replies.alarmLeftDays : replies.alarmLeftDaysHours, { d, h: rest });
  }
  const left = h === 0 ? replies.alarmLeftMinutes : min === 0 ? replies.alarmLeftHours : replies.alarmLeftBoth;
  return fill(left, { h, m: min });
}

/** "Rings at 17:30 today, in 2 h 5 min", "09:00 Mon–Fri, next in 16 h". */
export function ringText(clock: Clock, now: Date, m: Messages, days = NO_DAYS): string {
  const at = nextRing(clock, now, days);
  const left = leftText(Math.ceil((at.getTime() - now.getTime()) / MINUTE_MS), m);
  if (days !== NO_DAYS) {
    return fill(m.tasks.reminder.repeats, { clock: clockText(clock), days: daysLabel(days, m), left });
  }
  const day = at.getDate() === now.getDate() ? m.tasks.reminder.today : m.tasks.reminder.tomorrow;
  return fill(day, { clock: clockText(clock), left });
}
