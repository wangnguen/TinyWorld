import { useEffect, useState } from 'react';

import { errorMessage, type UpdateInfo, type UpdateProgress } from '@tinyworld/core';

import { updateApi } from '../api';

/** Câu kết quả của nút Kiểm tra bản mới hiện chừng này ms rồi ẩn. */
const CHECK_MESSAGE_MS = 5_000;

type Phase = 'idle' | 'checking' | 'downloading' | 'restarting';

export interface Update {
  /** Bản mới (theo lần hỏi gần nhất), `null` nếu chưa thấy. */
  info: UpdateInfo | null;
  phase: Phase;
  progress: UpdateProgress | null;
  /** Câu báo lỗi khi hỏi hay tải. */
  message: string | null;
  /** Vừa bấm Kiểm tra bản mới và đang dùng bản mới nhất. */
  upToDate: boolean;
  check: () => void;
  install: () => void;
}

/** Trạng thái cập nhật cho cửa sổ Cài đặt: nghe Rust báo có bản mới, tiến độ tải (update.rs). */
export function useUpdate(): Update {
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [phase, setPhase] = useState<Phase>('idle');
  const [progress, setProgress] = useState<UpdateProgress | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [upToDate, setUpToDate] = useState(false);

  useEffect(() => {
    let alive = true;
    const unlisten = [updateApi.onUpdateAvailable(setInfo), updateApi.onUpdateProgress(setProgress)];
    updateApi
      .getUpdate()
      .then((next) => alive && next && setInfo(next))
      .catch((e: unknown) => console.warn('Không đọc được bản mới:', errorMessage(e)));
    return () => {
      alive = false;
      for (const promise of unlisten) promise.then((stop) => stop()).catch(() => {});
    };
  }, []);

  // Câu kết quả cạnh nút Kiểm tra bản mới tự ẩn; câu lỗi trong thẻ bản mới thì giữ tới lần bấm sau.
  useEffect(() => {
    if (!(message || upToDate) || phase !== 'idle' || info) return;
    const timer = window.setTimeout(() => {
      setMessage(null);
      setUpToDate(false);
    }, CHECK_MESSAGE_MS);
    return () => window.clearTimeout(timer);
  }, [message, upToDate, phase, info]);

  const check = () => {
    setPhase('checking');
    setMessage(null);
    setUpToDate(false);
    updateApi
      .checkUpdate()
      .then((next) => {
        setInfo(next);
        setUpToDate(!next);
      })
      .catch((e: unknown) => setMessage(errorMessage(e)))
      .finally(() => setPhase('idle'));
  };

  const install = () => {
    setPhase('downloading');
    setProgress(null);
    setMessage(null);
    updateApi
      .installUpdate()
      // Tải xong: app thoát, bộ cài chạy rồi tự mở lại TinyWorld.
      .then(() => setPhase('restarting'))
      .catch((e: unknown) => {
        setPhase('idle');
        setMessage(errorMessage(e));
      });
  };

  return { info, phase, progress, message, upToDate, check, install };
}
