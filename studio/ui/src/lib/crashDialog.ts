// The crash dialog's rules, kept apart from the markup so they can be tested.

type GuardedKey = { target: EventTarget | null; stopImmediatePropagation(): void; preventDefault(): void };

/** While the crash dialog is open no app shortcut sees a key (S, Ctrl+K and
 *  the rest stay off); a key on the dialog's own buttons keeps its default. */
export function guardKey(event: GuardedKey, inside: (target: EventTarget | null) => boolean) {
  event.stopImmediatePropagation();
  if (!inside(event.target)) event.preventDefault();
}

export type CrashAction = 'recovery' | 'dismiss' | 'force' | 'retry' | 'saveas' | 'discard' | 'keep';

/** The buttons after Copy error details. Once Force close could not save a
 *  copy, the dialog never offers it again as if it would save: it offers
 *  Retry, Save as, Close without saving, or Keep working. */
export function crashActions(previous: boolean, failure: string, closing: boolean) {
  const button = (id: CrashAction, label: string, danger = false, busy = false) => ({ id, label, danger, disabled: busy && closing });
  if (previous) return [button('recovery', 'Open Recovery'), button('dismiss', 'Dismiss')];
  if (failure) return [button('retry', 'Retry', false, true), button('saveas', 'Save as…', false, true),
    button('discard', 'Close without saving', true, true), button('keep', 'Keep working')];
  return [button('force', closing ? 'Saving…' : 'Force close', true, true), button('keep', 'Keep working')];
}
