import { useContext, type ReactNode } from 'react';
import ReactMarkdown, { type Components } from 'react-markdown';
import remarkGfm from 'remark-gfm';

import { LangContext, useMessages } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';

/** Opens in the browser, where the user is signed in. */
export function WebLink({
  href,
  className,
  title,
  children,
}: {
  href: string | undefined;
  className?: string;
  title?: string;
  children: ReactNode;
}) {
  return (
    <a
      className={className}
      title={title}
      href={href}
      onClick={(event) => {
        event.preventDefault();
        if (href && /^https?:\/\//.test(href)) {
          settingsApi.openLink(href).catch((e: unknown) => console.warn('Could not open the link:', e));
        }
      }}
    >
      {children}
    </a>
  );
}

const components: Components = {
  a: ({ href, children }) => <WebLink href={href}>{children}</WebLink>,
  // A picture needs the sign-in of the browser, and nothing may be loaded from elsewhere just by looking at a task.
  img: function Picture({ src }) {
    const m = useMessages().work;
    return <WebLink href={typeof src === 'string' ? src : undefined}>{m.picture}</WebLink>;
  },
};

/** The text of a task or of a comment, as the server keeps it. */
export function TaskMarkdown({ text }: { text: string }) {
  // Also draws the word for a picture again after a change of the language.
  const lang = useContext(LangContext);
  return (
    <div className="md">
      <ReactMarkdown key={lang} remarkPlugins={[remarkGfm]} components={components}>
        {text}
      </ReactMarkdown>
    </div>
  );
}
