import { getVersion } from '@tauri-apps/api/app';

import { EVENTS, type PreviewState, type Settings, type UserPet } from '@tinyworld/core';

import { call, listen } from '@/shared/tauri';

export const settingsApi = {
  getSettings: () => call<Settings>('get_settings'),
  /** Return the values after Rust clamps them to supported ranges. */
  setSettings: (settings: Settings) => call<Settings>('set_settings', { settings }),
  /** Windows startup status from the Run key. */
  getAutostart: () => call<boolean>('get_autostart'),
  setAutostart: (enabled: boolean) => call<void>('set_autostart', { enabled }),
  /** Build and Release inject the app version into tauri.conf.json. */
  version: () => getVersion(),
  /** Open an HTTP or HTTPS link in the browser. */
  openLink: (url: string) => call<void>('open_link', { url }),
  /** Reveal the folder containing tinyworld.log in Explorer. */
  openLogFolder: () => call<void>('open_log_folder'),
  /** Imported pets in the data directory. */
  listUserPets: () => call<UserPet[]>('list_user_pets'),
  /** The tab that was asked for from outside, once, or null. */
  takeTab: () => call<string | null>('take_settings_tab'),
  onTab: (callback: () => void) => listen(EVENTS.settingsTab, () => callback()),
  onSettingsChanged: (callback: (settings: Settings) => void) =>
    listen<Settings>(EVENTS.settingsChanged, (event) => callback(event.payload)),
  /** The overlay changed the active preview. */
  onPreviewChanged: (callback: (state: PreviewState) => void) =>
    listen<PreviewState>(EVENTS.previewChanged, (event) => callback(event.payload)),
  /** An imported pet was saved or removed. */
  onUserPetsChanged: (callback: () => void) => listen(EVENTS.userPetsChanged, () => callback()),
};
