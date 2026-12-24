import { EVENTS, type FocusPlan, type FocusState } from '@tinyworld/core';

import { call, listen } from '@/shared/tauri';

export const focusApi = {
  state: () => call<FocusState>('focus_state'),
  start: () => call<FocusState>('start_focus'),
  stop: () => call<FocusState>('stop_focus'),
  skipRest: () => call<FocusState>('skip_rest'),
  /** A session that is running keeps its plan. */
  setPlan: (plan: FocusPlan) => call<FocusState>('set_focus_plan', { plan }),
  /** Puts an earned decoration in the corner, or takes it away when it is there. */
  place: (key: string) => call<FocusState>('place_decoration', { key }),
  onChanged: (callback: (state: FocusState) => void) =>
    listen<FocusState>(EVENTS.focusChanged, (event) => callback(event.payload)),
};
