import '@/styles/tokens.css';
import '@/styles/scrollbar.css';
import '@/styles/window-bar.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import '@/windows/importer/importer.css';

import { ImporterWindow } from '@/windows/importer/ImporterWindow';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ImporterWindow />
  </StrictMode>,
);
