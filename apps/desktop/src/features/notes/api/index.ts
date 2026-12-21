import { EVENTS, type NotesState } from '@tinyworld/core';

import { call, listen } from '@/shared/tauri';

export const notesApi = {
  /** Load the entire notebook. */
  getNotes: () => call<NotesState>('get_notes'),
  /** Consume a sticky note click once, or return null. */
  takeNotesFocus: () => call<string | null>('take_notes_focus'),
  /** Save the notebook and return the result after backend limits. */
  saveNotes: (state: NotesState) => call<NotesState>('save_notes', { state }),
  removeNote: (id: string) => call<void>('remove_note', { id }),
  storeNoteImage: (data: string) => call<string>('store_note_image', { data }),
  readNoteImage: (reference: string) => call<string>('read_note_image', { reference }),
  /** Write and open Documents/TinyWorld/notes.md and return its path. */
  exportNotes: () => call<string>('export_notes'),
  /** Open the Notes window. */
  openNotes: () => call<void>('open_notes'),
  /** A task added a note. */
  onNotesChanged: (callback: (state: NotesState) => void) =>
    listen<NotesState>(EVENTS.notesChanged, (event) => callback(event.payload)),
  /** A sticky note was clicked. Consume the selection with takeNotesFocus. */
  onNotesFocus: (callback: () => void) => listen(EVENTS.notesFocus, () => callback()),
  onNoteRemoved: (callback: (id: string) => void) =>
    listen<string>(EVENTS.noteRemoved, (event) => callback(event.payload)),
};
