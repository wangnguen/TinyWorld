/** Recent successful tasks stored in the chat WebView. */
export const RECENT_KEY = 'tinyworld.tasks.recent';
/** Maximum number of distinct recent tasks. */
export const RECENT_MAX = 5;

export function loadRecent(): string[] {
  try {
    const list: unknown = JSON.parse(localStorage.getItem(RECENT_KEY) ?? '[]');
    return Array.isArray(list) ? list.filter((t): t is string => typeof t === 'string').slice(0, RECENT_MAX) : [];
  } catch {
    return [];
  }
}

export function saveRecent(list: string[]) {
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(list));
  } catch (e) {
    console.warn('Could not save the recent tasks:', e);
  }
}

/** Move the text to the front, deduplicate and trim to the limit. */
export const pushRecent = (list: string[], text: string) =>
  [text, ...list.filter((t) => t !== text)].slice(0, RECENT_MAX);
