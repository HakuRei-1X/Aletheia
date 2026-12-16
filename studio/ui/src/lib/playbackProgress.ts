// A pause can arrive before the backend has assigned a run ID. Wait for
// startup once, then ignore the old clock if the user sought in the meantime.
export async function pauseAfterStart(
  starting: Promise<void> | null,
  pause: () => Promise<number | null>,
  stillCurrent: () => boolean,
) {
  if (starting) await starting;
  const at = await pause();
  return stillCurrent() ? at : null;
}

// A seek flushes WebView2's audio buffers. Give one correction time to
// settle, then use the native player if the two clocks keep diverging.
export function soundtrackSync() {
  let correctedAt = -Infinity;
  let driftSince: number | undefined;
  return (now: number, videoTime: number, audioTime: number, seeking: boolean) => {
    if (seeking || Math.abs(audioTime - videoTime) <= 0.075) {
      driftSince = undefined;
      return 'continue';
    }
    driftSince ??= now;
    if (now - driftSince < 100) return 'continue';
    if (now - correctedAt < 500) return 'continue';
    if (now - correctedAt < 2000) return 'fallback';
    correctedAt = now;
    driftSince = undefined;
    return 'seek';
  };
}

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
