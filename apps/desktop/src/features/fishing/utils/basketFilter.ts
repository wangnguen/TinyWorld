import { FISH, gradeOf, type FishGrade, type FishSpecies, type Kept } from '@tinyworld/core';

/** Fish that a sale should leave in the basket. */
export type Keep = 'variant' | 'rare' | 'record';
export const KEEPS: readonly Keep[] = ['variant', 'rare', 'record'];

export interface BasketFilter {
  /** Rarity colors to show; empty shows every color. */
  grades: readonly FishGrade[];
  /** Only this species, or null for all of them. */
  species: string | null;
  keep: readonly Keep[];
}

const KEEP_KEY = 'tinyworld.basket.keep';
const SPECIES = new Map(FISH.map((species) => [species.id, species]));

export const speciesOf = (id: string): FishSpecies | undefined => SPECIES.get(id);
/** Something the app no longer knows counts as common, the color its row has. */
export const gradeOfKept = (kept: Kept): FishGrade => {
  const species = speciesOf(kept.id);
  return species ? gradeOf(species) : 'common';
};

/** Has one of these colors; none stands for all of them. */
export const inColors = (kept: Kept, grades: readonly FishGrade[]) =>
  grades.length === 0 || grades.includes(gradeOfKept(kept));

const KEPT_BY: Record<Keep, (kept: Kept) => boolean> = {
  variant: (kept) => kept.variant !== null,
  rare: (kept) => !['common', 'junk'].includes(gradeOfKept(kept)),
  record: (kept) => kept.record,
};

export const isKept = (kept: Kept, keep: Keep) => KEPT_BY[keep](kept);

/** The fish to show and sell. */
export function filterBasket(rows: readonly Kept[], filter: BasketFilter): Kept[] {
  return rows.filter(
    (kept) =>
      inColors(kept, filter.grades) &&
      (filter.species === null || filter.species === kept.id) &&
      !filter.keep.some((keep) => isKept(kept, keep)),
  );
}

/** Without the choices that no fish in the basket answers any more: they end with the last fish sold. */
export function stillThere(filter: BasketFilter, basket: readonly Kept[]): BasketFilter {
  const grades = filter.grades.filter((grade) => basket.some((kept) => gradeOfKept(kept) === grade));
  const species = basket.some((kept) => kept.id === filter.species && inColors(kept, grades)) ? filter.species : null;
  return { grades, species, keep: filter.keep };
}

/** Species in the basket with how many there are, sorted by name. */
export function speciesIn(
  rows: readonly Kept[],
  nameOf: (id: string) => string,
  locale: string,
): { id: string; name: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const kept of rows) counts.set(kept.id, (counts.get(kept.id) ?? 0) + 1);
  return [...counts]
    .map(([id, count]) => ({ id, name: nameOf(id), count }))
    .sort((a, b) => a.name.localeCompare(b.name, locale));
}

/** What the user chose to keep last time. */
export function loadKeep(): Keep[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(KEEP_KEY) ?? '[]');
    return Array.isArray(saved) ? KEEPS.filter((keep) => saved.includes(keep)) : [];
  } catch {
    return [];
  }
}

export function saveKeep(keep: readonly Keep[]) {
  try {
    localStorage.setItem(KEEP_KEY, JSON.stringify(keep));
  } catch {
    // Without storage the choice only lasts until the window closes.
  }
}
