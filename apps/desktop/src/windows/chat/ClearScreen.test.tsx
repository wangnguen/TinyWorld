// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { isClearCommand } from '@/features/assistant';

import { ChatWindow } from './ChatWindow';

const api = vi.hoisted(() => {
  const listen = async () => () => {};
  return {
    getSettings: async () => ({ chat: true, assistant: true, lang: 'en' }),
    chatTarget: async () => ({ name: 'Boggo', pet: 'c-boggo' }),
    chatSuggestions: async () => [],
    takeChatPrefill: async () => null,
    taskTargets: async () => ({ apps: [], sites: [], ready: true }),
    onChatTarget: listen,
    onSettingsChanged: listen,
    onChatPrefill: listen,
    onTaskImage: listen,
    onChatPartial: vi.fn(listen),
    sendChat: vi.fn(),
    runCommand: vi.fn(),
  };
});
vi.mock('@/features/assistant/api', () => ({ assistantApi: api }));
vi.mock('@/shared/settings/api', () => ({ settingsApi: api }));
vi.mock('@/features/assistant/components/ChatScene', () => ({ ChatScene: () => null, HILL_FOOT: 0 }));
vi.mock('@/shared/sprites/sprites', () => ({
  listPacks: () => [{ id: 'c-boggo' }],
  loadThumbnail: () => new Promise(() => {}),
}));

let root: Root;
const button = (selector: string) => document.querySelector<HTMLButtonElement>(selector)!;
async function enter(text: string) {
  const box = document.querySelector<HTMLTextAreaElement>('.chat__pane:not([hidden]) textarea')!;
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(box, text);
    box.dispatchEvent(new Event('input', { bubbles: true }));
  });
  await act(async () => {
    box.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  });
}

beforeEach(async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  localStorage.clear();
  root = createRoot(document.body.appendChild(document.createElement('div')));
  await act(async () => root.render(<ChatWindow />));
});
afterEach(async () => {
  await act(async () => root.unmount());
  document.body.replaceChildren();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

test('clear only matches standalone commands', () => {
  expect(isClearCommand(' /CLS ')).toBe(true);
  expect(isClearCommand('/clear later')).toBe(false);
  expect(isClearCommand('explain /clear')).toBe(false);
});

test('clearing a pending chat drops its reply and resets the next prompt', async () => {
  let finish!: (reply: unknown) => void;
  api.sendChat.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  await enter('previous-query-123');
  expect(document.body.textContent).toContain('previous-query-123');
  await enter('/clear');
  await act(async () => finish({ text: 'late-answer' }));
  expect(document.body.textContent).not.toContain('previous-query-123');
  expect(document.body.textContent).not.toContain('late-answer');
  api.sendChat.mockResolvedValue({ text: 'new-answer' });
  await enter('new-query-456');
  expect(api.sendChat).toHaveBeenCalledTimes(2);
  expect(JSON.stringify(api.sendChat.mock.calls[1])).not.toContain('previous-query-123');
  await act(async () => button('.chat__pane:not([hidden]) .composer__clear').click());
  expect(document.body.textContent).not.toContain('new-query-456');
});

test('clearing tasks skips dispatch and keeps recent commands and the other tab', async () => {
  api.sendChat.mockResolvedValue({ text: 'hello' });
  await enter('keep-chat');
  await act(async () => button('[role="tab"]:last-child').click());
  let finish!: (outcome: unknown) => void;
  api.runCommand.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  await enter('/music');
  await enter('/cls');
  await act(async () => finish({ handled: true, options: [], choices: [], reply: 'late-result' }));
  expect(api.runCommand).toHaveBeenCalledTimes(1);
  expect(document.body.textContent).not.toContain('late-result');
  expect(button('.recent__run').textContent).toBe('/music');
  expect(localStorage.getItem('tinyworld.tasks.history')).toBe('["/music"]');
  expect(document.body.textContent).toContain('keep-chat');
  api.runCommand.mockResolvedValue({ handled: true, options: [], choices: [], reply: 'done-task' });
  await enter('/music');
  expect(document.body.textContent).toContain('done-task');
  await act(async () => button('.composer--task .composer__clear').click());
  expect(document.body.textContent).not.toContain('done-task');
});
