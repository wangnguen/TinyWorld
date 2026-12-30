// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import type { Editor } from '@tiptap/react';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { messages, type WorkState, type WorkTask } from '@tinyworld/core';

import { LangContext } from '@/shared/i18n';

import { useWork } from '../hooks/useWork';
import { storePasted } from '../utils/pasted';
import { WorkPage } from './WorkPage';

const m = messages('en').work;
const app = vi.hoisted(() => ({
  state: null as unknown,
  focus: null as { task: number | null } | null,
  changed: () => {},
  see: vi.fn(async () => {}),
  pin: vi.fn(async () => {}),
  saveNote: vi.fn(async () => {}),
  reply: vi.fn(),
  addPicture: vi.fn(),
  statuses: vi.fn(),
  setStatus: vi.fn(),
  read: vi.fn(async () => {}),
  openLink: vi.fn(async () => {}),
}));
vi.mock('../api', () => ({
  workApi: {
    ...app,
    get: async () => structuredClone(app.state),
    takeFocus: async () => app.focus,
    onChanged: async (callback: () => void) => {
      app.changed = callback;
      return () => {};
    },
    onFocus: async () => () => {},
  },
}));
vi.mock('@/shared/settings/api', () => ({ settingsApi: { openLink: app.openLink } }));

const task = (id: number, more: Partial<WorkTask> = {}): WorkTask => ({
  id,
  title: `Task ${id}`,
  project: '',
  status: { name: 'Open', color: '#00aa00' },
  priority: { name: 'High', color: '#ff0000' },
  text: '',
  comments: [],
  issues: [],
  version: 1,
  url: `https://op.example/work_packages/${id}`,
  note: '',
  seen: 0,
  unread: 0,
  fresh: false,
  pinned: false,
  ...more,
});
const state = (tasks: WorkTask[], done: WorkTask[] = []): WorkState => ({
  options: { on: true, minutes: 5, tellTasks: true, tellComments: true, tellStatus: true, prefix: '' },
  address: 'https://op.example',
  readAt: 1_800_000_000,
  problem: null,
  spare: false,
  tasks,
  done,
  phone: { bot: '', code: null, paired: false, problem: null },
});

const host = document.createElement('div');
const onFocus = vi.fn();
let root: ReturnType<typeof createRoot>;
function Page() {
  return <WorkPage book={useWork(onFocus)} />;
}
const show = () =>
  act(async () =>
    root.render(
      <LangContext.Provider value="en">
        <Page />
      </LangContext.Provider>,
    ),
  );
const rows = () => [...host.querySelectorAll<HTMLButtonElement>('.work-row')];
const type = (input: HTMLInputElement | HTMLTextAreaElement, value: string) => {
  Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input), 'value')!.set!.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
};

