export type TimedLine = { start: number; end: number; text: string };

/** Spaces `lines` from `playhead` to `end` (the clip's end), on beats when
 *  there are any. Every start and end stays inside the clip: the preferred
 *  0.2 s between starts shrinks to an even share when the lines need it, and
 *  each start leaves room for the lines still to come. Returns an error
 *  message when the clip cannot hold that many lines. */
export function spreadLines(lines: string[], playhead: number, end: number, beats: number[]): TimedLine[] | string {
  const n = lines.length;
  const shortest = 0.05;
  if (!n) return [];
  if (!(end > 0) || end < n * shortest) return `The clip is too short for ${n} lines.`;
  // From the playhead, unless the lines can't fit after it.
  let from = Number.isFinite(playhead) && playhead >= 0 && playhead < end - 1 ? playhead : 0;
  if (end - from < n * shortest) from = 0;
  const step = (end - from) / n;
  // Prefer 0.2 s between starts, but never more than an even share.
  const gap = Math.min(0.2, step);
  const sorted = beats.filter((beat) => beat >= from && beat <= end).sort((a, b) => a - b);
  // The beat nearest `even` among those inside lo..hi, by binary search.
  const snap = (even: number, lo: number, hi: number) => {
    const target = Math.min(hi, Math.max(lo, even));
    let a = 0, b = sorted.length;
    while (a < b) { const m = (a + b) >> 1; if (sorted[m] < target) a = m + 1; else b = m; }
    const after = a < sorted.length && sorted[a] <= hi ? sorted[a] : null;
    const before = a > 0 && sorted[a - 1] >= lo ? sorted[a - 1] : null;
    if (after === null) return before;
    if (before === null) return after;
    return Math.abs(after - even) < Math.abs(before - even) ? after : before;
  };
  // Snap to beats, but leave room for every line still to come.
  const starts: number[] = [];
  for (let i = 0; i < n; i++) {
    const even = from + i * step;
    const lo = i === 0 ? from : starts[i - 1] + gap;
    const hi = end - (n - i) * gap;
    starts.push(i === 0 ? from : snap(even, lo, hi) ?? Math.min(hi, Math.max(lo, even)));
  }
  return lines.map((text, i) => {
    const next = i + 1 < n ? starts[i + 1] : end;
    return { text, start: starts[i], end: Math.min(end, Math.max(next, starts[i] + shortest)) };
  });
}
