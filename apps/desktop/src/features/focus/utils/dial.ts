export interface Range {
  min: number;
  max: number;
  step: number;
}

export const clamp = (value: number, { min, max }: Range) => Math.min(max, Math.max(min, value));

/**
 * Value of the dial for a pointer at (x, y) from its middle. The ring starts at the top, goes clockwise and holds `max` in
 * one turn. While dragging, `from` is the value so far: the knob stops at the top instead of jumping between the ends.
 */
export function valueAt(x: number, y: number, range: Range, from?: number): number {
  let turn = Math.atan2(x, -y) / (2 * Math.PI);
  if (turn < 0) turn += 1;
  if (from !== undefined) {
    const before = from / range.max;
    if (before - turn > 0.5) turn = 1;
    else if (turn - before > 0.5) turn = 0;
  }
  return clamp(Math.round((turn * range.max) / range.step) * range.step, range);
}

/** Point on a circle of `radius` after `share` of a turn, from the top clockwise. */
export function pointAt(share: number, radius: number): { x: number; y: number } {
  const angle = share * 2 * Math.PI;
  return { x: radius * Math.sin(angle), y: -radius * Math.cos(angle) };
}
