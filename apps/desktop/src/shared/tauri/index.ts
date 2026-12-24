import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';

export { listen } from '@tauri-apps/api/event';

/** The window this page is in, for the title bar the app draws itself. */
export const appWindow = {
  minimize: () => getCurrentWindow().minimize(),
  toggleMaximize: () => getCurrentWindow().toggleMaximize(),
  isMaximized: () => getCurrentWindow().isMaximized(),
  close: () => getCurrentWindow().close(),
};

/** Let the user choose a zip in `folder` with the Windows file dialog. Null when they cancel. */
export function pickZip(title: string, folder: string): Promise<string | null> {
  return invoke<string | null>('pick_zip', { title, folder });
}

/** Forward an overlay command through the Tauri shell. */
export function call<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>('call', { name, args });
}
