import { useEffect, useState } from 'react';

import { type Lang } from '@tinyworld/core';

import { WindowBar } from '@/components/ui/WindowBar';
import { Notes } from '@/features/notes';
import { useWork, WorkPage } from '@/features/work';
import { guessLang, LangContext, useMessages } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';

type Tab = 'notes' | 'work';

/**
 * Grouped note cards support autosave, checklists, accent-insensitive search and Markdown export. With a work site in
 * Settings the tasks have a page beside them.
 */
export function NotesWindow() {
  const [lang, setLang] = useState<Lang>(guessLang);
  const [chosen, setChosen] = useState<Tab>('notes');
  const work = useWork(() => setChosen('work'));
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
  const tab = work.ready ? chosen : 'notes';
  return (
    <LangContext.Provider value={lang}>
      <WindowBar maximize />
      {work.ready && <Tabs tab={tab} news={work.news} onTab={setChosen} />}
      <Notes lang={lang} hidden={tab !== 'notes'} onFocus={() => setChosen('notes')} />
      {tab === 'work' && <WorkPage book={work} />}
    </LangContext.Provider>
  );
}

function Tabs({ tab, news, onTab }: { tab: Tab; news: boolean; onTab: (tab: Tab) => void }) {
  const m = useMessages().work;
  const button = (value: Tab, label: string, dot: boolean) => (
    <button
      type="button"
      role="tab"
      aria-selected={tab === value}
      className={tab === value ? 'tabs__tab tabs__tab--active' : 'tabs__tab'}
      onClick={() => onTab(value)}
    >
      {label}
      <i className={dot ? 'tabs__dot tabs__dot--on' : 'tabs__dot'} />
    </button>
  );
  return (
    <nav className="tabs" role="tablist">
      {button('notes', m.notesTab, false)}
      {button('work', m.tab, news)}
    </nav>
  );
}
