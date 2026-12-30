import { useEffect, useRef, useState, type KeyboardEvent } from 'react';

import { errorMessage, fill, isAppError, messages, type ChatTarget, type Lang, type Settings } from '@tinyworld/core';

import { WindowBar } from '@/components/ui/WindowBar';
import {
  assistantApi,
  Avatar,
  buildPrompt,
  ChatScene,
  ClearScreen,
  dayKey,
  dayText,
  isClearCommand,
  Message,
  MESSAGE_MAX,
  personaOf,
  pickSuggestions,
  TaskPanel,
  turnsOf,
  withoutSignInPitch,
  type Entry,
} from '@/features/assistant';
import { guessLang, LangContext } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';

/** Last tab selected on this device. */
const MODE_KEY = 'tinyworld.chat.mode';

type Mode = 'chat' | 'tasks';

/** Settings flags for the chat and local task tabs. */
type Features = { chat: boolean; tasks: boolean };
const featuresOf = (settings: Settings): Features => ({ chat: settings.chat, tasks: settings.assistant });

function loadMode(): Mode {
  try {
    return localStorage.getItem(MODE_KEY) === 'tasks' ? 'tasks' : 'chat';
  } catch {
    return 'chat';
  }
}

/** Each enabled tab keeps its own in-memory history. Closing the window or changing pets starts a new session. */
export function ChatWindow() {
  const [target, setTarget] = useState<ChatTarget | null>(null);
  const [entries, setEntries] = useState<Entry[]>([]);
  const [input, setInput] = useState('');
  const [sending, setSending] = useState(false);
  /** Follow Settings and fall back to the Windows locale until it loads. */
  const [lang, setLang] = useState<Lang>(guessLang);
  const m = messages(lang);
  const [features, setFeatures] = useState<Features | null>(null);
  const [mode, setMode] = useState<Mode>(loadMode);
  /** The timer button changes the key on every click so identical prefills still apply. */
  const [prefill, setPrefill] = useState<{ text: string; key: number } | null>(null);
  /** Prefer today's suggestions and fall back to built-in prompts. Clicking one sends it immediately. */
  const [suggestions, setSuggestions] = useState(() => pickSuggestions(m.prompt.suggestions));
  const [suggestionLanguage, setSuggestionLanguage] = useState(lang);
  if (suggestionLanguage !== lang) {
    setSuggestionLanguage(lang);
    setSuggestions(pickSuggestions(m.prompt.suggestions));
  }
  /** Daily suggestions for the current language, empty until available. */
  const written = useRef<string[]>([]);
  const nextId = useRef(1);
  const currentTarget = useRef<ChatTarget | null>(null);
  const activeRequest = useRef<{ request: string; replyId: number; question: string } | null>(null);
  const end = useRef<HTMLDivElement>(null);
  const box = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    let alive = true;
    settingsApi
      .getSettings()
      .then((settings) => {
        setLang(settings.lang);
        setFeatures(featuresOf(settings));
      })
      .catch((e: unknown) => console.warn('Không đọc được cài đặt:', errorMessage(e)));
    const unlisten = [
      assistantApi.onChatTarget((next) => {
        if (!alive) return;
        if (currentTarget.current?.pet !== next.pet) {
          activeRequest.current = null;
          setSending(false);
          setEntries([]);
          setSuggestions((shown) => (written.current.length > 0 ? pickSuggestions(written.current) : shown));
        }
        currentTarget.current = next;
        setTarget(next);
        box.current?.focus();
      }),
      settingsApi.onSettingsChanged((settings) => {
        setLang(settings.lang);
        setFeatures(featuresOf(settings));
      }),
      assistantApi.onChatPartial(({ request, text }) => {
        const active = activeRequest.current;
        if (alive && active?.request === request) {
          const shown = withoutSignInPitch(text, active.question);
          setEntries((list) => upsert(list, { id: active.replyId, kind: 'pet', text: shown, streaming: true }));
        }
      }),
      assistantApi.onChatPrefill(() => takePrefill()),
    ];
    /** Apply any pending overlay prefill to its target tab. */
    const takePrefill = () => {
      // Taking it empties it in the overlay, so a page that is already gone must leave it for the next one.
      if (!alive) return;
      assistantApi
        .takeChatPrefill()
        .then((next) => {
          if (!alive || !next) return;
          setMode(next.mode);
          if (next.mode === 'tasks') setPrefill((old) => ({ text: next.text, key: (old?.key ?? 0) + 1 }));
          else setInput(next.text);
        })
        .catch((e: unknown) => console.warn('Không lấy được chữ gõ sẵn:', errorMessage(e)));
    };
    // Read once after subscribing in case the prefill arrived during mount.
    unlisten[3].then(takePrefill).catch(() => {});
    // Subscribe before reading the target so a preloaded window cannot miss a pet while loading.
    unlisten[0]
      .then(() => assistantApi.chatTarget())
      .then((t) => {
        if (!alive || !t || currentTarget.current) return;
        currentTarget.current = t;
        setTarget(t);
      })
      .catch((e: unknown) => console.warn('Không biết đang chat với ai:', errorMessage(e)));
    return () => {
      alive = false;
      activeRequest.current = null;
      for (const promise of unlisten) promise.then((stop) => stop()).catch(() => {});
    };
  }, []);

  // Rust caches suggestions per day and language across window opens.
  useEffect(() => {
    const text = messages(lang);
    let alive = true;
    written.current = [];
    const now = new Date();
    assistantApi
      .chatSuggestions(dayKey(now), dayText(now, text))
      .then((list) => {
        if (!alive || list.length < 2) return;
        written.current = list;
        setSuggestions(pickSuggestions(list));
      })
      .catch((e: unknown) => console.warn('Không lấy được câu gợi ý:', errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [lang]);

  useEffect(() => {
    document.documentElement.lang = lang;
  }, [lang]);

  useEffect(() => {
    end.current?.scrollIntoView({ block: 'end' });
  }, [entries, sending]);

  const add = (kind: Entry['kind'], text: string, extra?: Pick<Entry, 'followUps' | 'images'>) =>
    setEntries((list) => [...list, { id: nextId.current++, kind, text, ...extra }]);

  const clearScreen = () => {
    // Discard pending chunks and the final response after clearing the conversation.
    activeRequest.current = null;
    setSending(false);
    setEntries([]);
    setInput('');
    box.current?.focus();
  };

  const send = async (text: string) => {
    const message = text.trim().slice(0, MESSAGE_MAX);
    if (isClearCommand(message)) return clearScreen();
    if (!target || currentTarget.current?.pet !== target.pet || activeRequest.current || !message) return;
    const history = turnsOf(entries);
    const prompt = buildPrompt(personaOf(target.pet, target.name, m), history, message, new Date(), m);
    const id = nextId.current++;
    setEntries((list) => [...list, { id, kind: 'user', text: message }]);
    setInput('');
    setSending(true);
    const replyId = nextId.current++;
    const active = { request: crypto.getRandomValues(new Uint32Array(4)).join('-'), replyId, question: message };
    activeRequest.current = active;
    try {
      const reply = await assistantApi.sendChat(prompt, active.request);
      if (activeRequest.current !== active) return;
      const { followUps, images } = reply;
      const shown = withoutSignInPitch(reply.text, message);
      setEntries((list) => upsert(list, { id: replyId, kind: 'pet', text: shown, followUps, images }));
    } catch (e) {
      if (activeRequest.current !== active) return;
      // Exclude incomplete replies from the context of future turns.
      setEntries((list) => list.filter((entry) => entry.id !== replyId));
      if (isAppError(e) && e.code === 'BUSY') {
        // Restore the unsent message so the user can retry.
        setEntries((list) => list.filter((entry) => entry.id !== id));
        setInput(message);
      }
      if (isAppError(e) && e.code === 'TIMEOUT' && history.length > 0) {
        // When a long conversation times out, mark the next turn as a fresh start.
        add('restart', m.chat.restart);
      } else {
        // Only the app's own sentences are shown; anything else is technical.
        if (!isAppError(e)) console.warn('Could not send the question:', errorMessage(e));
        const known = isAppError(e) ? e.message : m.chat.trouble;
        add('note', isAppError(e) && e.code === 'OFFLINE' ? m.chat.offline : known);
      }
    } finally {
      if (activeRequest.current === active) {
        activeRequest.current = null;
        setSending(false);
        box.current?.focus();
      }
    }
  };

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.key === 'Enter' && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      void send(input);
    }
  };

  const choose = (next: Mode) => {
    setMode(next);
    try {
      localStorage.setItem(MODE_KEY, next);
    } catch (e) {
      console.warn('Không lưu được tab đang mở:', e);
    }
  };
  // Hide the tab bar when only one feature is enabled.
  const shown: Mode = !features || (features.chat && features.tasks) ? mode : features.tasks ? 'tasks' : 'chat';
  const tabs = features?.chat === true && features.tasks;

  const name = target?.name ?? 'pet';
  /** Find the latest turn excluding notices to place follow-up buttons. */
  const lastTurn = entries.filter((entry) => entry.kind !== 'note').at(-1);
  return (
    <LangContext.Provider value={lang}>
      <WindowBar />
      <main className="chat">
        <header className="chat__head">
          <ChatScene />
          <strong className="chat__title">{name}</strong>
          {target && <Avatar pet={target.pet} />}
        </header>
        {tabs && (
          <nav className="chat__tabs" role="tablist">
            {(['chat', 'tasks'] as const).map((id) => (
              <button
                key={id}
                type="button"
                role="tab"
                aria-selected={shown === id}
                className={shown === id ? 'chat__tab chat__tab--active' : 'chat__tab'}
                onClick={() => choose(id)}
              >
                {m.chat.tabs[id]}
              </button>
            ))}
          </nav>
        )}
        {features?.tasks && (
          <TaskPanel name={name} lang={lang} active={shown === 'tasks'} ready={Boolean(target)} filled={prefill} />
        )}
        <div className="chat__pane" hidden={shown !== 'chat'}>
          <section className="chat__list" aria-live="polite">
            {entries.length === 0 && (
              <div className="chat__empty">
                <div className="chat__hello">
                  <strong>{fill(m.chat.anything, { name })}</strong>
                  <span>{m.chat.examples}</span>
                </div>
                <div className="chat__suggestions">
                  {suggestions.map((s) => (
                    <button
                      key={s}
                      type="button"
                      className="chip"
                      disabled={!target || sending}
                      onClick={() => void send(s)}
                    >
                      {s}
                    </button>
                  ))}
                </div>
              </div>
            )}
            {entries.map((entry) =>
              entry.kind === 'note' ? (
                <p key={entry.id} className="note">
                  {entry.text}
                </p>
              ) : (
                <Message
                  key={entry.id}
                  entry={entry}
                  name={name}
                  onGrow={() => end.current?.scrollIntoView({ block: 'end' })}
                  footer={
                    entry === lastTurn &&
                    entry.followUps &&
                    entry.followUps.length > 0 && (
                      <div className="chat__followups">
                        {entry.followUps.map((followUp) => (
                          <button
                            key={followUp.label}
                            type="button"
                            className="chip"
                            title={followUp.query}
                            disabled={!target || sending}
                            onClick={() => void send(followUp.query)}
                          >
                            {followUp.label}
                          </button>
                        ))}
                      </div>
                    )
                  }
                />
              ),
            )}
            {sending && !entries.some((entry) => entry.streaming) && (
              <p className="typing">
                <span className="typing__name">{name}</span> {m.chat.thinking}
                <span className="typing__dots" aria-hidden="true" />
              </p>
            )}
            <div ref={end} />
          </section>
          <form
            className="composer"
            onSubmit={(event) => {
              event.preventDefault();
              void send(input);
            }}
          >
            <ClearScreen onClear={clearScreen} />
            <textarea
              ref={box}
              className="composer__input"
              rows={1}
              autoFocus
              maxLength={MESSAGE_MAX}
              placeholder={fill(m.chat.placeholder, { name })}
              value={input}
              onChange={(event) => setInput(event.target.value)}
              onKeyDown={onKeyDown}
            />
            <button
              type="submit"
              className="composer__send"
              aria-label={m.chat.send}
              title={m.chat.sendTitle}
              disabled={!isClearCommand(input) && (!target || sending || !input.trim())}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <path d="M4 12l16-8-6 16-2.5-6.5z" />
                <path d="M11.5 13.5L20 4" />
              </svg>
            </button>
          </form>
        </div>
      </main>
    </LangContext.Provider>
  );
}

/** Replace a streaming reply by ID or append a new entry. */
function upsert(list: Entry[], entry: Entry): Entry[] {
  return list.some((e) => e.id === entry.id) ? list.map((e) => (e.id === entry.id ? entry : e)) : [...list, entry];
}
