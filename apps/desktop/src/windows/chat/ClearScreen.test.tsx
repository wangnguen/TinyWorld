// @vitest-environment happy-dom
import { act, StrictMode } from 'react';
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
    takeChatPrefill: vi.fn(async (): Promise<{ mode: string; text: string } | null> => null),
    taskTargets: async () => ({ apps: ['Zalo'], sites: ['YouTube'], ready: true }),
    understandsTask: vi.fn(async () => false),
    closeChat: vi.fn(async () => {}),
    answerCopied: vi.fn(async () => {}),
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
const field = () =>
  document
    .querySelector('.chat__pane:not([hidden])')!
    .querySelector<HTMLInputElement | HTMLTextAreaElement>('textarea, input')!;
async function type(text: string) {
  const box = field();
  await act(async () => {
    const proto = box.tagName === 'INPUT' ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
    Object.getOwnPropertyDescriptor(proto, 'value')!.set!.call(box, text);
    box.dispatchEvent(new Event('input', { bubbles: true }));
  });
}
async function press(key: string) {
  await act(async () => {
    field().dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
  });
}
async function enter(text: string) {
  await type(text);
  await press('Enter');
}
const openTasks = () => act(async () => button('[role="tab"]:last-child').click());
const labels = () => [...document.querySelectorAll('.tasks__label')].map((row) => row.textContent);
const done = { handled: true, failed: false, stay: false, options: [], choices: [], reply: 'done-task' };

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

test('opens on the tab the overlay asked for, also when React mounts the page twice', async () => {
  await act(async () => root.unmount());
  api.takeChatPrefill.mockClear();
  // The overlay hands the request over once.
  api.takeChatPrefill.mockResolvedValueOnce({ mode: 'tasks', text: '' });
  root = createRoot(document.body.appendChild(document.createElement('div')));
  await act(async () =>
    root.render(
      <StrictMode>
        <ChatWindow />
      </StrictMode>,
    ),
  );
  expect(api.takeChatPrefill).toHaveBeenCalledTimes(1);
  expect(document.querySelector('[role="tab"][aria-selected="true"]')!.textContent).toBe('Tasks');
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

test('a technical error is told in the words of the pet', async () => {
  const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
  api.sendChat.mockRejectedValueOnce(new Error('Google 1007'));
  await enter('hi');
  expect(document.body.textContent).toContain("I'm having a little trouble");
  expect(document.body.textContent).not.toContain('Google');
  api.sendChat.mockRejectedValueOnce({ code: 'UNAVAILABLE', message: 'try again in 30 seconds' });
  await enter('hi again');
  expect(document.body.textContent).toContain('try again in 30 seconds');
  warn.mockRestore();
});

test('a finished task closes the window and joins the recent tasks', async () => {
  api.runCommand.mockResolvedValue(done);
  await openTasks();
  await type('zal');
  expect(labels()[0]).toBe('Zalo');
  expect(document.querySelector('[role="option"]')!.getAttribute('aria-selected')).toBe('true');
  await press('Enter');
  expect(api.runCommand).toHaveBeenCalledWith('/app Zalo');
  expect(api.closeChat).toHaveBeenCalledTimes(1);
  expect(field().value).toBe('');
  expect(labels()).toEqual(['Zalo']);
  await act(async () => button('.tasks__forget').click());
  expect(labels()).toEqual([]);
  expect(localStorage.getItem('tinyworld.tasks.recent')).toBe('[]');
  expect(api.runCommand).toHaveBeenCalledTimes(1);
});

test('all recent tasks can be cleared at once', async () => {
  api.runCommand.mockResolvedValue(done);
  await openTasks();
  expect(document.querySelector('.tasks__clear')).toBeNull();
  await enter('/app Zalo');
  await enter('/app Chrome');
  expect(labels()).toEqual(['Chrome', 'Zalo']);
  await act(async () => button('.tasks__clear').click());
  expect(labels()).toEqual([]);
  expect(document.querySelector('.tasks__clear')).toBeNull();
  expect(document.activeElement).toBe(field());
  expect(localStorage.getItem('tinyworld.tasks.recent')).toBe('[]');
});

test('enter waits for the check of a sentence', async () => {
  let answer!: (understood: boolean) => void;
  api.understandsTask.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
  api.runCommand.mockResolvedValue(done);
  await openTasks();
  await enter('make it louder');
  expect(api.runCommand).not.toHaveBeenCalled();
  await act(async () => answer(true));
  expect(api.runCommand).toHaveBeenCalledWith('make it louder');
  api.understandsTask.mockImplementation(async () => false);
});

test('a task that failed or asks back keeps the window open', async () => {
  await openTasks();
  api.runCommand.mockResolvedValue({ ...done, failed: true, reply: 'cannot-do' });
  await enter('/app Zalo');
  expect(document.body.textContent).toContain('cannot-do');
  expect(field().value).toBe('/app Zalo');
  api.runCommand.mockResolvedValue({ ...done, failed: true, choices: ['Zalo', 'Zalo Web'], reply: 'which-one' });
  await enter('/app Zalo');
  expect(document.querySelectorAll('.tasks__suggest .chip')).toHaveLength(2);
  expect(api.closeChat).not.toHaveBeenCalled();
  expect(localStorage.getItem('tinyworld.tasks.recent')).toBeNull();
});

test('closing the window starts over for the next time', async () => {
  await openTasks();
  api.runCommand.mockResolvedValue({ ...done, failed: true, reply: 'cannot-do' });
  await enter('/app Zalo');
  const visibility = vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
  await act(async () => document.dispatchEvent(new Event('visibilitychange')));
  visibility.mockRestore();
  expect(field().value).toBe('');
  expect(document.body.textContent).not.toContain('cannot-do');
});

test('cancelling a reminder keeps the rest of the list', async () => {
  const option = (id: string) => ({ label: id, command: `/remind cancel ${id}`, clock: '17:30', detail: '' });
  api.runCommand.mockResolvedValueOnce({ ...done, failed: true, options: [option('a1'), option('b2')] });
  await openTasks();
  await enter('/remind list');
  api.runCommand.mockResolvedValueOnce({ ...done, failed: true, reply: 'cancelled' });
  await act(async () => button('.alarm__x').click());
  expect(api.runCommand).toHaveBeenLastCalledWith('/remind cancel a1');
  expect(document.querySelectorAll('.alarm')).toHaveLength(1);
  expect(document.body.textContent).toContain('cancelled');
  expect(api.closeChat).not.toHaveBeenCalled();
});

test('a calculation shows its result and Enter copies it', async () => {
  const write = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue();
  await openTasks();
  await type('15% * 230');
  expect(document.querySelector('.tasks__row--active')!.textContent).toBe('34.5Enter to copy');
  await press('Enter');
  expect(write).toHaveBeenCalledWith('34.5');
  expect(api.answerCopied).toHaveBeenCalledWith('34.5');
  expect(api.closeChat).toHaveBeenCalledTimes(1);
  expect(api.runCommand).not.toHaveBeenCalled();
  write.mockRejectedValueOnce(new Error('denied'));
  await enter('5 inch cm');
  expect(document.querySelector('.tasks__result')!.textContent).toBe("Couldn't copy");
  expect(api.closeChat).toHaveBeenCalledTimes(1);
  write.mockRestore();
});

test('the reminder form sends a clock time, the days and the text', async () => {
  vi.useFakeTimers({ now: new Date(2026, 11, 23, 15, 25), toFake: ['Date'] });
  try {
    await openTasks();
    await type('/remind ');
    const form = () => document.querySelector('.reminder');
    const [hour, minute] = [...form()!.querySelectorAll('.wheel')];
    const note = form()!.querySelector('input');
    const digit = (input: Element, key: string) =>
      act(async () => void input.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true })));
    expect(document.querySelector('.reminder__when')!.textContent).toBe('Rings at 15:30 today, in 5 min');
    await digit(hour!, '0');
    await digit(hour!, '7');
    expect(document.activeElement).toBe(minute);
    await digit(minute!, 'ArrowDown');
    expect(document.querySelector('.reminder__when')!.textContent).toBe('Rings at 07:31 tomorrow, in 16 h 6 min');
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(note, 'meeting');
      note!.dispatchEvent(new Event('input', { bubbles: true }));
    });
    api.runCommand.mockResolvedValueOnce(done);
    const day = (index: number) => document.querySelectorAll<HTMLButtonElement>('.reminder__day')[index]!;
    for (const index of [0, 1, 2]) await act(async () => day(index).click());
    expect(day(0).getAttribute('aria-pressed')).toBe('true');
    // The clock says Wednesday.
    expect(document.querySelector('.reminder__when')!.textContent).toBe('07:31 Mon–Wed, next in 4 days 16 h');
    await act(async () => button('.reminder__set').click());
    expect(api.runCommand).toHaveBeenLastCalledWith('/remind 07:31 Mon–Wed: meeting');
    expect(api.closeChat).toHaveBeenCalledTimes(1);
    await type('/remind 17');
    expect(form()).toBeNull();
  } finally {
    vi.useRealTimers();
  }
});

