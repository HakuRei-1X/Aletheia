// Céline's own window: whoever finds it open (newly made, or already there
// after the main window reloaded) makes sure its close is reported exactly
// once, so the docked panel can come back.
type Closable = { once(event: string, handler: () => void): unknown };

export function createCloseWatch() {
  let watching = 0;
  let next = 0;
  /** Returns true when this call started watching `window`. */
  return function watch(window: Closable, onclosed: () => void): boolean {
    if (watching) return false;
    const mine = (watching = ++next);
    const closed = () => {
      if (watching !== mine) return;
      watching = 0;
      onclosed();
    };
    const listen = (event: string) => {
      try { void Promise.resolve(window.once(event, closed)).catch(() => {}); } catch { /* window already gone */ }
    };
    listen('tauri://destroyed');
    listen('tauri://error');
    return true;
  };
}
