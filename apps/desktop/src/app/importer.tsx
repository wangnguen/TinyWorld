import '@/styles/tokens.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import '@/windows/importer/importer.css';

import { ImporterWindow } from '@/windows/importer/ImporterWindow';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ImporterWindow />
  </StrictMode>,
);
