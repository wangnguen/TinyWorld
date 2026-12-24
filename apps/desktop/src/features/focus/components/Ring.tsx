import { type ReactNode } from 'react';

import { pointAt } from '../utils/dial';

export type Tone = 'work' | 'rest' | 'rounds';

/** Size of the picture and radius of the ring in it. */
export const SIZE = 184;
const RADIUS = 78;
const TURN = 2 * Math.PI * RADIUS;

/** A ring filled up to `share`, with `children` in the middle. `ticks` marks that many steps, `knob` shows it can be dragged. */
export function Ring({
  share,
  tone,
  ticks = 0,
  knob = false,
  children,
}: {
  share: number;
  tone: Tone;
  ticks?: number;
  knob?: boolean;
  children: ReactNode;
}) {
  const end = pointAt(share, RADIUS);
  return (
    <div className={`ring ring--${tone}`}>
      <svg viewBox={`${-SIZE / 2} ${-SIZE / 2} ${SIZE} ${SIZE}`} aria-hidden="true">
        <circle className="ring__track" r={RADIUS} />
        {Array.from({ length: ticks }, (_, i) => {
          const { x, y } = pointAt(i / ticks, RADIUS);
          return <circle key={i} className="ring__tick" cx={x} cy={y} r={1.4} />;
        })}
        {share > 0 && (
          <circle
            className="ring__fill"
            r={RADIUS}
            strokeDasharray={`${share * TURN} ${TURN}`}
            transform="rotate(-90)"
          />
        )}
        {knob && <circle className="ring__knob" cx={end.x} cy={end.y} r={10} />}
      </svg>
      <div className="ring__middle">{children}</div>
    </div>
  );
}
