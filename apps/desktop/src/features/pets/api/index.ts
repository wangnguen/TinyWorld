import { call } from '@/shared/tauri';

export const petsApi = {
  /** Open the importer, optionally editing an existing pet. */
  openImport: (pet?: string) => call<void>('open_import', { pet: pet ?? null }),
};
