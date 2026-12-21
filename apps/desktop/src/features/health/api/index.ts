import { type ScreenStats } from '@tinyworld/core';

import { call } from '@/shared/tauri';

export const healthApi = {
  /** Recorded screen time, collected only when screenTime is enabled. */
  getStats: () => call<ScreenStats>('get_stats'),
  /** Delete all recorded screen time. */
  clearStats: () => call<void>('clear_stats'),
};
