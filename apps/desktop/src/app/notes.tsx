import '@/styles/tokens.css';
import '@/styles/scrollbar.css';
import '@/styles/steady.css';
import '@/styles/window-bar.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import '@/windows/notes/notes.css';
import '@/windows/notes/work.css';

import { NotesWindow } from '@/windows/notes/NotesWindow';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <NotesWindow />
  </StrictMode>,
);
