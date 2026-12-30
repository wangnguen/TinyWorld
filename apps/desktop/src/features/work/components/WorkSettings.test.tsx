// @vitest-environment happy-dom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { messages, type Settings, type WorkState } from '@tinyworld/core';

import { LangContext } from '@/shared/i18n';

import { WorkSettings } from './WorkSettings';

const m = messages('en').work;
const options = { on: false, minutes: 5, tellTasks: true, tellComments: true, tellStatus: true, prefix: '' };
const fresh: WorkState = {
  options,
  address: '',
  readAt: null,
  problem: null,
  spare: true,
  tasks: [],
  done: [],
  phone: { bot: '', code: null, paired: false, problem: null },
};
const app = vi.hoisted(() => ({ state: null as unknown, connect: vi.fn(), forget: vi.fn(), setOptions: vi.fn() }));
vi.mock('@/shared/settings/api', () => ({ settingsApi: {} }));
vi.mock('../api', () => ({
  workApi: { get: async () => app.state, onChanged: async () => () => {}, ...app },
}));

const host = document.createElement('div');
let root: ReturnType<typeof createRoot>;
const button = (label: string) => [...host.querySelectorAll('button')].find((b) => b.textContent.startsWith(label));
const type = (input: HTMLInputElement, value: string) => {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
};
const settings = (vitals: boolean, vitalsItems: Settings['vitalsItems']) => ({ vitals, vitalsItems }) as Settings;
const onChange = vi.fn();
const show = (now = settings(false, ['cpu'])) =>
  act(async () =>
    root.render(
      <LangContext.Provider value="en">
        <WorkSettings settings={now} onChange={onChange} />
      </LangContext.Provider>,
    ),
  );

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  document.body.append(host);
  root = createRoot(host);
  app.state = fresh;
  app.setOptions.mockImplementation(async (next: unknown) => ({ ...(app.state as WorkState), options: next }));
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

test('it is off at first, and nothing can be told before there is a connection', async () => {
  await show();
  const boxes = () => [...host.querySelectorAll<HTMLInputElement>('.checkbox')];
  expect(boxes().map((box) => box.checked)).toEqual([false, false, true, true, true]);
  expect(boxes().map((box) => box.disabled)).toEqual([false, true, true, true, true]);
  await act(async () => boxes()[0]!.click());
  expect(app.setOptions).toHaveBeenCalledWith({ ...options, on: true });
  expect(boxes()[1]!.disabled).toBe(true);
  expect(host.textContent).toContain(m.tokenSpare);
});

test('without a token the one that is there is used, and why it failed is shown', async () => {
  app.state = { ...fresh, options: { ...options, on: true } };
  app.connect.mockRejectedValueOnce({ code: 'work_token', message: 'wrong token' });
  await show();
  const [address, token] = [...host.querySelectorAll<HTMLInputElement>('.work-setup__form input')];
  expect(button(m.connect)!.disabled).toBe(true);
  expect(token!.type).toBe('password');
  await act(async () => type(address!, 'https://op.example'));
  await act(async () => button(m.connect)!.click());
  expect(app.connect).toHaveBeenLastCalledWith('https://op.example', null);
  expect(host.querySelector('.hint--error')!.textContent).toBe('wrong token');

  app.connect.mockResolvedValueOnce({ ...(app.state as WorkState), address: 'https://op.example', spare: false });
  await act(async () => type(token!, ' secret '));
  await act(async () => button(m.connect)!.click());
  expect(app.connect).toHaveBeenLastCalledWith('https://op.example', 'secret');
  expect(address!.isConnected).toBe(false);
  expect(host.querySelector('.work-setup__text strong')!.textContent).toBe('op.example');
});

test('everything is deleted only after a second click', async () => {
  app.state = { ...fresh, options: { ...options, on: true }, address: 'https://op.example' };
  app.forget.mockResolvedValueOnce(fresh);
  await show();
  await act(async () => button(m.forget)!.click());
  expect(app.forget).not.toHaveBeenCalled();
  await act(async () => button(m.forgetAsk)!.click());
  expect(app.forget).toHaveBeenCalledOnce();
  expect(host.querySelector(`[aria-label="${m.address}"]`)).not.toBeNull();
});

test('the tasks come and go on the strip without changing the rest', async () => {
  app.state = { ...fresh, options: { ...options, on: true }, address: 'https://op.example' };
  const box = () => host.querySelectorAll<HTMLInputElement>('.checkbox')[1]!;
  await show(settings(false, ['cpu', 'claude']));
  await act(async () => box().click());
  expect(onChange).toHaveBeenLastCalledWith({ vitalsItems: ['cpu', 'claude', 'work'] });
  await show(settings(false, ['cpu', 'claude', 'work']));
  expect(box().checked, 'also while the rest is off').toBe(true);
  await act(async () => box().click());
  expect(onChange).toHaveBeenLastCalledWith({ vitalsItems: ['cpu', 'claude'] });

  // Turned off, they can still be taken off the strip, but not put there.
  app.state = fresh;
  await act(async () => root.unmount());
  root = createRoot(host);
  await show(settings(true, ['cpu', 'work']));
  expect(box().disabled).toBe(false);
  await act(async () => box().click());
  expect(onChange).toHaveBeenLastCalledWith({ vitalsItems: ['cpu'] });
  await show(settings(true, ['cpu']));
  expect(box().disabled).toBe(true);
});

test('minutes are taken when they are typed in full, and stay within the limits', async () => {
  app.state = { ...fresh, options: { ...options, on: true }, address: 'https://op.example' };
  await show();
  const minutes = () => host.querySelector<HTMLInputElement>('.input--number')!;
  await act(async () => type(minutes(), '900'));
  expect(app.setOptions).not.toHaveBeenCalled();
  await act(async () => minutes().dispatchEvent(new FocusEvent('focusout', { bubbles: true })));
  expect(app.setOptions).toHaveBeenCalledWith({ ...options, on: true, minutes: 240 });
  app.setOptions.mockClear();
  await act(async () => type(minutes(), ''));
  await act(async () => minutes().dispatchEvent(new FocusEvent('focusout', { bubbles: true })));
  expect(app.setOptions).not.toHaveBeenCalled();
  expect(minutes().value).toBe('240');
});

test('the letters in front of a number are saved when the field is left', async () => {
  app.state = { ...fresh, options: { ...options, on: true }, address: 'https://op.example' };
  await show();
  const field = () => host.querySelector<HTMLInputElement>('.input--prefix')!;
  await act(async () => type(field(), ' ABC- '));
  expect(host.textContent).toContain('ABC-1234');
  expect(app.setOptions).not.toHaveBeenCalled();
  await act(async () => field().dispatchEvent(new FocusEvent('focusout', { bubbles: true })));
  expect(app.setOptions).toHaveBeenCalledWith({ ...options, on: true, prefix: 'ABC-' });
});
