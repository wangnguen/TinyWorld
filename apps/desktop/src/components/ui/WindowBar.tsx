import { useEffect, useState } from 'react';

import { useMessages } from '@/shared/i18n';
import { appWindow } from '@/shared/tauri';

import icon16 from '../../../src-tauri/icons/16x16.png';
import icon24 from '../../../src-tauri/icons/24x24.png';
import icon32 from '../../../src-tauri/icons/32x32.png';

/**
 * The title bar the app draws in place of the Windows one (window-bar.css). Drag it to move the window. `maximize` is
 * for windows that can fill the screen: it adds the middle button, and Tauri handles a double click on the bar.
 */
export function WindowBar({ maximize = false }: { maximize?: boolean }) {
  const text = useMessages().window;
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!maximize) return;
    let alive = true;
    const read = () =>
      appWindow
        .isMaximized()
        .then((now) => {
          if (alive) setMaximized(now);
        })
        .catch(() => {});
    void read();
    window.addEventListener('resize', read);
    return () => {
      alive = false;
      window.removeEventListener('resize', read);
    };
  }, [maximize]);

  const button = (label: string, path: string, onClick: () => Promise<void>, close = false) => (
    <button
      type="button"
      className={close ? 'window-bar__button window-bar__button--close' : 'window-bar__button'}
      aria-label={label}
      title={label}
      // The window buttons are not part of the page, so Tab starts at the content.
      tabIndex={-1}
      onClick={() => void onClick().catch((e: unknown) => console.warn(`${label}:`, e))}
    >
      <svg viewBox="0 0 10 10" aria-hidden="true">
        <path d={path} />
      </svg>
    </button>
  );

  return (
    <div className="window-bar" data-tauri-drag-region>
      <img className="window-bar__icon" src={icon16} srcSet={`${icon16} 1x, ${icon24} 1.5x, ${icon32} 2x`} alt="" />
      <span className="window-bar__name">TinyWorld</span>
      {button(text.minimize, 'M0 5.5h10', appWindow.minimize)}
      {maximize &&
        (maximized
          ? button(text.restore, 'M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2', appWindow.toggleMaximize)
          : button(text.maximize, 'M.5.5h9v9h-9z', appWindow.toggleMaximize))}
      {button(text.close, 'M.5.5l9 9M9.5.5l-9 9', appWindow.close, true)}
    </div>
  );
}
