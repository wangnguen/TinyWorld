import type { WorkLabel } from '@tinyworld/core';

/** A priority or a status with its color on the server. */
export function Mark({ label }: { label: WorkLabel }) {
  if (!label.name) return null;
  return (
    <span className="work-mark">
      <i style={{ background: label.color ?? 'var(--muted)' }} />
      {label.name}
    </span>
  );
}
