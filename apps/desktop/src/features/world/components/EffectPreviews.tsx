import { useEffect, useState } from 'react';

import {
  errorMessage,
  fill,
  MUTATION_PREVIEW_SECONDS,
  MUTATIONS,
  PREVIEW_COLD,
  PREVIEW_HOT,
  PREVIEW_SECONDS,
  type Mutation,
  type PreviewState,
  type Sky,
  type WeatherPreview,
} from '@tinyworld/core';

import { PlayIcon } from '@/components/ui/icons';
import { useMessages } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';
import { skyIconSvg } from '@/shared/sky/skyIcons';

import { worldApi } from '../api';

const PREVIEW_SKIES: Sky[] = ['sunny', 'clear', 'cloudy', 'rain', 'storm', 'snow', 'fog', 'petals'];
const PREVIEW_TEMPERATURES: { temperature: number; warmth: 'hot' | 'cold' }[] = [
  { temperature: PREVIEW_HOT, warmth: 'hot' },
  { temperature: PREVIEW_COLD, warmth: 'cold' },
];
const NO_PREVIEW: PreviewState = {
  sky: null,
  temperature: null,
  until: null,
  ghost: false,
  mutation: null,
  mutationUntil: null,
};
/** Refresh the preview countdown periodically. */
const COUNTDOWN_MS = 500;

/** Small weather icon. */
function SkyIcon({ sky }: { sky: Sky }) {
  return <span className="sky-icon" dangerouslySetInnerHTML={{ __html: skyIconSvg(sky) }} />;
}

/** Preview a temporary weather effect. */
export function EffectPreviews() {
  const m = useMessages();
  const [state, setState] = useState<PreviewState>(NO_PREVIEW);
  const [now, setNow] = useState(() => Date.now());
  const [problem, setProblem] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    const unlisten = settingsApi.onPreviewChanged((next) => {
      setState(next);
      setNow(Date.now());
    });
    worldApi
      .getPreview()
      .then((next) => {
        if (!alive) return;
        setState(next);
        setNow(Date.now());
      })
      .catch((e: unknown) => console.warn('Không đọc được trạng thái xem thử:', errorMessage(e)));
    return () => {
      alive = false;
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    if (state.until === null && state.mutationUntil === null) return;
    const timer = window.setInterval(() => setNow(Date.now()), COUNTDOWN_MS);
    return () => window.clearInterval(timer);
  }, [state.until, state.mutationUntil]);

  const left = state.until === null ? 0 : Math.max(0, Math.ceil((state.until - now) / 1000));
  const sky = left > 0 ? state.sky : null;
  const temperature = left > 0 ? state.temperature : null;
  const active = sky !== null || temperature !== null;
  const pondLeft = state.mutationUntil === null ? 0 : Math.max(0, Math.ceil((state.mutationUntil - now) / 1000));
  const mutation = pondLeft > 0 ? state.mutation : null;

  const send = (next: WeatherPreview) => {
    setProblem(null);
    worldApi.previewWeather(next).catch((e: unknown) => setProblem(errorMessage(e)));
  };
  const sendMutation = (next: Mutation | null) => {
    setProblem(null);
    worldApi.previewMutation(next).catch((e: unknown) => setProblem(errorMessage(e)));
  };
  const stop = () => {
    if (active) send({ sky: null, temperature: null });
    if (mutation) sendMutation(null);
  };
  const flyGhost = () => {
    setProblem(null);
    worldApi.previewGhost().catch((e: unknown) => setProblem(errorMessage(e)));
  };
  const temperatureLabel = (t: number, warmth?: 'hot' | 'cold') =>
    warmth ? fill(m.world[warmth], { temperature: t }) : `${t}°C`;

  const names = [
    sky === null ? undefined : m.world.skies[sky],
    temperature === null
      ? undefined
      : temperatureLabel(temperature, PREVIEW_TEMPERATURES.find((p) => p.temperature === temperature)?.warmth),
  ].filter((name) => name !== undefined);
  let status = m.world.previewNone;
  if (active) status = fill(m.world.previewing, { names: names.join(' · '), seconds: left });
  else if (mutation) status = fill(m.world.previewing, { names: m.fish.mutations[mutation], seconds: pondLeft });
  else if (state.ghost) status = m.world.ghostFlying;

  return (
    <section className="field">
      <h2 className="field__label">
        <PlayIcon />
        {m.world.preview}
      </h2>
      <p className="hint">{fill(m.world.previewHint, { seconds: PREVIEW_SECONDS })}</p>
      <div className="preview-row">
        <span className="preview-row__label">{m.world.previewWeather}</span>
        <div className="segments" role="group" aria-label={m.world.previewWeather}>
          {PREVIEW_SKIES.map((p) => (
            <button
              key={p}
              type="button"
              className={`segment segment--icon${sky === p ? ' segment--active' : ''}`}
              aria-pressed={sky === p}
              onClick={() => send({ sky: sky === p ? null : p, temperature })}
            >
              <SkyIcon sky={p} />
              {m.world.skies[p]}
            </button>
          ))}
        </div>
      </div>
      <div className="preview-row">
        <span className="preview-row__label">{m.world.previewTemperature}</span>
        <div className="segments" role="group" aria-label={m.world.previewTemperature}>
          {PREVIEW_TEMPERATURES.map((p) => (
            <button
              key={p.temperature}
              type="button"
              className={`segment segment--${p.warmth}${temperature === p.temperature ? ' segment--active' : ''}`}
              aria-pressed={temperature === p.temperature}
              onClick={() => send({ sky, temperature: temperature === p.temperature ? null : p.temperature })}
            >
              {temperatureLabel(p.temperature, p.warmth)}
            </button>
          ))}
        </div>
      </div>
      <div className="preview-row">
        <span className="preview-row__label">{m.world.previewEvent}</span>
        <div className="segments" role="group" aria-label={m.world.previewEvent}>
          <button
            type="button"
            className={`segment${state.ghost ? ' segment--active' : ''}`}
            aria-pressed={state.ghost}
            disabled={state.ghost}
            onClick={flyGhost}
          >
            {m.world.ghostButton}
          </button>
        </div>
      </div>
      <div className="preview-row">
        <span className="preview-row__label">{m.world.previewPond}</span>
        <div className="segments" role="group" aria-label={m.world.previewPond}>
          {MUTATIONS.map((p) => (
            <button
              key={p}
              type="button"
              className={`segment${mutation === p ? ' segment--active' : ''}`}
              aria-pressed={mutation === p}
              title={fill(m.world.previewPondHint, { minutes: MUTATION_PREVIEW_SECONDS / 60 })}
              onClick={() => sendMutation(mutation === p ? null : p)}
            >
              {m.fish.mutations[p]}
            </button>
          ))}
        </div>
      </div>
      <div className={`preview-status${active || mutation || state.ghost ? ' preview-status--on' : ''}`} role="status">
        <span className="preview-status__text">{status}</span>
        <button type="button" className="button button--quiet" disabled={!active && !mutation} onClick={stop}>
          {m.world.stop}
        </button>
        {active && <span className="preview-status__bar" style={{ width: `${(left / PREVIEW_SECONDS) * 100}%` }} />}
        {!active && mutation && (
          <span className="preview-status__bar" style={{ width: `${(pondLeft / MUTATION_PREVIEW_SECONDS) * 100}%` }} />
        )}
      </div>
      {problem && <p className="hint hint--error">{problem}</p>}
    </section>
  );
}
