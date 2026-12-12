export interface Source { path: string; from: number; rate: number }
export type Fades = [number, number];
export interface Bounds { x0: number; x1: number; top: number; h: number }
export interface Strip { image: HTMLCanvasElement; duration: number; frames: number; width: number; height: number }

// Only one decode at a time per queue. Replace pending work as the viewport changes.
export class SourceQueue<T> {
  private session = -1;
  private active = false;
  private wanted = new Set<string>();
  private cache = new Map<string, T | null>();
  private load: (path: string) => Promise<T | null>;
  private repaint: () => void;
  private limit: number;
  constructor(limit: number, load: (path: string) => Promise<T | null>, repaint: () => void) {
    this.limit = limit;
    this.load = load;
    this.repaint = repaint;
  }

  get(path: string) { return this.cache.get(path); }

  update(session: number, paths: string[]) {
    if (session !== this.session) { this.session = session; this.cache.clear(); }
    this.wanted = new Set([...new Set(paths)].slice(0, this.limit));
    for (const path of this.wanted) {
      if (this.cache.has(path)) {
        const hit = this.cache.get(path)!;
        this.cache.delete(path);
        this.cache.set(path, hit);
      }
    }
    void this.pump();
  }

  private async pump() {
    if (this.active) return;
    this.active = true;
    try {
      for (;;) {
        const path = [...this.wanted].find(p => !this.cache.has(p));
        if (path === undefined) break;
        const session = this.session;
        const result = await this.load(path).catch(() => null);
        if (session !== this.session || !this.wanted.has(path)) continue;
        if (this.cache.size >= this.limit) this.cache.delete(this.cache.keys().next().value!);
        this.cache.set(path, result);
        this.repaint();
      }
    } finally { this.active = false; }
  }
}

export function decodeStrip(buffer: ArrayBuffer): Strip {
  const view = new DataView(buffer);
  const duration = view.getFloat64(0, true);
  const frames = view.getUint32(8, true), width = view.getUint32(12, true), height = view.getUint32(16, true);
  const rgb = new Uint8Array(buffer, 20);
  if (!Number.isFinite(duration) || duration <= 0 || !frames || !width || !height ||
      rgb.length !== 3 * frames * width * height) throw Error('Invalid video strip');
  const image = document.createElement('canvas');
  image.width = frames * width;
  image.height = height;
  const ctx = image.getContext('2d')!;
  const pixels = ctx.createImageData(image.width, height);
  for (let i = 0, j = 0; i < rgb.length;) {
    pixels.data[j++] = rgb[i++]; pixels.data[j++] = rgb[i++]; pixels.data[j++] = rgb[i++]; pixels.data[j++] = 255;
  }
  ctx.putImageData(pixels, 0, 0);
  return { image, frames, width, height, duration };
}

export function sourceStart(ref: Source, item: { start: number; end: number }, start: number, end: number) {
  const trimmed = Math.abs(end - start - (item.end - item.start)) > 1e-6;
  return trimmed ? Math.max(0, ref.from + (start - item.start) * ref.rate) : ref.from;
}

export function frameIndex(time: number, duration: number, frames: number) {
  return Math.min(frames - 1, Math.max(0, Math.floor(time * frames / duration)));
}

export function paintStrip(g: CanvasRenderingContext2D, strip: Strip, from: number, span: number, b: Bounds) {
  const count = Math.max(1, Math.min(20, Math.round((b.x1 - b.x0) / 90)));
  const width = (b.x1 - b.x0) / count;
  for (let i = 0; i < count; i++) {
    const sample = frameIndex(from + span * (i + 0.5) / count, strip.duration, strip.frames);
    g.drawImage(strip.image, sample * strip.width, 0, strip.width, strip.height,
      b.x0 + i * width, b.top, width, b.h);
  }
}

// Reserve space on each side for trim grips even when a fade is zero.
export function fadeHandles(b: Bounds, length: number, fades: Fades) {
  const width = b.x1 - b.x0;
  if (width < 20 || length <= 0) return null;
  const inset = Math.min(width * 0.25, 15);
  const scale = (width - 2 * inset) / length;
  const left = b.x0 + inset + Math.min(length, Math.max(0, fades[0])) * scale;
  const right = b.x1 - inset - Math.min(length, Math.max(0, fades[1])) * scale;
  return { left, right, scale, radius: Math.min(5.5, width / 8) };
}

export function hitFade(handles: NonNullable<ReturnType<typeof fadeHandles>>, x: number): 0 | 1 | null {
  const a = Math.abs(handles.left - x), b = Math.abs(handles.right - x);
  if (Math.min(a, b) > handles.radius) return null;
  if (a === b) return x <= handles.left ? 0 : 1;
  return a < b ? 0 : 1;
}

export function dragFade(fades: Fades, side: 0 | 1, delta: number, length: number): Fades {
  const next: Fades = [...fades];
  next[side] = Math.max(0, Math.min(length - fades[1 - side], fades[side] + (side ? -delta : delta)));
  return next;
}

export function overviewWindow(at: number, grab: number, duration: number, visible: number) {
  return Math.max(0, Math.min(duration - visible, at - grab));
}

export function followPosition(at: number, scroll: number, visible: number, maxScroll: number) {
  if (at < scroll) return Math.max(0, at - visible * 0.1);
  if (at > scroll + visible) return Math.min(maxScroll, at - visible * 0.9);
  return scroll;
}

export function paintFades(g: CanvasRenderingContext2D, b: Bounds, length: number, fades: Fades, active?: 0 | 1) {
  const handles = fadeHandles(b, length, fades);
  if (!handles) return;
  g.save();
  for (const side of [0, 1] as const) {
    const edge = side ? b.x1 : b.x0;
    const x = side ? handles.right : handles.left;
    if (fades[side] > 0) {
      g.beginPath();
      g.moveTo(edge, b.top + b.h); g.lineTo(x, b.top + 4);
      g.strokeStyle = '#fff'; g.lineWidth = 1.2; g.stroke();
      g.lineTo(x, b.top); g.lineTo(edge, b.top); g.closePath();
      g.fillStyle = 'rgba(0,0,0,.35)'; g.fill();
    }
    g.fillStyle = '#fff';
    const size = Math.min(6, 2 * handles.radius);
    g.fillRect(Math.round(x - size/2), b.top + 2, size, 6);
    if (active === side) {
      g.font = '10px Consolas, monospace';
      g.textAlign = 'center';
      g.fillText(fades[side].toFixed(2) + 's', Math.min(b.x1 - 17, Math.max(b.x0 + 17, x)), b.top + 12);
    }
  }
  g.restore();
}
