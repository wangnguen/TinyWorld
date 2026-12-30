import { useState } from 'react';

import { errorMessage, fill, type WorkState } from '@tinyworld/core';

import { Fold } from '@/components/ui/Fold';
import { SteadyText } from '@/components/ui/SteadyText';
import { useMessages } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';

import { workApi } from '../api';

/** The tasks on the phone, through a Telegram bot of the user: its token, the code that pairs it, and a test. */
export function PhoneSettings({
  state,
  disabled,
  onState,
}: {
  state: WorkState;
  /** There are no tasks to show. */
  disabled: boolean;
  onState: (state: WorkState) => void;
}) {
  const messages = useMessages();
  const m = messages.phone;
  const { bot } = state.phone;
  const [open, setOpen] = useState(false);
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = (action: Promise<WorkState>) => {
    setBusy(true);
    setError(null);
    action.then(
      (next) => {
        setBusy(false);
        setAsking(false);
        setOpen(false);
        onState(next);
      },
      (e: unknown) => {
        setBusy(false);
        setError(errorMessage(e));
      },
    );
  };
  const press = () => {
    if (!bot) {
      setError(null);
      setOpen(!open);
    } else if (asking) run(workApi.forgetPhone());
    else setAsking(true);
  };
  const label = bot ? (asking ? m.forgetAsk : m.forget) : open ? messages.work.cancel : m.setup;

  return (
    <div className={disabled ? 'toggle toggle--off' : 'toggle'}>
      <div className="work-setup__row">
        <span className="toggle__text">
          <strong>{m.label}</strong>
          <small>{m.hint}</small>
        </span>
        <button
          type="button"
          className={bot ? 'button button--quiet work-setup__forget' : 'button button--quiet'}
          // A bot can always be disconnected.
          disabled={busy || (disabled && !bot)}
          onClick={press}
          onBlur={() => setAsking(false)}
        >
          <SteadyText among={[m.setup, messages.work.cancel, m.forget, m.forgetAsk]}>{label}</SteadyText>
        </button>
      </div>
      <Fold open={bot !== '' || (open && !disabled)}>
        <div className="work-phone">
          {bot ? (
            <Bot state={state} disabled={disabled || busy} onState={onState} />
          ) : (
            <Connect busy={busy} onConnect={(token, password) => run(workApi.connectPhone(token, password))} />
          )}
          {error && <p className="hint hint--error">{error}</p>}
        </div>
      </Fold>
    </div>
  );
}

function Connect({ busy, onConnect }: { busy: boolean; onConnect: (token: string, password: string) => void }) {
  const m = useMessages().phone;
  const [token, setToken] = useState('');
  const [password, setPassword] = useState('');
  return (
    <form
      className="work-setup__form"
      onSubmit={(event) => {
        event.preventDefault();
        onConnect(token.trim(), password);
      }}
    >
      <input
        className="input"
        type="password"
        autoComplete="off"
        aria-label={m.token}
        placeholder={m.token}
        value={token}
        onChange={(event) => setToken(event.target.value)}
      />
      <p className="hint">{m.tokenWhere}</p>
      {/* In sight: it is typed again on the phone, and nothing tells of a slip here. */}
      <input
        className="input"
        type="text"
        autoComplete="off"
        spellCheck={false}
        aria-label={m.password}
        placeholder={m.password}
        value={password}
        onChange={(event) => setPassword(event.target.value)}
      />
      <p className="hint">{m.passwordHint}</p>
      <div className="work-setup__row">
        <button type="submit" className="button button--primary" disabled={busy || !token.trim() || !password}>
          <SteadyText among={[m.connect, m.connecting]}>{busy ? m.connecting : m.connect}</SteadyText>
        </button>
      </div>
    </form>
  );
}

/** A bot that waits for the code, or that is paired. */
function Bot({
  state,
  disabled,
  onState,
}: {
  state: WorkState;
  disabled: boolean;
  onState: (state: WorkState) => void;
}) {
  const m = useMessages().phone;
  const { bot, code, paired, problem } = state.phone;
  const [busy, setBusy] = useState(false);
  const [tested, setTested] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = <T,>(action: Promise<T>, done: (answer: T) => void) => {
    setBusy(true);
    setError(null);
    action.then(
      (answer) => {
        setBusy(false);
        done(answer);
      },
      (e: unknown) => {
        setBusy(false);
        setError(errorMessage(e));
      },
    );
  };
  const trouble = error ?? problem;
  const told = paired ? m.paired : code ? m.code : m.codeOld;

  return (
    <>
      <div className="work-setup__row">
        <div className="work-setup__text">
          <strong className={!paired && code ? 'work-phone__code' : undefined}>
            {paired || !code ? `@${bot}` : code}
          </strong>
          <small className={trouble ? 'hint--error' : undefined}>{trouble ?? told}</small>
        </div>
        {paired ? (
          <button
            type="button"
            className="button button--quiet"
            disabled={disabled || busy}
            onClick={() => run(workApi.tryPhone(), () => setTested(true))}
            onBlur={() => setTested(false)}
          >
            <SteadyText among={[m.test, m.tested]}>{tested ? m.tested : m.test}</SteadyText>
          </button>
        ) : (
          <button
            type="button"
            className="button button--quiet"
            disabled={disabled || busy || code !== null}
            onClick={() => run(workApi.newPhoneCode(), onState)}
          >
            {m.newCode}
          </button>
        )}
        <button
          type="button"
          className="button button--quiet"
          onClick={() => {
            settingsApi
              .openLink(`https://t.me/${bot}`)
              .catch((e: unknown) => console.warn('Could not open the bot:', e));
          }}
        >
          {m.openBot}
        </button>
      </div>
      <p className="hint">{paired ? m.needs : fill(m.find, { bot })}</p>
    </>
  );
}
