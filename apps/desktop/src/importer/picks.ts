// Pure helpers for editing frame picks in an import specification.
import {
  defaultRefs,
  formatFrameRef,
  IMPORT_STATES,
  NO_AUTO_FLIP,
  parseFrameRef,
  type AnimationName,
  type FrameRef,
  type ImportSpec,
  type ImportState,
  type MotionName,
  type SheetRows,
  type StatePick,
} from '@tinyworld/core';

/** Maximum frames per state. */
export const MAX_STATE_FRAMES = 8;

/** Fixed-slot poses such as jumps replace one slot at a time. */
export const SLOT_STATES: readonly AnimationName[] = ['jump'];

export function stateOf(name: AnimationName): ImportState {
  const state = IMPORT_STATES.find((s) => s.name === name);
  if (!state) throw new Error(`Không có trạng thái ${name}.`);
  return state;
}

/** Resolve the current frames for one state. */
export function currentRefs(name: AnimationName, rows: SheetRows, pick?: StatePick): FrameRef[] {
  const state = stateOf(name);
  const row = pick?.row ?? state.from.row;
  if (pick?.frames) return pick.frames.flatMap((ref) => parseFrameRef(ref, row) ?? []);
  if (pick?.row && pick.row !== state.from.row) {
    const count = rows[row]?.length ?? 0;
    return Array.from({ length: state.count ? Math.min(state.count, count) : count }, (_, index) => ({
      row,
      index,
      flip: false,
    }));
  }
  return defaultRefs(state, rows);
}

/** Resolve the facing override for this state. */
export function flipChoice(name: AnimationName, pick?: StatePick): 'auto' | 'keep' | 'flip' {
  if (pick?.flip === true) return 'flip';
  if (pick?.flip === false || NO_AUTO_FLIP.includes(name)) return 'keep';
  return 'auto';
}

/** Check if this state uses the default frames. */
export function usesDefault(pick?: StatePick): boolean {
  return !pick?.frames && !pick?.row;
}

/** Resolve the effective motion, including the default. */
export function currentMotion(name: AnimationName, pick?: StatePick): MotionName | null {
  if (pick?.motion === false) return null;
  return pick?.motion ?? stateOf(name).from.motion ?? null;
}

function withPick(spec: ImportSpec, name: AnimationName, pick: StatePick | undefined): ImportSpec {
  const next = { ...spec.pick };
  if (pick && Object.keys(pick).length > 0) next[name] = pick;
  else delete next[name];
  const rest = { ...spec };
  delete rest.pick;
  return Object.keys(next).length > 0 ? { ...rest, pick: next } : rest;
}

/** Empty selections restore the default frames and preserve the selected motion. */
export function withRefs(spec: ImportSpec, name: AnimationName, refs: FrameRef[]): ImportSpec {
  const rest = { ...(spec.pick?.[name] ?? {}) };
  delete rest.row;
  delete rest.frames;
  if (refs.length === 0) return withPick(spec, name, rest);
  return withPick(spec, name, { ...rest, frames: refs.map(formatFrameRef) });
}

/** Clicking a source frame appends or replaces a slot. Return null when the state is full. */
export function addRef(spec: ImportSpec, name: AnimationName, rows: SheetRows, ref: FrameRef): ImportSpec | null {
  const pick = spec.pick?.[name];
  const state = stateOf(name);
  if (usesDefault(pick) || state.count === 1) return withRefs(spec, name, [ref]);
  const refs = currentRefs(name, rows, pick);
  if (refs.length >= MAX_STATE_FRAMES) return null;
  return withRefs(spec, name, [...refs, ref]);
}

/** Replace one selected slot. */
export function withSlot(
  spec: ImportSpec,
  name: AnimationName,
  rows: SheetRows,
  at: number,
  ref: FrameRef,
): ImportSpec {
  const refs = [...currentRefs(name, rows, spec.pick?.[name])];
  if (at < 0 || at >= refs.length) return spec;
  refs[at] = ref;
  return withRefs(spec, name, refs);
}

/** Flip, remove or reorder individual frames. */
export function editRef(
  spec: ImportSpec,
  name: AnimationName,
  rows: SheetRows,
  at: number,
  action: 'flip' | 'remove' | 'earlier' | 'later',
): ImportSpec {
  const refs = [...currentRefs(name, rows, spec.pick?.[name])];
  if (!refs[at]) return spec;
  if (action === 'flip') refs[at] = { ...refs[at], flip: !refs[at].flip };
  else if (action === 'remove') refs.splice(at, 1);
  else {
    const to = action === 'earlier' ? at - 1 : at + 1;
    if (to < 0 || to >= refs.length) return spec;
    [refs[at], refs[to]] = [refs[to], refs[at]];
  }
  return withRefs(spec, name, refs);
}

/** Omit the motion override when it matches the default. */
export function withMotion(spec: ImportSpec, name: AnimationName, motion: MotionName | null): ImportSpec {
  const rest = { ...(spec.pick?.[name] ?? {}) };
  delete rest.motion;
  const fallback = stateOf(name).from.motion ?? null;
  if (motion === fallback) return withPick(spec, name, rest);
  return withPick(spec, name, { ...rest, motion: motion ?? false });
}

/** Override the horizontal flip for the entire state. */
export function withFlip(spec: ImportSpec, name: AnimationName, flip: boolean | null): ImportSpec {
  const rest = { ...(spec.pick?.[name] ?? {}) };
  delete rest.flip;
  return withPick(spec, name, flip === null ? rest : { ...rest, flip });
}

/** Clear all overrides for one state. */
export function resetState(spec: ImportSpec, name: AnimationName): ImportSpec {
  return withPick(spec, name, undefined);
}

/** A row scale of one preserves the source size. */
export function withSize(spec: ImportSpec, row: string, size: number): ImportSpec {
  const sizes = { ...spec.sizes };
  if (Math.abs(size - 1) < 0.005) delete sizes[row];
  else sizes[row] = Math.round(size * 100) / 100;
  const rest = { ...spec };
  delete rest.sizes;
  return Object.keys(sizes).length > 0 ? { ...rest, sizes } : rest;
}

/** Resolve the effective scale for one row. */
export function rowSize(spec: ImportSpec, row: string): number {
  const size = spec.sizes?.[row];
  if (Array.isArray(size)) return size.length ? size.reduce((a, b) => a + b, 0) / size.length : 1;
  return size ?? 1;
}
