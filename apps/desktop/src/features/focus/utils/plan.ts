import type { FocusPlan } from '@tinyworld/core';

export const samePlan = (a: FocusPlan, b: FocusPlan) => a.work === b.work && a.rest === b.rest && a.rounds === b.rounds;

/** When a session started `now` ends. There is no rest after the last round. */
export function endOf({ work, rest, rounds }: FocusPlan, now: Date): Date {
  return new Date(now.getTime() + (work * rounds + rest * (rounds - 1)) * 60_000);
}
