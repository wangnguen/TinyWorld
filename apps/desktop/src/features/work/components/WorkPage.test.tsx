// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { messages, type WorkState, type WorkTask } from '@tinyworld/core';

import { LangContext } from '@/shared/i18n';

import { useWork } from '../hooks/useWork';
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
  openLink: vi.fn(async () => {}),
}));
vi.mock('../api', () => ({
  workApi: {
    ...app,
    get: async () => structuredClone(app.state),
    read: async () => {},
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
  url: `https://op.example/work_packages/${id}`,
  note: '',
  seen: 0,
  unread: 0,
  fresh: false,
  pinned: false,
  ...more,
});
const state = (tasks: WorkTask[], done: WorkTask[] = []): WorkState => ({
  options: { on: true, minutes: 5, tellTasks: true, tellComments: true, tellStatus: true },
  address: 'https://op.example',
  readAt: 1_800_000_000,
  problem: null,
  spare: false,
  tasks,
  done,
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
    { id: 1, at: '2027-01-04T02:00:00Z', text: 'old', mine: false },
    { id: 2, at: '2027-01-05T02:00:00Z', text: 'mine', mine: true },
    { id: 3, at: '2027-01-05T03:00:00Z', text: 'look ![shot](https://op.example/a.png)', mine: false },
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

test('an answer is sent once, and its text stays when that fails', async () => {
  app.state = state([task(12), task(13)], [task(9, { note: 'x' })]);
  app.focus = { task: 12 };
  await show();
  const box = () => host.querySelector<HTMLTextAreaElement>('.work-reply textarea')!;
  const button = () => host.querySelector<HTMLButtonElement>('.work-reply button')!;
  const enter = (ctrlKey: boolean) =>
    act(async () => box().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey, bubbles: true })));
  expect(button().disabled).toBe(true);
  await act(async () => type(box(), 'Xong rồi'));
  await enter(false);
  expect(app.reply).not.toHaveBeenCalled();

  app.reply.mockRejectedValueOnce({ code: 'WORK_UNSURE', message: 'maybe' });
  await enter(true);
  expect(app.reply).toHaveBeenCalledExactlyOnceWith(12, 'Xong rồi');
  expect(box().value).toBe('Xong rồi');
  expect(host.querySelector('.work-reply__error')!.textContent).toBe('maybe');

  let sent: (state: WorkState) => void = () => {};
  app.reply.mockReturnValueOnce(new Promise<WorkState>((resolve) => (sent = resolve)));
  await act(async () => button().click());
  expect(button().disabled && box().readOnly).toBe(true);
  await enter(true);
  expect(app.reply).toHaveBeenCalledTimes(2);
  const mine = { id: 5, at: '2027-01-05T02:00:00Z', text: 'Xong rồi', mine: true };
  await act(async () => sent(state([task(12, { comments: [mine] }), task(13)])));
  expect(box().value).toBe('');
  expect(host.querySelector('.work-chat__item--mine')!.textContent).toContain('Xong rồi');

  // Each task has a draft of its own, and a closed one takes no answer.
  await act(async () => type(box(), 'a'));
  await act(async () => rows()[1]!.click());
  expect(box().value).toBe('');
  await act(async () => rows()[0]!.click());
  expect(box().value).toBe('a');
  await act(async () => app.changed());
  await act(async () => rows()[2]!.click());
  expect(box()).toBeNull();
});

test('tasks are found by number, title and note, and only open ones can be pinned', async () => {
  app.state = state([task(12), task(13, { note: 'Tìm lỗi' })], [task(9, { note: 'x' })]);
  await show();
  expect(rows()).toHaveLength(3);
  await act(async () => type(host.querySelector<HTMLInputElement>('.notes__search')!, 'tim loi'));
  expect(rows().map((row) => row.querySelector('small')!.textContent)).toEqual(['#13']);
  await act(async () => rows()[0]!.click());
  const pin = () => host.querySelector<HTMLButtonElement>('.work-pin')!;
  await act(async () => pin().click());
  expect(app.pin).toHaveBeenCalledWith(13, true);
  await act(async () => type(host.querySelector<HTMLInputElement>('.notes__search')!, '#9'));
  await act(async () => rows()[0]!.click());
  expect(pin().disabled).toBe(true);
});
