import { NodeViewWrapper, type NodeViewProps } from '@tiptap/react';

import { RichEditor } from '@/components/editor/RichEditor';
import { SteadyText } from '@/components/ui/SteadyText';
import { useMessages } from '@/shared/i18n';

import { isBlank, type WorkBook } from '../hooks/useWork';
import { pastedPicture, storePasted } from '../utils/pasted';

function PastedPicture({ node }: NodeViewProps) {
  const m = useMessages().notes.format;
  const png = pastedPicture(String(node.attrs.src));
  return (
    <NodeViewWrapper as="span" className="note-image-node" contentEditable={false}>
      <span className="note-image">
        {png ? <img src={`data:image/png;base64,${png}`} alt={m.image} draggable={false} /> : m.image}
      </span>
    </NodeViewWrapper>
  );
}

const PICTURES = { store: storePasted, View: PastedPicture };

/** Writes a comment on the server, with the editor of the notes. Enter is a new line, since the client reads it. */
export function Reply({ task, book }: { task: number; book: WorkBook }) {
  const m = useMessages().work;
  const text = book.drafts[task] ?? '';
  const busy = book.sending === task;
  const problem = book.unsent?.id === task ? (book.unsent.message ?? m.pictureLost) : null;
  return (
    <div
      className="work-reply"
      // Before the editor, for which these keys are a new line.
      onKeyDownCapture={(event) => {
        if (event.key !== 'Enter' || !(event.ctrlKey || event.metaKey)) return;
        if (!(event.target as Element).closest('.tiptap')) return;
        event.preventDefault();
        event.stopPropagation();
        book.send(task);
      }}
    >
      <div className="work-reply__box" inert={busy}>
        <RichEditor
          // Empty again after an answer was sent.
          key={book.sent[task] ?? 0}
          value={text}
          label={m.reply}
          placeholder={m.reply}
          pictures={PICTURES}
          onChange={(markdown) => book.setDraft(task, markdown)}
        />
      </div>
      <div className="work-reply__row">
        <small className={problem ? 'work-reply__error' : undefined}>{problem ?? m.sendHint}</small>
        <button
          type="button"
          className="notes__add"
          disabled={book.sending !== null || isBlank(text)}
          onClick={() => book.send(task)}
        >
          <SteadyText among={[m.send, m.sending]}>{busy ? m.sending : m.send}</SteadyText>
        </button>
      </div>
    </div>
  );
}
