import { SparkIcon } from '@/components/ui/icons';
import { Toggle } from '@/components/ui/Toggle';
import { useMessages } from '@/shared/i18n';

import { CityField } from './CityField';
import { EffectPreviews } from './EffectPreviews';
import { MusicEffects } from './MusicEffects';
import { OccasionList } from './OccasionList';
import { type Props } from './worldProps';

/** World settings for location, weather and events. */
export function WorldSettings({ settings, onChange }: Props) {
  const m = useMessages();
  return (
    <>
      <p className="tip">{m.world.tip}</p>
      <CityField city={settings.city} onChange={(city) => onChange({ city })} />
      <section className="field">
        <h2 className="field__label">
          <SparkIcon />
          {m.world.effects}
        </h2>
        <div className="toggles">
          <Toggle
            label={m.world.weather}
            hint={m.world.weatherHint}
            checked={settings.weather}
            onChange={(weather) => onChange({ weather })}
          />
          <Toggle
            label={m.world.temperature}
            hint={m.world.temperatureHint}
            checked={settings.temperatureTag}
            onChange={(temperatureTag) => onChange({ temperatureTag })}
          />
          <Toggle
            label={m.world.chatter}
            hint={m.world.chatterHint}
            checked={settings.chatter}
            onChange={(chatter) => onChange({ chatter })}
          />
          <Toggle
            label={m.world.events}
            hint={m.world.eventsHint}
            checked={settings.events}
            onChange={(events) => onChange({ events })}
          />
          <Toggle
            label={m.world.ghost}
            hint={m.world.ghostHint}
            checked={settings.ghost}
            onChange={(ghost) => onChange({ ghost })}
          />
          <Toggle
            label={m.world.fishing}
            hint={m.world.fishingHint}
            checked={settings.fishing}
            onChange={(fishing) => onChange({ fishing })}
          />
          <Toggle
            label={m.world.musicCorner}
            hint={m.world.musicCornerHint}
            checked={settings.musicCorner}
            onChange={(musicCorner) => onChange({ musicCorner })}
          />
          {settings.musicCorner && <MusicEffects settings={settings} onChange={onChange} />}
        </div>
      </section>
      <EffectPreviews />
      <OccasionList
        occasions={settings.occasions}
        timezone={settings.city?.timezone ?? null}
        disabled={!settings.events}
        onChange={(occasions) => onChange({ occasions })}
      />
    </>
  );
}
