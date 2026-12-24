import { useCallback, useEffect, useRef, useState, type CSSProperties, type PointerEvent, type RefObject } from 'react';

import { typedValue, wheelRows } from '@/shared/input/numbers';

import { nearest, pad, wrap } from '../utils/reminder';

/** Height of one row at the front of the drum, in pixels. Matches `--row` in chat.css. */
const ROW = 32;
/** Angle between two rows of the drum, in degrees, and the rows drawn on each side of the middle one. */
const TURN = 22;
const SIDE = 3;
const RADIUS = ROW / Math.tan((TURN * Math.PI) / 180);
/** Pointer travel that still counts as a click. */
const CLICK_PX = 4;
/** A flick keeps rolling for about this long, in milliseconds. */
const FLICK_MS = 140;
/** Part of the remaining distance covered per frame. */
const EASE = 0.28;

/**
 * One column of the time picker: a drum of numbers that rolls endlessly. Use the mouse wheel, drag it, click a number,
 * type two digits or press the arrow keys.
 */
export function ClockWheel({
  label,
  initial,
  max,
  field,
  onChange,
  onFull,
}: {
  label: string;
  initial: number;
  max: number;
  field: RefObject<HTMLDivElement | null>;
  onChange: (value: number) => void;
  /** Two digits were typed. */
  onFull: () => void;
}) {
  const size = max + 1;
  /** Row in the middle. It counts on past `max` so that the drum never has to jump back. */
  const [position, setPosition] = useState(initial);
  const shown = useRef(initial);
  const target = useRef(initial);
  const frame = useRef(0);
  const typed = useRef('');
  const rolled = useRef(0);
  const drag = useRef<{ y: number; from: number; moved: boolean; lastY: number; lastAt: number; speed: number } | null>(
    null,
  );

  const show = useCallback((next: number) => {
    shown.current = next;
    setPosition(next);
  }, []);
  const roll = useCallback(
    (to: number) => {
      target.current = to;
      onChange(wrap(to, size));
      cancelAnimationFrame(frame.current);
      if (window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
        show(to);
        return;
      }
      const step = () => {
        const left = target.current - shown.current;
        if (Math.abs(left) < 0.01) {
          show(target.current);
          return;
        }
        show(shown.current + left * EASE);
        frame.current = requestAnimationFrame(step);
      };
      frame.current = requestAnimationFrame(step);
    },
    [onChange, show, size],
  );
  useEffect(() => () => cancelAnimationFrame(frame.current), []);

  // React listens to the wheel passively, which would also scroll the tab.
  useEffect(() => {
    const el = field.current;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      typed.current = '';
      rolled.current += wheelRows(event);
      const rows = Math.trunc(rolled.current);
      if (rows === 0) return;
      rolled.current -= rows;
      roll(target.current + rows);
    };
    el?.addEventListener('wheel', wheel, { passive: false });
    return () => el?.removeEventListener('wheel', wheel);
  }, [field, roll]);

  const release = (event: PointerEvent<HTMLDivElement>) => {
    const held = drag.current;
    if (!held) return;
    drag.current = null;
    if (held.moved) {
      const resting = event.timeStamp - held.lastAt > 60;
      roll(Math.round(shown.current - (resting ? 0 : held.speed * FLICK_MS) / ROW));
      return;
    }
    // A click on a number rolls it to the middle.
    const box = event.currentTarget.getBoundingClientRect();
    const away = Math.max(-1, Math.min(1, (event.clientY - box.top - box.height / 2) / RADIUS));
    roll(target.current + Math.round((Math.asin(away) * 180) / Math.PI / TURN));
  };

  const middle = Math.round(position);
  const value = wrap(middle, size);
  return (
    <div
      ref={field}
      className="wheel"
      tabIndex={0}
      role="spinbutton"
      aria-label={label}
      aria-valuenow={value}
      aria-valuetext={pad(value)}
      aria-valuemin={0}
      aria-valuemax={max}
      onFocus={() => {
        typed.current = '';
      }}
      onKeyDown={(event) => {
        if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
          event.preventDefault();
          typed.current = '';
          roll(target.current + (event.key === 'ArrowDown' ? 1 : -1));
        } else if (/^\d$/.test(event.key) && !event.ctrlKey && !event.altKey && !event.metaKey) {
          event.preventDefault();
          typed.current += event.key;
          const next = typedValue(typed.current, max);
          if (next !== null) roll(nearest(target.current, next, size));
          if (typed.current.length === 2) {
            typed.current = '';
            onFull();
          }
        }
      }}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        cancelAnimationFrame(frame.current);
        typed.current = '';
        const y = event.clientY;
        drag.current = { y, from: shown.current, moved: false, lastY: y, lastAt: event.timeStamp, speed: 0 };
      }}
      onPointerMove={(event) => {
        const held = drag.current;
        if (!held) return;
        const y = event.clientY;
        held.moved ||= Math.abs(y - held.y) > CLICK_PX;
        if (!held.moved) return;
        const elapsed = event.timeStamp - held.lastAt;
        if (elapsed > 0) held.speed = (y - held.lastY) / elapsed;
        held.lastY = y;
        held.lastAt = event.timeStamp;
        const next = held.from - (y - held.y) / ROW;
        show(next);
        onChange(wrap(Math.round(next), size));
      }}
      onPointerUp={release}
      onPointerCancel={release}
    >
      {Array.from({ length: 2 * SIDE + 1 }, (_, i) => {
        const row = middle + i - SIDE;
        const angle = (row - position) * TURN;
        const style: CSSProperties = {
          opacity: Math.max(0, Math.cos((angle * Math.PI) / 180)) ** 2.5,
          transform: `translateZ(${-RADIUS}px) rotateX(${-angle}deg) translateZ(${RADIUS}px)`,
        };
        return (
          <span
            key={row}
            className={row === middle ? 'wheel__row wheel__row--chosen' : 'wheel__row'}
            style={style}
            aria-hidden="true"
          >
            {pad(wrap(row, size))}
          </span>
        );
      })}
    </div>
  );
}
