import { useCallback, useEffect, useRef, useState } from 'react';

import { errorMessage, fill, messages, type Language, type Messages, type Settings } from '@tinyworld/core';

import {
  ChatIcon,
  CubeIcon,
  GaugeIcon,
  GlobeIcon,
  InfoIcon,
  PinIcon,
  RunnerIcon,
  UnseenIcon,
  WindowsIcon,
} from '@/components/ui/icons';
import { Panels } from '@/components/ui/Panels';
import { SteadyPage } from '@/components/ui/SteadyPage';
import { Toggle } from '@/components/ui/Toggle';
import { WindowBar } from '@/components/ui/WindowBar';
import { AiNewsSettings } from '@/features/ai-news';
import { AssistantSettings } from '@/features/assistant';
import { BackupMenu } from '@/features/backup';
import { FilesSettings } from '@/features/files';
import { FishArea } from '@/features/fishing';
import { FocusArea } from '@/features/focus';
import { HealthSettings } from '@/features/health';
import { PetPicker, PetPreview } from '@/features/pets';
import { UpdateCard, UpdateCheck, useUpdate } from '@/features/update';
import { VitalsSettings } from '@/features/vitals';
import { WorkSettings } from '@/features/work';
import { CornerDecor, NightScene, PineDecor, WorldSettings } from '@/features/world';
import { guessLang, LangContext, useMessages } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';
import { HILL_SPOT } from '@/shared/sky/sceneGeometry';
import { listPacks, resolvePacks, setUserPets, type PackInfo } from '@/shared/sprites/sprites';
import { settle } from '@/shared/state/settle';

interface Option<T> {
  value: T;
  label: string;
}

const SIZES: Option<number>[] = [0.5, 0.75, 1, 1.5, 2].map((value) => ({
  value,
  label: `${value * 100}%`,
}));

const SPEEDS: { value: number; key: keyof Messages['settings']['speeds'] }[] = [
  { value: 0.5, key: 'slow' },
  { value: 1, key: 'normal' },
  { value: 1.5, key: 'fast' },
];

/** `0` follows the display. */
const FPS: { value: number; key: keyof Messages['settings']['fpsChoices'] }[] = [
  { value: 30, key: 'low' },
  { value: 60, key: 'high' },
  { value: 0, key: 'display' },
];

const LANGUAGES: Language[] = ['auto', 'vi', 'en'];

type Tab = 'pet' | 'world' | 'health' | 'focus' | 'fishbook';
const TABS: Tab[] = ['pet', 'world', 'health', 'focus', 'fishbook'];

/** Below the title. A release only has its version, a build of `main` also its run and commit. */
function versionLabel(version: string, m: Messages): string {
  // The version in tauri.conf.json is not the real one here, CI writes it when it builds.
  if (import.meta.env.DEV) return m.settings.devBuild;
  const build = import.meta.env.VITE_BUILD;
  return build ? fill(m.settings.versionBuild, { version, build }) : fill(m.settings.version, { version });
}

