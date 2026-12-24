import { fill, type Messages, type Quest } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';

function questText(m: Messages, quest: Quest): string {
  const { quests } = m.fish;
  const n = quest.need;
  if (quest.kind === 'weather') return fill(quests.weather, { n, when: quests.when[quest.weather] });
  if (quest.kind === 'size') return fill(quests.size, { n, size: quest.size });
  return fill(quests[quest.kind], { n });
}

/** Today's three quests with their progress. The coins arrive by themselves with the last fish. */
export function Quests({ quests }: { quests: Quest[] }) {
  const m = useMessages();
  const done = (quest: Quest) => quest.have >= quest.need;
  return (
    <section className="quests">
      <h2 className="pond-now__label">{m.fish.quests.title}</h2>
      {quests.every(done) ? (
        <p className="quests__done">{m.fish.quests.done}</p>
      ) : (
        <ul className="quests__list">
          {quests.map((quest) => (
            <li key={quest.kind} className={done(quest) ? 'quest quest--done' : 'quest'}>
              <span className="quest__mark" aria-hidden="true">
                <svg viewBox="0 0 12 12">
                  <path d="M3 6.2 5.2 8.4 9 4" />
                </svg>
              </span>
              <span className="quest__text">{questText(m, quest)}</span>
              <span className="quest__count">
                {fill(m.fish.quests.progress, { have: quest.have, need: quest.need })}
              </span>
              <span className="quest__reward">{fill(m.fish.quests.reward, { coins: quest.reward })}</span>
              <progress className="quest__bar" max={quest.need} value={quest.have} aria-label={questText(m, quest)} />
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
