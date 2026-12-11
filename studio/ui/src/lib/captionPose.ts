import type { CaptionLayout } from './api';

export type Point = [number, number];

export function moveCaption(anchor: Point, delta: Point, size: Point): Point {
  const snap = (value: number) => {
    const clamped = Math.max(0, Math.min(100, value));
    return Math.abs(clamped - 50) < 1.5 ? 50 : Math.round(clamped * 10) / 10;
  };
  return [snap(anchor[0] + delta[0] * 100 / size[0]), snap(anchor[1] + delta[1] * 100 / size[1])];
}

export function captionPose(layout: CaptionLayout, elapsed: number, duration: number) {
  const keys = layout.keys;
  if (keys.length) {
    const next = keys.findIndex((key) => key.time > elapsed);
    const a = keys[next < 0 ? keys.length - 1 : Math.max(0, next - 1)];
    const b = next > 0 ? keys[next] : a;
    const t = a === b ? 0 : (elapsed - a.time) / (b.time - a.time);
    const easing: Record<string, number> = { in: t * t, out: t * (2 - t), inout: t * t * (3 - 2 * t), hold: 0 };
    const weight = Object.hasOwn(easing, a.easing) ? easing[a.easing] : t;
    const mix = (start: number, end: number) => start + (end - start) * weight;
    return { x: mix(a.x_pct, b.x_pct), y: mix(a.y_pct, b.y_pct),
      scale: mix(a.scale_pct, b.scale_pct) / 100, rotation: mix(a.rotation_deg, b.rotation_deg) };
  }
  const enter = Math.max(0.001, Math.min(Math.max(0.1, Math.min(3, layout.animation_seconds)), duration / 2));
  const phase = Math.min(1, elapsed / enter);
  const progress = Math.min(1, elapsed / Math.max(0.01, duration));
  let [x, y] = layout.anchor;
  let scale = 1;
  switch (layout.animation) {
    case 'rise': y += 100 / 9 * (1 - phase); break;
    case 'slide_left': x += 100 / 6 * (1 - phase); break;
    case 'slide_right': x -= 100 / 6 * (1 - phase); break;
    case 'float': y += 100 / 45 * (1 - 2 * progress); break;
    case 'drift_left': x += 100 / 24 * (1 - 2 * progress); break;
    case 'drift_right': x -= 100 / 24 * (1 - 2 * progress); break;
    case 'exit_up': y -= 100 / 9 * Math.max(0, (elapsed - duration + enter) / enter); break;
    case 'pop': scale = 0.65 + 0.35 * phase; break;
    case 'zoom_out': scale = 1.25 - 0.25 * phase; break;
  }
  return { x, y, scale, rotation: 0 };
}
