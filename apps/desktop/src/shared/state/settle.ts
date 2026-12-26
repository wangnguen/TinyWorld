const equal = (a: unknown, b: unknown) => a === b || JSON.stringify(a) === JSON.stringify(b);

/**
 * `next` with every value that did not change taken over from `current`, or `current` itself when nothing did. React
 * then skips what shows the rest.
 */
export function settle<T extends object>(current: T | null, next: T): T {
  if (!current) return next;
  const keys = Object.keys(next) as (keyof T)[];
  const merged = { ...next };
  let same = keys.length === Object.keys(current).length;
  for (const key of keys) {
    if (equal(current[key], next[key])) merged[key] = current[key];
    else same = false;
  }
  return same ? current : merged;
}
