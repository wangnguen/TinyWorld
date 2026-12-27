import { expect, test } from 'vitest';

import { messages, TASK_COMMANDS } from '@tinyworld/core';

import { asksReminder, completion, recentRow, taskRows, type RowContext } from './taskRows';

const context: RowContext = {
  lang: 'vi',
  name: 'Boggo',
  m: messages('vi'),
  targets: { apps: ['Zalo', 'Visual Studio Code', 'Google Chrome'], sites: ['YouTube', 'Google'], ready: true },
  understood: false,
};
const runs = (input: string, understood = false) =>
  taskRows(input, { ...context, understood }).map((row) => row.run ?? row.fill);

test('names need no command', () => {
  expect(runs('zal')).toEqual(['/app Zalo', '/gg zal', '/yt zal']);
  expect(runs('mở zalo', true)[0]).toBe('/app Zalo');
  expect(runs('studio')[0]).toBe('/app Visual Studio Code');
  expect(runs('am luong')[0]).toBe('/amluong');
});

test('other text goes to the pet, else it is searched on the web', () => {
  expect(runs('giá vàng')).toEqual(['/gg giá vàng', '/yt giá vàng']);
  expect(runs('tăng âm lượng', true)[0]).toBe('tăng âm lượng');
  expect(runs('github.com')[0]).toBe('/web github.com');
});

test('a result comes first unless the text can be a year, a date or a telephone number', () => {
  const copies = (input: string) => taskRows(input, context).map((row) => row.copy ?? row.run);
  expect(copies('15% * 230')).toEqual(['34,5', '/gg 15% * 230', '/yt 15% * 230']);
  expect(copies('30/4')).toEqual(['/gg 30/4', '/yt 30/4', '7,5']);
});

test('a command name works without the slash', () => {
  expect(runs('yt lofi')).toEqual(['/yt lofi', '/gg yt lofi']);
  expect(runs('/yt lofi')).toEqual(['/yt lofi']);
  expect(runs('/app chro')).toEqual(['/app Google Chrome']);
});

test('a slash lists every command and keys stay unique', () => {
  expect(taskRows('/', context)).toHaveLength(TASK_COMMANDS.length);
  for (const input of ['/', 'g', 'google', 'yt a', 'app zalo', 'mở google']) {
    const keys = taskRows(input, { ...context, understood: true }).map((row) => row.key);
    expect(new Set(keys).size, input).toBe(keys.length);
  }
});

test('the reminder command opens its form', () => {
  expect(taskRows('/hen', context)[0]).toMatchObject({ fill: '/hen ' });
  expect(asksReminder('/hen ')).toBe(true);
  expect(asksReminder('/remind  ')).toBe(true);
  for (const input of ['/hen', '/hen 17:30', '/yt ', 'hen ']) expect(asksReminder(input), input).toBe(false);
  expect(runs('/hen ')).toEqual(['/hen']);
  expect(runs('/hen 17:30 họp')).toEqual(['/hen 17:30 họp']);
});

test('Tab finishes the name being typed', () => {
  const tab = (input: string) => completion(taskRows(input, context)[0], input, context);
  expect(tab('/y')).toBe('/yt ');
  expect(tab('/we')).toBe('/web ');
  expect(tab('we')).toBe('web ');
  expect(tab('za')).toBe('Zalo');
  expect(tab('/za')).toBe('/app Zalo');
  expect(tab('/app chro')).toBe('/app Google Chrome');
  expect(tab('/chu')).toBe('/chup');
  // The reminder form opens only with the slash.
  expect(tab('he')).toBe('/hen ');
  // Other text is left alone.
  for (const input of ['giá vàng', 'yt lofi', '/yt lofi', 'github.com', '/khongco'])
    expect(tab(input), input).toBeNull();
  // Enter then runs what the first row said, and one more Tab changes nothing.
  for (const input of ['/y', 'we', 'za', 'studio', '/chu', 'am luong']) {
    const text = tab(input) ?? '';
    expect(taskRows(text, context)[0]?.key, input).toBe(taskRows(input, context)[0]?.key);
    expect(tab(text), text).toBeNull();
  }
});

test('recent tasks read like their target', () => {
  expect(recentRow('/app Zalo', context.m)).toMatchObject({ label: 'Zalo', detail: 'Ứng dụng', run: '/app Zalo' });
  expect(recentRow('/chup', context.m).label).toBe(context.m.tasks.commands.screenshot.title);
  expect(recentRow('mở zalo', context.m)).toMatchObject({ label: 'mở zalo', detail: '' });
});
