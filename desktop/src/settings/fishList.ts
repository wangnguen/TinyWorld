import { useEffect, useRef } from 'react';

import type { Messages } from '@tinyworld/core';

export const nameOf = (m: Messages, id: string) => m.fish.names[id as keyof Messages['fish']['names']] ?? id;
/**
 * Danh sách luôn cao bằng một trang đầy (thanh trang không nhảy), nên sang trang ít con hay lọc ra ít con thì chỗ
 * đang xem chỉ còn khoảng trống. `key` đổi mà đầu danh sách đã cuộn khuất phía trên thì cuộn lên tới đầu danh sách.
 */
export function useRevealTop<T extends HTMLElement>(key: string | number) {
  const ref = useRef<T>(null);
  const last = useRef(key);
  useEffect(() => {
    if (last.current === key) {
      return;
    }
    last.current = key;
    const list = ref.current;
    let scroller = list?.parentElement ?? null;
    while (scroller && !/(auto|scroll)/.test(getComputedStyle(scroller).overflowY)) {
      scroller = scroller.parentElement;
    }
    if (!list || !scroller) {
      return;
    }
    const above = list.getBoundingClientRect().top - scroller.getBoundingClientRect().top - REVEAL_MARGIN;
    if (above < 0) {
      const smooth = !matchMedia('(prefers-reduced-motion: reduce)').matches;
      scroller.scrollBy({ top: above, behavior: smooth ? 'smooth' : 'auto' });
    }
  }, [key]);
  return ref;
}

/** Chừa chút khoảng phía trên đầu danh sách khi cuộn lên (px). */
const REVEAL_MARGIN = 12;
