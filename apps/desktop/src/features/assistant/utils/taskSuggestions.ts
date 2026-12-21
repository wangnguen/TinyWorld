import { fold, TASK_COMMANDS, taskNames, type Lang, type TaskCommand } from '@tinyworld/core';

/** Match names or descriptions and fall back to common commands. */
export function suggestFor(text: string, lang: Lang, titleOf: (c: TaskCommand) => string): TaskCommand[] {
  const words = fold(text.replace(/^\//, ''))
    .split(' ')
    .filter((w) => w.length >= 2);
  const scored = TASK_COMMANDS.map((command) => {
    const haystack = fold(`${taskNames(command).join(' ')} ${titleOf(command)} ${command.names[lang]}`);
    return { command, score: words.filter((w) => haystack.includes(w) || w.includes(command.names[lang])).length };
  }).filter((s) => s.score > 0);
  scored.sort((a, b) => b.score - a.score);
  const picked = scored.slice(0, 4).map((s) => s.command);
  return picked.length > 0 ? picked : TASK_COMMANDS.filter((c) => ['yt', 'app', 'web', 'vol'].includes(c.id));
}
