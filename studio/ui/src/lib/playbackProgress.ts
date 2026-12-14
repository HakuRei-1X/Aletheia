// The web player can stay buffering without ever emitting an error.
// Sample the editor clock without adding work to every rendered frame.
export function playbackProgress(now: number, playhead: number) {
  let moved = now;
  let last = playhead;
  return (time: number, position: number, movie: boolean, hidden: boolean) => {
    if (hidden || position !== last) {
      last = position;
      moved = time;
      return 'moving';
    }
    const idle = time - moved;
    if (movie && idle >= 3500) {
      moved = time;
      return 'fallback';
    }
    if (idle >= 12000) return 'stop';
    return idle >= 750 ? 'waiting' : 'moving';
  };
}
