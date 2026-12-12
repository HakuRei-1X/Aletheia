import type { NativeDucking, NativePlan, NativeSound } from './api';

const clampUnit = (value: number) => Math.max(0, Math.min(1, value));

export function duckedVolume(ducking: NativeDucking | null, time: number) {
  if (!ducking) return 1;
  const { ramp, level } = ducking;
  let dip = 0;
  for (const [from, to] of ducking.ranges) {
    if (time < from - ramp) break;
    dip = Math.max(dip, clampUnit(Math.min((time - from + ramp) / ramp, (to + ramp - time) / ramp)));
  }
  return 1 - (1 - level) * dip;
}

export function gainAt(sound: NativeSound, time: number) {
  const fadeIn = sound.fade_in > 0.01 ? clampUnit((time - sound.envelope_start) / sound.fade_in) : 1;
  const fadeOut = sound.fade_out > 0.01 ? clampUnit((sound.envelope_end - time) / sound.fade_out) : 1;
  return sound.volume * fadeIn * fadeOut;
}

interface Voice {
  url: string;
  element: HTMLAudioElement;
  source?: MediaElementAudioSourceNode;
  gain?: GainNode;
  lastAttempt: number;
  active: boolean;
}

/** Play independent stems against the viewer's timeline clock. */
export class FastAudio {
  private readonly voices = new Map<string, Voice>();
  private context: AudioContext | null = null;
  private reportedError = false;
  private readonly report: (message: string) => void;

  constructor(report: (message: string) => void) {
    this.report = report;
  }

  activate() {
    // HTMLMediaElement.volume tops out at 1. A gain node allows Studio to
    // preview the full project volume range without decoding the track twice.
    if (!this.context && typeof AudioContext !== 'undefined') this.context = new AudioContext();
    if (this.context?.state === 'suspended') void this.context.resume().catch(() => {});
    this.reportedError = false;
  }

  private reportOnce(message: string) {
    if (this.reportedError) return;
    this.reportedError = true;
    this.report(message);
  }

  private dispose(id: string, voice: Voice) {
    voice.element.pause();
    voice.element.removeAttribute('src');
    voice.element.load();
    voice.source?.disconnect();
    voice.gain?.disconnect();
    this.voices.delete(id);
  }

  private voice(id: string, url: string, amplified: boolean): Voice {
    const old = this.voices.get(id);
    if (old && old.url === url && !!old.gain === amplified) return old;
    if (old) this.dispose(id, old);

    const element = new Audio();
    const voice: Voice = { url, element, lastAttempt: -Infinity, active: false };
    if (amplified && this.context) {
      // The Tauri asset protocol sends CORS headers for this window.
      element.crossOrigin = 'anonymous';
      voice.source = this.context.createMediaElementSource(element);
      voice.gain = this.context.createGain();
      voice.source.connect(voice.gain).connect(this.context.destination);
    }
    element.preload = 'auto';
    element.src = url;
    this.voices.set(id, voice);
    return voice;
  }

  tick(plan: NativePlan, urls: Record<string, string>, time: number, seek: boolean, muted = false, previewVolume = 1) {
    const ducking = duckedVolume(plan.ducking, time);
    const nearby = new Set<string>();
    for (const sound of plan.sounds) {
      const url = urls[sound.path];
      if (!url || time < sound.start - 1 || time >= sound.end) continue;
      nearby.add(sound.id);
      const amplified = sound.volume > 1 && this.context?.state === 'running';
      const voice = this.voice(sound.id, url, amplified);
      const { element, gain } = voice;
      if (time < sound.start) {
        voice.active = false;
        element.pause();
        continue;
      }

      const source = sound.source + (time - sound.start) * sound.speed;
      const scale = muted ? 0 : gainAt(sound, time) * (sound.music ? ducking : 1) * plan.mix_gain * clampUnit(previewVolume);
      if (gain) gain.gain.value = scale;
      else {
        if (scale > 1) this.reportOnce('Fast playback could not apply the requested audio boost. Use Exact playback to hear the full level.');
        element.volume = Math.min(1, scale);
      }
      element.playbackRate = sound.speed;
      if (element.error) {
        this.reportOnce('Fast playback could not decode an audio track. Use Exact playback for this media.');
        continue;
      }
      if (Number.isFinite(element.duration) && source >= element.duration) {
        voice.active = false;
        element.pause();
        continue;
      }
      if (seek || !voice.active || Math.abs(element.currentTime - source) > 0.25) element.currentTime = source;
      voice.active = true;
      const now = performance.now();
      if (element.paused && now - voice.lastAttempt >= 500) {
        voice.lastAttempt = now;
        void element.play().catch((error) => {
          if (error?.name !== 'AbortError' && this.voices.get(sound.id) === voice && voice.active) {
            this.reportOnce('Fast playback could not start an audio track. Use Exact playback for this media.');
          }
        });
      }
    }
    for (const [id, voice] of this.voices) if (!nearby.has(id)) this.dispose(id, voice);
  }

  pause() {
    for (const voice of this.voices.values()) {
      voice.active = false;
      voice.lastAttempt = -Infinity;
      voice.element.pause();
    }
  }

  clear() {
    for (const [id, voice] of this.voices) this.dispose(id, voice);
  }

  close() {
    this.clear();
    if (this.context) void this.context.close().catch(() => {});
  }
}
