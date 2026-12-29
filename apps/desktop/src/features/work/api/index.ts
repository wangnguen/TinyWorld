import { EVENTS, type WorkOptions, type WorkState, type WorkStatuses } from '@tinyworld/core';

import { call, listen } from '@/shared/tauri';

export const workApi = {
  get: () => call<WorkState>('get_work'),
  setOptions: (options: WorkOptions) => call<WorkState>('set_work_options', { options }),
  /** Checks both with the server and keeps them. Without a token the one that is kept is used. */
  connect: (address: string, token: string | null) => call<WorkState>('connect_work', { address, token }),
  /** Writes `text` as a comment of the user on the server. Never sent again by itself. */
  reply: (id: number, text: string) => call<WorkState>('reply_work', { id, text }),
  /** Adds a picture (PNG in base64) to the task on the server, for an answer that comes next. Returns its path there. */
  addPicture: (id: number, data: string) => call<string>('add_work_picture', { id, data }),
  /** Asks the server what the status of the task can be changed to. */
  statuses: (id: number) => call<WorkStatuses>('get_work_statuses', { id }),
  /** Changes the status on the server, unless somebody changed the task after `version`. */
  setStatus: (id: number, version: number, status: number) =>
    call<WorkState>('set_work_status', { id, version, status }),
  /** Reads the server now; `onChanged` tells when that is done. */
  read: () => call<void>('read_work'),
  /** Deletes the token, the tasks and the notes on them. */
  forget: () => call<WorkState>('forget_work'),
  /** The user looks at the task: nothing in it is new any more. */
  see: (id: number) => call<void>('see_work', { id }),
  pin: (id: number, pinned: boolean) => call<void>('pin_work', { id, pinned }),
  saveNote: (id: number, note: string) => call<void>('save_work_note', { id, note }),
  /** The page should be shown, at this task if there is one. Told once, null otherwise. */
  takeFocus: () => call<{ task: number | null } | null>('take_work_focus'),
  onChanged: (callback: () => void) => listen(EVENTS.workChanged, () => callback()),
  onFocus: (callback: () => void) => listen(EVENTS.workFocus, () => callback()),
};
