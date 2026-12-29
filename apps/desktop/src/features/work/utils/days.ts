import type { Lang } from '@tinyworld/core';

const two = (n: number) => String(n).padStart(2, '0');
const dayOf = (year: number, month: number, day: number, lang: Lang, now: Date) => {
  const text = lang === 'vi' ? `${two(day)}/${two(month)}` : `${two(month)}/${two(day)}`;
  return year === now.getFullYear() ? text : `${text}/${year}`;
};

/** `14:05` today, with the day before that. */
export function moment(at: Date, lang: Lang, now = new Date()): string {
  const time = `${two(at.getHours())}:${two(at.getMinutes())}`;
  if (at.toDateString() === now.toDateString()) return time;
  return `${dayOf(at.getFullYear(), at.getMonth() + 1, at.getDate(), lang, now)} ${time}`;
}

/** The day a task is due (`YYYY-MM-DD`) in words, and whether that is before today, today or later. */
export function dueDay(due: string, lang: Lang, now = new Date()): { day: string; when: 'past' | 'today' | 'later' } {
  const [year = 0, month = 1, day = 1] = due.split('-').map(Number);
  const today = `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
  return {
    day: dayOf(year, month, day, lang, now),
    when: due < today ? 'past' : due === today ? 'today' : 'later',
  };
}
