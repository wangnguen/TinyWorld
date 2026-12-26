import { type MusicSide } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

import { type Props } from './worldProps';

const MUSIC_EFFECTS = {
  notes: 'M9 17V5l11-2v12M9 9l11-2M9 17a3 3 0 1 1-6 0 3 3 0 1 1 6 0M20 15a3 3 0 1 1-6 0 3 3 0 1 1 6 0',
  bars: 'M3 17V9m6 11V4m6 13V7m6 8v-4',
  lights: 'M12 2v4M4 13a8 8 0 1 0 16 0 8 8 0 1 0-16 0M4 13h16M12 5q-7 8 0 16 7-8 0-16',
  waves: 'M8 8q-4 4 0 8m8-8q4 4 0 8M5 4q-8 8 0 16M19 4q8 8 0 16M12 11v2',
  hearts: 'M12 21 3 12C-2 4 8 1 12 7c4-6 14-3 9 5Z',
  stars: 'm12 2 3 7 7 1-5 5 1 7-6-4-6 4 1-7-5-5 7-1Z',
};
const EFFECT_KEYS = Object.keys(MUSIC_EFFECTS) as (keyof typeof MUSIC_EFFECTS)[];
const FLIGHT_SPEEDS = ['0.5', '1', '1.5', '2'] as const;

export function MusicEffects({ settings, onChange }: Props) {
  const world = useMessages().world;
  const labels = world.musicEffects;
  const effects = settings.musicEffects;
  const enabled = EFFECT_KEYS.some((key) => effects[key]);
  const update = (patch: Partial<typeof effects>) => onChange({ musicEffects: { ...effects, ...patch } });
  return (
    <div className="sub-field music-effects">
      <div className="preview-row">
        <span className="preview-row__label">{labels.side}</span>
        <div className="segments" role="group" aria-label={world.musicSide}>
          {MUSIC_SIDES.map((side) => (
            <button
              key={side}
              type="button"
              className={settings.musicSide === side ? 'segment segment--active' : 'segment'}
              aria-pressed={settings.musicSide === side}
              onClick={() => onChange({ musicSide: side })}
            >
              {world.musicSides[side]}
            </button>
          ))}
        </div>
      </div>
      <div className="preview-row">
        <span className="preview-row__label">{world.effects}</span>
        <div className="segments music-effects__options" role="group" aria-label={labels.title}>
          {EFFECT_KEYS.map((key) => (
            <button
              key={key}
              type="button"
              aria-pressed={effects[key]}
              className={`segment segment--icon${effects[key] ? ' segment--active' : ''}`}
              onClick={() => update({ [key]: !effects[key] })}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d={MUSIC_EFFECTS[key]} />
              </svg>
              {labels[key]}
            </button>
          ))}
          <button
            type="button"
            className="segment"
            disabled={!enabled}
            onClick={() =>
              update({ notes: false, bars: false, lights: false, waves: false, hearts: false, stars: false })
            }
          >
            {labels.off}
          </button>
        </div>
      </div>
      <div className="preview-row">
        <span className="preview-row__label">{labels.intensity}</span>
        <div className={enabled ? 'segments' : 'segments segments--off'} role="group" aria-label={labels.intensity}>
          {(['low', 'medium', 'high'] as const).map((intensity) => (
            <button
              key={intensity}
              type="button"
              aria-pressed={effects.intensity === intensity}
              className={effects.intensity === intensity ? 'segment segment--active' : 'segment'}
              disabled={!enabled}
              onClick={() => update({ intensity })}
            >
              {labels[intensity]}
            </button>
          ))}
        </div>
      </div>
      <div className="preview-row">
        <span className="preview-row__label">{labels.speed}</span>
        <div className="segments" role="group" aria-label={labels.speed}>
          {FLIGHT_SPEEDS.map((speed) => (
            <button
              key={speed}
              type="button"
              title={labels.speedHint}
              aria-pressed={effects.speed === speed}
              className={effects.speed === speed ? 'segment segment--active' : 'segment'}
              onClick={() => update({ speed })}
            >
              {speed}×
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

const MUSIC_SIDES: MusicSide[] = ['auto', 'left', 'right'];
