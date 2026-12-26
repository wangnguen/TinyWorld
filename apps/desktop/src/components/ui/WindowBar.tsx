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

  return (
    <div className="window-bar" data-tauri-drag-region>
      <img className="window-bar__icon" src={icon16} srcSet={`${icon16} 1x, ${icon24} 1.5x, ${icon32} 2x`} alt="" />
      <span className="window-bar__name">TinyWorld</span>
      <BarButton label={text.minimize} path="M0 5.5h10" onPress={appWindow.minimize} />
      {maximize &&
        (maximized ? (
          <BarButton label={text.restore} path="M.5 2.5h7v7h-7zM2.5 2.5v-2h7v7h-2" onPress={appWindow.toggleMaximize} />
        ) : (
          <BarButton label={text.maximize} path="M.5.5h9v9h-9z" onPress={appWindow.toggleMaximize} />
        ))}
      <BarButton label={text.close} path="M.5.5l9 9M9.5.5l-9 9" onPress={appWindow.close} close />
    </div>
  );
}

function BarButton({
  label,
  path,
  onPress,
  close = false,
}: {
  label: string;
  path: string;
  onPress: () => Promise<void>;
  close?: boolean;
}) {
  return (
    <button
      type="button"
      className={close ? 'window-bar__button window-bar__button--close' : 'window-bar__button'}
      aria-label={label}
      title={label}
      // The window buttons are not part of the page, so Tab starts at the content.
      tabIndex={-1}
      onClick={() => void onPress().catch((e: unknown) => console.warn(`${label}:`, e))}
    >
      <svg viewBox="0 0 10 10" aria-hidden="true">
        <path d={path} />
      </svg>
    </button>
  );
}