beforeEach(() => {
  app.statuses.mockResolvedValue([]);
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.spyOn(document, 'hasFocus').mockReturnValue(true);
  app.focus = null;
  document.body.append(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  vi.clearAllMocks();
});

test('a task shows who wrote what, the latest first, and marks what is new', async () => {
  const comments = [
    { id: 1, at: '2027-01-04T02:00:00Z', text: 'old', mine: false, anchor: 'comment-1' },
    { id: 2, at: '2027-01-05T02:00:00Z', text: 'mine', mine: true, anchor: 'comment-2' },
    { id: 3, at: '2027-01-05T03:00:00Z', text: 'look ![shot](https://op.example/a.png)', mine: false, anchor: '' },
  ];
  const issues = [{ url: 'https://git.example/a/b/issues/7', number: 7 }];
  app.state = state([task(12, { comments, issues, seen: 2, unread: 1 }), task(13)]);
  await show();
  expect(app.see).not.toHaveBeenCalled();
  expect(rows()[0]!.textContent).toContain('1 new');

  const scrolled = vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(() => {});
  await act(async () => rows()[0]!.click());
  expect(app.see).toHaveBeenCalledWith(12);
  expect(scrolled).toHaveBeenCalledOnce();
  const items = () => [...host.querySelectorAll('.work-chat__item')];
  expect(items().map((item) => item.querySelector('strong')!.textContent)).toEqual([m.client, m.me, m.client]);
  expect(items().map((item) => item.className.includes('--mine'))).toEqual([false, true, false]);
  expect(items().map((item) => item.querySelector('.work-new') !== null)).toEqual([true, false, false]);
  // Pictures are not loaded, they open on the web.
  expect(host.querySelector('img')).toBeNull();
  await act(async () => items()[0]!.querySelector('a')!.click());
  expect(app.openLink).toHaveBeenLastCalledWith('https://op.example/a.png');
  await act(async () => host.querySelector<HTMLElement>('.work-part--issues a')!.click());
  expect(app.openLink).toHaveBeenLastCalledWith(issues[0]!.url);
  await act(async () => host.querySelector<HTMLElement>('.work-task__head a')!.click());
  expect(app.openLink).toHaveBeenLastCalledWith('https://op.example/work_packages/12');

  // Seen now, but still marked while the user reads it.
  app.state = state([task(12, { comments, issues, seen: 3 }), task(13)]);
  await act(async () => app.changed());
  expect(rows()[0]!.querySelector('.work-new')).toBeNull();
  expect(items()[0]!.querySelector('.work-new')).not.toBeNull();
  expect(app.see).toHaveBeenCalledOnce();
});

test('a window in the background has not shown the news to anybody', async () => {
  vi.mocked(document.hasFocus).mockReturnValue(false);
  app.state = state([task(12, { fresh: true })]);
  app.focus = { task: 12 };
  await show();
  expect(onFocus).toHaveBeenCalledOnce();
  expect(host.querySelector('.work-task')).not.toBeNull();
  expect(app.see).not.toHaveBeenCalled();
  vi.mocked(document.hasFocus).mockReturnValue(true);
  await act(async () => window.dispatchEvent(new Event('focus')));
  expect(app.see).toHaveBeenCalledWith(12);
});

test('a note is saved after a pause, and what is typed is not replaced by older text', async () => {
  vi.useFakeTimers();
  app.state = state([task(12, { note: 'a' })]);
  app.focus = { task: 12 };
  await show();
  const note = () => host.querySelector('textarea')!;
  await act(async () => type(note(), 'ab'));
  await act(async () => app.changed());
  expect(note().value).toBe('ab');
  expect(app.saveNote).not.toHaveBeenCalled();
  await act(async () => vi.advanceTimersByTimeAsync(400));
  expect(app.saveNote).toHaveBeenCalledExactlyOnceWith(12, 'ab');

  // Closing the window does not wait for the pause.
  await act(async () => type(note(), 'abc'));
  await act(async () => window.dispatchEvent(new Event('beforeunload')));
  expect(app.saveNote).toHaveBeenLastCalledWith(12, 'abc');
  vi.useRealTimers();
});

/** The editor of the answer. Tiptap keeps itself on the element that it fills. */
const box = () => host.querySelector<HTMLElement & { editor: Editor }>('.work-reply .tiptap')!;
const send = () => host.querySelector<HTMLButtonElement>('.work-reply__row button')!;
const write = (text: string) =>
  act(async () => void box().editor.commands.insertContent(text, { contentType: 'markdown' }));
const enter = (ctrlKey: boolean) =>
  act(async () => box().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey, bubbles: true })));

test('an answer is sent once, and its text stays when that fails', async () => {
  app.state = state([task(12), task(13)], [task(9, { note: 'x' })]);
  app.focus = { task: 12 };
  await show();
  expect(send().disabled).toBe(true);
  await act(async () => void box().editor.commands.enter());
  expect(send().disabled, 'an empty line is no answer').toBe(true);
  await act(async () => void box().editor.commands.clearContent(true));
  await write('Xong **rồi**');
  await enter(false);
  expect(app.reply).not.toHaveBeenCalled();

  app.reply.mockRejectedValueOnce({ code: 'WORK_UNSURE', message: 'maybe' });
  await enter(true);
  // Without the empty line at the end.
  expect(app.reply).toHaveBeenCalledExactlyOnceWith(12, 'Xong **rồi**');
  expect(box().textContent).toBe('Xong rồi');
  expect(host.querySelector('.work-reply__error')!.textContent).toBe('maybe');

  let sent: (state: WorkState) => void = () => {};
  app.reply.mockReturnValueOnce(new Promise<WorkState>((resolve) => (sent = resolve)));
  await act(async () => send().click());
  expect(send().disabled && box().closest('[inert]') !== null).toBe(true);
  await enter(true);
  expect(app.reply).toHaveBeenCalledTimes(2);
  const mine = { id: 5, at: '2027-01-05T02:00:00Z', text: 'Xong rồi', mine: true, anchor: 'comment-5' };
  await act(async () => sent(state([task(12, { comments: [mine] }), task(13)])));
  expect(box().textContent).toBe('');
  expect(host.querySelector('.work-chat__item--mine')!.textContent).toContain('Xong rồi');
  // The client can be sent straight to it.
  const writeText = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue();
  const link = () => host.querySelector<HTMLButtonElement>('.work-chat__item--mine .work-link')!;
  await act(async () => link().click());
  expect(writeText).toHaveBeenLastCalledWith('https://op.example/work_packages/12/activity#comment-5');
  expect(link().className).toContain('work-link--done');

  // Each task has a draft of its own, and a closed one takes no answer.
  await write('- a');
  await act(async () => rows()[1]!.click());
  expect(box().textContent).toBe('');
  await act(async () => rows()[0]!.click());
  expect(box().querySelector('li')!.textContent).toBe('a');
  await act(async () => app.changed());
  await act(async () => rows()[2]!.click());
  expect(box()).toBeNull();
});

