import { invoke } from '@tauri-apps/api/core';

export { listen } from '@tauri-apps/api/event';

/** Forward an overlay command through the Tauri shell. */
export function call<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  return invoke<T>('call', { name, args });
}
