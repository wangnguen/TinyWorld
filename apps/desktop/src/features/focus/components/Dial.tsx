import { useEffect, useRef, type PointerEvent } from 'react';

import { typedValue, wheelRows } from '@/shared/input/numbers';

import { clamp, valueAt, type Range } from '../utils/dial';
import { Ring, type Tone } from './Ring';

/** Digits typed further apart than this many milliseconds are two numbers. */
const TYPING_MS = 1200;

/**
 * A number on a ring. Drag the knob or press the ring to move in steps; the mouse wheel and the arrow keys move by one, and
 * digits set the number directly.
 */
export function Dial({
  label,
  unit,
  tone,
  value,
  range,
  onChange,
}: {
  label: string;
  unit?: string;
  tone: Tone;
  value: number;
  range: Range;
  onChange: (value: number) => void;
}) {
  const dial = useRef<HTMLDivElement>(null);
  const dragged = useRef<number | null>(null);
  const typed = useRef({ text: '', at: 0 });
  const rolled = useRef(0);

  const set = (next: number) => {
    const inside = clamp(next, range);
    if (inside !== value) onChange(inside);
  };
  // The listener below lives as long as the dial.
  const move = useRef<(by: number) => void>(() => {});
  useEffect(() => {
    move.current = (by) => set(value + by);
  });

  // React listens to the wheel passively, which would also scroll the page.
  useEffect(() => {
    const element = dial.current;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      rolled.current += wheelRows(event);
      const rows = Math.trunc(rolled.current);
      rolled.current -= rows;
      // Rolling up adds.
      if (rows !== 0) move.current(-rows);
    };
    element?.addEventListener('wheel', wheel, { passive: false });
    return () => element?.removeEventListener('wheel', wheel);
  }, []);

  const follow = (event: PointerEvent<HTMLDivElement>, from?: number) => {
    const box = event.currentTarget.getBoundingClientRect();
    const x = event.clientX - box.left - box.width / 2;
    const y = event.clientY - box.top - box.height / 2;
    dragged.current = valueAt(x, y, range, from);
    set(dragged.current);
  };
  const release = () => {
    dragged.current = null;
  };

  return (
    <div
      ref={dial}
      className="dial"
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuemin={range.min}
      aria-valuemax={range.max}
      aria-valuenow={value}
      aria-valuetext={unit ? `${value} ${unit}` : String(value)}
      onPointerDown={(event) => {
        if (event.button !== 0) return;
        event.currentTarget.setPointerCapture(event.pointerId);
        follow(event);
      }}
      onPointerMove={(event) => {
        if (dragged.current !== null) follow(event, dragged.current);
      }}
      onPointerUp={release}
      onPointerCancel={release}
      onKeyDown={(event) => {
        const steps: Record<string, number> = {
          ArrowUp: value + 1,
          ArrowRight: value + 1,
          ArrowDown: value - 1,
          ArrowLeft: value - 1,
          PageUp: value + range.step,
          PageDown: value - range.step,
          Home: range.min,
          End: range.max,
        };
        if (event.key in steps) {
          event.preventDefault();
          typed.current.text = '';
          set(steps[event.key]);
        } else if (/^\d$/.test(event.key) && !event.ctrlKey && !event.altKey && !event.metaKey) {
          event.preventDefault();
          const old = event.timeStamp - typed.current.at < TYPING_MS ? typed.current.text : '';
          typed.current = { text: old + event.key, at: event.timeStamp };
          const next = typedValue(typed.current.text, range.max);
          // The first digit of a longer number can be too small by itself.
          if (next !== null && next >= range.min) set(next);
        }
      }}
    >
      <Ring share={value / range.max} tone={tone} ticks={Math.round(range.max / range.step)} knob>
        <span className="ring__value">{value}</span>
        <span className="ring__unit">{unit ?? label}</span>
      </Ring>
    </div>
  );
}
