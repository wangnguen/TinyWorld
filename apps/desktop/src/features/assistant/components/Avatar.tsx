import { useEffect, useRef } from 'react';

import { settingsApi } from '@/shared/settings/api';
import { listPacks, loadThumbnail, setUserPets } from '@/shared/sprites/sprites';
import { setSmoothing } from '@/shared/sprites/spriteSet';

import { HILL_FOOT } from '../utils/chatGeometry';

/** Header frame height in CSS pixels, including padding around the pet. */
const AVATAR_HEIGHT = 76;

/** Only load the idle strip for the pet facing the conversation on the header hill. */
export function Avatar({ pet }: { pet: string }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let cancelled = false;
    let timer = 0;
    // Imported pets live outside the bundle. Fetch their list from the overlay first.
    const known = listPacks().some((pack) => pack.id === pet);
    (known ? Promise.resolve() : settingsApi.listUserPets().then(setUserPets))
      .then(() => loadThumbnail(pet))
      .then(({ image, frames, fps, anchor, pixelArt, facing }) => {
        const canvas = ref.current;
        const ctx = canvas?.getContext('2d');
        if (cancelled || !canvas || !ctx) return;
        const { width, height } = frames[0];
        // Use integer upscaling to preserve pixel edges and fit oversized images to the frame.
        const fit = AVATAR_HEIGHT / height;
        const scale = fit >= 1 ? Math.round(fit) : fit;
        const flip = facing === 'right';
        const footX = (flip ? width - anchor.x : anchor.x) * scale;
        const dpr = window.devicePixelRatio || 1;
        canvas.width = Math.round(width * scale * dpr);
        canvas.height = Math.round(height * scale * dpr);
        Object.assign(canvas.style, {
          width: `${width * scale}px`,
          height: `${height * scale}px`,
          right: `${HILL_FOOT.right - (width * scale - footX)}px`,
          top: `${HILL_FOOT.y - anchor.y * scale}px`,
        });
        let index = 0;
        const draw = () => {
          const frame = frames[index++ % frames.length];
          ctx.setTransform(1, 0, 0, 1, 0, 0);
          ctx.clearRect(0, 0, canvas.width, canvas.height);
          setSmoothing(ctx, pixelArt, scale * dpr);
          if (flip) ctx.setTransform(-1, 0, 0, 1, canvas.width, 0);
          ctx.drawImage(image, frame.x, frame.y, frame.width, frame.height, 0, 0, canvas.width, canvas.height);
        };
        draw();
        if (frames.length > 1) timer = window.setInterval(draw, 1000 / fps);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [pet]);
  return <canvas ref={ref} className="chat__avatar" aria-hidden="true" />;
}
