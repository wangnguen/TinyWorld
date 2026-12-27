import {
  fold,
  TASK_COMMANDS,
  taskNames,
  type Lang,
  type Messages,
  type TaskCommand,
  type TaskTargets,
} from '@tinyworld/core';

import { calculate } from './calculator';

/** Most app, website and command matches shown at once. */
const MATCHES_MAX = 6;
/** Longer queries also match in the middle of a name. */
const MIDDLE_QUERY = 3;
const WEB_ADDRESS = /^(https?:\/\/\S+|[\w-]+(\.[\w-]+)*\.[a-z]{2,}(\/\S*)?)$/i;
const OPEN_VERB = /^(?:mở|mo|open|bật|bat)\s+(?=\S)/i;

/** One line of the result list. Picking it runs a task, or fills the box when the command still needs text. */
export interface TaskRow {
  key: string;
  label: string;
  detail: string;
  run?: string;
  fill?: string;
  /** Result of a calculation: picking the row copies it. */
  copy?: string;
  /** Name of the command, app or website, for Tab to finish. Rows made from the typed text have none. */
  name?: string;
}

export interface RowContext {
  lang: Lang;
  /** Pet name for the "ask" row. */
  name: string;
  m: Messages;
  targets: TaskTargets | null;
  /** The pet can do the typed text as is. */
  understood: boolean;
}

const slash = (command: TaskCommand, lang: Lang) => `/${command.names[lang]}`;

const commandNamed = (typed: string) => TASK_COMMANDS.find((c) => taskNames(c).includes(fold(typed)));

const textOf = (command: TaskCommand, m: Messages): { title: string; args: string } => {
  const text = m.tasks.commands[command.id as keyof typeof m.tasks.commands];
  return { title: text?.title ?? command.id, args: text && 'args' in text ? text.args : '' };
};

/** 0 for an exact name, then prefixes, word prefixes and other matches; null for no match. */
function rank(name: string, query: string): number | null {
  const folded = fold(name);
  if (folded === query) return 0;
  if (folded.startsWith(query)) return 1;
  if (folded.split(/[^a-z0-9]+/).some((word) => word.startsWith(query))) return 2;
  return query.length >= MIDDLE_QUERY && folded.includes(query) ? 3 : null;
}

/** "/remind " with nothing after it: the tab shows the reminder form. */
export function asksReminder(input: string): boolean {
  const [, name = ''] = /^\s*\/(\S+)\s+$/.exec(input) ?? [];
  return commandNamed(name)?.id === 'remind';
}

/**
 * What Tab writes in the box: the name being typed, finished ("/y" to "/yt ", "we" to "web "). Null when `row` is not
 * such a name or the box already says it.
 */
export function completion(row: TaskRow | undefined, input: string, context: RowContext): string | null {
  if (!row?.name) return null;
  // Commands that take text end with a space, ready for it.
  const space = row.name.endsWith(' ') ? ' ' : '';
  const slashed = row.fill ?? `${row.run}${space}`;
  // Without a slash the plain name is enough, unless it would mean something else.
  const plain = !input.trimStart().startsWith('/') && !asksReminder(slashed);
  const text = plain && taskRows(row.name, context)[0]?.key === row.key ? row.name : slashed;
  return text === input ? null : text;
}

function commandRow(command: TaskCommand, { lang, m }: RowContext): TaskRow {
  const { title, args } = textOf(command, m);
  const name = slash(command, lang);
  return {
    key: `command:${command.id}`,
    label: title,
    detail: args ? `${name} ${args}` : name,
    name: command.arg === 'none' ? command.names[lang] : `${command.names[lang]} `,
    // The reminder command opens its form.
    ...(command.arg === 'required' || command.id === 'remind' ? { fill: `${name} ` } : { run: name }),
  };
}

/** Commands, websites and apps matching `query`, best match first. */
function matches(query: string, context: RowContext, pools: ('commands' | 'sites' | 'apps')[]): TaskRow[] {
  const { m, targets } = context;
  const found: { row: TaskRow; rank: number }[] = [];
  const add = (row: TaskRow, score: number | null) => {
    if (score !== null) found.push({ row, rank: score });
  };
  for (const pool of pools) {
    if (pool === 'commands') {
      for (const command of TASK_COMMANDS) {
        const scores = [...taskNames(command), textOf(command, m).title]
          .map((name) => rank(name, query))
          .filter((score) => score !== null);
        add(commandRow(command, context), scores.length > 0 ? Math.min(...scores) : null);
      }
      continue;
    }
    const site = pool === 'sites';
    for (const name of targets?.[pool] ?? []) {
      const run = `${site ? '/web' : '/app'} ${name}`;
      add({ key: run, label: name, detail: site ? m.tasks.sites : m.tasks.apps, run, name }, rank(name, query));
    }
  }
  // Sorting is stable, so equal matches keep their order: commands, websites, then the most used apps.
  return found
    .sort((a, b) => a.rank - b.rank)
    .slice(0, MATCHES_MAX)
    .map((f) => f.row);
}

