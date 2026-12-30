import type { WorkComment, WorkTask } from '@tinyworld/core';

import { SteadyText } from '@/components/ui/SteadyText';
import { useMessages } from '@/shared/i18n';

import { useCopy } from '../hooks/useCopy';

/** Copies the address of a comment on the web, to send it to somebody who should look at it. */
export function CopyLink({ task, comment }: { task: WorkTask; comment: WorkComment }) {
  const m = useMessages().work;
  const { done, copy } = useCopy();
  const page = `${task.url}/activity`;
  return (
    <button
      type="button"
      className={done ? 'work-link work-link--done' : 'work-link'}
      title={m.copyLinkHint}
      onClick={() => copy(comment.anchor ? `${page}#${comment.anchor}` : page)}
    >
      <SteadyText among={[m.copyLink, m.copied]}>{done ? m.copied : m.copyLink}</SteadyText>
    </button>
  );
}
