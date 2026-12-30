import { useEffect, useEffectEvent, useRef, useState, type ReactNode } from 'react';

import { errorMessage, fill, fold, type WorkTask } from '@tinyworld/core';

import { SteadyText } from '@/components/ui/SteadyText';
import { useLang, useMessages } from '@/shared/i18n';

import type { WorkBook } from '../hooks/useWork';
import { moment } from '../utils/days';
import { CopyLink } from './CopyLink';
import { CopyNumber } from './CopyNumber';
import { Mark } from './Mark';
import { Reply } from './Reply';
import { StatusMenu } from './StatusMenu';
import { TaskMarkdown, WebLink } from './TaskMarkdown';

/** The tasks of the user: a list on the left, and everything about the chosen one on the right. */
export function WorkPage({ book }: { book: WorkBook }) {
  const m = useMessages().work;
  const lang = useLang();
  const [query, setQuery] = useState('');
  const search = useRef<HTMLInputElement>(null);
  const { state, picked } = book;

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey || event.key.toLowerCase() !== 'f')
        return;
      event.preventDefault();
      search.current?.focus();
      search.current?.select();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const loaded = state !== null;
  const refresh = useEffectEvent(() => {
    // The window stays ready out of sight, where nobody looks at it.
    if (document.hasFocus()) book.refresh();
  });
  useEffect(() => {
    if (!loaded) return;
    refresh();
    const onFocus = () => refresh();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [loaded]);

  if (!state) return <main className="work">{book.error && <p className="notes__error">{book.error}</p>}</main>;

  const wanted = fold(query);
  const matches = (task: WorkTask) => !wanted || fold(`#${task.id} ${task.title} ${task.note}`).includes(wanted);
  const open = state.tasks.filter(matches);
  const done = state.done.filter(matches);
  const task = [...state.tasks, ...state.done].find((one) => one.id === picked);
  const problem = book.error ?? (state.problem && errorMessage(state.problem));
  const read = state.readAt === null ? m.never : fill(m.readAt, { time: moment(new Date(state.readAt * 1000), lang) });
  const row = (one: WorkTask) => (
    <li key={one.id} className="work-item">
      <TaskRow task={one} active={one.id === picked} onPick={() => book.pick(one.id)} />
      <CopyNumber id={one.id} prefix={state.options.prefix} />
    </li>
  );

  return (
    <main className="work">
      <header className="notes__head">
        <h1>{m.title}</h1>
        <input
          ref={search}
          className="notes__search"
          type="search"
          placeholder={m.search}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
        />
        <button type="button" className="notes__export" disabled={book.reading} onClick={book.read}>
          {m.read}
        </button>
      </header>
      <p className={problem ? 'work__status work__status--problem' : 'work__status'} title={problem ?? undefined}>
        {problem ?? read}
      </p>
      <div className="work__columns">
        <div className="work__list">
          {open.length === 0 && done.length === 0 && <p className="notes__empty">{wanted ? m.emptySearch : m.empty}</p>}
          <ul>{open.map(row)}</ul>
          {done.length > 0 && (
            <>
              <h2 className="notes__section-title">
                {m.done} <small>{done.length}</small>
              </h2>
              <ul>{done.map(row)}</ul>
            </>
          )}
        </div>
        {task ? (
          <TaskView
            key={task.id}
            task={task}
            prefix={state.options.prefix}
            closed={state.done.includes(task)}
            onSee={() => book.see(task.id)}
            onPin={(pinned) => book.pin(task.id, pinned)}
            onNote={(note) => book.setNote(task.id, note)}
            status={
              <StatusMenu
                status={state.done.includes(task) ? { name: m.done, color: 'var(--ok)' } : task.status}
                version={task.version}
                disabled={state.done.includes(task)}
                onAsk={() => book.askStatuses(task)}
                onPick={(status) => book.setStatus(task, status)}
              />
            }
            reply={<Reply task={task.id} book={book} />}
          />
        ) : (
          <p className="notes__empty">{m.pick}</p>
        )}
      </div>
    </main>
  );
}

