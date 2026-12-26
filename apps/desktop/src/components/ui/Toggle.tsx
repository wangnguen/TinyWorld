import type { ReactNode } from 'react';

import { Fold } from './Fold';

/** One switch of a `.toggles` block: its name, a line about it, and more controls that open below it. */
export function Toggle({
  label,
  hint,
  checked,
  disabled = false,
  onChange,
  children,
}: {
  label: string;
  hint: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
  /** More controls, such as minutes, in sight while the switch is on. */
  children?: ReactNode;
}) {
  return (
    <div className={disabled ? 'toggle toggle--off' : 'toggle'}>
      <label className="toggle__main">
        <input
          className="checkbox"
          type="checkbox"
          checked={checked}
          disabled={disabled}
          onChange={(event) => onChange(event.target.checked)}
        />
        <span className="toggle__text">
          <strong>{label}</strong>
          <small>{hint}</small>
        </span>
      </label>
      {children && (
        <Fold open={checked}>
          <div className="toggle__extra">{children}</div>
        </Fold>
      )}
    </div>
  );
}
