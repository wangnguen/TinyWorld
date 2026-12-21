import { EVENTS, type FishBook, type LookKind, type PondSchedule, type TackleState } from '@tinyworld/core';

import { call, listen } from '@/shared/tauri';

export const fishingApi = {
  /** Recorded catches by species. */
  fishbook: () => call<FishBook>('fishbook'),
  /** Basket, coin balance and shop inventory. */
  tackle: () => call<TackleState>('tackle'),
  /** Sell basket positions, or pass null to sell everything. */
  sellFish: (keys: number[]) => call<TackleState>('sell_fish', { keys }),
  /** Buy and equip an item. Fails if the balance is insufficient. */
  buyLook: (kind: LookKind, id: string) => call<TackleState>('buy_look', { kind, id }),
  /** Equip an owned rod or pond. */
  equipLook: (kind: LookKind, id: string) => call<TackleState>('equip_look', { kind, id }),
  /** Preview even unowned items for 40 seconds. Requires fishing. */
  previewLook: (kind: LookKind, id: string) => call<void>('preview_look', { kind, id }),
  /** Pond mutation schedule. */
  pondSchedule: () => call<PondSchedule>('pond_schedule'),
  /** A pet caught another fish. */
  onFishbookChanged: (callback: (book: FishBook) => void) =>
    listen<FishBook>(EVENTS.fishbookChanged, (event) => callback(event.payload)),
  /** The basket or balance changed. */
  onTackleChanged: (callback: (state: TackleState) => void) =>
    listen<TackleState>(EVENTS.tackleChanged, (event) => callback(event.payload)),
};
