import type { ReactNode } from 'react';

/** Content that slides open and closed, so that what stands below glides instead of jumping. */
export function Fold({ open, children }: { open: boolean; children: ReactNode }) {
  return (
    <div className={open ? 'fold fold--open' : 'fold'} inert={!open}>
      <div className="fold__content">{children}</div>
    </div>
  );
}
