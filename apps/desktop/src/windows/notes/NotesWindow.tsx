import { useEffect, useState } from 'react';

import { type Lang } from '@tinyworld/core';

import { WindowBar } from '@/components/ui/WindowBar';
import { Notes } from '@/features/notes';
import { guessLang, LangContext } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';

/** Grouped note cards support autosave, checklists, accent-insensitive search and Markdown export. */
export function NotesWindow() {
  const [lang, setLang] = useState<Lang>(guessLang);
  useEffect(() => {
    settingsApi
      .getSettings()
      .then((settings) => setLang(settings.lang))
      .catch(() => {});
    const unlisten = settingsApi.onSettingsChanged((settings) => setLang(settings.lang));
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);
  return (
    <LangContext.Provider value={lang}>
      <WindowBar maximize />
      <Notes lang={lang} />
    </LangContext.Provider>
  );
}
