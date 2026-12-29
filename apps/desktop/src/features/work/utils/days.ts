import type { Lang } from '@tinyworld/core';

const two = (n: number) => String(n).padStart(2, '0');

/** `14:05` today, with the day in front before that. */
export function moment(at: Date, lang: Lang, now = new Date()): string {
  const time = `${two(at.getHours())}:${two(at.getMinutes())}`;
  if (at.toDateString() === now.toDateString()) return time;
  const [day, month] = [two(at.getDate()), two(at.getMonth() + 1)];
  const date = lang === 'vi' ? `${day}/${month}` : `${month}/${day}`;
  return at.getFullYear() === now.getFullYear() ? `${date} ${time}` : `${date}/${at.getFullYear()} ${time}`;
}
