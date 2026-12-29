const KEY = 'tinyworld.work.ready';

/** Whether there was a Work page the last time the window was open, so that its tabs do not come in late. */
export function lastReady(): boolean {
  try {
    return localStorage.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

export function rememberReady(ready: boolean): void {
  try {
    if (ready) localStorage.setItem(KEY, '1');
    else localStorage.removeItem(KEY);
  } catch {
    // Without storage the tabs only come a moment later.
  }
}