/** Text that starts with "/". */
function slashRows(input: string, context: RowContext): TaskRow[] {
  const { lang, m } = context;
  const [, name = '', argument] = /^\/(\S*)(?:\s+(.*))?$/s.exec(input) ?? [];
  if (argument === undefined) {
    if (!name) return TASK_COMMANDS.map((command) => commandRow(command, context));
    return matches(fold(name), context, ['commands', 'sites', 'apps']);
  }
  const command = commandNamed(name);
  const text = argument.trim();
  if (!command) return [];
  if (command.id === 'app' || command.id === 'web') {
    const found = matches(fold(text), context, [command.id === 'app' ? 'apps' : 'sites']);
    if (found.length > 0 || !text) return found;
  }
  if (!text && command.id === 'remind') {
    return [{ key: 'pending', label: m.tasks.reminder.pending, detail: '', run: slash(command, lang) }];
  }
  if (!text) return [commandRow(command, context)];
  return [{ key: 'typed', label: text, detail: textOf(command, m).title, run: `${slash(command, lang)} ${text}` }];
}

/** Rows for the typed text. The first one is what Enter runs. */
export function taskRows(input: string, context: RowContext): TaskRow[] {
  const text = input.trim();
  if (!text) return [];
  if (text.startsWith('/')) return slashRows(input.trimStart(), context);
  const { lang, name, m, understood } = context;
  const rows: TaskRow[] = [];
  const answer = calculate(text, lang);
  const result = answer && { key: 'answer', label: answer.text, detail: m.tasks.copyAnswer, copy: answer.text };
  if (result && answer.sure) rows.push(result);
  if (WEB_ADDRESS.test(text)) {
    rows.push({ key: 'address', label: text, detail: m.tasks.commands.web.title, run: `/web ${text}` });
  }
  // "yt lofi" works like "/yt lofi". Single letters stay plain text.
  const [, word = '', argument = ''] = /^(\S+)\s+(.+)$/s.exec(text) ?? [];
  const command = word.length > 1 ? commandNamed(word) : undefined;
  if (command && command.arg !== 'none') {
    const run = `${slash(command, lang)} ${argument}`;
    if (command.id === 'app' || command.id === 'web') {
      rows.push(...matches(fold(argument), context, [command.id === 'app' ? 'apps' : 'sites']));
    } else {
      rows.push({ key: 'typed', label: argument, detail: textOf(command, m).title, run });
    }
  }
  const opening = text.replace(OPEN_VERB, '');
  rows.push(...matches(fold(opening), context, opening === text ? ['commands', 'sites', 'apps'] : ['sites', 'apps']));
  // A sentence such as "turn the volume up". App names and commands above already cover the rest.
  if (understood && (rows.length === 0 || (!command && opening === text && /\s/.test(text)))) {
    rows.push({ key: 'ask', label: text, detail: m.tasks.ask.replace('{name}', () => name), run: text });
  }
  // Text that is nothing else is searched on the web.
  if (command?.id !== 'gg') rows.push({ key: 'google', label: text, detail: m.tasks.google, run: `/gg ${text}` });
  if (command?.id !== 'yt') {
    rows.push({ key: 'youtube', label: text, detail: m.tasks.youtube, run: `/yt ${text}` });
  }
  if (result && !answer.sure) rows.push(result);
  return rows.filter((row, i) => rows.findIndex((other) => other.key === row.key) === i);
}

/** Readable row for a task that ran before, such as "/app Zalo". */
export function recentRow(run: string, m: Messages): TaskRow {
  const [, name = '', argument = ''] = /^\/(\S+)(?:\s+(.+))?$/s.exec(run) ?? [];
  const command = commandNamed(name);
  if (!command) return { key: `recent:${run}`, label: run, detail: '', run };
  const { title } = textOf(command, m);
  const detail = command.id === 'app' ? m.tasks.apps : command.id === 'web' ? m.tasks.sites : title;
  return { key: `recent:${run}`, label: argument || title, detail: argument ? detail : '', run };
}
