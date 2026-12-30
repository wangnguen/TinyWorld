// @vitest-environment happy-dom
import { act, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';

import { fill, messages, type WorkPhone, type WorkState } from '@tinyworld/core';

import { LangContext } from '@/shared/i18n';

import { PhoneSettings } from './PhoneSettings';

const m = messages('en').phone;
const none: WorkPhone = { bot: '', code: null, paired: false, problem: null };
const waiting: WorkPhone = { ...none, bot: 'my_bot', code: '012345' };
const paired: WorkPhone = { ...none, bot: 'my_bot', paired: true };
const app = vi.hoisted(() => ({
  connectPhone: vi.fn(),
  newPhoneCode: vi.fn(),
  tryPhone: vi.fn(),
  forgetPhone: vi.fn(),
  openLink: vi.fn(async () => {}),
}));
vi.mock('../api', () => ({ workApi: app }));
vi.mock('@/shared/settings/api', () => ({ settingsApi: { openLink: app.openLink } }));

const host = document.createElement('div');
let root: ReturnType<typeof createRoot>;
const of = (phone: WorkPhone) => ({ phone }) as WorkState;
const button = (label: string) => [...host.querySelectorAll('button')].find((b) => b.textContent.startsWith(label))!;
const type = (input: HTMLInputElement, value: string) => {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
  input.dispatchEvent(new Event('input', { bubbles: true }));
};
function Card({ phone, disabled }: { phone: WorkPhone; disabled: boolean }) {
  const [state, setState] = useState(of(phone));
  return <PhoneSettings state={state} disabled={disabled} onState={setState} />;
}
const show = (phone: WorkPhone, disabled = false) =>
  act(async () =>
    root.render(
      <LangContext.Provider value="en">
        <Card phone={phone} disabled={disabled} />
      </LangContext.Provider>,
    ),
  );

beforeEach(() => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  document.body.append(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

test('a bot is connected with its token and a password, and then shows the code', async () => {
  await show(none);
  const fold = () => host.querySelector('.fold')!;
  expect(fold().className).not.toContain('fold--open');
  await act(async () => button(m.setup).click());
  expect(fold().className).toContain('fold--open');
  const [token, password] = [...host.querySelectorAll('input')];
  expect([token!.type, password!.type]).toEqual(['password', 'text']);
  await act(async () => type(token!, ' 12:abc '));
  expect(button(m.connect).disabled).toBe(true);
  await act(async () => type(password!, 'mot cau de nho 7'));

  app.connectPhone.mockRejectedValueOnce({ code: 'PHONE_TOKEN', message: 'wrong token' });
  await act(async () => button(m.connect).click());
  expect(app.connectPhone).toHaveBeenLastCalledWith('12:abc', 'mot cau de nho 7');
  expect(host.querySelector('.hint--error')!.textContent).toBe('wrong token');
  expect(password!.value, 'what was typed stays').toBe('mot cau de nho 7');

  app.connectPhone.mockResolvedValueOnce(of(waiting));
  await act(async () => button(m.connect).click());
  expect(host.querySelector('.work-phone__code')!.textContent).toBe('012345');
  expect(host.textContent).toContain(fill(m.find, { bot: 'my_bot' }));
  expect(host.querySelector('input')).toBeNull();
  expect(button(m.newCode).disabled).toBe(true);
  await act(async () => button(m.openBot).click());
  expect(app.openLink).toHaveBeenCalledWith('https://t.me/my_bot');
});

test('a code that is too old makes room for a new one', async () => {
  await show({ ...waiting, code: null });
  expect(host.textContent).toContain(m.codeOld);
  app.newPhoneCode.mockResolvedValueOnce(of(waiting));
  await act(async () => button(m.newCode).click());
  expect(host.querySelector('.work-phone__code')!.textContent).toBe('012345');
});

test('a paired phone gets a test, and is let go only after a second click', async () => {
  await show({ ...paired, problem: 'no network' });
  expect(host.querySelector('.hint--error')!.textContent).toBe('no network');
  app.tryPhone.mockResolvedValueOnce(undefined);
  await act(async () => button(m.test).click());
  expect(app.tryPhone).toHaveBeenCalledOnce();
  expect(button(m.tested)).toBeTruthy();
  app.forgetPhone.mockResolvedValueOnce(of(none));
  await act(async () => button(m.forget).click());
  expect(app.forgetPhone).not.toHaveBeenCalled();
  await act(async () => button(m.forgetAsk).click());
  expect(app.forgetPhone).toHaveBeenCalledOnce();
  expect(button(m.setup)).toBeTruthy();
});

test('without tasks there is nothing to connect, but a bot can still be let go', async () => {
  await show(none, true);
  expect(button(m.setup).disabled).toBe(true);
  await act(async () => root.unmount());
  root = createRoot(host);
  await show(paired, true);
  expect(button(m.test).disabled).toBe(true);
  expect(button(m.forget).disabled).toBe(false);
});
