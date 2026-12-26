import '@/styles/tokens.css';
import '@/styles/scrollbar.css';
import '@/styles/steady.css';
import '@/styles/window-bar.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import '@/windows/settings/settings.css';

import { SettingsWindow } from '@/windows/settings/SettingsWindow';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <SettingsWindow />
  </StrictMode>,
);