test('pictures go to the server first, and only once', async () => {
  app.state = state([task(12)]);
  app.focus = { task: 12 };
  await show();
  const name = await storePasted('UE5H');
  await write(`Xem ![](${name}) nhé`);
  expect(box().querySelector('img')!.src).toBe('data:image/png;base64,UE5H');
  app.addPicture.mockResolvedValue('/api/v3/attachments/31/content');
  app.reply.mockRejectedValueOnce({ code: 'OFFLINE', message: 'no network' });
  await enter(true);
  app.reply.mockResolvedValueOnce(app.state);
  await enter(true);
  expect(app.addPicture).toHaveBeenCalledExactlyOnceWith(12, 'UE5H');
  expect(app.reply).toHaveBeenCalledTimes(2);
  expect(app.reply).toHaveBeenLastCalledWith(12, 'Xem ![](/api/v3/attachments/31/content) nhé');

  // A picture of a note is only on this computer.
  await write(`![](notes-images/${'a'.repeat(64)}.png)`);
  await enter(true);
  expect(host.querySelector('.work-reply__error')!.textContent).toBe(m.pictureLost);
  expect(app.reply).toHaveBeenCalledTimes(2);
});

test('the status is changed to one that the server allows', async () => {
  app.state = state([task(12)], [task(9, { note: 'x' })]);
  app.focus = { task: 12 };
  app.statuses.mockRejectedValue({ code: 'OFFLINE', message: 'no network' });
  await show();
  const now = () => host.querySelector<HTMLButtonElement>('.work-status__now')!;
  const menu = () => host.querySelector('.work-status__menu');
  const choices = () => [...host.querySelectorAll<HTMLButtonElement>('.work-status__menu button')];
  expect(now().textContent).toBe('Open');
  expect(app.statuses, 'before the menu is opened').toHaveBeenCalledOnce();
  await act(async () => now().click());
  expect(app.statuses).toHaveBeenCalledTimes(2);
  expect(menu()!.textContent).toBe('no network');
  await act(async () => now().click());
  expect(menu()).toBeNull();

  const statuses = [
    { id: 1, name: 'Open', color: null, closed: false },
    { id: 2, name: 'In review', color: '#0000ff', closed: false },
    { id: 3, name: 'Closed', color: null, closed: true },
  ];
  app.statuses.mockResolvedValue(statuses);
  await act(async () => now().click());
  expect(app.statuses).toHaveBeenLastCalledWith(12);
  expect(choices().map((one) => one.textContent)).toEqual(['Open', 'In review', `Closed${m.statusCloses}`]);
  expect(choices().map((one) => one.disabled)).toEqual([true, false, false]);

  // Somebody was faster: the menu says so and stays.
  app.setStatus.mockRejectedValueOnce({ code: 'WORK_CHANGED', message: 'just changed' });
  await act(async () => choices()[1]!.click());
  expect(app.setStatus).toHaveBeenCalledExactlyOnceWith(12, 'Open', 2);
  expect(host.querySelector('.work-status__problem')!.textContent).toBe('just changed');
  const reviewed = { status: { name: 'In review', color: '#0000ff' }, version: 2 };
  app.state = state([task(12, reviewed), task(13)]);
  app.setStatus.mockResolvedValueOnce(app.state);
  await act(async () => choices()[1]!.click());
  expect(menu()).toBeNull();
  expect(now().textContent).toBe('In review');

  // The task changed, so the server was asked again. After that the menu is there at once.
  expect(app.statuses).toHaveBeenCalledTimes(4);
  app.statuses.mockReturnValue(new Promise(() => {}));
  await act(async () => now().click());
  expect(choices().map((one) => one.disabled)).toEqual([false, true, false]);
  await act(async () => now().click());
  await act(async () => rows()[1]!.click());
  await act(async () => now().click());
  expect(menu()!.textContent, 'another task').toBe(m.statusLoading);
  await act(async () => rows()[0]!.click());
  await act(async () => now().click());
  expect(choices()).toHaveLength(3);
  expect(app.statuses).toHaveBeenCalledTimes(5);

  app.statuses.mockResolvedValue([]);
  app.state = state([task(12, { ...reviewed, version: 3 })]);
  await act(async () => app.changed());
  expect(menu()!.textContent).toBe(m.statusFixed);
  await act(async () => void document.body.dispatchEvent(new Event('pointerdown', { bubbles: true })));
  expect(menu()).toBeNull();
});

