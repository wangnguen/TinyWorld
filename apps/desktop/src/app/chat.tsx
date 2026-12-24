import '@/styles/tokens.css';
import '@/styles/scrollbar.css';
import '@/styles/window-bar.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import '@/windows/chat/chat.css';

import { ChatWindow } from '@/windows/chat/ChatWindow';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <ChatWindow />
  </StrictMode>,
);
