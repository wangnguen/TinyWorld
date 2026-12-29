import { expect, test } from 'vitest';

import { moment } from './days';

const now = new Date(2027, 0, 5, 9, 30);

test('a moment has its day unless that is today', () => {
  expect(moment(new Date(2027, 0, 5, 8, 5), 'vi', now)).toBe('08:05');
  expect(moment(new Date(2027, 0, 4, 18, 0), 'vi', now)).toBe('04/01 18:00');
  expect(moment(new Date(2026, 11, 31, 18, 0), 'en', now)).toBe('12/31/2026 18:00');
});