test('who comes back to the window sees what was edited on the web', async () => {
  app.state = { ...state([task(12)], [task(9)]), readAt: Math.floor(Date.now() / 1000) - 60 };
  vi.mocked(document.hasFocus).mockReturnValue(false);
  await show();
  expect(app.read, 'nobody looks').not.toHaveBeenCalled();
  vi.mocked(document.hasFocus).mockReturnValue(true);
  await act(async () => window.dispatchEvent(new Event('focus')));
  expect(app.read).toHaveBeenCalledOnce();
  app.state = { ...state([task(12)], [task(9)]), readAt: Math.floor(Date.now() / 1000) };
  await act(async () => app.changed());
  await act(async () => window.dispatchEvent(new Event('focus')));
  expect(app.read, 'just read').toHaveBeenCalledOnce();
  await act(async () => rows()[1]!.click());
  expect(host.querySelector<HTMLButtonElement>('.work-status__now')!.disabled).toBe(true);
});

test('tasks are found by number, title and note, and only open ones can be pinned', async () => {
  app.state = state([task(12), task(13, { note: 'Tìm lỗi' })], [task(9, { note: 'x' })]);
  await show();
  expect(rows()).toHaveLength(3);
  await act(async () => type(host.querySelector<HTMLInputElement>('.notes__search')!, 'tim loi'));
  expect(rows()).toHaveLength(1);
  expect(host.querySelector('.work-item .work-number')!.textContent).toBe('#13');
  await act(async () => rows()[0]!.click());
  const pin = () => host.querySelector<HTMLButtonElement>('.work-pin')!;
  await act(async () => pin().click());
  expect(app.pin).toHaveBeenCalledWith(13, true);
  await act(async () => type(host.querySelector<HTMLInputElement>('.notes__search')!, '#9'));
  await act(async () => rows()[0]!.click());
  expect(pin().disabled).toBe(true);
});

test('a click on a number copies it with the letters in front, and opens nothing', async () => {
  const writeText = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue();
  const now = state([task(12), task(13)]);
  app.state = { ...now, options: { ...now.options, prefix: 'ABC-' } };
  app.focus = { task: 12 };
  await show();
  const inList = () => host.querySelectorAll<HTMLButtonElement>('.work-item .work-number')[1]!;
  await act(async () => inList().click());
  expect(writeText).toHaveBeenLastCalledWith('ABC-13');
  expect(inList().title).toBe(m.copied);
  expect(rows()[1]!.getAttribute('aria-current'), 'the task is not opened').toBe('false');
  await act(async () => host.querySelector<HTMLButtonElement>('.work-task__head .work-number')!.click());
  expect(writeText).toHaveBeenLastCalledWith('ABC-12');
  expect(app.openLink).not.toHaveBeenCalled();
});

test('a comment whose place is not known yet leads to the comments of its task', async () => {
  const writeText = vi.spyOn(navigator.clipboard, 'writeText').mockResolvedValue();
  const comments = [{ id: 3, at: '2027-01-05T03:00:00Z', text: 'look', mine: false, anchor: '' }];
  app.state = state([task(12, { comments })]);
  app.focus = { task: 12 };
  await show();
  await act(async () => host.querySelector<HTMLButtonElement>('.work-link')!.click());
  expect(writeText).toHaveBeenLastCalledWith('https://op.example/work_packages/12/activity');
});