test('answering a question about the time runs that reminder and closes', async () => {
  const options = [
    { label: 'At 17:30', command: '/remind 17:30 meeting' },
    { label: 'In 17 h 30 min', command: '/remind 17h30p meeting' },
  ];
  api.runCommand.mockResolvedValueOnce({ ...done, failed: true, options });
  await openTasks();
  await enter('/remind 17h30 meeting');
  expect(api.closeChat).not.toHaveBeenCalled();
  api.runCommand.mockResolvedValueOnce(done);
  await act(async () => button('.options .chip').click());
  expect(api.runCommand).toHaveBeenLastCalledWith('/remind 17:30 meeting');
  expect(api.closeChat).toHaveBeenCalledTimes(1);
});

test('clearing tasks drops a late outcome and keeps the other tab', async () => {
  api.sendChat.mockResolvedValue({ text: 'hello' });
  await enter('keep-chat');
  await openTasks();
  let finish!: (outcome: unknown) => void;
  api.runCommand.mockReturnValueOnce(new Promise((resolve) => (finish = resolve)));
  await enter('/music');
  await enter('/cls');
  await act(async () => finish(done));
  expect(api.runCommand).toHaveBeenCalledTimes(1);
  expect(api.closeChat).not.toHaveBeenCalled();
  expect(document.body.textContent).toContain('keep-chat');
  await type('zal');
  await press('Escape');
  expect(field().value).toBe('');
  expect(api.closeChat).not.toHaveBeenCalled();
  await press('Escape');
  expect(api.closeChat).toHaveBeenCalledTimes(1);
});
