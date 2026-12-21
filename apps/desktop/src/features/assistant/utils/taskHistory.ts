/** Recent successful tasks stored in the chat WebView. */
export const RECENT_KEY = 'tinyworld.tasks.recent';
/** Maximum number of distinct recent tasks. */
export const RECENT_MAX = 12;
/** Up and Down recall all typed entries, including unrecognized commands. */
export const HISTORY_KEY = 'tinyworld.tasks.history';
/** Maximum number of entries in the input history. */
export const HISTORY_MAX = 50;

export function loadList(key: string): string[] {
  try {
    const list: unknown = JSON.parse(localStorage.getItem(key) ?? '[]');
    return Array.isArray(list) ? list.filter((t): t is string => typeof t === 'string') : [];
  } catch {
    return [];
  }
}

export function saveList(key: string, list: string[]) {
  try {
    localStorage.setItem(key, JSON.stringify(list));
  } catch (e) {
    console.warn('Không lưu được việc đã giao:', e);
  }
}

/** Move the text to the front, deduplicate and trim to the limit. */
export const pushFront = (list: string[], text: string, max: number) =>
  [text, ...list.filter((t) => t !== text)].slice(0, max);
