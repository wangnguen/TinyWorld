import { useEffect, useEffectEvent, useState, type ReactNode } from 'react';

import { errorMessage, fill, type ChatImage, type FollowUp } from '@tinyworld/core';

import { useMessages } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';

import { parseReply, type Inline } from '../utils/markdown';
import { type Line } from '../utils/prompt';

/** Duration of the copy confirmation in milliseconds. */
const COPIED_MS = 1500;
/** Reveal at least this many characters per frame and a fraction of the backlog to keep up with streaming. */
const REVEAL_MIN = 3;
const REVEAL_CATCH_UP = 15;

/** A chat row can also be a notice or a restart marker after a long conversation times out. See turnsOf. */
export interface Entry extends Line {
  id: number;
  /** Show suggested questions only under the most recent pet reply. */
  followUps?: FollowUp[];
  /** Show Google image results below the reply. */
  images?: ChatImage[];
  /** Partial reply received via onChatPartial, still waiting for the final result. */
  streaming?: boolean;
}

/** Reveal more characters per frame as the backlog grows. Continue when a streaming reply gets longer. */
function useReveal(text: string, animate: boolean): [string, boolean] {
  const [shown, setShown] = useState(animate ? 0 : text.length);
  useEffect(() => {
    if (shown >= text.length) return;
    const frame = requestAnimationFrame(() =>
      setShown((n) => Math.min(text.length, n + Math.max(REVEAL_MIN, Math.ceil((text.length - n) / REVEAL_CATCH_UP)))),
    );
    return () => cancelAnimationFrame(frame);
  }, [shown, text]);
  let n = Math.min(shown, text.length);
  // Keep surrogate pairs intact when revealing emoji.
  if (n < text.length && /[\uD800-\uDBFF]/.test(text[n - 1] ?? '')) n += 1;
  return [text.slice(0, n), n >= text.length];
}

/** Notify the parent as the reply grows. Wait for the final text before showing images, copy and follow-up actions. */
export function Message({
  entry,
  name,
  footer,
  onGrow,
}: {
  entry: Entry;
  name: string;
  footer?: ReactNode;
  onGrow: () => void;
}) {
  const m = useMessages();
  const [copied, setCopied] = useState(false);
  const [shown, revealed] = useReveal(entry.text, entry.kind === 'pet');
  const done = revealed && !entry.streaming;
  const notifyGrowth = useEffectEvent(onGrow);
  useEffect(() => {
    if (entry.kind === 'pet') notifyGrowth();
  }, [shown.length, done, entry.kind]);
  if (entry.kind === 'user') return <div className="msg msg--user">{entry.text}</div>;
  if (entry.kind === 'restart') {
    return (
      <div className="msg msg--pet">
        <span className="msg__name">{name}</span>
        <p>{entry.text}</p>
      </div>
    );
  }
  const copy = () => {
    navigator.clipboard
      .writeText(entry.text)
      .then(() => {
        setCopied(true);
        window.setTimeout(() => setCopied(false), COPIED_MS);
      })
      .catch((e: unknown) => console.warn('Không chép được:', e));
  };
  return (
    <>
      <div className="msg msg--pet">
        <span className="msg__name">{name}</span>
        <Reply text={shown} />
        {done && entry.images && entry.images.length > 0 && (
          <div className="msg__images">
            {entry.images.map((image) => (
              <button
                key={image.src}
                type="button"
                className="msg__image"
                title={fill(m.chat.imageSource, { title: image.title, site: image.site }).trim()}
                onClick={() =>
                  settingsApi
                    .openLink(image.page)
                    .catch((e: unknown) => console.warn('Không mở được link:', errorMessage(e)))
                }
              >
                <img
                  src={image.src}
                  alt={image.title}
                  width={image.width || undefined}
                  height={image.height || undefined}
                />
              </button>
            ))}
          </div>
        )}
        {done && (
          <button type="button" className="msg__copy" onClick={copy}>
            {copied ? m.chat.copied : m.chat.copy}
          </button>
        )}
      </div>
      {done && footer}
    </>
  );
}

function Reply({ text }: { text: string }) {
  return (
    <>
      {parseReply(text).map((block, i) => {
        switch (block.kind) {
          case 'heading':
            return (
              <p key={i} className="md-heading">
                <Inlines parts={block.content} />
              </p>
            );
          case 'code':
            return (
              <pre key={i} className="md-code">
                {block.text}
              </pre>
            );
          case 'list': {
            const items = block.items.map((item, j) => (
              <li key={j}>
                <Inlines parts={item} />
              </li>
            ));
            return block.ordered ? <ol key={i}>{items}</ol> : <ul key={i}>{items}</ul>;
          }
          default:
            return (
              <p key={i}>
                {block.lines.map((line, j) => (
                  <span key={j}>
                    {j > 0 && <br />}
                    <Inlines parts={line} />
                  </span>
                ))}
              </p>
            );
        }
      })}
    </>
  );
}

function Inlines({ parts }: { parts: Inline[] }): ReactNode {
  return parts.map((part, i) => {
    switch (part.kind) {
      case 'bold':
        return <strong key={i}>{part.text}</strong>;
      case 'italic':
        return <em key={i}>{part.text}</em>;
      case 'code':
        return <code key={i}>{part.text}</code>;
      case 'link':
        return (
          <a
            key={i}
            href={part.url}
            title={part.url}
            onClick={(event) => {
              event.preventDefault();
              settingsApi
                .openLink(part.url)
                .catch((e: unknown) => console.warn('Không mở được link:', errorMessage(e)));
            }}
          >
            {part.text}
          </a>
        );
      default:
        return <span key={i}>{part.text}</span>;
    }
  });
}
