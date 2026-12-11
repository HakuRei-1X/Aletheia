export function timecode(seconds: number, fps: number): string {
  const rate = Math.max(1, Math.round(fps || 30));
  const total = Math.max(0, Math.floor(seconds * rate + 1e-6));
  const f = total % rate;
  const s = Math.floor(total / rate);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${pad(Math.floor(s / 3600))}:${pad(Math.floor(s / 60) % 60)}:${pad(s % 60)}:${pad(f)}`;
}

export function shortTime(seconds: number): string {
  const s = Math.max(0, seconds);
  const m = Math.floor(s / 60);
  return `${m}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
}

export function parseTimecode(text: string, fps: number): number | null {
  const parts = text.trim().split(':');
  if (parts.length > 4 || parts.some((part) => !part)) return null;
  const rate = Math.max(1, Math.round(fps || 30));
  const hasFrames = parts.length === 4;
  const tail = parts.at(-1)!;
  if (!parts.slice(0, -1).every((part) => /^\d+$/.test(part))) return null;
  if (!(hasFrames ? /^\d+$/ : /^\d+(\.\d+)?$/).test(tail)) return null;
  const values = parts.map(Number);
  const frames = hasFrames ? values.pop()! : 0;
  if (frames >= rate || values.slice(1).some((value) => value >= 60)) return null;
  const seconds = values.reduce((total, value) => total * 60 + value, 0) + frames / rate;
  return Number.isFinite(seconds) ? seconds : null;
}
