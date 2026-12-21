import { type Lang } from '@tinyworld/core';

const two = (n: number) => String(n).padStart(2, '0');

/** Use local day and month order. Include the year only for earlier years. */
export function stamp(ms: number, lang: Lang): string {
  const d = new Date(ms);
  const day =
    lang === 'vi' ? `${two(d.getDate())}/${two(d.getMonth() + 1)}` : `${two(d.getMonth() + 1)}/${two(d.getDate())}`;
  const year = d.getFullYear() === new Date().getFullYear() ? '' : `/${d.getFullYear()}`;
  return `${day}${year} ${two(d.getHours())}:${two(d.getMinutes())}`;
}
