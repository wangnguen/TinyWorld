import { expect, test } from 'vitest';

import { dueDay, moment } from './days';

const now = new Date(2027, 0, 5, 9, 30);

test('a moment has its day unless that is today', () => {
  expect(moment(new Date(2027, 0, 5, 8, 5), 'vi', now)).toBe('08:05');
  expect(moment(new Date(2027, 0, 4, 18, 0), 'vi', now)).toBe('04/01 18:00');
  expect(moment(new Date(2026, 11, 31, 18, 0), 'en', now)).toBe('12/31/2026 18:00');
});

test('a task is due before, on or after today', () => {
  expect(dueDay('2027-01-04', 'vi', now)).toEqual({ day: '04/01', when: 'past' });
  expect(dueDay('2027-01-05', 'vi', now)).toEqual({ day: '05/01', when: 'today' });
  expect(dueDay('2028-02-01', 'en', now)).toEqual({ day: '02/01/2028', when: 'later' });
});
