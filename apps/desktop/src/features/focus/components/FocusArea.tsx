import { useCallback, useEffect, useRef, useState } from 'react';

import { errorMessage, fill, FOCUS_RANGES, type FocusPlan, type FocusState, type FocusTimer } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';
import { settle } from '@/shared/state/settle';

import { focusApi } from '../api';
import { endOf, samePlan } from '../utils/plan';
import { Decorations } from './Decorations';
import { Dial } from './Dial';
import { Ring } from './Ring';

/** A changed plan is saved once it has rested for this many milliseconds. */
const SAVE_MS = 500;
/** "Done at 23:25" is worked out again this often. */
const END_MS = 10_000;

const pad = (n: number) => String(n).padStart(2, '0');
const clock = (seconds: number) => `${pad(Math.floor(seconds / 60))}:${pad(seconds % 60)}`;

/** The state with the moment it arrived, from which the clock on the page runs on by itself. */
interface Loaded {
  state: FocusState;
  at: number;
}

/** Tab "Focus" of Settings: the clock with its plan, what was done so far, and the decorations. */
export function FocusArea() {
  const m = useMessages();
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [error, setError] = useState<string | null>(null);

  const show = useCallback((state: FocusState) => {
    setLoaded((current) => ({ state: settle(current?.state ?? null, state), at: performance.now() }));
    setError(null);
  }, []);
  const run = useCallback((task: Promise<FocusState>) => task.then(show, (e) => setError(errorMessage(e))), [show]);

  useEffect(() => {
    const load = () => void run(focusApi.state());
    const unlisten = focusApi.onChanged(show);
    void unlisten.then(load, load);
    // Coming back to the window after midnight or after the computer slept.
    window.addEventListener('focus', load);
    return () => {
      window.removeEventListener('focus', load);
      unlisten.then((stop) => stop()).catch(() => {});
    };
  }, [run, show]);

  if (!loaded) return error && <p className="error">{error}</p>;
  const { state, at } = loaded;
  const { timer } = state;
  const time =
    state.minutes < 60
      ? fill(m.focus.minutes, { n: state.minutes })
      : fill(m.focus.hours, { h: Math.floor(state.minutes / 60), m: state.minutes % 60 });

  return (
    <>
      <div className="focus-stage">
        <Planned plan={state.plan} away={timer !== null} run={run} />
        {timer && <Running key={`${timer.round}-${timer.working}`} timer={timer} at={at} run={run} />}
      </div>
      <dl className="focus-stats">
        <div>
          <dt>{m.focus.today}</dt>
          <dd>{fill(m.focus.sessions, { n: state.today })}</dd>
        </div>
        <div>
          <dt>{m.focus.total}</dt>
          <dd>{fill(m.focus.sessions, { n: state.rounds })}</dd>
        </div>
        <div>
          <dt>{m.focus.time}</dt>
          <dd>{time}</dd>
        </div>
      </dl>
      <Decorations owned={state.owned} placed={state.placed} onPlace={(key) => void run(focusApi.place(key))} />
      {error && <p className="error">{error}</p>}
    </>
  );
}

type Run = (task: Promise<FocusState>) => Promise<void>;

