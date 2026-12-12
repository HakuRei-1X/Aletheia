import type { LyricAction } from './api';

export function pickLine(chosen: number[], anchor: number | null, index: number, available: number[], toggle: boolean, range: boolean) {
  const next = new Set(toggle ? chosen : []);
  if (range && anchor !== null) {
    for (const i of available) if (i >= Math.min(anchor, index) && i <= Math.max(anchor, index)) next.add(i);
  } else {
    anchor = index;
    if (toggle && next.has(index)) next.delete(index);
    else next.add(index);
  }
  const indices = [...next].sort((a, b) => a - b);
  return { indices, anchor, active: next.has(index) ? index : indices.at(-1) ?? null };
}

export function shiftGroup(lines: {start:number}[], indices: number[], delta: number) {
  return indices.reduce((shift, i) => Math.max(shift, -lines[i].start), delta);
}

// Mirror Selection::reorder's stable ordering so repeated moves stay attached to
// the same cues even when several lines have identical text and timestamps.
export function remapLines(lines: {start:number}[], action: Extract<LyricAction, {kind:'stretch'|'shift'}>) {
  const selected = new Set(action.indices);
  const first = action.indices.reduce((at, i) => Math.min(at, lines[i].start), Infinity);
  const time = action.kind === 'shift'
    ? (t:number) => t + Math.max(-first, action.seconds)
    : (t:number) => first + (t - first) * action.factor;
  const sorted = lines.map(({start}, i) => ({ old:i, start:selected.has(i) ? time(start) : start }))
    .sort((a,b) => a.start - b.start);
  const order: number[] = [];
  sorted.forEach(({old}, i) => { order[old] = i; });
  return order;
}
