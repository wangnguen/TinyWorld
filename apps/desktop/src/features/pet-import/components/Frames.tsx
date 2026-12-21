// Render source frames, animated states and a desktop-scale walk preview.
import { useEffect, useRef } from 'react';

import { PET_BASELINE, PET_FRAME, solidBounds, type BuiltState, type PetFacing, type PetImage } from '@tinyworld/core';

import { imageData } from '../utils/images';

/** Use the same contact threshold as ALPHA_THRESHOLD in crates/overlay/src/sprites.rs. */
const WALL_ALPHA = 32;

/** Desktop speed at 100% scale in pixels per second. See sim/tuning.rs. */
const WALK_SPEED = 30;
/** Walk and pause durations before turning around. */
const STROLL_WALK_S = 4;
const STROLL_REST_S = 1.5;

// Cache each bitmap for the lifetime of its worker result.
const bitmaps = new WeakMap<PetImage, Promise<ImageBitmap>>();

function bitmapOf(image: PetImage): Promise<ImageBitmap> {
  let bitmap = bitmaps.get(image);
  if (!bitmap) {
    bitmap = createImageBitmap(imageData(image));
    bitmaps.set(image, bitmap);
  }
  return bitmap;
}

/** Size the backing buffer for the display and keep drawing coordinates in CSS pixels. */
function prepare(canvas: HTMLCanvasElement, width: number, height: number): CanvasRenderingContext2D | null {
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.round(width * dpr);
  canvas.height = Math.round(height * dpr);
  canvas.style.width = `${width}px`;
  canvas.style.height = `${height}px`;
  const ctx = canvas.getContext('2d');
  if (!ctx) return null;
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  return ctx;
}

function drawImage(
  ctx: CanvasRenderingContext2D,
  bitmap: ImageBitmap,
  width: number,
  height: number,
  flip: boolean,
  backdrop?: (ctx: CanvasRenderingContext2D) => void,
): void {
  ctx.clearRect(0, 0, width, height);
  backdrop?.(ctx);
  ctx.save();
  if (flip) {
    ctx.translate(width, 0);
    ctx.scale(-1, 1);
  }
  ctx.drawImage(bitmap, 0, 0, width, height);
  ctx.restore();
}

/** Fit the requested width without stretching. Flip horizontally when requested. */
export function Frame({ image, width, flip = false }: { image: PetImage; width: number; flip?: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);
  const height = Math.round((image.height * width) / image.width);

  useEffect(() => {
    let cancelled = false;
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = prepare(canvas, width, height);
    bitmapOf(image)
      .then((bitmap) => {
        if (!cancelled && ctx) drawImage(ctx, bitmap, width, height, flip);
      })
      .catch((error) => console.warn('Không vẽ được frame:', error));
    return () => {
      cancelled = true;
    };
  }, [image, width, height, flip]);

  return <canvas ref={ref} aria-hidden="true" />;
}

/** Place the climbing wall at the furthest contact point across frames, matching climb_reach in sprites.rs. */
function wallOf(frames: PetImage[], side: PetFacing, size: number): (ctx: CanvasRenderingContext2D) => void {
  const boxes = frames.flatMap((frame) => solidBounds(frame, WALL_ALPHA) ?? []);
  const edge = side === 'right' ? Math.max(...boxes.map((b) => b.right + 1)) : Math.min(...boxes.map((b) => b.left));
  const x = (edge * size) / PET_FRAME;
  const ground = ((PET_BASELINE + 1) * size) / PET_FRAME;
  return (ctx) => {
    ctx.fillStyle = 'rgba(141, 163, 212, 0.14)';
    if (side === 'right') ctx.fillRect(x, 0, size - x, ground);
    else ctx.fillRect(0, 0, x, ground);
    ctx.fillStyle = 'rgba(156, 192, 255, 0.75)';
    ctx.fillRect(side === 'right' ? x : x - 1, 0, 1, ground);
  };
}

/** Play at the original frame rate. Repeat one-shot states with a short pause for inspection. */
export function StatePreview({ state, size, wall }: { state: BuiltState; size: number; wall?: PetFacing }) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = prepare(canvas, size, size);
    if (!ctx) return;
    let cancelled = false;
    let timer = 0;
    const backdrop = wall && state.frames.length ? wallOf(state.frames, wall, size) : undefined;
    Promise.all(state.frames.map(bitmapOf))
      .then((frames) => {
        if (cancelled || frames.length === 0) return;
        let index = 0;
        const step = 1000 / Math.max(1, state.fps);
        const tick = () => {
          if (cancelled) return;
          drawImage(ctx, frames[index], size, size, false, backdrop);
          const last = index === frames.length - 1;
          index = (index + 1) % frames.length;
          // Hold the final frame between repeats. Static frames need no timer.
          if (frames.length > 1) timer = window.setTimeout(tick, last && !state.loop ? Math.max(step, 600) : step);
        };
        tick();
      })
      .catch((error) => console.warn(`Không vẽ được ${state.name}:`, error));
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [state, size, wall]);

  return <canvas ref={ref} aria-hidden="true" />;
}

/** Walk back and forth at desktop scale with idle pauses at both ends. */
export function StrollPreview({
  walk,
  idle,
  facing,
  width,
  size,
}: {
  walk: BuiltState;
  idle: BuiltState;
  facing: PetFacing;
  width: number;
  size: number;
}) {
  const ref = useRef<HTMLCanvasElement>(null);
  // Preserve the walk phase when a frame or direction changes.
  const start = useRef<number | null>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = prepare(canvas, width, size);
    if (!ctx) return;
    let cancelled = false;
    let request = 0;
    Promise.all([Promise.all(walk.frames.map(bitmapOf)), Promise.all(idle.frames.map(bitmapOf))])
      .then(([walking, standing]) => {
        if (cancelled || walking.length === 0 || standing.length === 0) return;
        const leg = Math.min(WALK_SPEED * STROLL_WALK_S, width - size);
        const walkTime = leg / WALK_SPEED;
        const half = walkTime + STROLL_REST_S;
        const from = (width - leg) / 2;
        const draw = (now: number) => {
          if (cancelled) return;
          start.current ??= now;
          const t = ((now - start.current) / 1000) % (half * 2);
          const dir = t < half ? 1 : -1;
          const local = t % half;
          const moving = local < walkTime;
          const travelled = Math.min(local, walkTime) * WALK_SPEED;
          // The foot anchor is halfway across the frame (96 of 192 pixels).
          const foot = dir > 0 ? from + travelled : from + leg - travelled;
          const frames = moving ? walking : standing;
          const fps = moving ? walk.fps : idle.fps;
          const bitmap = frames[Math.floor((moving ? local : local - walkTime) * fps) % frames.length];
          const flip = dir > 0 !== (facing === 'right');
          ctx.clearRect(0, 0, width, size);
          ctx.save();
          ctx.translate(Math.round(foot - size / 2) + (flip ? size : 0), 0);
          if (flip) ctx.scale(-1, 1);
          ctx.drawImage(bitmap, 0, 0, size, size);
          ctx.restore();
          request = requestAnimationFrame(draw);
        };
        request = requestAnimationFrame(draw);
      })
      .catch((error) => console.warn('Không vẽ được pet đi thử:', error));
    return () => {
      cancelled = true;
      cancelAnimationFrame(request);
    };
  }, [walk, idle, facing, width, size]);

  return <canvas ref={ref} aria-hidden="true" />;
}
