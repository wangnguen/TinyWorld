/** Chỗ pet đứng trên đồi trong `NightScene` (CSS pixel, gốc là góc trên trái của cảnh). */
export const HILL_SPOT = { x: 384, y: 112 };

/** Ngôi sao 5 cánh tâm (cx, cy), bán kính r. */
export function starPath(cx: number, cy: number, r: number): string {
  const points = Array.from({ length: 10 }, (_, i) => {
    const angle = (Math.PI / 5) * i - Math.PI / 2;
    const radius = i % 2 === 0 ? r : r * 0.45;
    return `${(cx + radius * Math.cos(angle)).toFixed(1)},${(cy + radius * Math.sin(angle)).toFixed(1)}`;
  });
  return `M${points.join('L')}Z`;
}
