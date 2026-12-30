import { useEffect, useState } from 'react';

import { errorMessage, fill, WORK_MINUTES, type Settings, type WorkOptions, type WorkState } from '@tinyworld/core';

import { TaskIcon } from '@/components/ui/icons';
import { SteadyText } from '@/components/ui/SteadyText';
import { Toggle } from '@/components/ui/Toggle';
import { useLang, useMessages } from '@/shared/i18n';

import { workApi } from '../api';
import { moment } from '../utils/days';
import { PhoneSettings } from './PhoneSettings';

/** Before the app answers, like `Options::default` in work.rs. */
const OFF: WorkState = {
  options: { on: false, minutes: 5, tellTasks: true, tellComments: true, tellStatus: true, prefix: '' },
  address: '',
  readAt: null,
  problem: null,
  spare: false,
  tasks: [],
  done: [],
  phone: { bot: '', code: null, paired: false, problem: null },
};

/** The connection to an OpenProject server, how often it is read, and what a pet tells about it. */
export function WorkSettings({
  settings,
  onChange,
}: {
  settings: Settings;
  onChange: (patch: Partial<Settings>) => void;
}) {
  const m = useMessages().work;
  const [state, setState] = useState<WorkState>(OFF);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const load = () => {
      workApi.get().then(setState, (e: unknown) => setError(errorMessage(e)));
    };
    load();
    const unlisten = workApi.onChanged(load);
    return () => {
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, []);

  const { options } = state;
  const connected = state.address !== '';
  const change = (patch: Partial<WorkOptions>) => {
    const next = { ...options, ...patch };
    setState({ ...state, options: next });
    workApi.setOptions(next).then(
      (saved) => {
        setState(saved);
        setError(null);
      },
      (e: unknown) => {
        // Back to what the app has, which may have changed meanwhile.
        workApi.get().then(setState, () => {});
        setError(errorMessage(e));
      },
    );
  };
  const quiet = !options.on || !connected;
  // They share the strip with the load of the computer. Where that is off, the tasks stand there alone.
  const onStrip = settings.vitalsItems.includes('work');
  const showOnStrip = (on: boolean) => {
    const others = settings.vitalsItems.filter((item) => item !== 'work');
    onChange({ vitalsItems: on ? [...others, 'work'] : others });
  };

  return (
    <section className="field">
      <h2 className="field__label">
        <TaskIcon />
        {m.title}
      </h2>
      <div className="toggles">
        <Toggle label={m.toggle} hint={m.toggleHint} checked={options.on} onChange={(on) => change({ on })}>
          <div className="work-setup">
            <Connection key={state.address} state={state} onState={setState} />
            <Minutes key={options.minutes} value={options.minutes} onChange={(minutes) => change({ minutes })} />
            <Prefix key={`prefix ${options.prefix}`} value={options.prefix} onChange={(prefix) => change({ prefix })} />
          </div>
        </Toggle>
        <Toggle
          label={m.strip}
          hint={m.stripHint}
          checked={onStrip}
          // It can always be taken off the strip.
          disabled={quiet && !onStrip}
          onChange={showOnStrip}
        />
      </div>
      <p className="hint">{m.tell}</p>
      <div className="toggles">
        <Toggle
          label={m.tellTasks}
          hint={m.tellTasksHint}
          checked={options.tellTasks}
          disabled={quiet}
          onChange={(tellTasks) => change({ tellTasks })}
        />
        <Toggle
          label={m.tellComments}
          hint={m.tellCommentsHint}
          checked={options.tellComments}
          disabled={quiet}
          onChange={(tellComments) => change({ tellComments })}
        />
        <Toggle
          label={m.tellStatus}
          hint={m.tellStatusHint}
          checked={options.tellStatus}
          disabled={quiet}
          onChange={(tellStatus) => change({ tellStatus })}
        />
      </div>
      <div className="toggles">
        <PhoneSettings state={state} disabled={quiet} onState={setState} />
      </div>
      <p className="hint">{m.privacy}</p>
      {error && <p className="hint hint--error">{error}</p>}
    </section>
  );
}

