import { useEffect, useRef, useState } from 'react';

import type { Settings } from '@tinyworld/core';

import { OpenBoxIcon } from '@/components/ui/icons';
import { Toggle } from '@/components/ui/Toggle';
import { useMessages } from '@/shared/i18n';

/** Like `STAMP_MAX_LEN` in crates/core/src/settings.rs. */
const STAMP_MAX = 60;

/** Files dropped on a pet, and the words it stamps on pictures. `calls` goes up when a pet asks for those words. */
export function FilesSettings({
  settings,
  onChange,
  calls,
}: {
  settings: Settings;
  onChange: (patch: Partial<Settings>) => void;
  calls: number;
}) {
  const m = useMessages().files;
  // Typed here first: letters with accents are put together while typing, and an answer from the app must not get in
  // between.
  const [stamp, setStamp] = useState(settings.stamp);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!calls) return;
    field.current?.scrollIntoView({ block: 'center' });
    field.current?.focus({ preventScroll: true });
  }, [calls]);
  return (
    <section className="field">
      <h2 className="field__label">
        <OpenBoxIcon />
        {m.title}
      </h2>
      <div className="toggles">
        <Toggle
          label={m.toggle}
          hint={m.toggleHint}
          checked={settings.fileDrop}
          onChange={(fileDrop) => onChange({ fileDrop })}
        >
          <label className="stamp-field">
            <span>{m.stampLabel}</span>
            <input
              ref={field}
              className="input"
              value={stamp}
              maxLength={STAMP_MAX}
              placeholder={m.stampPlaceholder}
              onChange={(event) => {
                setStamp(event.target.value);
                onChange({ stamp: event.target.value });
              }}
            />
          </label>
        </Toggle>
      </div>
    </section>
  );
}
