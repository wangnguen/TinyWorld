import { errorMessage, fill } from '@tinyworld/core';

import { useLang, useMessages } from '@/shared/i18n';
import { settingsApi } from '@/shared/settings/api';

import type { Update } from '../hooks/useUpdate';

const megabytes = (bytes: number, locale: string) =>
  `${(bytes / 1024 / 1024).toLocaleString(locale, { maximumFractionDigits: 1 })} MB`;

/** Thẻ "Có bản mới" ngay dưới đầu trang: cập nhật ngay (tải, cài đè, tự mở lại) hoặc xem có gì mới. */
export function UpdateCard({ update }: { update: Update }) {
  const { info, phase, progress, message, install } = update;
  const m = useMessages();
  const locale = useLang() === 'vi' ? 'vi-VN' : 'en-US';
  if (!info) return null;
  const percent = progress && progress.total > 0 ? Math.floor((progress.received / progress.total) * 100) : 0;
  const openPage = () =>
    settingsApi
      .openLink(info.page)
      .catch((e: unknown) => console.warn('Không mở được trang bản mới:', errorMessage(e)));

  let detail = fill(m.update.detail, { current: info.current, size: megabytes(info.size, locale) });
  if (phase === 'downloading') detail = fill(m.update.downloading, { percent });
  else if (phase === 'restarting') detail = m.update.restarting;

  return (
    <section className="update" aria-live="polite">
      <div className="update__text">
        <strong>{fill(m.update.available, { version: info.version })}</strong>
        <small>{detail}</small>
      </div>
      <div className="update__actions">
        <button type="button" className="button button--quiet" onClick={openPage}>
          {m.update.whatsNew}
        </button>
        <button type="button" className="button button--primary" disabled={phase !== 'idle'} onClick={install}>
          {m.update.install}
        </button>
      </div>
      {message && <p className="update__message">{message}</p>}
      {phase === 'downloading' && <span className="update__bar" style={{ width: `${percent}%` }} />}
    </section>
  );
}

/**
 * Nút nhỏ "Kiểm tra bản mới" dưới dòng phiên bản ở đầu trang; bấm xong câu kết quả hiện thế chỗ vài giây.
 * Đã có thẻ bản mới thì ẩn (thẻ lo hết).
 */
export function UpdateCheck({ update }: { update: Update }) {
  const { info, phase, message, upToDate, check } = update;
  const m = useMessages();
  if (info) return null;
  const said = message ?? (upToDate ? m.update.latest : null);
  if (said && phase === 'idle') return <p className="hero__check hero__check--message">{said}</p>;
  return (
    <button type="button" className="hero__check" disabled={phase !== 'idle'} onClick={check}>
      {phase === 'checking' ? m.update.checking : m.update.check}
    </button>
  );
}