function Running({ timer, at, run }: { timer: FocusTimer; at: number; run: Run }) {
  const m = useMessages();
  const [now, setNow] = useState(at);
  useEffect(() => {
    const handle = setInterval(() => setNow(performance.now()), 250);
    return () => clearInterval(handle);
  }, []);
  const left = Math.min(timer.total, Math.max(0, Math.ceil(timer.left - Math.max(0, now - at) / 1000)));

  return (
    <section className={`focus-card focus-card--running${timer.working ? '' : ' focus-card--rest'}`}>
      <div className="focus-card__head">
        <span>{timer.working ? m.focus.work : m.focus.rest}</span>
        <span
          className="focus-card__rounds"
          role="img"
          aria-label={fill(m.focus.round, { round: timer.round, rounds: timer.rounds })}
        >
          {Array.from({ length: timer.rounds }, (_, i) => {
            const done = i + 1 < timer.round || (i + 1 === timer.round && !timer.working);
            const kind = done ? 'done' : i + 1 === timer.round ? 'now' : 'next';
            return <i key={i} className={`focus-card__round focus-card__round--${kind}`} />;
          })}
        </span>
      </div>
      <Ring share={left / timer.total} tone={timer.working ? 'work' : 'rest'}>
        <span className="ring__clock" role="timer">
          {clock(left)}
        </span>
      </Ring>
      <div className="focus-card__actions">
        <button type="button" className="button button--quiet" onClick={() => void run(focusApi.stop())}>
          {m.focus.stop}
        </button>
        {!timer.working && (
          <button type="button" className="button button--primary" onClick={() => void run(focusApi.skipRest())}>
            {m.focus.skip}
          </button>
        )}
      </div>
    </section>
  );
}

const PARTS = ['work', 'rest', 'rounds'] as const;

/**
 * The plan on one dial: the row below chooses which of its three numbers the dial turns. While the clock runs it is
 * `away`: out of sight and out of reach, but its room stays.
 */
function Planned({ plan, away, run }: { plan: FocusPlan; away: boolean; run: Run }) {
  const m = useMessages();
  const [draft, setDraft] = useState(plan);
  const [part, setPart] = useState<keyof FocusPlan>('work');
  const [now, setNow] = useState(() => new Date());
  const saved = useRef(plan);
  const save = useCallback(async (next: FocusPlan) => {
    if (samePlan(next, saved.current)) return;
    saved.current = next;
    await focusApi.setPlan(next);
  }, []);

  useEffect(() => {
    const handle = setInterval(() => setNow(new Date()), END_MS);
    return () => clearInterval(handle);
  }, []);
  useEffect(() => {
    if (samePlan(draft, saved.current)) return;
    const handle = setTimeout(() => void run(save(draft).then(focusApi.state)), SAVE_MS);
    return () => clearTimeout(handle);
  }, [draft, run, save]);

  const names: Record<keyof FocusPlan, string> = { work: m.focus.work, rest: m.focus.rest, rounds: m.focus.rounds };
  const unit = (id: keyof FocusPlan) => (id === 'rounds' ? undefined : m.focus.unit);
  const end = endOf(draft, now);

  return (
    <section className={`focus-card focus-card--idle${away ? ' focus-card--away' : ''}`} inert={away}>
      <Dial
        key={part}
        label={names[part]}
        unit={unit(part)}
        tone={part}
        value={draft[part]}
        range={FOCUS_RANGES[part]}
        onChange={(value) => setDraft((old) => ({ ...old, [part]: value }))}
      />
      <div className="focus-card__plan" role="radiogroup">
        {PARTS.map((id) => (
          <button
            key={id}
            type="button"
            role="radio"
            aria-checked={part === id}
            className={part === id ? `plan-part plan-part--${id} plan-part--active` : `plan-part plan-part--${id}`}
            onClick={() => setPart(id)}
          >
            <span className="plan-part__name">{names[id]}</span>
            <span className="plan-part__value">
              {draft[id]}
              {unit(id) && <small> {unit(id)}</small>}
            </span>
          </button>
        ))}
      </div>
      <p className="focus-card__end">
        {fill(m.focus.ends, { time: `${pad(end.getHours())}:${pad(end.getMinutes())}` })}
      </p>
      <div className="focus-card__actions">
        <button
          type="button"
          className="button button--primary"
          onClick={() => void run(save(draft).then(focusApi.start))}
        >
          {m.focus.start}
        </button>
      </div>
      <p className="hint focus-card__hint">
        {m.focus.adjust}
        <br />
        {m.focus.hint}
      </p>
    </section>
  );
}
