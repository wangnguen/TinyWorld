import { expect, test } from 'vitest';

import { messages } from '@tinyworld/core';

import { typedValue, wheelRows } from '@/shared/input/numbers';

import { clockText, firstClock, nearest, nextRing, ringText, wrap } from './reminder';

const at = (hour: number, minute: number, second = 0) => new Date(2026, 11, 23, hour, minute, second);

test('the form starts a few minutes ahead on a round time', () => {
  expect(clockText(firstClock(at(9, 2)))).toBe('09:10');
  expect(clockText(firstClock(at(9, 5)))).toBe('09:10');
  expect(clockText(firstClock(at(23, 56)))).toBe('00:05');
  expect(clockText(firstClock(at(9, 53)))).toBe('10:00');
});

test('the wheel rolls endlessly and takes the short way', () => {
  expect([wrap(24, 24), wrap(-1, 24), wrap(61, 60)]).toEqual([0, 23, 1]);
  expect(nearest(23, 1, 24)).toBe(25);
  expect(nearest(0, 23, 24)).toBe(-1);
  expect(nearest(50, 30, 60)).toBe(30);
  expect(nearest(17, 17, 24)).toBe(17);
});

test('one wheel notch is one row whatever the Windows scroll setting', () => {
  expect(wheelRows({ deltaY: 100, wheelDeltaY: -120 })).toBe(1);
  expect(wheelRows({ deltaY: 200, wheelDeltaY: -120 })).toBe(1);
  expect(wheelRows({ deltaY: -200, wheelDeltaY: 120 })).toBe(-1);
  expect(wheelRows({ deltaY: 25, wheelDeltaY: -30 })).toBe(0.25);
  expect(wheelRows({ deltaY: -100 })).toBe(-1);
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
