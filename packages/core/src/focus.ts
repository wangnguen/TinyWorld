/** Focus sessions (`crates/sim/src/focus.rs`): work and rest in turns, a decoration to put around the clock every round. */

/** Minutes to work and to rest, and how many times. */
export interface FocusPlan {
  work: number;
  rest: number;
  rounds: number;
}

/** What each number may be, and the steps in which the dial is dragged. The overlay keeps to the same ranges (`Plan::sane`). */
export const FOCUS_RANGES: Record<keyof FocusPlan, { min: number; max: number; step: number }> = {
  work: { min: 10, max: 90, step: 5 },
  rest: { min: 1, max: 30, step: 1 },
  rounds: { min: 1, max: 8, step: 1 },
};

/** The session that is running. */
export interface FocusTimer {
  working: boolean;
  /** Seconds left in this phase when the state was sent, and seconds it takes in all. */
  left: number;
  total: number;
  /** From 1. */
  round: number;
  rounds: number;
}

/** Command `focus_state`, event `focus-changed`. */
export interface FocusState {
  plan: FocusPlan;
  timer: FocusTimer | null;
  /** Rounds done today and in all, and their minutes. */
  today: number;
  rounds: number;
  minutes: number;
  /** Decorations like "plant-0" (name and color), in the order they were earned, and those around the clock now. */
  owned: string[];
  placed: string[];
}

/** The places for decorations, like `DECORATIONS` in Rust: three on the clock, one beside it. Each holds one at a time. */
export const FOCUS_SLOTS = {
  lamp: ['mushroom', 'lantern', 'moon', 'reading', 'candle', 'lava', 'jar'],
  desk: ['mug', 'boba', 'cactus', 'fishbowl', 'books', 'hourglass', 'pencils'],
  toy: ['duck', 'kitten', 'teddy', 'snowglobe', 'radio', 'headphones', 'robot'],
  floor: ['plant', 'globe', 'beanbag', 'easel', 'telescope', 'guitar', 'gifts'],
} as const;

export type FocusSlot = keyof typeof FOCUS_SLOTS;
export type Decoration = (typeof FOCUS_SLOTS)[FocusSlot][number];
/** Every decoration comes in this many colors. */
export const DECORATION_COLORS = 3;
