import type { ImagePlace } from './api';

/** Where an image sits `elapsed` seconds into its range, matching the
 *  renderer: keyframes ease from each key to the next, the base values
 *  hold until the first key, and the last key holds after it. */
export function imagePose(place: ImagePlace, elapsed: number) {
  const keys = [...place.keys].filter((k) => Number.isFinite(k.time) && k.time >= 0).sort((a, b) => a.time - b.time).slice(0, 32);
  const base = Math.max(0, Math.min(100, place.opacity ?? 100)) / 100;
  if (!keys.length) return { x: place.x, y: place.y, width: place.width, rotation: place.rotation, opacity: base };
  if (keys[0].time > 0.0001) keys.unshift({ time: 0, x: place.x, y: place.y, width: place.width, rotation: 0, opacity: 100, easing: 'linear' });
  const next = keys.findIndex((k) => k.time > elapsed);
  const a = keys[next < 0 ? keys.length - 1 : Math.max(0, next - 1)];
  const b = next > 0 ? keys[next] : a;
  const u = a === b ? 0 : Math.max(0, Math.min(1, (elapsed - a.time) / Math.max(0.0001, b.time - a.time)));
  const ease: Record<string, number> = { hold: 0, in: u * u, out: u * (2 - u), inout: u * u * (3 - 2 * u) };
  const f = Object.hasOwn(ease, a.easing) ? ease[a.easing] : u;
  const mix = (p: number, q: number) => p + (q - p) * f;
  const keyed = Math.max(0, Math.min(100, mix(a.opacity ?? 100, b.opacity ?? 100))) / 100;
  return { x: mix(a.x, b.x), y: mix(a.y, b.y), width: mix(a.width, b.width), rotation: place.rotation + mix(a.rotation, b.rotation), opacity: base * keyed };
}

/** How visible an image is at `at`, including its fade in and out (0–1). */
export function imageAlpha(place: ImagePlace, start: number, end: number, at: number) {
  const fade = Math.max(0, place.fade ?? 0);
  const edge = fade > 0 ? Math.max(0, Math.min(1, (at - start) / fade, (end - at) / fade)) : 1;
  return imagePose(place, at - start).opacity * edge;
}

type Placed = { id?: { kind: string; index: number } | null; place?: ImagePlace | null; start: number; end: number };

/** The images that take drags at `at`, bottom to top (later ones are drawn
 *  on top). Only layers you can see take drags, so an invisible layer on top
 *  never steals one meant for the picture below; the layer chosen on the
 *  timeline stays draggable even while hidden. */
export function draggableImages<T extends Placed>(images: T[], at: number, selected: { kind: string; index: number } | null, showImages = true) {
  if (!showImages) return [];
  return images.filter((image): image is T & { id: { kind: string; index: number }; place: ImagePlace } =>
    !!image.id && !!image.place && image.start <= at && at < image.end
    && (imageAlpha(image.place, image.start, image.end, at) > 0.02
      || (selected?.kind === 'image' && selected.index === image.id.index)));
}

/** The size factor for a corner drag of (px, py) screen pixels. The size
 *  follows the pointer along the centre-to-corner line, turned with the
 *  image, so dragging outward always grows it at any rotation. `base` is the
 *  width in % of a `width` px frame, `aspect` is height / width. The limits
 *  match the engine: scale 0.05–20, width 1–100 %. */
export function cornerScale(px: number, py: number, base: number, width: number, aspect: number, rotation: number) {
  const turn = rotation * Math.PI / 180;
  const hw = base * width / 200, hh = hw * aspect;
  const vx = hw * Math.cos(turn) - hh * Math.sin(turn), vy = hw * Math.sin(turn) + hh * Math.cos(turn);
  const along = (px * vx + py * vy) / Math.max(16, vx * vx + vy * vy);
  return Math.min(20, 100 / Math.max(0.01, base), Math.max(0.05, 1 / Math.max(0.01, base), 1 + along));
}

/** A drag that ends where it began (a snap back to centre) places nothing,
 *  so no floating copy is held for it. */
export function changesPlacement(dx: number, dy: number, scale: number) {
  return Math.abs(dx) >= 0.001 || Math.abs(dy) >= 0.001 || Math.abs(scale - 1) >= 0.0001;
}

/** The held copy after an edit settles: only the gesture that made it lets it
 *  go, so a late answer never clears a newer drag. */
export function settleHeld<T extends { seq: number }>(held: T | null, settled: number): T | null {
  return held?.seq === settled ? null : held;
}
