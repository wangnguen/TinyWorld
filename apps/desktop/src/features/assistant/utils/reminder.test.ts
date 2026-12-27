import { expect, test } from 'vitest';

import { messages } from '@tinyworld/core';

import { typedValue, wheelRows } from '@/shared/input/numbers';

import { clockText, daysLabel, firstClock, nearest, nextRing, reminderText, ringText, wrap } from './reminder';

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

const MON_FRI = 0b0011111;

test('repeated days have the names that the reminder command reads', () => {
  // The same examples are in alarm_days.rs.
  const both = (days: number) => [daysLabel(days, messages('vi')), daysLabel(days, messages('en'))];
  expect(both(0b1111111)).toEqual(['mỗi ngày', 'every day']);
  expect(both(MON_FRI)).toEqual(['T2–T6', 'Mon–Fri']);
  expect(both(0b1100000)).toEqual(['T7, CN', 'Sat, Sun']);
  expect(both(0b1010111)).toEqual(['T2–T4, T6, CN', 'Mon–Wed, Fri, Sun']);
  expect(both(0b0010000)).toEqual(['T6 hằng tuần', 'every Fri']);
});

test('a repeating reminder shows its next day', () => {
  // The test day is a Wednesday.
  const nine = { hour: 9, minute: 0 };
  expect(nextRing(nine, at(8, 0), MON_FRI).getDate()).toBe(23);
  expect(nextRing(nine, at(9, 0), MON_FRI).getDate()).toBe(24);
  expect(nextRing(nine, at(9, 0), 0b0000100).getDate()).toBe(30);
  const text = (days: number) => ringText(nine, at(10, 0), messages('vi'), days);
  expect(text(MON_FRI)).toBe('09:00 T2–T6, lần tới còn 23 giờ');
  expect(text(0b0100000)).toBe('09:00 T7 hằng tuần, lần tới còn 2 ngày 23 giờ');
  expect(text(0b0000100)).toBe('09:00 T4 hằng tuần, lần tới còn 6 ngày 23 giờ');
});

test('the note is never read as the days', () => {
  const text = (days: number, note: string) => reminderText({ hour: 9, minute: 0 }, days, note, messages('vi'));
  expect(text(0, ' họp ')).toBe('09:00 họp');
  expect(text(0, '')).toBe('09:00');
  expect(text(MON_FRI, '')).toBe('09:00 T2–T6');
  expect(text(MON_FRI, 'họp daily')).toBe('09:00 T2–T6: họp daily');
  expect(text(0b1111111, 'một viên thuốc')).toBe('09:00 mỗi ngày: một viên thuốc');
  expect(text(0, 'tối nay họp')).toBe('09:00 : tối nay họp');
  for (const note of [
    'nữa rồi',
    'mai mối',
    'pm báo cáo',
    'a.m. run',
    'next week plan',
    'tomorrow plan',
    'hôm nay ăn gì',
  ])
    expect(text(0, note)).toBe(`09:00 : ${note}`);
  expect(text(0, 'amen')).toBe('09:00 amen');
  expect(text(0, 'thứ 6 nộp bài')).toBe('09:00 : thứ 6 nộp bài');
  expect(text(0b0000101, '- 6 viên thuốc')).toBe('09:00 T2, T4: - 6 viên thuốc');
  expect(text(MON_FRI, 'T7 đi chơi')).toBe('09:00 T2–T6: T7 đi chơi');
  expect(text(0, 'tuần báo')).toBe('09:00 tuần báo');
});

test('a time that has passed rings tomorrow', () => {
  expect(nextRing({ hour: 17, minute: 30 }, at(10, 0)).getDate()).toBe(23);
  expect(nextRing({ hour: 10, minute: 0 }, at(10, 0)).getDate()).toBe(24);
  const text = (hour: number, minute: number, now: Date) => ringText({ hour, minute }, now, messages('vi'));
  expect(text(17, 30, at(15, 25))).toBe('Sẽ nhắc lúc 17:30 hôm nay, còn 2 giờ 5 phút');
  expect(text(15, 30, at(15, 25, 30))).toBe('Sẽ nhắc lúc 15:30 hôm nay, còn 5 phút');
  expect(text(7, 25, at(15, 25))).toBe('Sẽ nhắc lúc 07:25 ngày mai, còn 16 giờ');
});

test('an hour that summer time skips today is there tomorrow', () => {
  // The hour of 2 o'clock is missing on March 14, 2027 in New York. Elsewhere the test only checks the clock.
  const ring = nextRing({ hour: 2, minute: 30 }, new Date(2027, 2, 14, 12, 0));
  expect([ring.getDate(), ring.getHours(), ring.getMinutes()]).toEqual([15, 2, 30]);
});
