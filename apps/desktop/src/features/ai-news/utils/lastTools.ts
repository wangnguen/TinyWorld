import type { AiTools } from '../api';

const KEY = 'tinyworld.ai.tools';

/** What the app found the last time Settings was open. Before that the tools count as found, which they mostly are. */
export function lastTools(): AiTools {
  const first: AiTools = { news: true, limits: true, codexHooks: false };
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(KEY) ?? '{}');
    if (typeof saved !== 'object' || saved === null) return first;
    const read = (key: keyof AiTools) => {
      const value = (saved as Partial<Record<keyof AiTools, unknown>>)[key];
      return typeof value === 'boolean' ? value : first[key];
    };
    return { news: read('news'), limits: read('limits'), codexHooks: read('codexHooks') };
  } catch {
    return first;
  }
}

export function rememberTools(tools: AiTools): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(tools));
  } catch {
    // Without storage Settings only looks a bit less still.
  }
}
