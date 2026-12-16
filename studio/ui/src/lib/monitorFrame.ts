import type { FrameEvent } from './api';

export function monitorTime(at: number, fps: number | undefined, scrubbing: boolean) {
  if (!scrubbing) return at;
  const rate = Math.max(1, fps || 30);
  return Math.floor(at * rate + 1e-8) / rate;
}

export function acceptsFrame(
  event: Pick<FrameEvent, 'run_id' | 'at' | 'native_draft'>,
  playing: boolean,
  scrubbing: boolean,
  target: number,
) {
  if (event.run_id !== null) return playing;
  if (playing) return false;
  // The native reader intentionally finishes intermediate frames while the
  // pointer moves. After release only the requested time may update the UI.
  return (scrubbing && !!event.native_draft) || Math.abs(event.at - target) < 1e-8;
}
