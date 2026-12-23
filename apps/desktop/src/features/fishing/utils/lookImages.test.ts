import { expect, test } from 'vitest';

import tackle from '../../../../../../packages/core/src/tackle.json';
import { lookImage } from './lookImages';

test('every rod and pond in the shop has a preview image', () => {
  const names = [...tackle.rods.map((rod) => `rod-${rod.id}`), ...tackle.ponds.map((pond) => `pond-${pond.id}`)];
  expect(names.length).toBeGreaterThan(0);
  expect(names.filter((name) => !lookImage(name))).toEqual([]);
});
