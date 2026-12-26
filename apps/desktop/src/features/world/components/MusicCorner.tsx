import { Fold } from '@/components/ui/Fold';
import { useMessages } from '@/shared/i18n';

import { MusicEffects } from './MusicEffects';
import { type Props } from './worldProps';

const SHOWS = ['call', 'auto', 'off'] as const;

/** When the music corner opens, with its look below while it is on. */
export function MusicCorner({ settings, onChange }: Props) {
  const world = useMessages().world;
  const current = settings.musicCorner ? settings.musicShow : 'off';
  return (
    <>
      <div className="toggle">
        <div className="toggle__text">
          <strong>{world.musicCorner}</strong>
          <small>{world.musicCornerHint}</small>
        </div>
        <div className="choices choices--compact toggle__choices" role="radiogroup" aria-label={world.musicCorner}>
          {SHOWS.map((show) => (
            <button
              key={show}
              type="button"
              role="radio"
              aria-checked={current === show}
              className={current === show ? 'choice choice--active' : 'choice'}
              onClick={() => onChange(show === 'off' ? { musicCorner: false } : { musicCorner: true, musicShow: show })}
            >
              {world.musicShows[show]}
            </button>
          ))}
        </div>
      </div>
      <Fold open={settings.musicCorner}>
        <MusicEffects settings={settings} onChange={onChange} />
      </Fold>
    </>
  );
}
