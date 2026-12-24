import { expect, test } from 'vitest';

import { pointAt, valueAt } from './dial';

const WORK = { min: 10, max: 90, step: 5 };
const ROUNDS = { min: 1, max: 8, step: 1 };

test('the ring starts at the top and goes clockwise', () => {
  expect(valueAt(0, 50, WORK)).toBe(45);
  expect(valueAt(-50, 0.1, ROUNDS)).toBe(6);
  expect(valueAt(50, 0, ROUNDS)).toBe(2);
});

test('dragging stays in range and moves in steps', () => {
  expect(valueAt(5, -50, WORK)).toBe(10);
  const { x, y } = pointAt(26 / 90, 40);
  expect(valueAt(x, y, WORK, 30)).toBe(25);
});

test('the knob stops at the top instead of jumping to the other end', () => {
  expect(valueAt(5, -50, WORK, 85)).toBe(90);
  expect(valueAt(-5, -50, WORK, 10)).toBe(10);
  // A press on the ring goes there directly.
  expect(valueAt(-5, -50, WORK)).toBe(90);
});

test('the knob lies where the pointer has to be for its value', () => {
  for (let value = 10; value < 90; value += 5) {
    const { x, y } = pointAt(value / 90, 74);
    expect(valueAt(x, y, WORK, value)).toBe(value);
  }
});
