import { EVENTS, type PetdexPet, type SaveUserPet, type UserPetSource } from '@tinyworld/core';

import { call, listen } from '@/shared/tauri';

export const importerApi = {
  /** Original sheet and mapping for editing an imported pet. */
  getUserPet: (pet: string) => call<UserPetSource>('get_user_pet', { pet }),
  /** Create or update a pet. The overlay validates the pack and returns its ID. */
  saveUserPet: (save: SaveUserPet) => call<{ id: string }>('save_user_pet', { ...save }),
  /** Remove the import and deselect it if visible. */
  deleteUserPet: (pet: string) => call<void>('delete_user_pet', { pet }),
  /** Fetch by Petdex URL or slug. Reports OFFLINE without a connection. */
  fetchPetdex: (query: string) => call<PetdexPet>('fetch_petdex', { query }),
  /** Initial pet to edit, or null for a new import. */
  importTarget: () => call<string | null>('import_target'),
  onImportTarget: (callback: (pet: string | null) => void) =>
    listen<{ pet: string | null }>(EVENTS.importTarget, (event) => callback(event.payload.pet)),
};
