import { useEffect, useEffectEvent, useRef, useState, type FormEvent } from 'react';

import { fill, messages, type Settings, type SheetRows, type UserPet } from '@tinyworld/core';

import { WindowBar } from '@/components/ui/WindowBar';
import {
  BuildClient,
  BuildError,
  describeError,
  Editor,
  fromFiles,
  fromPetdex,
  fromUserPet,
  importerApi,
  type EditedSheet,
  type LoadedSheet,
} from '@/features/pet-import';
import { PetThumbnail } from '@/features/pets';
import { guessLang, LangContext } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';
import { listPacks, setUserPets } from '@/shared/sprites/sprites';

const PETDEX = 'https://petdex.dev/';

type Screen = { kind: 'home' } | { kind: 'editor'; sheet: LoadedSheet | EditedSheet; rows: SheetRows; key: number };

type Busy = 'petdex' | 'file' | 'pet' | null;

/** Import a Petdex or local sheet, manage saved pets, then open the frame editor. */
export function ImporterWindow() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const lang = settings?.lang ?? guessLang();
  const m = messages(lang);
  const [client, setClient] = useState<BuildClient | null>(null);
  const [screen, setScreen] = useState<Screen>({ kind: 'home' });
  const [pets, setPets] = useState<UserPet[] | null>(null);
  // Each reload creates new blob URLs. Use them to invalidate thumbnail caches.
  const [versions, setVersions] = useState<Map<string, string | undefined>>(new Map());
  const [busy, setBusy] = useState<Busy>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [confirm, setConfirm] = useState<string | null>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const folderInput = useRef<HTMLInputElement>(null);
  const opened = useRef(0);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  // StrictMode disposes the old worker before starting a new one.
  useEffect(() => {
    const worker = new BuildClient();
    // The worker belongs to this effect and must be replaced after StrictMode cleanup.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    setClient(worker);
    return () => worker.dispose();
  }, []);

  useEffect(() => {
    settingsApi
      .getSettings()
      .then(setSettings)
      .catch((e: unknown) => console.warn('Không đọc được cài đặt:', e));
    const unlisten = settingsApi.onSettingsChanged(setSettings);
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    const refresh = () =>
      settingsApi
        .listUserPets()
        .then((list) => {
          if (cancelled) return;
          setUserPets(list);
          setVersions(new Map(listPacks().map((pack) => [pack.id, pack.version])));
          setPets(list);
        })
        .catch((e: unknown) => console.warn('Không đọc được pet đã nhập:', e));
    refresh();
    const unlisten = settingsApi.onUserPetsChanged(refresh);
    return () => {
      cancelled = true;
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  /** Stay on the home screen on failure. A later open request supersedes any pending load. */
  const open = async (kind: Exclude<Busy, null>, load: () => Promise<LoadedSheet | EditedSheet>) => {
    if (!client) return;
    const mine = ++opened.current;
    setBusy(kind);
    setError(null);
    try {
      const sheet = await load();
      const rows = await client.load(sheet.sheet);
      if (mine !== opened.current) return;
      setScreen({ kind: 'editor', sheet, rows, key: mine });
    } catch (e) {
      if (mine !== opened.current) return;
      setError(e instanceof BuildError && !e.code ? m.importer.errors.image : describeError(m, e));
    } finally {
      if (mine === opened.current) setBusy(null);
    }
  };

  const openPet = (id: string) => open('pet', () => fromUserPet(id));
  const onImportTarget = useEffectEvent(openPet);

  // Settings can target an existing pet both at launch and while the importer is open.
  useEffect(() => {
    if (!client) return;
    importerApi
      .importTarget()
      .then((pet) => {
        if (pet) void onImportTarget(pet);
      })
      .catch(() => {});
    const unlisten = importerApi.onImportTarget((pet) => {
      if (pet) void onImportTarget(pet);
    });
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [client]);

  const submitPetdex = (event: FormEvent) => {
    event.preventDefault();
    const text = query.trim();
    if (text) void open('petdex', () => fromPetdex(text));
  };

  const pickFiles = (files: FileList | null) => {
    const list = files ? [...files] : [];
    if (list.length) void open('file', () => fromFiles(list));
  };

  const remove = async (id: string) => {
    setConfirm(null);
    try {
      await importerApi.deleteUserPet(id);
    } catch (e) {
      setError(describeError(m, e));
    }
  };

  return (
    <LangContext.Provider value={lang}>
      <WindowBar maximize />
      {screen.kind === 'editor' && client ? (
        <Editor
          key={screen.key}
          client={client}
          sheet={screen.sheet}
          rows={screen.rows}
          onBack={() => setScreen({ kind: 'home' })}
        />
      ) : (
        <main className="home">
          <header className="home__head">
            <h1>{m.importer.title}</h1>
            <p className="hint">{m.importer.intro}</p>
          </header>

          <div className="sources">
            <section className="card">
              <h2>{m.importer.petdex.title}</h2>
              <form className="card__row" onSubmit={submitPetdex}>
                <input
                  className="input"
                  value={query}
                  placeholder={m.importer.petdex.placeholder}
                  spellCheck={false}
                  onChange={(event) => setQuery(event.target.value)}
                />
                <button type="submit" className="button button--primary" disabled={busy !== null || !query.trim()}>
                  {busy === 'petdex' ? m.importer.petdex.fetching : m.importer.petdex.fetch}
                </button>
              </form>
              <p className="hint">
                {m.importer.petdex.hint}{' '}
                <button type="button" className="link-button" onClick={() => openLink(PETDEX)}>
                  {m.importer.petdex.browse}
                </button>
              </p>
            </section>

            <section className="card">
              <h2>{m.importer.file.title}</h2>
              <div className="card__row">
                <button
                  type="button"
                  className="button"
                  disabled={busy !== null}
                  onClick={() => fileInput.current?.click()}
                >
                  {m.importer.file.pick}
                </button>
                <button
                  type="button"
                  className="button"
                  disabled={busy !== null}
                  onClick={() => folderInput.current?.click()}
                >
                  {m.importer.file.folder}
                </button>
                {busy === 'file' && <span className="hint">{m.importer.file.reading}</span>}
              </div>
              <p className="hint">{m.importer.file.hint}</p>
              <input
                ref={fileInput}
                type="file"
                hidden
                multiple
                accept=".zip,.json,.webp,.png,.gif,.jpg,.jpeg,application/zip,image/*"
                onChange={(event) => {
                  pickFiles(event.target.files);
                  event.target.value = '';
                }}
              />
              <input
                ref={(input) => {
                  folderInput.current = input;
                  input?.setAttribute('webkitdirectory', '');
                }}
                type="file"
                hidden
                onChange={(event) => {
                  pickFiles(event.target.files);
                  event.target.value = '';
                }}
              />
            </section>
          </div>

          {busy === 'pet' && <p className="hint">{m.importer.editor.loading}</p>}
          {error && <p className="hint hint--error">{error}</p>}

          <section className="saved">
            <h2>{m.importer.list.title}</h2>
            {pets && pets.length === 0 && <p className="hint">{m.importer.list.empty}</p>}
            {pets && pets.length > 0 && (
              <ul className="saved__list">
                {pets.map((pet) => {
                  const name = pet.info?.name ?? pet.id;
                  const source = pet.info?.source;
                  return (
                    <li key={pet.id} className="saved-pet">
                      <span className="saved-pet__thumb">
                        <PetThumbnail id={pet.id} version={versions.get(pet.id)} />
                      </span>
                      <span className="saved-pet__text">
                        <strong>{name}</strong>
                        {source?.author && (
                          <small>
                            {fill(m.importer.list.by, { author: source.author })}
                            {source.type === 'petdex' && (
                              <>
                                {' · '}
                                <button type="button" className="link-button" onClick={() => openLink(source.page)}>
                                  {m.importer.list.page}
                                </button>
                              </>
                            )}
                          </small>
                        )}
                      </span>
                      {confirm === pet.id ? (
                        <span className="confirm">
                          <span>{fill(m.importer.list.confirm, { name })}</span>
                          <button type="button" className="button button--danger" onClick={() => remove(pet.id)}>
                            {m.importer.list.delete}
                          </button>
                          <button type="button" className="button" onClick={() => setConfirm(null)}>
                            {m.importer.list.cancel}
                          </button>
                        </span>
                      ) : (
                        <span className="saved-pet__actions">
                          <button
                            type="button"
                            className="button"
                            disabled={busy !== null}
                            onClick={() => openPet(pet.id)}
                          >
                            {m.importer.list.edit}
                          </button>
                          <button type="button" className="button" onClick={() => setConfirm(pet.id)}>
                            {m.importer.list.delete}
                          </button>
                        </span>
                      )}
                    </li>
                  );
                })}
              </ul>
            )}
          </section>
        </main>
      )}
    </LangContext.Provider>
  );
}

function openLink(url: string): void {
  settingsApi.openLink(url).catch((error: unknown) => console.warn('Không mở được link:', error));
}