/** The address and the token. Both are checked with the server before they are kept. */
function Connection({ state, onState }: { state: WorkState; onState: (state: WorkState) => void }) {
  const m = useMessages().work;
  const lang = useLang();
  const connected = state.address !== '';
  const [editing, setEditing] = useState(false);
  const [address, setAddress] = useState(state.address);
  const [token, setToken] = useState('');
  const [busy, setBusy] = useState(false);
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const run = (action: Promise<WorkState>) => {
    setBusy(true);
    setError(null);
    action.then(
      (next) => {
        setBusy(false);
        setEditing(false);
        setAsking(false);
        setToken('');
        onState(next);
      },
      (e: unknown) => {
        setBusy(false);
        setError(errorMessage(e));
      },
    );
  };

  if (connected && !editing) {
    const problem = error ?? (state.problem && errorMessage(state.problem));
    const read =
      state.readAt === null ? m.never : fill(m.readAt, { time: moment(new Date(state.readAt * 1000), lang) });
    return (
      <div className="work-setup__row">
        <div className="work-setup__text">
          <strong title={state.address}>{state.address.replace(/^https?:\/\//, '')}</strong>
          <small className={problem ? 'hint--error' : undefined}>{problem ?? read}</small>
        </div>
        <button type="button" className="button button--quiet" disabled={busy} onClick={() => setEditing(true)}>
          {m.change}
        </button>
        <button
          type="button"
          className="button button--quiet work-setup__forget"
          disabled={busy}
          onClick={() => (asking ? run(workApi.forget()) : setAsking(true))}
          onBlur={() => setAsking(false)}
        >
          <SteadyText among={[m.forget, m.forgetAsk]}>{asking ? m.forgetAsk : m.forget}</SteadyText>
        </button>
      </div>
    );
  }
  return (
    <form
      className="work-setup__form"
      onSubmit={(event) => {
        event.preventDefault();
        run(workApi.connect(address, token.trim() || null));
      }}
    >
      <input
        className="input"
        type="text"
        inputMode="url"
        spellCheck={false}
        aria-label={m.address}
        placeholder={m.addressPlaceholder}
        value={address}
        onChange={(event) => setAddress(event.target.value)}
      />
      <input
        className="input"
        type="password"
        autoComplete="off"
        aria-label={m.token}
        placeholder={m.tokenPlaceholder}
        value={token}
        onChange={(event) => setToken(event.target.value)}
      />
      <p className="hint">{state.spare ? m.tokenSpare : m.tokenWhere}</p>
      <div className="work-setup__row">
        <button type="submit" className="button button--primary" disabled={busy || !address.trim()}>
          <SteadyText among={[m.connect, m.connecting]}>{busy ? m.connecting : m.connect}</SteadyText>
        </button>
        {connected && (
          <button type="button" className="button button--quiet" disabled={busy} onClick={() => setEditing(false)}>
            {m.cancel}
          </button>
        )}
      </div>
      {error && <p className="hint hint--error">{error}</p>}
    </form>
  );
}

/** Saved when the user leaves the field, so that a half typed number is not taken. */
function Minutes({ value, onChange }: { value: number; onChange: (minutes: number) => void }) {
  const m = useMessages().work;
  const [text, setText] = useState(String(value));
  const done = () => {
    const typed = Math.round(Number(text));
    if (!text.trim() || !Number.isFinite(typed)) {
      setText(String(value));
      return;
    }
    const minutes = Math.min(WORK_MINUTES.max, Math.max(WORK_MINUTES.min, typed));
    setText(String(minutes));
    if (minutes !== value) onChange(minutes);
  };
  return (
    <label className="work-setup__row">
      <span className="work-setup__text">{m.every}</span>
      <input
        className="input input--number"
        type="number"
        min={WORK_MINUTES.min}
        max={WORK_MINUTES.max}
        value={text}
        onChange={(event) => setText(event.target.value)}
        onBlur={done}
        onKeyDown={(event) => {
          if (event.key === 'Enter') done();
        }}
      />
    </label>
  );
}

/** What stands in front of the number of a task that is copied. Saved when the user leaves the field. */
function Prefix({ value, onChange }: { value: string; onChange: (prefix: string) => void }) {
  const m = useMessages().work;
  const [text, setText] = useState(value);
  const done = () => {
    if (text.trim() !== value) onChange(text.trim());
  };
  return (
    <label className="work-setup__row">
      <span className="work-setup__text">
        {m.prefix}
        <small>{fill(m.prefixHint, { number: `${text.trim()}1234` })}</small>
      </span>
      <input
        className="input input--prefix"
        type="text"
        spellCheck={false}
        maxLength={20}
        placeholder="ABC-"
        value={text}
        onChange={(event) => setText(event.target.value)}
        onBlur={done}
        onKeyDown={(event) => {
          if (event.key === 'Enter') done();
        }}
      />
    </label>
  );
}
