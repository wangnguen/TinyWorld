import { useEffect, useRef, type CSSProperties } from 'react';

import { DECORATION_COLORS, fill, FOCUS_SLOTS, type Decoration, type FocusSlot } from '@tinyworld/core';

import { SparkIcon } from '@/components/ui/icons';
import { useMessages } from '@/shared/i18n';

import { mainColor, pictures, type Picture } from '../utils/pictures';

interface Props {
  owned: string[];
  placed: string[];
  onPlace: (key: string) => void;
}

const COLORS = Array.from({ length: DECORATION_COLORS }, (_, color) => color);
/** What stands on the clock is shown twice as large as it is there. */
const SCALES: Record<FocusSlot, number> = { lamp: 2, desk: 2, toy: 2, floor: 1 };
const ALL = Object.values(FOCUS_SLOTS).flat().length * DECORATION_COLORS;

/** Everything that can stand around the clock, one row for each place. A press puts an earned piece up or away. */
export function Decorations({ owned, placed, onPlace }: Props) {
  const m = useMessages();
  return (
    <section className="field">
      <h2 className="field__label">
        <SparkIcon />
        {m.focus.decor}
        <span className="decor__count">{fill(m.focus.have, { have: owned.length, all: ALL })}</span>
      </h2>
      <p className="hint">{m.focus.decorHint}</p>
      <div className="decor">
        {(Object.keys(FOCUS_SLOTS) as FocusSlot[]).map((slot) => (
          <div key={slot} className="decor__slot">
            <h3 className="decor__name">{m.focus.slots[slot]}</h3>
            <div className="decor__row">
              {FOCUS_SLOTS[slot].map((name) => (
                <Item key={name} name={name} scale={SCALES[slot]} owned={owned} placed={placed} onPlace={onPlace} />
              ))}
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}

function Item({ name, scale, owned, placed, onPlace }: Props & { name: Decoration; scale: number }) {
  const m = useMessages();
  const title = m.focus.pieces[name];
  const keyOf = (color: number) => `${name}-${color}`;
  const mine = COLORS.filter((color) => owned.includes(keyOf(color)));
  const up = mine.find((color) => placed.includes(keyOf(color)));
  // The one that is up, else the newest.
  const newest = [...mine].sort((a, b) => owned.indexOf(keyOf(b)) - owned.indexOf(keyOf(a)))[0];
  const shown = up ?? newest ?? 0;
  const picture = pictures[name];

  return (
    <div className="decor__item">
      <button
        type="button"
        className={up === undefined ? 'decor__tile' : 'decor__tile decor__tile--placed'}
        aria-pressed={up !== undefined}
        aria-label={title}
        title={mine.length > 0 ? title : m.focus.locked}
        disabled={mine.length === 0}
        onClick={() => onPlace(keyOf(shown))}
      >
        <PixelArt picture={picture} color={shown} scale={scale} />
      </button>
      <div className="decor__colors">
        {mine.length > 0 &&
          COLORS.map((color) => (
            <button
              key={color}
              type="button"
              className={up === color ? 'decor__color decor__color--shown' : 'decor__color'}
              style={{ '--piece': mainColor(picture, color) } as CSSProperties}
              aria-label={fill(m.focus.color, { piece: title, n: color + 1 })}
              disabled={!mine.includes(color)}
              onClick={() => up !== color && onPlace(keyOf(color))}
            />
          ))}
      </div>
    </div>
  );
}

/** The picture, `scale` times the size it has beside a pet of 100%. */
function PixelArt({ picture: { rows, colors }, color, scale }: { picture: Picture; color: number; scale: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const context = canvas.current?.getContext('2d');
    if (!context) return;
    context.clearRect(0, 0, rows[0].length, rows.length);
    rows.forEach((row, y) =>
      [...row].forEach((letter, x) => {
        if (letter === ' ') return;
        context.fillStyle = colors[color][letter];
        context.fillRect(x, y, 1, 1);
      }),
    );
  }, [rows, colors, color]);
  return (
    <canvas
      ref={canvas}
      width={rows[0].length}
      height={rows.length}
      style={{ width: rows[0].length * scale, height: rows.length * scale }}
      aria-hidden="true"
    />
  );
}
