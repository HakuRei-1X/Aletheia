// Number properties in the side panels: what to send for a typed or dragged
// value, what the field shows afterwards, and when a live (dragged) number
// must be dropped because its edit failed or changed nothing.

/** `send` is null when nothing should be sent; `show` is what the field displays. */
export function numberEntry(control: { min: number; max: number }, raw: string, current: unknown): { send: number | null; show: number } {
  const now = Number(current);
  const value = Number(raw);
  if (!raw.trim() || !Number.isFinite(value)) return { send: null, show: now };
  const clamped = Math.min(control.max, Math.max(control.min, value));
  return { send: clamped === now ? null : clamped, show: clamped };
}

/**
 * Tracks the newest edit per property. `settle` runs `onfail` when that edit
 * is answered false (failed or unchanged) or rejects, unless a newer edit or
 * drag of the same property started meanwhile.
 */
export function createPropertyEdits() {
  const latest = new Map<string, number>();
  let counter = 0;
  const touch = (key: string) => { const mine = ++counter; latest.set(key, mine); return mine; };
  return {
    touch,
    settle(key: string, answer: unknown, onfail: () => void) {
      const mine = touch(key);
      const done = (ok: unknown) => { if (ok === false && latest.get(key) === mine) onfail(); };
      if (answer instanceof Promise) answer.then(done, () => done(false));
      else done(answer);
    },
  };
}
