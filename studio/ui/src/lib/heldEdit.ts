// After a timeline drop the dragged position stays drawn until the edited
// project arrives (the component lets go when `project` changes). This is
// the rest: an edit answered as failed or unchanged lets go at once, a
// fallback timer covers an edit that is never answered, and only the newest
// hold can be released by its own answer or timer.
export function createHold(release: () => void, wait = 1500) {
  let token = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const drop = () => { token++; clearTimeout(timer); };
  return {
    /** Starts holding for the edit `answer` (the edit's promise, if any). */
    hold(answer?: unknown) {
      const mine = ++token;
      clearTimeout(timer);
      timer = setTimeout(() => { if (mine === token) { drop(); release(); } }, wait);
      const settle = (ok: unknown) => { if (mine === token && ok === false) { drop(); release(); } };
      if (answer instanceof Promise) answer.then(settle, () => settle(false));
      return mine;
    },
    /** A new gesture owns the drawing: older answers and timers do nothing. */
    drop,
  };
}
