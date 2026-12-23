import { expect, test } from 'vitest';

import { messages } from '@tinyworld/core';

import { clockText, firstClock, nextRing, ringText, stepped, typedValue } from './reminder';

const at = (hour: number, minute: number, second = 0) => new Date(2026, 11, 23, hour, minute, second);

test('the form starts a few minutes ahead on a round time', () => {
  expect(clockText(firstClock(at(9, 2)))).toBe('09:10');
  expect(clockText(firstClock(at(9, 5)))).toBe('09:10');
  expect(clockText(firstClock(at(23, 56)))).toBe('00:05');
  expect(clockText(firstClock(at(9, 53)))).toBe('10:00');
});

test('stepping lands on round values and wraps', () => {
  expect(stepped(12, 1, 5, 59)).toBe(15);
  expect(stepped(12, -1, 5, 59)).toBe(10);
  expect(stepped(55, 1, 5, 59)).toBe(0);
  expect(stepped(0, -1, 5, 59)).toBe(55);
  expect(stepped(23, 1, 1, 23)).toBe(0);
  expect(stepped(0, -1, 1, 23)).toBe(23);
});

test('typing keeps the value in range', () => {
  expect(typedValue('7', 23)).toBe(7);
  expect(typedValue('17', 23)).toBe(17);
  expect(typedValue('179', 23)).toBe(9);
  expect(typedValue('75', 59)).toBe(5);
  expect(typedValue('x', 59)).toBeNull();
});

test('a time that has passed rings tomorrow', () => {
  expect(nextRing({ hour: 17, minute: 30 }, at(10, 0)).getDate()).toBe(23);
  expect(nextRing({ hour: 10, minute: 0 }, at(10, 0)).getDate()).toBe(24);
  const text = (hour: number, minute: number, now: Date) => ringText({ hour, minute }, now, messages('vi'));
  expect(text(17, 30, at(15, 25))).toBe('Sẽ nhắc lúc 17:30 hôm nay, còn 2 giờ 5 phút');
  expect(text(15, 30, at(15, 25, 30))).toBe('Sẽ nhắc lúc 15:30 hôm nay, còn 5 phút');
  expect(text(7, 25, at(15, 25))).toBe('Sẽ nhắc lúc 07:25 ngày mai, còn 16 giờ');
});
