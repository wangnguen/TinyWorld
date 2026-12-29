import { useEffect, useRef } from 'react';

import type { Settings, VitalsItem } from '@tinyworld/core';

import { Fold } from '@/components/ui/Fold';
import { ChipIcon } from '@/components/ui/icons';
import { Toggle } from '@/components/ui/Toggle';
import { useMessages } from '@/shared/i18n';

const ITEMS: VitalsItem[] = [
  'cpu',
  'ram',
  'gpu',
  'heat',
  'vram',
  'fps',
  'network',
  'claude',
  'codex',
  'antigravity',
  'work',
];
const LAYOUTS = ['line', 'column'] as const;
const PLACES = ['taskbar', 'topLeft', 'topRight', 'bottomLeft', 'bottomRight'] as const;
const BACKS = ['clear', 'soft', 'solid'] as const;

/** Turns on the strip with the load of the computer and the limits of the AI tools, and sets what it shows. */
export function VitalsSettings({
  settings,
  onChange,
  calls = 0,
}: {
  settings: Settings;
  onChange: (patch: Partial<Settings>) => void;
  /** How often this section was asked for: it scrolls into view each time. */
  calls?: number;
}) {
  const m = useMessages().vitals;
  const section = useRef<HTMLElement>(null);
  useEffect(() => {
    if (calls > 0) section.current?.scrollIntoView({ block: 'start' });
  }, [calls]);
  const { vitals, vitalsItems: items } = settings;
  // They stand on the strip also when the rest is off, so its look still matters.
  const tasks = items.includes('work');
  // The strip has its own look there.
  const onTaskbar = settings.vitalsPlace === 'taskbar';
  return (
    <section ref={section} className="field">
      <h2 className="field__label">
        <ChipIcon />
        {m.title}
      </h2>
      <div className="toggles">
        <Toggle label={m.toggle} hint={m.hint} checked={vitals} onChange={(vitals) => onChange({ vitals })} />
      </div>
      <Fold open={vitals || tasks}>
        <div className="sub-field">
          <div className="vitals-look">
            <span>{m.show}</span>
            <div className="segments" role="group" aria-label={m.show}>
              {ITEMS.map((item) => {
                const on = items.includes(item);
                return (
                  <button
                    key={item}
                    type="button"
                    aria-pressed={on}
                    className={on ? 'segment segment--active' : 'segment'}
                    // Turned on, the strip has something else than the tasks too.
                    disabled={item !== 'work' && (!vitals || (on && items.length === (tasks ? 2 : 1)))}
                    onClick={() =>
                      onChange({ vitalsItems: ITEMS.filter((other) => items.includes(other) !== (other === item)) })
                    }
                  >
                    {m.items[item]}
                  </button>
                );
              })}
            </div>
            <Choice
              label={m.place}
              ids={PLACES}
              names={m.places}
              value={settings.vitalsPlace}
              onChange={(vitalsPlace) => onChange({ vitalsPlace })}
            />
            <Choice
              label={m.layout}
              ids={LAYOUTS}
              names={m.layouts}
              value={settings.vitalsLayout}
              disabled={onTaskbar}
              onChange={(vitalsLayout) => onChange({ vitalsLayout })}
            />
            <Choice
              label={m.back}
              ids={BACKS}
              names={m.backs}
              value={settings.vitalsBack}
              disabled={onTaskbar}
              onChange={(vitalsBack) => onChange({ vitalsBack })}
            />
          </div>
        </div>
      </Fold>
    </section>
  );
}

function Choice<T extends string>({
  label,
  ids,
  names,
  value,
  disabled = false,
  onChange,
}: {
  label: string;
  ids: readonly T[];
  names: Record<T, string>;
  /** May be none of `ids`, such as a place the user dragged the strip to. */
  value: string;
  disabled?: boolean;
  onChange: (id: T) => void;
}) {
  return (
    <>
      <span>{label}</span>
      <div className={disabled ? 'segments segments--off' : 'segments'} role="radiogroup" aria-label={label}>
        {ids.map((id) => (
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={value === id}
            disabled={disabled}
            className={value === id ? 'segment segment--active' : 'segment'}
            onClick={() => onChange(id)}
          >
            {names[id]}
          </button>
        ))}
      </div>
    </>
  );
}
