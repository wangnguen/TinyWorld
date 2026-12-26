import { useEffect, useRef, type ReactNode } from 'react';

/**
 * The part of a window that scrolls. When its content gets shorter, the page keeps its height as far down as it is in
 * view, so that the view does not jump. Scrolling up gives the empty room back. `footer` stays at the bottom.
 */
export function SteadyPage({ children, footer }: { children: ReactNode; footer: ReactNode }) {
  const view = useRef<HTMLElement>(null);
  const page = useRef<HTMLDivElement>(null);
  const rest = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const [scroller, column, empty] = [view.current, page.current, rest.current];
    if (!scroller || !column || !empty) return;
    const hold = () => {
      column.style.minHeight = `${scroller.scrollTop + scroller.clientHeight}px`;
    };
    // Little is left of a long list: rather move than show a page that is mostly empty.
    const settle = () => {
      const spare = empty.offsetHeight - scroller.clientHeight / 2;
      if (spare > 0 && scroller.scrollTop > 0) {
        column.style.minHeight = `${Math.max(scroller.clientHeight, column.offsetHeight - spare)}px`;
      }
    };
    hold();
    scroller.addEventListener('scroll', hold, { passive: true });
    const resized = new ResizeObserver(hold);
    resized.observe(scroller);
    const emptied = new ResizeObserver(settle);
    emptied.observe(empty);
    return () => {
      scroller.removeEventListener('scroll', hold);
      resized.disconnect();
      emptied.disconnect();
    };
  }, []);

  return (
    <main ref={view} className="page-view">
      <div ref={page} className="page">
        {children}
        <div ref={rest} className="page__rest" />
        {footer}
      </div>
    </main>
  );
}
