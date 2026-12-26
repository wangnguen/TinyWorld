import { useState, type KeyboardEvent, type ReactNode } from 'react';

import { fill, FISH_GRADES, type Kept } from '@tinyworld/core';

import { useLang, useMessages } from '@/shared/i18n';

import {
  gradeOfKept,
  inColors,
  isKept,
  KEEPS,
  saveKeep,
  speciesIn,
  speciesOf,
  type BasketFilter,
} from '../utils/basketFilter';
import { nameOf } from '../utils/fishList';
import { FishSprite } from './FishBook';

type Menu = 'colors' | 'species' | 'keep';

const flip = <T,>(list: readonly T[], item: T) =>
  list.includes(item) ? list.filter((other) => other !== item) : [...list, item];

/** One row that narrows the basket by rarity color and species, and holds back what should not be sold. */
export function BasketFilters({
  basket,
  filter,
  onChange,
}: {
  basket: readonly Kept[];
  filter: BasketFilter;
  onChange: (filter: BasketFilter) => void;
}) {
  const m = useMessages();
  const t = m.fish.basket;
  const lang = useLang();
  const [open, setOpen] = useState<Menu | null>(null);
  const { grades, species, keep } = filter;
  const [onlyColor] = grades;
  const kept = basket.filter((fish) => keep.some((what) => isKept(fish, what)));
  const ofColors = basket.filter((kept) => inColors(kept, grades));

  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (!open) return;
    if (event.key === 'Escape') {
      event.stopPropagation();
      event.currentTarget.querySelector<HTMLElement>('[aria-expanded="true"]')?.focus();
      setOpen(null);
      return;
    }
    const items = [...event.currentTarget.querySelectorAll<HTMLElement>('[role^="menuitem"]')];
    const at = items.indexOf(document.activeElement as HTMLElement);
    const next = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: items.length - 1 }[event.key];
    if (next === undefined) return;
    event.preventDefault();
    items[Math.max(0, Math.min(next, items.length - 1))]?.focus();
  };
  const chip = (menu: Menu, on: boolean, label: string, face: ReactNode) => (
    <button
      type="button"
      className={`basket-chip basket-chip--${menu}${on ? ' basket-chip--on' : ''}`}
      aria-haspopup="menu"
      aria-expanded={open === menu}
      aria-label={label}
      onClick={() => setOpen(open === menu ? null : menu)}
    >
      {face}
      <svg className="basket-chip__arrow" viewBox="0 0 12 12" aria-hidden="true">
        <path d="M3 4.5 6 7.5l3-3" />
      </svg>
    </button>
  );

  return (
    <div
      className="basket-filters"
      onKeyDown={onKeyDown}
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setOpen(null);
      }}
    >
      {chip(
        'colors',
        grades.length > 0,
        t.filterColor,
        <>
          <span className="basket-dots">
            {(grades.length > 0 ? grades.slice(0, 3) : FISH_GRADES.slice(1, 4)).map((grade) => (
              <i key={grade} className={`basket-dot basket-dot--${grade}`} />
            ))}
          </span>
          <span className="basket-chip__name">
            {grades.length === 0
              ? t.color
              : grades.length === 1
                ? m.fish.tiers[onlyColor!]
                : fill(t.colors, { count: grades.length })}
          </span>
        </>,
      )}
      {chip(
        'species',
        species !== null,
        t.filterSpecies,
        <span className="basket-chip__name">{species === null ? t.species : nameOf(m, species)}</span>,
      )}
      {chip(
        'keep',
        keep.length > 0,
        t.keep,
        <>
          <svg className="basket-chip__lock" viewBox="0 0 12 12" aria-hidden="true">
            <path d="M2.5 5.5h7v5h-7zM4 5.5V4a2 2 0 0 1 4 0v1.5" />
          </svg>
          <span className="basket-chip__name">
            {keep.length > 0 ? fill(t.keeping, { count: kept.length }) : t.keep}
          </span>
        </>,
      )}
      <button
        type="button"
        className="basket-filters__clear"
        disabled={grades.length === 0 && species === null}
        onClick={() => onChange({ ...filter, grades: [], species: null })}
      >
        {t.clearFilters}
      </button>

      {open === 'colors' && (
        <div className="basket-menu basket-menu--two" role="menu" aria-label={t.filterColor}>
          {FISH_GRADES.map((grade) => (
            <Item
              key={grade}
              many
              on={grades.includes(grade)}
              count={basket.filter((kept) => gradeOfKept(kept) === grade).length}
              onPick={() => onChange({ ...filter, grades: flip(grades, grade) })}
            >
              <i className={`basket-dot basket-dot--${grade}`} />
              <span className="basket-item__name">{m.fish.tiers[grade]}</span>
            </Item>
          ))}
        </div>
      )}
      {open === 'species' && (
        <div className="basket-menu" role="menu" aria-label={t.filterSpecies}>
          <Item
            on={species === null}
            count={ofColors.length}
            onPick={() => {
              onChange({ ...filter, species: null });
              setOpen(null);
            }}
          >
            <span className="basket-item__name">{t.allSpecies}</span>
          </Item>
          {speciesIn(ofColors, (id) => nameOf(m, id), lang).map(({ id, name, count }) => {
            const art = speciesOf(id);
            return (
              <Item
                key={id}
                on={species === id}
                count={count}
                onPick={() => {
                  onChange({ ...filter, species: id });
                  setOpen(null);
                }}
              >
                <span className="basket-item__art">
                  {art && <FishSprite species={art} variant={null} shadow={false} cell={0.5} />}
                </span>
                <span className="basket-item__name">{name}</span>
              </Item>
            );
          })}
        </div>
      )}
      {open === 'keep' && (
        <div className="basket-menu" role="menu" aria-label={t.keep}>
          <p className="basket-menu__hint">{t.keepHint}</p>
          {KEEPS.map((what) => (
            <Item
              key={what}
              many
              on={keep.includes(what)}
              count={basket.filter((kept) => isKept(kept, what)).length}
              onPick={() => {
                const next = flip(keep, what);
                saveKeep(next);
                onChange({ ...filter, keep: next });
              }}
            >
              <span className="basket-item__name">{t.keeps[what]}</span>
            </Item>
          ))}
        </div>
      )}
    </div>
  );
}

/** A choice in a menu; with `many` several can be on. */
function Item({
  many = false,
  on,
  count,
  onPick,
  children,
}: {
  many?: boolean;
  on: boolean;
  count: number;
  onPick: () => void;
  children: ReactNode;
}) {
  return (
    <button
      type="button"
      role={many ? 'menuitemcheckbox' : 'menuitemradio'}
      aria-checked={on}
      className="basket-item"
      disabled={count === 0 && !on}
      onClick={onPick}
    >
      {children}
      <span className="basket-item__count">{count}</span>
      <svg className="basket-item__check" viewBox="0 0 12 12" aria-hidden="true">
        <path d="M2.5 6.5 5 9l4.5-5.5" />
      </svg>
    </button>
  );
}