/** The Settings window. Every change applies right away, there is nothing to save. */
export function SettingsWindow() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [version, setVersion] = useState<string | null>(null);
  const [tab, setTab] = useState<Tab>('pet');
  const [vitalsCalls, setVitalsCalls] = useState(0);
  const [filesCalls, setFilesCalls] = useState(0);
  // The bundled packs and the imported pets. Null until those were read, or a chosen one would count as gone.
  const [packs, setPacks] = useState<PackInfo[] | null>(null);
  const updater = useUpdate();
  // A guess until the settings are here. Rust answers a change of the language with the new `lang`.
  const lang = settings?.lang ?? guessLang();
  const m = messages(lang);
  /** What the window shows, for `update`, which stays the same function. */
  const latest = useRef<Settings | null>(null);
  const show = useCallback((next: Settings) => {
    latest.current = settle(latest.current, next);
    setSettings(latest.current);
  }, []);

  useEffect(() => {
    Promise.all([settingsApi.getSettings(), settingsApi.getAutostart()])
      .then(([loaded, enabled]) => {
        show(loaded);
        setAutostart(enabled);
      })
      .catch((e) => setError(errorMessage(e)));
    // Without the version only a line of text is missing.
    settingsApi
      .version()
      .then(setVersion)
      .catch((e: unknown) => console.warn('Could not read the version:', errorMessage(e)));
  }, [show]);

  useEffect(() => {
    let alive = true;
    // The bundled packs show even when the imported pets cannot be read.
    const refresh = () =>
      settingsApi
        .listUserPets()
        .then(setUserPets)
        .catch((e: unknown) => console.warn('Could not read the imported pets:', errorMessage(e)))
        .finally(() => {
          if (alive) setPacks(listPacks());
        });
    void refresh();
    // The import window saved or removed a pet. Removing a chosen one changes the settings too.
    const unlisten = [settingsApi.onUserPetsChanged(() => void refresh()), settingsApi.onSettingsChanged(show)];
    return () => {
      alive = false;
      for (const promise of unlisten) promise.then((stop) => stop()).catch(() => {});
    };
  }, [show]);

  useEffect(() => {
    // The Focus button beside a pet opens Settings on that tab.
    const turn = () =>
      settingsApi
        .takeTab()
        .then((wanted) => {
          // Sections of the first tab: from the card with the load of the computer, and for the words of the stamp.
          if (wanted === 'vitals') setVitalsCalls((calls) => calls + 1);
          if (wanted === 'files') setFilesCalls((calls) => calls + 1);
          const next = wanted === 'vitals' || wanted === 'files' ? 'pet' : TABS.find((id) => id === wanted);
          if (next) setTab(next);
        })
        .catch((e: unknown) => console.warn('Could not read the tab to show:', errorMessage(e)));
    const unlisten = settingsApi.onTab(() => void turn());
    void unlisten.then(turn, turn);
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  const update = useCallback(
    async (patch: Partial<Settings>) => {
      const previous = latest.current;
      if (!previous) return;
      show({ ...previous, ...patch });
      const asked = latest.current;
      // An answer that comes after the next change is out of date and would turn that change back for a moment.
      const current = () => latest.current === asked;
      try {
        const saved = await settingsApi.setSettings({ ...previous, ...patch });
        if (current()) show(saved);
        setError(null);
      } catch (e) {
        if (current()) show(previous);
        setError(errorMessage(e));
      }
    },
    [show],
  );

  const toggleAutostart = async (enabled: boolean) => {
    setAutostart(enabled);
    try {
      await settingsApi.setAutostart(enabled);
      setAutostart(await settingsApi.getAutostart());
      setError(null);
    } catch (e) {
      setAutostart(!enabled);
      setError(errorMessage(e));
    }
  };

  // The overlay leaves out a chosen pack that is gone, and takes the first when none is left.
  const pets = settings && packs ? resolvePacks(settings.pets).flatMap((id) => id ?? []) : [];
  // The pet on the hill is drawn again when it was edited.
  const shown = packs?.find((pack) => pack.id === pets[0]);

  // The card of a new version stands above the rest, so wait until it is known whether there is one.
  const ready = settings !== null && autostart !== null && packs !== null && updater.known;

  return (
    <LangContext.Provider value={lang}>
      <WindowBar />
      <SteadyPage
        footer={
          ready && (
            <footer className="note">
              <InfoIcon />
              {m.settings.applied}
              <button
                type="button"
                className="note__link"
                title={m.settings.openLogHint}
                onClick={() => settingsApi.openLogFolder().catch((e: unknown) => setError(errorMessage(e)))}
              >
                {m.settings.openLog}
              </button>
              <CornerDecor />
            </footer>
          )
        }
      >
        <header className="hero">
          <NightScene />
          {settings && packs && (
            <PetPreview
              key={`${pets[0]}:${shown?.version ?? ''}`}
              pet={pets[0] ?? null}
              footX={HILL_SPOT.x}
              footY={HILL_SPOT.y}
              height={96}
            />
          )}
          <h1>{m.settings.title}</h1>
          {version && <p className="hero__version">{versionLabel(version, m)}</p>}
          <UpdateCheck update={updater} />
          <BackupMenu />
        </header>
        {ready && <UpdateCard update={updater} />}

        {!ready ? (
          <p className="muted loading">{error ?? m.settings.loading}</p>
        ) : (
          <>
            <nav className="tabs" role="tablist">
              {TABS.map((id) => (
                <button
                  key={id}
                  type="button"
                  role="tab"
                  aria-selected={tab === id}
                  className={tab === id ? 'tab tab--active' : 'tab'}
                  onClick={() => setTab(id)}
                >
                  {m.settings.tabs[id]}
                </button>
              ))}
            </nav>
            <Panels ids={TABS} active={tab}>
              {(id) =>
                id === 'world' ? (
                  <WorldSettings settings={settings} onChange={update} />
                ) : id === 'health' ? (
                  <HealthSettings settings={settings} onChange={update} />
                ) : id === 'focus' ? (
                  <FocusArea />
                ) : id === 'fishbook' ? (
                  <FishArea />
                ) : (
                  <PetTab
                    settings={settings}
                    packs={packs}
                    pets={pets}
                    autostart={autostart}
                    vitalsCalls={vitalsCalls}
                    filesCalls={filesCalls}
                    onChange={update}
                    onAutostart={toggleAutostart}
                  />
                )
              }
            </Panels>
            {error && <p className="error">{error}</p>}
          </>
        )}
      </SteadyPage>
    </LangContext.Provider>
  );
}

/** The first tab: the pets themselves, chat, tasks, the strip with the load of the computer, and the app. */
function PetTab({
  settings,
  packs,
  pets,
  autostart,
  vitalsCalls,
  filesCalls,
  onChange,
  onAutostart,
}: {
  settings: Settings;
  packs: PackInfo[];
  pets: string[];
  autostart: boolean;
  vitalsCalls: number;
  filesCalls: number;
  onChange: (patch: Partial<Settings>) => void;
  onAutostart: (enabled: boolean) => void;
}) {
  const m = useMessages();
  return (
    <>
      {packs.length > 1 && <PetPicker packs={packs} value={pets} onChange={(ids) => onChange({ pets: ids })} />}
      <section className="field">
        <h2 className="field__label">
          <CubeIcon />
          {m.settings.size}
        </h2>
        <Choices options={SIZES} value={settings.size} onChange={(size) => onChange({ size })} sparkle />
      </section>
      <section className="field">
        <h2 className="field__label">
          <RunnerIcon />
          {m.settings.speed}
        </h2>
        <Choices
          options={SPEEDS.map(({ value, key }) => ({ value, label: m.settings.speeds[key] }))}
          value={settings.speed}
          onChange={(speed) => onChange({ speed })}
        />
      </section>
      <section className="field">
        <h2 className="field__label">
          <GaugeIcon />
          {m.settings.fps}
        </h2>
        <p className="hint">{m.settings.fpsHint}</p>
        <Choices
          options={FPS.map(({ value, key }) => ({ value, label: m.settings.fpsChoices[key] }))}
          value={settings.fps}
          onChange={(fps) => onChange({ fps })}
          compact
        />
      </section>
      <section className="field">
        <h2 className="field__label">
          <ChatIcon />
          {m.settings.chat}
        </h2>
        <div className="toggles">
          <Toggle
            label={m.settings.chatToggle}
            hint={m.settings.chatHint}
            checked={settings.chat}
            onChange={(chat) => onChange({ chat })}
          />
        </div>
      </section>
      <AssistantSettings settings={settings} onChange={onChange} />
      <VitalsSettings settings={settings} onChange={onChange} calls={vitalsCalls} />
      <AiNewsSettings settings={settings} onChange={onChange} />
      <WorkSettings settings={settings} onChange={onChange} />
      <FilesSettings settings={settings} onChange={onChange} calls={filesCalls} />
      <section className="field">
        <h2 className="field__label">
          <PinIcon />
          {m.settings.sheets}
        </h2>
        <div className="toggles">
          <Toggle
            label={m.settings.sheetsToggle}
            hint={m.settings.sheetsHint}
            checked={settings.notesThrough}
            onChange={(notesThrough) => onChange({ notesThrough })}
          />
        </div>
      </section>
      <section className="field">
        <h2 className="field__label">
          <UnseenIcon />
          {m.settings.share}
        </h2>
        <div className="toggles">
          <Toggle
            label={m.settings.shareToggle}
            hint={m.settings.shareHint}
            checked={settings.hideFromShare}
            onChange={(hideFromShare) => onChange({ hideFromShare })}
          />
        </div>
      </section>
      <section className="field">
        <h2 className="field__label">
          <GlobeIcon />
          {m.settings.language}
        </h2>
        <Choices
          options={LANGUAGES.map((value) => ({ value, label: m.settings.languages[value] }))}
          value={settings.language}
          onChange={(language) => onChange({ language })}
          compact
        />
      </section>
      <label className="startup">
        <WindowsIcon />
        <input
          className="checkbox"
          type="checkbox"
          checked={autostart}
          onChange={(event) => onAutostart(event.target.checked)}
        />
        <span className="startup__text">
          <strong>{m.settings.startup}</strong>
          <small>{m.settings.startupHint}</small>
        </span>
        <PineDecor />
      </label>
    </>
  );
}

function Choices<T extends number | string>({
  options,
  value,
  onChange,
  sparkle = false,
  compact = false,
}: {
  options: Option<T>[];
  value: T;
  onChange: (value: T) => void;
  /** A few small sparks on the chosen button. */
  sparkle?: boolean;
  /** Smaller words, for buttons with long ones. */
  compact?: boolean;
}) {
  const className = ['choices', sparkle && 'choices--sparkle', compact && 'choices--compact'].filter(Boolean).join(' ');
  return (
    <div className={className} role="radiogroup">
      {options.map((option) => {
        const active = option.value === value;
        return (
          <button
            key={option.value}
            type="button"
            role="radio"
            aria-checked={active}
            className={active ? 'choice choice--active' : 'choice'}
            onClick={() => onChange(option.value)}
          >
            {option.label}
          </button>
        );
      })}
    </div>
  );
}
