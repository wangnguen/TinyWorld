import { useEffect, useState } from 'react';

import type { Settings } from '@tinyworld/core';

import { Fold } from '@/components/ui/Fold';
import { BellIcon } from '@/components/ui/icons';
import { Toggle } from '@/components/ui/Toggle';
import { useMessages } from '@/shared/i18n';

import { aiNewsApi, type AiTools } from '../api';
import { lastTools, rememberTools } from '../utils/lastTools';

/** What a pet tells about Claude Code and Codex: done, waiting for the user, almost out of a limit. */
export function AiNewsSettings({
  settings,
  onChange,
}: {
  settings: Settings;
  onChange: (patch: Partial<Settings>) => void;
}) {
  const m = useMessages().aiNews;
  const { aiNews, aiLimitNews } = settings;
  // What was found last time, so that nothing moves when the answer comes.
  const [tools, setTools] = useState<AiTools>(lastTools);
  useEffect(() => {
    let gone = false;
    // The change itself was sent before this, and the app answers in turn.
    aiNewsApi.tools().then(
      (found) => {
        rememberTools(found);
        if (!gone) setTools(found);
      },
      () => {},
    );
    return () => {
      gone = true;
    };
  }, [aiNews]);
  return (
    <section className="field">
      <h2 className="field__label">
        <BellIcon />
        {m.title}
      </h2>
      <div className="toggles">
        <Toggle
          label={m.news}
          hint={tools.news ? m.newsHint : m.none}
          checked={aiNews}
          // Settings from another computer may have it on: it can always be turned off.
          disabled={!tools.news && !aiNews}
          onChange={(on) => onChange({ aiNews: on })}
        />
        <Toggle
          label={m.limits}
          hint={tools.limits ? m.limitsHint : tools.news ? m.noProgram : m.none}
          checked={aiLimitNews}
          disabled={!tools.limits && !aiLimitNews}
          onChange={(on) => onChange({ aiLimitNews: on })}
        />
      </div>
      <Fold open={aiNews && tools.codexHooks}>
        <div className="sub-field">
          <p className="hint">{m.codex}</p>
        </div>
      </Fold>
    </section>
  );
}
