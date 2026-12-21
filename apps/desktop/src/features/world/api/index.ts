import {
  EVENTS,
  type CityResult,
  type Mutation,
  type PreviewState,
  type WeatherFailure,
  type WeatherPreview,
  type WeatherReport,
} from '@tinyworld/core';

import { call, listen } from '@/shared/tauri';

export const worldApi = {
  /** Latest report, or null if no city or report is available. */
  getWeather: () => call<WeatherReport | null>('get_weather'),
  /** Open-Meteo city search. Reports OFFLINE without a connection. */
  searchCity: (query: string) => call<CityResult[]>('search_city', { query }),
  /** Set both fields to null to stop previewing. Hidden or paused pets cannot preview weather. */
  previewWeather: (preview: WeatherPreview) => call<void>('preview_weather', { preview }),
  /** Trigger a ghost flyby. */
  previewGhost: () => call<void>('preview_ghost'),
  /** Preview state when Settings opens. */
  getPreview: () => call<PreviewState>('get_preview'),
  /** Send a pet fishing during a temporary mutation, or pass null to stop. Requires fishing. */
  previewMutation: (mutation: Mutation | null) => call<void>('preview_mutation', { mutation }),
  onWeatherChanged: (callback: (report: WeatherReport | null) => void) =>
    listen<WeatherReport | null>(EVENTS.weatherChanged, (event) => callback(event.payload)),
  onWeatherFailed: (callback: (failure: WeatherFailure) => void) =>
    listen<WeatherFailure>(EVENTS.weatherFailed, (event) => callback(event.payload)),
};
