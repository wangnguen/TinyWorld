import { useEffect, useRef, useState } from 'react';

import {
  errorMessage,
  isAppError,
  type City,
  type CityResult,
  type WeatherFailure,
  type WeatherReport,
} from '@tinyworld/core';
import { daySky, REPORT_MAX_AGE, skyOf, wallClock } from '@tinyworld/sim';

import { PinIcon } from '@/components/ui/icons';
import { useLang, useMessages } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';

import { worldApi } from '../api';

/** Wait for a pause in typing before searching. */
const SEARCH_DELAY_MS = 450;
const SEARCH_MIN = 2;
/** Refresh the selected city clock on this interval. */
const CLOCK_MS = 15_000;

const pad = (n: number) => String(n).padStart(2, '0');

/** How long cached weather remains usable. */
function freshReport(report: WeatherReport | null, city: City): WeatherReport | null {
  if (!report) return null;
  if (Math.abs(report.latitude - city.latitude) > 1e-6 || Math.abs(report.longitude - city.longitude) > 1e-6)
    return null;
  return Date.now() / 1000 - report.fetchedAt < REPORT_MAX_AGE ? report : null;
}

/** Search for a city and follow its weather. */
export function CityField({ city, onChange }: { city: City | null; onChange: (city: City | null) => void }) {
  const m = useMessages();
  const lang = useLang();
  const [query, updateQuery] = useState('');
  const [results, setResults] = useState<CityResult[]>([]);
  /** Search progress, empty results, connectivity or localized backend errors. */
  const [status, setStatus] = useState<'searching' | 'none' | 'offline' | { error: string } | null>(null);
  const [report, setReport] = useState<WeatherReport | null>(null);
  const [failure, setFailure] = useState<WeatherFailure | null>(null);
  const [now, setNow] = useState(() => new Date());
  /** Whether the focus is in the search: what it found lies over the page only that long. */
  const [searching, setSearching] = useState(false);
  /** Reject results from superseded requests. */
  const search = useRef(0);
  function setQuery(value: string) {
    updateQuery(value);
    if (value.trim().length < SEARCH_MIN) {
      search.current++;
      setResults([]);
      setStatus(null);
    }
  }

  // Repeat the search when localized city names change.
  useEffect(() => {
    const text = query.trim();
    const id = ++search.current;
    if (text.length < SEARCH_MIN) return;
    const timer = window.setTimeout(() => {
      setStatus('searching');
      worldApi
        .searchCity(text)
        .then((found) => {
          if (id !== search.current) return;
          setResults(found);
          setStatus(found.length ? null : 'none');
        })
        .catch((e: unknown) => {
          if (id !== search.current) return;
          setResults([]);
          setStatus(isAppError(e) && e.code === 'OFFLINE' ? 'offline' : { error: errorMessage(e) });
        });
    }, SEARCH_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [query, lang]);

  // Subscribe to weather reports and errors and load the latest known report.
  useEffect(() => {
    let alive = true;
    const unlisten = [
      worldApi.onWeatherChanged((next) => {
        setReport(next);
        if (next) setFailure(null);
      }),
      worldApi.onWeatherFailed(setFailure),
    ];
    worldApi
      .getWeather()
      .then((next) => alive && setReport(next))
      .catch((e: unknown) => console.warn('Could not read the weather:', errorMessage(e)));
    return () => {
      alive = false;
      for (const promise of unlisten) promise.then((stop) => stop()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    const timer = window.setInterval(() => setNow(new Date()), CLOCK_MS);
    return () => window.clearInterval(timer);
  }, []);

  const choose = (result: CityResult) => {
    setFailure(null);
    setQuery('');
    onChange({
      name: result.label,
      latitude: result.latitude,
      longitude: result.longitude,
      timezone: result.timezone,
    });
  };

  let weatherText = m.world.fetching;
  const fresh = city ? freshReport(report, city) : null;
  const wall = wallClock(now, city?.timezone);
  if (fresh) {
    weatherText = `${m.pet.skyNames[daySky(skyOf(fresh.code), wall.getMonth(), fresh.isDay)]}, ${Math.round(fresh.temperature)}°C`;
  } else if (failure) weatherText = failure.offline ? m.pet.noNetwork : m.pet.noWeather;

  let statusText: string | null = null;
  // The cities found so far stay until there are others.
  if (results.length > 0) statusText = null;
  else if (status === 'searching') statusText = m.world.searching;
  else if (status === 'none') statusText = m.world.noCity;
  else if (status === 'offline') statusText = m.pet.noNetwork;
  else if (status) statusText = status.error;

  return (
    <section className="field">
      <h2 className="field__label">
        <PinIcon />
        {m.world.city}
      </h2>
      {city ? (
        <div className="city">
          <div className="city__text">
            <strong>{city.name}</strong>
            <small>
              {pad(wall.getHours())}:{pad(wall.getMinutes())} · {weatherText}
            </small>
          </div>
          <button type="button" className="button button--quiet" onClick={() => onChange(null)}>
            {m.world.removeCity}
          </button>
        </div>
      ) : (
        <p className="city city--none hint">{m.world.cityHint}</p>
      )}
      {/* Open-Meteo is licensed under CC BY 4.0: name the source with a link wherever its data shows. */}
      <p className="hint hint--small">
        {m.world.source}{' '}
        <a
          className="link"
          href="https://open-meteo.com/"
          onClick={(event) => {
            event.preventDefault();
            settingsApi
              .openLink('https://open-meteo.com/')
              .catch((e: unknown) => console.warn('Could not open the link:', errorMessage(e)));
          }}
        >
          Open-Meteo.com
        </a>
      </p>
      <div
        className="city-search"
        onFocus={() => setSearching(true)}
        onBlur={(event) => {
          if (!event.currentTarget.contains(event.relatedTarget)) setSearching(false);
        }}
      >
        <input
          className="input"
          type="search"
          placeholder={city ? m.world.changeCity : m.world.findCity}
          value={query}
          maxLength={80}
          onChange={(event) => setQuery(event.target.value)}
        />
        {searching && (statusText || results.length > 0) && (
          <div className="results">
            {statusText && <p className="hint results__status">{statusText}</p>}
            {results.length > 0 && (
              <ul className="results__list">
                {results.map((result) => (
                  <li key={`${result.latitude},${result.longitude}`}>
                    <button type="button" className="result" onClick={() => choose(result)}>
                      {result.label}
                    </button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        )}
      </div>
    </section>
  );
}
