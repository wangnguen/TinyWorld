import { EVENTS, type UpdateInfo, type UpdateProgress } from '@tinyworld/core';

import { call, listen } from '@/shared/tauri';

export const updateApi = {
  /** Latest known update, or null if none was found. */
  getUpdate: () => call<UpdateInfo | null>('get_update'),
  /** Check GitHub now. Returns null if current and reports OFFLINE without a connection. */
  checkUpdate: () => call<UpdateInfo | null>('check_update'),
  /** Download the installer, then exit so it can replace and restart the app. Concurrent downloads report BUSY. */
  installUpdate: () => call<void>('install_update'),
  /** A background or manual check found a newer version. */
  onUpdateAvailable: (callback: (info: UpdateInfo) => void) =>
    listen<UpdateInfo>(EVENTS.updateAvailable, (event) => callback(event.payload)),
  /** Download progress for the requested installer. */
  onUpdateProgress: (callback: (progress: UpdateProgress) => void) =>
    listen<UpdateProgress>(EVENTS.updateProgress, (event) => callback(event.payload)),
};
