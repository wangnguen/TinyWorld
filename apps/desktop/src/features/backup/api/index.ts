import type { BackupInfo } from '@tinyworld/core';

import { call, pickZip } from '@/shared/tauri';

export const backupApi = {
  /** Save a backup in the Documents folder, open that folder and return the path of the file. */
  create: () => call<string>('create_backup'),
  /** Ask for a backup file. Null when the user cancels. */
  pick: async (title: string) => pickZip(title, await call<string>('backup_folder')),
  inspect: (path: string) => call<BackupInfo>('inspect_backup', { path }),
  /** Replace the data with the backup. The app restarts right after. */
  restore: (path: string) => call<BackupInfo>('restore_backup', { path }),
};
