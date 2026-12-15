// Event listeners that register asynchronously (Tauri `listen` and friends
// resolve to their unlisten function later). After `dispose`, a listener that
// finishes registering is removed at once instead of leaking.
type Off = () => void;

export function createDisposer() {
  let live = true;
  const offs: Off[] = [];
  const run = (off: Off) => { try { off(); } catch { /* already removed */ } };
  return {
    get live() { return live; },
    add(off: Off | Promise<Off> | null | undefined) {
      void Promise.resolve(off).then((f) => {
        if (typeof f !== 'function') return;
        if (live) offs.push(f); else run(f);
      }, () => {});
    },
    dispose() {
      live = false;
      offs.splice(0).forEach(run);
    },
  };
}
