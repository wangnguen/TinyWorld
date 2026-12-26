import { expect, test } from 'vitest';

import { settle } from './settle';

test('keeps what did not change', () => {
  const current = { size: 1, city: { name: 'Huế' }, items: ['cpu'] };
  expect(settle(current, structuredClone(current))).toBe(current);
  const next = settle(current, { size: 2, city: { name: 'Huế' }, items: ['cpu', 'ram'] });
  expect(next).toEqual({ size: 2, city: { name: 'Huế' }, items: ['cpu', 'ram'] });
  expect(next.city).toBe(current.city);
  expect(settle(null, current)).toBe(current);
  // A value that is gone is a change too.
  expect(settle<object>(current, { size: 1, city: { name: 'Huế' } })).toEqual({ size: 1, city: { name: 'Huế' } });
});
