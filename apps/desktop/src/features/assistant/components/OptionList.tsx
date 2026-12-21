import { type TaskOption } from '@tinyworld/core';

/** Show times, reminders, countdowns and cancel buttons in a table. Hide cancelled rows. */
export function OptionList({
  options,
  used,
  disabled,
  cancelLabel,
  onPick,
}: {
  options: TaskOption[];
  used: string[];
  disabled: boolean;
  cancelLabel: string;
  onPick: (option: TaskOption, rows: TaskOption[]) => void;
}) {
  const all = options.filter((o) => o.clock);
  const rows = all.filter((r) => !used.includes(r.command));
  // Only offer bulk cancellation for multiple reminders. Always show unrelated actions.
  const others = options.filter((o) => !o.clock && !used.includes(o.command) && (all.length === 0 || rows.length > 1));
  if (rows.length === 0 && others.length === 0) return null;
  return (
    <div className="options">
      {rows.length > 0 && (
        <ul className="alarms">
          {rows.map((row) => {
            return (
              <li key={row.command} className="alarm">
                <span className="alarm__clock">{row.clock}</span>
                <span className="alarm__body">
                  <span className="alarm__text" title={row.label}>
                    {row.label}
                  </span>
                  {row.detail && <span className="alarm__left">{row.detail}</span>}
                </span>
                <button
                  type="button"
                  className="alarm__x"
                  disabled={disabled}
                  title={`${cancelLabel}: ${row.clock} · ${row.label}`}
                  aria-label={`${cancelLabel}: ${row.clock} · ${row.label}`}
                  onClick={() => onPick(row, all)}
                >
                  <svg viewBox="0 0 10 10" aria-hidden="true">
                    <path d="M2 2l6 6M8 2l-6 6" />
                  </svg>
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {others.length > 0 && (
        <div className="tasks__suggest">
          {others.map((option) => (
            <button
              key={option.command}
              type="button"
              className="chip chip--small"
              disabled={disabled}
              onClick={() => onPick(option, all)}
            >
              {option.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
