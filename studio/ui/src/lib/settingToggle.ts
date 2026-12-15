// A checkbox whose setting is saved by the app: on failure the box goes back
// to what it was and the reason is shown, instead of an unhandled rejection
// and a box that no longer matches the setting.
export type ToggleResult<T> = { ok: true; value: T } | { ok: false; checked: boolean; error: string };

export async function saveToggle<T>(wanted: boolean, save: (value: boolean) => Promise<T>): Promise<ToggleResult<T>> {
  try { return { ok: true, value: await save(wanted) }; }
  catch (failure) {
    const reason = failure instanceof Error ? failure.message : String(failure);
    return { ok: false, checked: !wanted, error: reason };
  }
}
