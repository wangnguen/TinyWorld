import '@/styles/tokens.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import '@/windows/notes/notes.css';

import { NotesWindow } from '@/windows/notes/NotesWindow';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <NotesWindow />
  </StrictMode>,
);