function TaskRow({ task, active, onPick }: { task: WorkTask; active: boolean; onPick: () => void }) {
  const m = useMessages().work;
  const news = task.fresh ? m.fresh : task.unread > 0 ? fill(m.unread, { count: task.unread }) : null;
  return (
    <button
      type="button"
      className={active ? 'work-row work-row--active' : 'work-row'}
      aria-current={active}
      style={{ borderLeftColor: task.priority.color ?? 'var(--line-strong)' }}
      onClick={onPick}
    >
      <span className="work-row__top">
        {/* Room for the number, which is a button of its own beside this one. */}
        <span />
        {news && <span className="work-new">{news}</span>}
      </span>
      <strong>{task.title}</strong>
      <span className="work-row__facts">
        <Mark label={task.priority} />
        <Mark label={task.status} />
      </span>
    </button>
  );
}

function TaskView({
  task,
  prefix,
  closed,
  onSee,
  onPin,
  onNote,
  status,
  reply,
}: {
  task: WorkTask;
  /** Stands in front of the number when it is copied. */
  prefix: string;
  closed: boolean;
  onSee: () => void;
  onPin: (pinned: boolean) => void;
  onNote: (note: string) => void;
  /** Where the user sees and changes the status. */
  status: ReactNode;
  /** Where the user answers. */
  reply: ReactNode;
}) {
  const m = useMessages().work;
  const lang = useLang();
  // What was new when the task was opened stays marked while the user reads it.
  const [seen] = useState(task.seen);
  // Somebody who comes for a new comment need not look for it below a long text.
  const chat = useRef<HTMLElement>(null);
  const goToChat = useEffectEvent(() => {
    if (task.unread > 0) chat.current?.scrollIntoView({ block: 'start' });
  });
  useEffect(() => goToChat(), []);
  const comments = [...task.comments].reverse();
  const isNew = task.fresh || task.unread > 0;

  // A window in the background is not looked at.
  const look = useEffectEvent(() => {
    if (isNew && document.hasFocus()) onSee();
  });
  useEffect(() => {
    look();
    const onFocus = () => look();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [isNew]);

  return (
    <article className="work-task">
      <header className="work-task__head">
        <h2>
          <CopyNumber id={task.id} prefix={prefix} />{' '}
          <WebLink href={task.url} title={m.open}>
            {task.title}
          </WebLink>
        </h2>
        <button
          type="button"
          className={task.pinned ? 'work-pin work-pin--on' : 'work-pin'}
          aria-pressed={task.pinned}
          // Only an open task can be on the screen.
          disabled={closed}
          onClick={() => onPin(!task.pinned)}
        >
          <SteadyText among={[m.pin, m.unpin]}>{task.pinned ? m.unpin : m.pin}</SteadyText>
        </button>
      </header>
      <div className="work-task__facts">
        <Mark label={task.priority} />
        {status}
      </div>
      {task.issues.length > 0 && (
        <section className="work-part work-part--issues">
          <h3>{m.issues}</h3>
          <ul>
            {task.issues.map((issue) => (
              <li key={issue.url}>
                <WebLink href={issue.url} title={issue.url}>
                  {fill(m.issue, { number: issue.number })}
                </WebLink>
              </li>
            ))}
          </ul>
        </section>
      )}
      <section className="work-part work-part--note">
        <h3>{m.note}</h3>
        <textarea
          rows={2}
          aria-label={m.note}
          placeholder={m.notePlaceholder}
          value={task.note}
          onChange={(event) => onNote(event.target.value)}
        />
      </section>
      <section className="work-part">
        <h3>{m.text}</h3>
        {task.text.trim() ? <TaskMarkdown text={task.text} /> : <p className="work-part__none">{m.noText}</p>}
      </section>
      <section ref={chat} className="work-part">
        <h3>
          {m.comments} <small>{comments.length}</small>
        </h3>
        {!closed && reply}
        {comments.length === 0 && <p className="work-part__none">{m.noComments}</p>}
        <ul className="work-chat">
          {comments.map((comment) => (
            <li key={comment.id} className={comment.mine ? 'work-chat__item work-chat__item--mine' : 'work-chat__item'}>
              <p className="work-chat__who">
                <strong>{comment.mine ? m.me : m.client}</strong>
                <time dateTime={comment.at}>{moment(new Date(comment.at), lang)}</time>
                {!comment.mine && comment.id > seen && <span className="work-new">{m.new}</span>}
                <CopyLink task={task} comment={comment} />
              </p>
              <TaskMarkdown text={comment.text} />
            </li>
          ))}
        </ul>
      </section>
    </article>
  );
}
