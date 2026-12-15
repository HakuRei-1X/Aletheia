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
