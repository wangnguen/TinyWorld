import type { Decoration } from '@tinyworld/core';

// Written by scripts/study-art.mjs together with the art of the corner itself.
import decorations from '../decorations.json';

/** Rows of letters, a space is empty, and what each letter means in every color of the piece. */
export interface Picture {
  rows: string[];
  colors: Record<string, string>[];
}

export const pictures: Record<Decoration, Picture> = decorations;

/** The color that tells a piece from its other colors: of the letters that differ, the one that fills the most. */
export function mainColor({ rows, colors }: Picture, color: number): string {
  const count = new Map<string, number>();
  for (const letter of rows.join('').replaceAll(' ', '')) {
    if (colors.some((palette) => palette[letter] !== colors[0][letter])) {
      count.set(letter, (count.get(letter) ?? 0) + 1);
    }
  }
  const [letter] = [...count].reduce((most, next) => (next[1] > most[1] ? next : most));
  return colors[color][letter];
}
