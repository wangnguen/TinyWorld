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
