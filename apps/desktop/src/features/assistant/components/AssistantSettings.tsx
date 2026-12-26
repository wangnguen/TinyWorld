import { useEffect, useState } from 'react';

import { errorMessage, type OpenMode, type Settings } from '@tinyworld/core';

import { Fold } from '@/components/ui/Fold';
import { TaskIcon } from '@/components/ui/icons';
import { Toggle } from '@/components/ui/Toggle';
import { useMessages } from '@/shared/i18n';

import { assistantApi } from '../api';
import { ShortcutField } from './ShortcutField';

const OPEN_MODES: OpenMode[] = ['fast', 'walk'];

/** Tasks for a pet: turns on their tab in the chat window, with its shortcut and the way pages and apps are opened. */
export function AssistantSettings({
  settings,
  onChange,
}: {
  settings: Settings;
  onChange: (patch: Partial<Settings>) => void;
}) {
  const m = useMessages();
  const [taken, setTaken] = useState(false);
  const setQuickKey = (quickKey: string | null) => onChange({ quickKey });
  // The overlay tries the shortcut as it saves the settings, so ask again with every saved copy.
  useEffect(() => {
    let alive = true;
    assistantApi
      .quickKeyTaken()
      .then((next) => {
        if (alive) setTaken(next);
      })
      .catch((e: unknown) => console.warn('Could not check the shortcut:', errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [settings]);
  return (
    <section className="field">
      <h2 className="field__label">
        <TaskIcon />
        {m.assistant.title}
      </h2>
      <div className="toggles">
        <Toggle
          label={m.assistant.toggle}
          hint={m.assistant.hint}
          checked={settings.assistant}
          onChange={(assistant) => onChange({ assistant })}
        />
      </div>
      <Fold open={settings.assistant}>
        <div className="sub-field">
          <ShortcutField value={settings.quickKey} taken={taken} onChange={setQuickKey} />
        </div>
        <div className="sub-field">
          <p className="hint">{m.assistant.openModeHint}</p>
          <div className="choices choices--compact" role="radiogroup" aria-label={m.assistant.openMode}>
            {OPEN_MODES.map((mode) => (
              <button
                key={mode}
                type="button"
                role="radio"
                aria-checked={settings.openMode === mode}
                className={settings.openMode === mode ? 'choice choice--active' : 'choice'}
                onClick={() => onChange({ openMode: mode })}
              >
                {m.assistant.openModes[mode]}
              </button>
            ))}
          </div>
        </div>
      </Fold>
    </section>
  );
}
