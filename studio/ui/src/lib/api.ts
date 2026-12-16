// Talks to the Rust side. Outside Tauri (a plain browser) it falls back to a
// demo project so the layout can be checked without the app.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

export type ItemKind = 'clip' | 'lyric' | 'audio' | 'image' | 'slow' | 'adjustment' | 'cinema';
export interface ItemId { kind: ItemKind; index: number }
export interface WaveRef { path: string; from: number; rate: number }
export interface Item { id: ItemId | null; name: string; start: number; end: number; track: number; wave?: WaveRef | null; color?: string | null }
export interface CaptionPoseKey {
  time: number; x_pct: number; y_pct: number; scale_pct: number; rotation_deg: number; easing: string;
}
export interface CaptionLayout {
  anchor: [number, number]; horizontal: 'left' | 'center' | 'right'; vertical: 'top' | 'middle' | 'bottom';
  font_size: number; text: string; font: string; bold: boolean; italic: boolean;
  animation: string; animation_seconds: number; keys: CaptionPoseKey[]; movable: boolean;
}
export interface ImageKey { time: number; x: number; y: number; width: number; rotation: number; opacity?: number; easing: string }
/** `opacity` is 0–100 and `fade` the fade in/out length in seconds. */
export interface ImagePlace { x: number; y: number; width: number; rotation: number; aspect: number | null; path: string; keys: ImageKey[]; opacity?: number; fade?: number }
export interface ImageItem extends Item { place?: ImagePlace }
export interface LyricItem extends Item { confidence?: number | null; estimated?: boolean | null; reviewed?: boolean; look?: number | null; caption?: CaptionLayout }
export type LyricAction =
  | { kind: 'add'; at: number }
  | { kind: 'delete' | 'merge' | 'mix_looks'; indices: number[] }
  | { kind: 'shift'; indices: number[]; seconds: number; row_delta?: number }
  | { kind: 'stretch'; indices: number[]; factor: number }
  | { kind: 'review'; indices: number[]; reviewed: boolean }
  | { kind: 'assign_look'; indices: number[]; look: number | null };
export interface Wave { peaks: number[]; pps: number }
export type Handle = 'left' | 'body' | 'right';
export interface LegacyImportReport {
  archive: string; notices: string[]; media_directory: string | null; clips: number; captions: number;
}
export interface Update {
  project: ProjectView; session_id: number; revision: number; can_undo: boolean; can_redo: boolean; status: string;
  legacy_report?: LegacyImportReport;
}
export type TimelineAction = { kind: 'cut'; at: number } | { kind: 'duplicate' | 'raise' | 'lower' | 'mute' | 'detach' | 'join' };
export const copyClip = (index: number, sessionId: number) => invoke<void>('copy_clip', { index, sessionId });
export const filmstrip = (path: string) => invoke<ArrayBuffer>('filmstrip', { path });
export type Edit =
  | { op: 'fade'; item: ItemId; incoming: boolean; seconds: number }
  | { op: 'timeline'; item: ItemId; action: TimelineAction }
  | { op: 'paste'; at: number }
  | { op: 'closegap'; at: number; include_layers: boolean }
  | { op: 'times'; item: ItemId; start: number; end: number; track_delta?: number }
  | { op: 'moverows'; items: ItemId[]; delta: number }
  | { op: 'split'; at: number; snap_beats: boolean; beat_track?: number }
  | { op: 'delete'; item: ItemId }
  | { op: 'set'; item: ItemId; key: string; value: number | boolean | string }
  | { op: 'texts'; changes: [number, string][]; expected?: [number, string][] }
  | { op: 'lyrics'; action: LyricAction }
  | { op: 'look'; key: string; value: number | boolean | string }
  | { op: 'lookbatch'; changes: { key: string; value: number | boolean | string }[] }
  | { op: 'textlook'; action: Record<string, unknown> }
  | { op: 'videolook'; action: Record<string, unknown> }
  | { op: 'motionlook'; action: Record<string, unknown> }
  | { op: 'output'; name?: string; fps?: number; size?: OutputSize }
  | { op: 'frame'; crop?: string; blurred?: boolean; blur?: number }
  | { op: 'tool'; name: string; at?: number; value?: unknown }
  | { op: 'undo' } | { op: 'redo' };
export interface DragRequest { item: ItemId; handle: Handle; delta: number; scale: number; snap: boolean; snap_beats: boolean; beat_track?: number; playhead: number; bypass: boolean }
export interface DragResult { start: number; end: number; snapped: [number, string] | null }
export interface MediaItem { id?: ItemId | null; name: string; path?: string; kind: 'video' | 'audio' | 'image'; color: string | null }
export interface Mixer {
  song: string | null;
  song_volume: number;
  tracks: { index: number; name: string; beats?: number[] }[];
  ducking_enabled: boolean;
  ducking_level: number;
  ducking_ramp: number;
  ducking_ranges: number;
}
export interface ProjectView {
  name: string; path: string; duration: number; full_duration: number; fps: number; width: number; height: number;
  frame?: { crop: string; blurred: boolean; blur: number };
  media: MediaItem[]; clips: Item[]; lyrics: LyricItem[]; audio: Item[]; images: ImageItem[]; effects: Item[]; beats: number[];
  clip_sources?: WaveRef[]; clip_fades?: [number, number][]; audio_fades?: [number, number][];
  clip_order?: number[]; clip_mutes?: boolean[]; audio_mutes?: boolean[]; video_gaps?: [number, number][];
  slow_ranges?: { start: number; end: number; speed: number }[];
  slow_mode?: string;
  text_looks?: string[];
  tracks?: Record<string, boolean>;
  mixer: Mixer;
}
export interface FrameEvent { id: number; at: number; ms: number; error: string | null; run_id: number | null; cached?: boolean; native_draft?: boolean; black?: boolean }

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export async function openProject(path?: string): Promise<Update | null> {
  if (!inTauri) return demo.open();
  return invoke<Update | null>('open_project', { path: path ?? null });
}

export async function newProject(): Promise<Update> {
  if (!inTauri) {
    demo.open();
    demo.project = { ...demoProject(), name: 'New project', clips: [], lyrics: [], audio: [], images: [], effects: [], media: [], beats: [], duration: 0, full_duration: 0, mixer: demoMixer(null) };
    return demo.update('New project');
  }
  return invoke<Update>('new_project');
}

export async function importMedia(at: number, audioOnly = false): Promise<{ update: Update; added: number; errors: string[] } | null> {
  if (!inTauri) {
    const p = demo.project!;
    if (audioOnly) {
      demo.remember();
      const name = 'imported.wav';
      const index = p.mixer.tracks.length;
      p.mixer.tracks.push({ index, name });
      p.audio.push({ id: { kind: 'audio', index }, name, start: at, end: at + 8, track: p.audio.length });
      p.media.push({ name, kind: 'audio', id: {kind:'audio',index}, color: null });
      p.duration = Math.max(p.duration, at + 8);
      p.full_duration = Math.max(p.full_duration, p.duration);
      return { update: demo.update('Imported 1 file'), added: 1, errors: [] };
    }
    const start = p.clips.length ? p.clips[p.clips.length - 1].end : 0;
    p.clips.push({ id: { kind: 'clip', index: p.clips.length }, name: 'imported.mp4', start, end: start + 8, track: 0 });
    p.media.push({ name: 'imported.mp4', kind: 'video', id: p.clips.at(-1)?.id, color: null });
    p.duration = Math.max(p.duration, start + 8);
    p.full_duration = Math.max(p.full_duration, p.duration);
    return { update: demo.update('Imported 1 file'), added: 1, errors: [] };
  }
  return invoke('import_media', { at, audioOnly });
}

export async function importSong(): Promise<Update | null> {
  if (inTauri) return invoke<Update | null>('import_song');
  demo.remember();
  const p = demo.project!;
  p.mixer.song = 'nightfall.wav';
  const song: Item = { id: null, name: p.mixer.song, start: 0, end: p.duration || 45, track: 0 };
  p.audio = [song, ...p.audio.filter((item) => item.id)];
  p.duration = Math.max(p.duration, song.end);
  p.full_duration = Math.max(p.full_duration, p.duration);
  return demo.update();
}

export async function startupProject(): Promise<Update | null> {
  if (!inTauri) return null;
  return invoke<Update | null>('startup_project');
}

export async function edit(change: Edit): Promise<Update | null> {
  if (!inTauri) return demo.edit(change);
  return invoke<Update | null>('edit', { edit: change });
}

export type Control =
  | { type: 'number'; min: number; max: number; step: number; unit: string }
  | { type: 'toggle' } | { type: 'text'; multiline: boolean } | { type: 'color' } | { type: 'info' };
export interface Property { key: string; label: string; section: string; control: Control; value: number | boolean | string }
export interface Inspection { title: string; kind: string; properties: Property[] }

export async function inspect(item: ItemId): Promise<Inspection | null> {
  if (!inTauri) return demo.inspect(item);
  return invoke<Inspection | null>('inspect', { item });
}

/** The peaks of one of the project's sound sources (null when it has none). */
export async function waveform(path: string): Promise<Wave | null> {
  if (!inTauri) return demoWave(path);
  return invoke<Wave | null>('waveform', { path });
}

function demoWave(path: string): Wave {
  let seed = [...path].reduce((a, c) => (a * 31 + c.charCodeAt(0)) >>> 0, 7);
  const random = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 2 ** 32);
  const pps = 25;
  const peaks = Array.from({ length: 50 * pps }, (_, i) => {
    const beat = Math.exp(-((i / pps) % 0.469) * 9);
    return Math.round(Math.min(100, 30 + 45 * beat + 25 * random()));
  });
  return { peaks, pps };
}

export interface CelineSpotlight {
  area: 'workspace' | 'header' | 'composer' | 'pages' | 'timeline' | 'viewer' | 'inspector' | 'preferences' | 'ai_settings' | 'file' | 'tools' | 'media' | 'action_search' | 'help';
  page?: 'Media' | 'Edit' | 'Audio' | 'Lyrics' | 'Look' | 'Deliver';
  section?: string;
  group?: string;
  control: string;
}
export type CelineReviewTarget =
  | { kind: 'time'; time: number }
  | { kind: 'item'; item: ItemId; time: number }
  | { kind: 'control'; page: 'Audio' | 'Deliver'; control: string };
export interface CelineCheck { name: string; outcome: 'passed' | 'failed'; detail: string; target: CelineReviewTarget | null }
export interface CelineDraft { id: number; group?: number; step_numbers?: number[]; title: string; lines: string[]; review?: CelineCheck[] }
export interface SpokenMatch { start: number; end: number; text: string }
export interface CelineAnswer { seek?: number; matches?: SpokenMatch[]; reply: string; drafts: CelineDraft[]; action?: string; spotlight?: CelineSpotlight }
let demoDraftId = 0;

/** One chat turn with Céline; `history` holds "You · …" / "Envy · …" lines. */
export type CommandOptions = {lines:number[]; snapBeats:boolean; busy:boolean};
export async function askCeline(request: string, history: string[], playhead: number, selection: ItemId | null, turnId = 0, options?:CommandOptions): Promise<CelineAnswer> {
  if (!inTauri) {
    if (/lyrics? from (my |the )?(music|audio|song|track)/i.test(request)) {
      return { reply: 'Open the project in Aletheia on your desktop to transcribe the recording with Whisper.', drafts: [] };
    }
    demoSteps.forEach((text, i) => setTimeout(() => celineListeners.forEach((f) => f(text, turnId)), 300 + i * 500));
    await new Promise((r) => setTimeout(r, 1800));
    if (/caption|lyric|bold|bigger/i.test(request)) return { reply: 'Here are two looks for the captions.', drafts: [
      { id: ++demoDraftId, title: 'Bold and bigger', lines: ['Caption size 72 px', 'Bold on'] },
      { id: ++demoDraftId, title: 'Clean uppercase', lines: ['Uppercase on'] }] };
    return { reply: "Hi! I can trim, retime and style your edit. Tell me what you'd like and I'll show a draft first.", drafts: [] };
  }
  return invoke<CelineAnswer>('celine', { request, history, playhead, selection, turnId, options });
}
const demoSteps = ['Reading your project', 'Asking my local model', 'Checking the drafts against your project'];
export const cancelCeline = (turnId: number) => inTauri ? invoke<boolean>('cancel_celine', { turnId }) : Promise.resolve(true);
const celineListeners: ((text: string, turnId: number) => void)[] = [];
export function onCelineStep(f: (text: string, turnId: number) => void) {
  if (!inTauri) { celineListeners.push(f); return () => celineListeners.splice(celineListeners.indexOf(f), 1); }
  const stop = listen<[number, string]>('celine-progress', ({ payload: [id, text] }) => f(text, id));
  return () => { stop.then((u) => u()); };
}
/** Céline speaks before she works ("On it: …"); it arrives while the request is still running. */
export function onCelineSay(f: (text: string) => void) {
  if (!inTauri) return () => {};
  const stop = listen<string>('celine-say', (e) => f(e.payload));
  return () => { stop.then((u) => u()); };
}
export async function previewDraft(id: number | null): Promise<void> {
  if (inTauri) await invoke('preview_draft', { id });
}
export async function keepDraft(id: number): Promise<Update> {
  if (!inTauri) return demo.update('Kept a draft from Céline');
  return invoke<Update>('keep_draft', { id });
}

export interface SongQuery { artist: string; title: string }
export interface LyricMatch { id: number; title: string; artist: string; album: string | null; duration: number | null; plain: string | null; synced: string | null }
export interface Correction { index: number; before: string; after: string }

export async function lyricGuess(): Promise<{ query: SongQuery; seconds: number | null }> {
  if (!inTauri) return { query: { artist: 'Nightfall', title: 'Afterglow' }, seconds: 45 };
  return invoke('lyric_guess');
}
export async function lyricSearch(query: string, title: string, seconds: number | null): Promise<{ found: LyricMatch[]; best: number | null }> {
  if (!inTauri) {
    await new Promise((r) => setTimeout(r, 400));
    const plain = 'Follow the light\nInto the afterglow\nWe were never alone';
    return { found: [
      { id: 1, title: 'Afterglow', artist: 'Nightfall', album: 'Night Songs', duration: 44, plain, synced: null },
      { id: 2, title: 'Afterglow (Live)', artist: 'Nightfall', album: null, duration: 230, plain, synced: null }], best: 0 };
  }
  return invoke('lyric_search', { query, title, seconds });
}
export async function lyricCheck(match: LyricMatch): Promise<{ check: { corrections: Correction[]; match_ratio: number }; published: string[] }> {
  if (!inTauri) {
    const published = (match.plain ?? '').split('\n');
    const lines = demo.project!.lyrics.map((l) => l.name);
    const corrections = lines.map((before, index) => ({ index, before, after: published[index] ?? before })).filter((c) => c.after !== c.before);
    return { check: { corrections, match_ratio: 0.9 }, published };
  }
  return invoke('lyric_check', { plain: match.plain, synced: match.synced });
}

export const outputSizes = [
  { id: '720p', name: '720p', width: 1280, height: 720 },
  { id: '1080p', name: '1080p', width: 1920, height: 1080 },
  { id: '1440p', name: '1440p', width: 2560, height: 1440 },
  { id: '9:16', name: 'Vertical 9:16', width: 1080, height: 1920 },
  { id: '1:1', name: 'Square 1:1', width: 1080, height: 1080 },
  { id: '4:5', name: 'Portrait 4:5', width: 1080, height: 1350 },
] as const;
export type OutputSize = typeof outputSizes[number]['id'];

export interface ExportOptions {
  platform: 'custom' | 'tiktok' | 'reel' | 'story' | 'android';
  quality: 'fast' | 'high' | 'maximum';
  multiplier: number;
  hardware: boolean;
}
export interface ExportJob {
  encoder?: string | null;
  id: number;
  path: string;
  status: 'queued' | 'running' | 'cancelling' | 'done' | 'failed' | 'cancelled';
  progress: number | null;
  error: string | null;
}
export interface ExportQueue { revision: number; jobs: ExportJob[] }

const demoExports: ExportQueue = { revision: 0, jobs: [] };
const exportListeners = new Set<(queue: ExportQueue) => void>();
let demoExportId = 0;
let demoExportTimer: ReturnType<typeof setInterval> | undefined;

function demoQueueChanged(): ExportQueue {
  demoExports.revision++;
  const snapshot = structuredClone(demoExports);
  for (const listener of exportListeners) listener(snapshot);
  if (!demoExportTimer && demoExports.jobs.some((job) => job.status === 'queued')) {
    demoExportTimer = setInterval(() => {
      const next = demoExports.jobs.find((job) => job.status === 'running') ?? demoExports.jobs.find((job) => job.status === 'queued');
      if (!next) { clearInterval(demoExportTimer); demoExportTimer = undefined; return; }
      next.progress = Math.min(1, (next.progress ?? 0) + 0.05);
      next.status = next.progress === 1 ? 'done' : 'running';
      demoQueueChanged();
    }, 150);
  }
  return snapshot;
}

export async function exportQueue(): Promise<ExportQueue> {
  return inTauri ? invoke<ExportQueue>('export_queue') : structuredClone(demoExports);
}

export async function exportVideo(options: ExportOptions): Promise<ExportQueue | null> {
  if (inTauri) return invoke('export_video', { ...options });
  const id = ++demoExportId;
  demoExports.jobs.push({ id, path: `C:/Videos/${demo.project?.name || 'Edit'} ${id}.mp4`, status: 'queued', progress: null, error: null });
  return demoQueueChanged();
}

export async function onExportQueue(listener: (queue: ExportQueue) => void): Promise<() => void> {
  if (inTauri) return listen<ExportQueue>('export-queue', ({ payload }) => listener(payload));
  exportListeners.add(listener);
  return () => { exportListeners.delete(listener); };
}

export async function updateExport(id: number, action: 'cancel' | 'remove' | 'retry'): Promise<ExportQueue> {
  if (inTauri) return invoke<ExportQueue>(`${action}_export`, { id });
  const index = demoExports.jobs.findIndex((job) => job.id === id);
  if (index >= 0) {
    const job = demoExports.jobs[index];
    if (action === 'remove') demoExports.jobs.splice(index, 1);
    else if (action === 'cancel') job.status = 'cancelled';
    else { job.status = 'queued'; job.progress = null; }
  }
  return demoQueueChanged();
}
export async function reveal(path: string) { if (inTauri) await invoke('reveal', { path }); }

export async function look(): Promise<Inspection> {
  if (!inTauri) return demo.look();
  return invoke<Inspection>('look');
}

export async function drag(request: DragRequest): Promise<DragResult> {
  if (!inTauri) return demo.drag(request);
  return invoke<DragResult>('drag', { request });
}

export interface Started { run_id: number }
export interface Stopped { run_id: number; at: number; error: string | null }

let demoTimer: ReturnType<typeof setInterval> | undefined;
let demoAt = 0;
let demoRun = 0;
const demoStopped: ((e: Stopped) => void)[] = [];

export async function play(at: number, width: number, height: number, muted = false, volume = 0.9): Promise<Started> {
  if (inTauri) return invoke<Started>('play', { at, width: Math.round(width), height: Math.round(height), muted, volume });
  clearInterval(demoTimer);
  const run_id = ++demoRun;
  const began = performance.now();
  const end = demo.project?.duration ?? 0;
  demoTimer = setInterval(() => {
    demoAt = at + (performance.now() - began) / 1000;
    if (demoAt >= end) { clearInterval(demoTimer); demoStopped.forEach((f) => f({ run_id, at: end, error: null })); return; }
    demoListeners.forEach((f) => f({ id: ++demoId, run_id, at: demoAt, ms: 0, error: null }));
  }, 1000 / 30);
  return { run_id };
}

export async function pause(): Promise<number | null> {
  if (inTauri) return invoke<number | null>('pause');
  clearInterval(demoTimer);
  return demoAt;
}

export async function setPreviewMuted(muted: boolean) {
  if (inTauri) await invoke('set_preview_muted', { muted });
}

export async function setPreviewVolume(volume: number) {
  if (inTauri) await invoke('set_preview_volume', { volume });
}

export async function onStopped(f: (e: Stopped) => void): Promise<() => void> {
  if (inTauri) return listen<Stopped>('stopped', (e) => f(e.payload));
  demoStopped.push(f);
  return () => demoStopped.splice(demoStopped.indexOf(f), 1);
}

export async function onNotice(f: (text: string) => void): Promise<() => void> {
  if (inTauri) return listen<string>('notice', (e) => f(e.payload));
  return () => {};
}

export async function save(saveAs: boolean): Promise<Update | null> {
  if (!inTauri) return demo.update('Saved locally');
  return invoke<Update | null>('save', { saveAs });
}

/** Paused on `at`: lets the app start playback from there in the background. */
export function preroll(at: number, width: number, height: number) {
  if (inTauri) void invoke('preroll', { at, width: Math.round(width), height: Math.round(height) }).catch(() => {});
}

export function requestFrame(at: number, width: number, height: number, draft = false) {
  if (inTauri) void invoke('request_frame', { at, width: Math.round(width), height: Math.round(height), draft });
  else setTimeout(() => demoListeners.forEach((f) => f({ id: ++demoId, at, ms: 0, error: null, run_id: null })), 30);
}

/// The URL of the newest rendered picture. On Windows, custom protocols are
/// served from http://<scheme>.localhost.
export function frameUrl(id: number): string {
  if (!inTauri) return '';
  const windows = navigator.userAgent.includes('Windows');
  return (windows ? 'http://slenvy.localhost/frame' : 'slenvy://localhost/frame') + '?id=' + id;
}

let demoId = 0;
const demoListeners: ((e: FrameEvent) => void)[] = [];
export async function onFrame(f: (e: FrameEvent) => void): Promise<() => void> {
  if (inTauri) return listen<FrameEvent>('frame', (e) => f(e.payload));
  demoListeners.push(f);
  return () => demoListeners.splice(demoListeners.indexOf(f), 1);
}

// A small stand-in for the Rust session, for checking the page in a browser.
const demo = {
  project: null as ProjectView | null,
  past: [] as string[],
  future: [] as string[],
  sessionId: 0,
  revision: 0,
  open(): Update { this.project = demoProject(); this.sessionId++; this.revision = 0; this.past = []; this.future = []; return this.update('Local project'); },
  update(status = 'Unsaved changes'): Update {
    return { project: structuredClone(this.project!), session_id: this.sessionId, revision: this.revision, can_undo: this.past.length > 0, can_redo: this.future.length > 0, status };
  },
  remember() {
    this.revision++;
    this.past.push(JSON.stringify(this.project));
    this.future = [];
  },
  list(kind: ItemKind): Item[] {
    const p = this.project!;
    return kind === 'clip' ? p.clips : kind === 'lyric' ? p.lyrics : kind === 'audio' ? p.audio : kind === 'image' ? p.images : p.effects;
  },
  inspect(id: ItemId): Inspection | null {
    const item = id.kind === 'audio'
      ? this.list('audio').find((track) => track.id?.index === id.index) as DemoAudioTrack | undefined
      : this.list(id.kind)?.[id.index];
    if (!item) return null;
    const time = (key: string, label: string, value: number): Property =>
      ({ key, label, section: 'Timing', control: { type: 'number', min: 0, max: this.project!.duration, step: 0.01, unit: 's' }, value });
    if (id.kind === 'lyric') return { title: `Line ${id.index + 1}`, kind: 'Lyric', properties: [
      { key: 'text', label: 'Text', section: 'Line', control: { type: 'text', multiline: true }, value: item.name },
      time('start', 'Start', item.start), time('end', 'End', item.end),
      { key: 'reviewed', label: 'Reviewed', section: 'Timing', control: { type: 'toggle' }, value: false },
    ] };
    if (id.kind === 'audio') {
      const track = item as DemoAudioTrack;
      return { title: track.name, kind: 'Audio', properties: [
        time('start', 'Timeline start', track.start),
        time('source_start', 'Source in', track.source_start ?? 0),
        time('length', 'Length', track.end - track.start),
        { key: 'volume', label: 'Volume', section: 'Level', control: { type: 'number', min: 0, max: 2, step: 0.01, unit: '×' }, value: track.volume ?? 1 },
        { key: 'muted', label: 'Mute track', section: 'Level', control: { type: 'toggle' }, value: track.muted ?? false },
        ...(['fade_in', 'fade_out'] as const).map((key): Property => ({
          key, label: key === 'fade_in' ? 'Fade in' : 'Fade out', section: 'Fade',
          control: { type: 'number', min: 0, max: 5, step: 0.05, unit: 's' }, value: track[key] ?? 0,
        })),
      ] };
    }
    return { title: item.name, kind: id.kind === 'clip' ? 'Clip' : id.kind, properties: [
      { key: 'name', label: 'Name', section: 'Clip', control: { type: 'text', multiline: false }, value: item.name },
      { key: 'speed', label: 'Speed', section: 'Speed', control: { type: 'number', min: 0.25, max: 2, step: 0.05, unit: '×' }, value: 1 },
      { key: 'muted', label: "Mute this clip's audio", section: 'Speed', control: { type: 'toggle' }, value: false },
      { key: 'fade_in', label: 'Fade in', section: 'Fade', control: { type: 'number', min: 0, max: item.end - item.start, step: 0.05, unit: 's' }, value: 0 },
      { key: 'file', label: 'File', section: 'Source', control: { type: 'info' }, value: item.name },
    ] };
  },
  looks: { 'style.size': 64, 'style.bold': true, 'style.italic': false, 'style.uppercase': true, 'style.text_color': '#ffffff', 'style.outline': 3, 'style.outline_color': '#000000', 'fx.contrast': 100, 'fx.saturation': 100, 'fx.brightness': 0 } as Record<string, number | boolean | string>,
  look(): Inspection {
    const v = this.looks;
    const n = (key: string, label: string, section: string, min: number, max: number, unit = ''): Property => ({ key, label, section, control: { type: 'number', min, max, step: 1, unit }, value: v[key] });
    const t = (key: string, label: string, section: string): Property => ({ key, label, section, control: { type: 'toggle' }, value: v[key] });
    const c = (key: string, label: string, section: string): Property => ({ key, label, section, control: { type: 'color' }, value: v[key] });
    return { title: 'Look', kind: 'Look', properties: [
      n('style.size', 'Size', 'Captions', 6, 320, 'px'), t('style.bold', 'Bold', 'Captions'), t('style.italic', 'Italic', 'Captions'), t('style.uppercase', 'Uppercase', 'Captions'),
      c('style.text_color', 'Text color', 'Captions'), n('style.outline', 'Outline', 'Outline & shadow', 0, 30, 'px'), c('style.outline_color', 'Outline color', 'Outline & shadow'),
      n('fx.brightness', 'Brightness', 'Color', -50, 50), n('fx.contrast', 'Contrast', 'Color', 50, 200, '%'), n('fx.saturation', 'Saturation', 'Color', 0, 300, '%'),
    ] };
  },
  drag(r: DragRequest): DragResult {
    const item = this.list(r.item.kind).find((entry) => entry.id?.kind === r.item.kind && entry.id.index === r.item.index);
    if (!item) throw new Error('That item is gone.');
    const len = item.end - item.start;
    if (r.handle === 'body') return { start: Math.max(0, item.start + r.delta), end: Math.max(0, item.start + r.delta) + len, snapped: null };
    if (r.handle === 'left') return { start: Math.min(item.end - 0.1, Math.max(0, item.start + r.delta)), end: item.end, snapped: null };
    return { start: item.start, end: Math.max(item.start + 0.1, item.end + r.delta), snapped: null };
  },
  edit(change: Edit): Update | null {
    const p = this.project!;
    if (change.op === 'undo' || change.op === 'redo') {
      const [from, to] = change.op === 'undo' ? [this.past, this.future] : [this.future, this.past];
      const state = from.pop();
      if (!state) return null;
      to.push(JSON.stringify(p));
      this.project = JSON.parse(state);
      this.revision++;
      return this.update();
    }
    this.remember();
    if ((change.op === 'times' || change.op === 'delete' || change.op === 'set') && change.item.kind === 'slow') {
      const ranges = p.slow_ranges ??= [];
      const range = ranges[change.item.index];
      if (!range) { this.past.pop(); return null; }
      if (change.op === 'delete') ranges.splice(change.item.index, 1);
      else if (change.op === 'times') { range.start = change.start; range.end = change.end; }
      else if (change.key === 'start') range.start = Math.max(0, Math.min(range.end - 0.01, Number(change.value)));
      else if (change.key === 'end') range.end = Math.min(36000, Math.max(range.start + 0.01, Number(change.value)));
      else if (change.key === 'speed') range.speed = Math.min(4, Math.max(0.1, Number(change.value)));
    } else if (change.op === 'times' || change.op === 'delete' || change.op === 'set') {
      const items = this.list(change.item.kind);
      const index = items.findIndex((entry) => entry.id?.kind === change.item.kind && entry.id.index === change.item.index);
      if (index < 0) { this.past.pop(); return null; }
      const item: DemoAudioTrack = items[index];
      if (change.op === 'times') Object.assign(item, { start: change.start, end: change.end });
      else if (change.op === 'delete') items.splice(index, 1);
      else if (change.key === 'text' || change.key === 'name') item.name = String(change.value);
      else if (change.key === 'length') item.end = item.start + Number(change.value);
      else if (change.key === 'muted') item.muted = Boolean(change.value);
      else if (change.key === 'start' || change.key === 'end' || change.key === 'source_start' || change.key === 'volume' || change.key === 'fade_in' || change.key === 'fade_out') {
        item[change.key] = Number(change.value);
      }
    }
    if (change.op === 'moverows') {
      const kind = change.items[0]?.kind;
      if (!change.delta || (kind !== 'clip' && kind !== 'audio') || !change.items.every((it) => it.kind === kind)) {
        this.past.pop(); return null;
      }
      const list = kind === 'clip' ? p.clips : p.audio.filter((it) => it.id);
      const hasSong = kind === 'audio' && p.audio.some((it) => !it.id);
      const minLimit = hasSong ? 1 : 0;
      const toRow = (it: Item) => kind === 'clip' ? Math.min(7, it.track) : it.track > 0 ? Math.min(7, it.track - 1) : minLimit;
      const rows = list.map(toRow);
      const sel = [...new Set(change.items.map((it) => it.index))].filter((i) => i >= 0 && i < list.length);
      if (!sel.length) { this.past.pop(); return null; }
      const minR = Math.min(...sel.map((i) => rows[i]));
      const maxR = Math.max(...sel.map((i) => rows[i]));
      const clamped = Math.max(Math.min(0, minLimit - minR), Math.min(Math.max(0, 7 - maxR), change.delta));
      if (!clamped) { this.past.pop(); return null; }
      const selSet = new Set(sel);
      const orig = [...rows];
      const swapped = new Set<number>();
      for (const i of sel) {
        const target = orig[i] + clamped;
        const a = list[i];
        for (let j = 0; j < list.length; j++) {
          if (selSet.has(j) || swapped.has(j) || orig[j] !== target) continue;
          const b = list[j];
          if (a.start < b.end - 1e-6 && b.start < a.end - 1e-6) {
            rows[j] = orig[i];
            swapped.add(j);
          }
        }
      }
      for (const i of sel) rows[i] = orig[i] + clamped;
      list.forEach((it, i) => { it.track = kind === 'clip' ? rows[i] : rows[i] + 1; });
    }
    if (change.op === 'look') this.looks[change.key] = change.value;
    if (change.op === 'lookbatch') for (const { key, value } of change.changes) this.looks[key] = value;
    if (change.op === 'output') {
      if (change.name !== undefined) p.name = change.name.trim();
      if (change.fps !== undefined) p.fps = Math.min(240, Math.max(24, change.fps));
      const size = outputSizes.find((size) => size.id === change.size);
      if (size) { p.width = size.width; p.height = size.height; }
    }
    if (change.op === 'texts') for (const [i, text] of change.changes) p.lyrics[i].name = text;
    if (change.op === 'lyrics') {
      const action = change.action;
      if (action.kind === 'add') {
        p.lyrics.push({ id: { kind: 'lyric', index: p.lyrics.length }, name: '', start: action.at, end: action.at + 1, track: 0 });
      } else {
        const indices = new Set(action.indices);
        const cues = p.lyrics.filter((_, i) => indices.has(i));
        if (action.kind === 'delete') p.lyrics = p.lyrics.filter((_, i) => !indices.has(i));
        if (action.kind === 'merge' && cues.length > 1) {
          p.lyrics = p.lyrics.filter((_, i) => !indices.has(i));
          p.lyrics.push({ ...cues[0], name: cues.map((cue) => cue.name.trim()).filter(Boolean).join(' '),
            start: Math.min(...cues.map((cue) => cue.start)), end: Math.max(...cues.map((cue) => cue.end)) });
        }
        if (action.kind === 'shift' && cues.length) {
          const delta = Math.max(action.seconds, -Math.min(...cues.map((cue) => cue.start)));
          for (const cue of cues) { cue.start += delta; cue.end += delta; }
        }
        if (action.kind === 'stretch' && cues.length) {
          const first = Math.min(...cues.map(cue => cue.start));
          const scale = (time: number) => first + (time - first) * action.factor;
          if (cues.some(cue => scale(cue.end) - scale(cue.start) < 0.05 - 1e-9 || scale(cue.end) > 36000)) {
            this.past.pop();
            throw Error('Keep lines at least 0.05 s long and within the timeline.');
          }
          for (const cue of cues) {
            cue.start = scale(cue.start); cue.end = scale(cue.end);
            for (const key of cue.caption?.keys ?? []) key.time *= action.factor;
          }
        }
        if (action.kind === 'review') for (const cue of cues) cue.reviewed = action.reviewed;
        if (action.kind === 'assign_look') for (const cue of cues) cue.look = action.look;
        if (action.kind === 'mix_looks') cues.forEach((cue, index) => {
          const look = index % ((p.text_looks?.length ?? 0) + 1);
          cue.look = look ? look - 1 : null;
        });
      }
      p.lyrics.sort((a, b) => a.start - b.start);
    }
    if (change.op === 'tool') {
      const t = (p.tracks ??= { show_video: true, mute_video: false, show_audio: true, mute_audio: false, show_lyrics: true, lock_lyrics: false, show_images: true, show_adjustments: true, mix_game_audio: false });
      const mixer = p.mixer;
      if (change.name in t || change.name === 'end_at_audio') t[change.name] = typeof change.value === 'boolean' ? change.value : !t[change.name];
      else if (change.name === 'slow_mode') p.slow_mode = String(change.value);
      else if (change.name === 'slow_add' || change.name === 'velocity_ramp') {
        const ranges = p.slow_ranges ??= [];
        const videoEnd = p.clips.reduce((end, clip) => Math.max(clip.end, end), 0);
        const at = change.at ?? 0;
        if (change.name === 'velocity_ramp' && videoEnd >= 1) {
          const hit = Math.min(Math.max(0.5, videoEnd - 1), Math.max(0.5, at));
          p.slow_ranges = ranges.filter(r => r.end <= hit - 0.5 || r.start >= Math.min(hit + 1, videoEnd));
          for (const [start, end, speed] of [[hit - 0.5, hit - 0.15, 2.5], [hit - 0.15, hit + 0.6, 0.4], [hit + 0.6, hit + 1, 2]]) {
            if (Math.min(end, videoEnd) - start > 0.1) p.slow_ranges.push({ start, end: Math.min(end, videoEnd), speed });
          }
        } else if (change.name === 'slow_add') {
          let start = Math.min(Math.max(0, at), Math.max(0, videoEnd - 0.3));
          let end = videoEnd;
          for (const range of [...ranges].sort((a, b) => a.start - b.start)) {
            if (range.start > start + 1e-6) { end = Math.min(end, range.start); break; }
            start = Math.max(start, range.end);
          }
          end = Math.min(end, start + 3);
          if (end - start < 0.3 - 1e-6) { this.past.pop(); return null; }
          ranges.push({ start, end, speed: 0.5 });
        }
        p.slow_ranges?.sort((a, b) => a.start - b.start);
      }
      else if (change.name === 'song_volume' || change.name === 'ducking_level' || change.name === 'ducking_ramp') mixer[change.name] = Number(change.value);
      else if (change.name === 'ducking_enabled') {
        mixer.ducking_enabled = Boolean(change.value);
        if (mixer.ducking_enabled && !mixer.ducking_ranges) mixer.ducking_ranges = p.lyrics.length;
      } else if (change.name === 'ducking_caption_ranges') mixer.ducking_ranges = p.lyrics.length;
      else if (change.name === 'remove_song') { mixer.song = null; p.audio = p.audio.filter((item) => item.id); }
    }
    if (change.op === 'split') {
      const i = p.clips.findIndex((c) => change.at > c.start + 0.05 && change.at < c.end - 0.05);
      if (i < 0) { this.past.pop(); return null; }
      p.clips.splice(i + 1, 0, { ...p.clips[i], start: change.at });
      p.clips[i].end = change.at;
    }
    for (const kind of ['clip', 'lyric', 'image'] as const) this.list(kind).forEach((it, index) => { if (it.id) it.id = { kind, index }; });
    p.mixer.tracks = p.audio.filter((it) => it.id).map((it, index) => {
      it.id = { kind: 'audio', index };
      return { index, name: it.name };
    });
    if (p.slow_ranges) {
      p.effects = p.effects.filter(e => e.id?.kind !== 'slow');
      p.slow_ranges.forEach(({start, end, speed}, index) => p.effects.push({
        id: { kind: 'slow', index }, name: `${speed > 1 ? 'Fast' : 'Slow'} ${Math.round(speed * 100)}%`,
        start, end, track: 0, color: speed > 1 ? '#2a6fa8' : '#2a8a84',
      }));
    }
    p.effects.forEach((it) => { if (it.id) it.id = { kind: it.id.kind, index: p.effects.filter((e) => e.id?.kind === it.id!.kind).indexOf(it) }; });
    return this.update();
  },
};

type DemoAudioTrack = Item & { source_start?: number; volume?: number; muted?: boolean; fade_in?: number; fade_out?: number };

function demoMixer(song: string | null): Mixer {
  return { song, song_volume: 1, tracks: [], ducking_enabled: false, ducking_level: 0.35, ducking_ramp: 0.2, ducking_ranges: 0 };
}

function demoProject(): ProjectView {
  const beats = Array.from({ length: 96 }, (_, i) => 0.25 + i * 0.469);
  return {
    name: 'Nightfall Edit', path: 'demo', duration: 45, full_duration: 45, fps: 30, width: 1920, height: 1080,
    media: ['tour.mp4', 'afterglow.mp4', 'nightfall.wav', 'b-roll 01.mp4', 'b-roll 02.mp4', 'crowd.mp4', 'stage.mp4', 'drone.mp4', 'logo.png']
      .map((name) => ({ name, kind: name.endsWith('.wav') ? 'audio' : name.endsWith('.png') ? 'image' : 'video', color: null })),
    clips: [
      { id: { kind: 'clip', index: 0 }, name: 'tour.mp4', start: 0, end: 13, track: 0, wave: { path: 'tour.mp4', from: 2, rate: 1 } },
      { id: { kind: 'clip', index: 1 }, name: 'afterglow.mp4', start: 13, end: 33, track: 0 },
      { id: { kind: 'clip', index: 2 }, name: 'b-roll 01.mp4', start: 33, end: 45, track: 0 },
    ],
    lyrics: [
      { id: { kind: 'lyric', index: 0 }, name: 'FOLLOW THE LIGHT', start: 4.5, end: 12.5, track: 0 },
      { id: { kind: 'lyric', index: 1 }, name: 'INTO THE AFTERGLOW', start: 15, end: 24, track: 0 },
      { id: { kind: 'lyric', index: 2 }, name: 'WE WERE NEVER ALONE', start: 27, end: 35, track: 0 },
    ],
    audio: [{ id: null, name: 'nightfall.wav', start: 0, end: 45, track: 0, wave: { path: 'nightfall.wav', from: 0, rate: 1 } }],
    images: [],
    effects: [
      { id: { kind: 'adjustment', index: 0 }, name: 'Impact hit', start: 13, end: 13.45, track: 0 },
      { id: { kind: 'adjustment', index: 1 }, name: 'Flash', start: 33, end: 33.3, track: 0 },
      { id: { kind: 'slow', index: 0 }, name: 'Slow 50%', start: 20, end: 23, track: 0 },
    ],
    beats,
    mixer: demoMixer('nightfall.wav'),
  };
}

export interface AiPrefs { ai_provider: number; ai_model_path: string; ai_url: string; ai_model: string; ai_key: string; ai_assistant_dir: string }
/** `download`: bytes of Céline's model when the runtime is installed without it. */
export interface AiStatus { prefs: AiPrefs; found: string | null; download: number | null }
const demoAi: AiStatus = { prefs: { ai_provider: 0, ai_model_path: '', ai_url: 'http://localhost:11434/v1', ai_model: '', ai_key: '', ai_assistant_dir: '' }, found: null, download: null };
export async function aiSettings(): Promise<AiStatus> {
  if (!inTauri) return structuredClone(demoAi);
  return invoke<AiStatus>('ai_settings');
}
export async function setAiSettings(prefs: AiPrefs): Promise<AiStatus> {
  if (!inTauri) { demoAi.prefs = { ...prefs }; return structuredClone(demoAi); }
  return invoke<AiStatus>('set_ai_settings', { prefs });
}
export async function pickAiPath(kind: 'folder' | 'model'): Promise<string | null> {
  if (!inTauri) return kind === 'folder' ? 'C:\\Aletheia\\assistant' : 'C:\\Models\\my-model.gguf';
  return invoke<string | null>('pick_ai_path', { kind });
}
export async function downloadCelineModel(): Promise<AiStatus> { return invoke<AiStatus>('download_celine_model'); }
export function onCelineDownload(handler: (progress: WhisperDownload) => void) {
  if (!inTauri) return () => {};
  let active = true;
  const stop = listen<WhisperDownload>('celine-download', ({ payload }) => { if (active) handler(payload); });
  return () => { active = false; void stop.then((f) => f()); };
}
export function onCelineStatus(handler: (status: AiStatus) => void) {
  if (!inTauri) return () => {};
  let active = true;
  const stop = listen<AiStatus>('celine-status', ({ payload }) => { if (active) handler(payload); });
  return () => { active = false; void stop.then((f) => f()); };
}
/** Errors Studio marks with this prefix get a "Set up Céline" button. */
export const SETUP = '[setup] ';

/** Studio draws its own title bar; these drive the frameless window. */
export async function windowAction(action: 'minimize' | 'maximize' | 'close') {
  if (!inTauri) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const w = getCurrentWindow();
  if (action === 'minimize') await w.minimize();
  else if (action === 'maximize') await w.toggleMaximize();
  else await w.close();
}

// ---- Library: Medal clips, bookmarked folders, recent projects, autosaves ----
export interface Bookmark { name: string; path: string }
export interface Places { medal: string | null; bookmarks: Bookmark[] }
export interface LibraryClip { path: string; name: string; game: string; kind: 'video' | 'audio' | 'image'; bytes: number; modified: number }
export interface RecentProject { name: string; path: string }
export interface Draft { path: string; name: string; file_name: string; modified: number; bytes: number; active: boolean }

const demoPlaces: Places = { medal: 'C:\\Users\\You\\Videos\\Medal\\Clips', bookmarks: [{ name: 'Edits', path: 'D:\\Edits' }] };
export async function places(): Promise<Places> {
  if (!inTauri) return structuredClone(demoPlaces);
  return invoke<Places>('places');
}
export async function addBookmark(path?: string): Promise<Places | null> {
  if (!inTauri) { demoPlaces.bookmarks.push({ name: 'Music', path: 'D:\\Music' }); return structuredClone(demoPlaces); }
  return invoke<Places | null>('add_bookmark', { path: path ?? null });
}
export async function removeBookmark(path: string): Promise<Places> {
  if (!inTauri) { demoPlaces.bookmarks = demoPlaces.bookmarks.filter((b) => b.path !== path); return structuredClone(demoPlaces); }
  return invoke<Places>('remove_bookmark', { path });
}
export async function chooseMedalFolder(): Promise<Places | null> {
  if (!inTauri) return structuredClone(demoPlaces);
  return invoke<Places | null>('choose_medal_folder');
}
export async function listFolder(path: string): Promise<LibraryClip[]> {
  if (!inTauri) {
    const now = Date.now() / 1000;
    const games = ['VALORANT', 'VALORANT', 'Counter-Strike 2', 'Fortnite', 'VALORANT', 'Counter-Strike 2'];
    return Array.from({ length: 14 }, (_, i) => ({ path: `${path}\\clip${i}.mp4`, name: `${games[i % 6]} ${new Date((now - i * 5400) * 1000).toLocaleDateString()} ${i + 1}`,
      game: path.includes('Medal') ? games[i % 6] : '', kind: 'video' as const, bytes: 4e7 + i * 1e6, modified: now - i * 5400 }));
  }
  return invoke<LibraryClip[]>('list_folder', { path });
}
export async function clipDurations(paths: string[]): Promise<[string, number | null][]> {
  if (!inTauri) return paths.map((path) => {
    const index = Number(path.match(/clip(\d+)\.mp4$/)?.[1] ?? 0);
    return [path, 18 + index * 11];
  });
  return invoke('clip_durations', { paths });
}
export function thumbUrl(path: string): string {
  if (!inTauri) return '';
  const windows = navigator.userAgent.includes('Windows');
  return (windows ? 'http://slenvy.localhost/thumb' : 'slenvy://localhost/thumb') + '?path=' + encodeURIComponent(path);
}
export const pickVideos = () => inTauri ? invoke<string[] | null>('pick_videos') : Promise.resolve(['Evening.mp4']);

export async function importPaths(paths: string[], at: number, replace = false, sessionId?: number, revision?: number): Promise<{ update: Update; added: number; errors: string[] }> {
  if (!inTauri) {
    if (replace) {
      await newProject();
      demo.project!.name = paths[0].split(/[\\/]/).pop()!.replace(/\.[^.]+$/, '');
    }
    if (!demo.project) demo.open();
    const p = demo.project!;
    for (const path of paths) {
      const name = path.split('\\').pop()!;
      const start = p.clips.length ? p.clips[p.clips.length - 1].end : 0;
      p.clips.push({ id: { kind: 'clip', index: p.clips.length }, name, start, end: start + 8, track: 0 });
      p.media.push({ name, path, kind: 'video', id: p.clips.at(-1)?.id, color: null });
      p.duration = Math.max(p.duration, start + 8);
    }
    return { update: demo.update(), added: paths.length, errors: [] };
  }
  return invoke('import_paths', { paths, at, replace, sessionId, revision });
}
export async function recentProjects(): Promise<RecentProject[]> {
  if (!inTauri) return [{ name: 'Nightfall Edit', path: 'D:\\Edits\\nightfall.json' }, { name: 'Ace montage', path: 'D:\\Edits\\ace.json' }];
  return invoke<RecentProject[]>('recent_projects');
}
let demoDrafts: Draft[] = [{
  path: 'Edit-1.json', file_name: 'Edit-1.json', name: 'Nightfall Edit',
  modified: Date.now() / 1000 - 600, bytes: 4096, active: false,
}];
export async function autosaves(): Promise<Draft[]> {
  if (!inTauri) return structuredClone(demoDrafts);
  return invoke<Draft[]>('autosaves');
}
export async function renameAutosave(path: string, name: string): Promise<Draft[]> {
  if (inTauri) return invoke<Draft[]>('rename_autosave', { path, name });
  const draft = demoDrafts.find((entry) => entry.path === path);
  if (draft) draft.name = name.trim() || 'Nightfall Edit';
  return autosaves();
}
export async function removeAutosave(path: string): Promise<Draft[]> {
  if (inTauri) return invoke<Draft[]>('remove_autosave', { path });
  demoDrafts = demoDrafts.filter((entry) => entry.path !== path);
  return autosaves();
}
export async function openAutosave(path: string): Promise<Update> {
  if (!inTauri) return demo.open();
  return invoke<Update>('open_autosave', { path });
}
export function ago(seconds: number): string {
  const d = Date.now() / 1000 - seconds;
  if (d < 90) return 'just now';
  if (d < 3600) return `${Math.round(d / 60)} min ago`;
  if (d < 86400) return `${Math.round(d / 3600)} h ago`;
  if (d < 86400 * 7) return `${Math.round(d / 86400)} d ago`;
  return new Date(seconds * 1000).toLocaleDateString();
}
export async function importSrt(): Promise<Update | null> {
  if (!inTauri) return demo.update();
  return invoke<Update | null>('import_srt');
}
export async function exportSrt(): Promise<string | null> {
  if (!inTauri) return 'Nightfall Edit.srt';
  return invoke<string | null>('export_srt');
}
/** Files dropped onto the window. */
export async function onDropFiles(f: (paths: string[]) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { getCurrentWebview } = await import('@tauri-apps/api/webview');
  return getCurrentWebview().onDragDropEvent((e) => { if (e.payload.type === 'drop' && e.payload.paths.length) f(e.payload.paths); });
}
/** A URL the page can play a local media file from. */
export async function mediaUrl(path: string): Promise<string> {
  if (!inTauri) return (globalThis as { __demoPlan?: unknown }).__demoPlan ? path : '';
  const { convertFileSrc } = await import('@tauri-apps/api/core');
  return convertFileSrc(path);
}

// ---- Céline in her own window ----
export async function popOutCeline(onclosed: () => void): Promise<boolean> {
  if (!inTauri) return false;
  const { WebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  const existing = await WebviewWindow.getByLabel('celine');
  if (existing) { void existing.once('tauri://destroyed', onclosed); await existing.setFocus(); return true; }
  const w = new WebviewWindow('celine', { url: 'index.html?celine', title: 'Céline', width: 420, height: 760, minWidth: 340, minHeight: 480,
    preventOverflow: true, decorations: false, shadow: true, transparent: true, theme: 'dark' });
  void w.once('tauri://destroyed', onclosed);
  void w.once('tauri://error', onclosed);
  return true;
}
/** True once Windows is blurring the desktop behind this (Céline's) window. */
export async function celineGlass(): Promise<boolean> {
  if (!inTauri) return false;
  try { return await invoke<boolean>('celine_glass'); } catch { return false; }
}
export async function emitAll(event: string, payload?: unknown) {
  if (!inTauri) return;
  const { emit } = await import('@tauri-apps/api/event');
  await emit(event, payload);
}
export async function listenAll<T>(event: string, f: (payload: T) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  return listen<T>(event, (e) => f(e.payload));
}
export const isCelineWindow = typeof location !== 'undefined' && location.search.includes('celine');
/** The viewer's live MJPEG picture stream (empty outside the app). */
export async function streamUrl(): Promise<string> {
  if (!inTauri) return '';
  return invoke<string>('stream_url');
}

// Original decoder plan types retained for regression fixtures.
export interface NativeSegment { start: number; end: number; path: string; source: number; speed: number; height?: number }
export interface NativeSound {
  id: string; path: string; start: number; end: number; source: number; speed: number; volume: number;
  envelope_start: number; envelope_end: number; fade_in: number; fade_out: number; music: boolean;
}
export interface NativeDucking { ranges: [number, number][]; level: number; ramp: number }
export interface NativePlan {
  duration: number; segments: NativeSegment[]; sounds: NativeSound[]; mix_gain: number; ducking: NativeDucking | null;
  captions: { start: number; end: number; text: string }[];
  look: { size: number; bold: boolean; italic: boolean; uppercase: boolean; outline: number; outline_color: string; color: string; margin: number; vertical: 'top' | 'middle' | 'bottom'; height: number };
  grade?: NativeGrade; adjustments?: NativeAdjust[]; images?: NativeImage[]; bars?: NativeBars[];
}
export interface NativeGrade { grain_levels?: number; pixel_size?: number; channel_shift?: number; brightness: number; contrast: number; saturation: number; hue: number; grayscale: number; sepia: number; invert: number; blur: number; vignette: number;
  zoom: number; rotation: number; flip_h: boolean; flip_v: boolean; shake: number; shake_speed: number; color?: NativeColorGrade; neon?: NativeNeon | null }
export interface NativeNeon {
  color: [number, number, number]; low: number; high: number; keep: number;
  sigma: [number, number, number]; gain: [number, number]; rainbow: boolean;
  pulse: [number, number, number] | null;
}
export interface NativeColorGrade {
  gains: [number, number, number] | null; gamma: number | null; posterize: number | null;
  duotone: [[number, number, number], [number, number, number]] | null;
}
export interface NativeAdjust { start: number; end: number; brightness: number; contrast: number; saturation: number; hue: number; blur: number; shake: number; flash: number; punch: number }
export interface NativeImage { path: string; start: number; end: number; x: number; y: number; width: number; opacity: number; rotation: number; fade: number; blur: number; keys: number[][] }
export interface NativeBars { start: number; end: number; height: number; mode: string; enter: number; exit: number }
// ---- Classic's tools: preferences, Whisper captions, beat detection, fullscreen ----
export interface Prefs {
  ui_scale: number;
  accent: number;
  reduce_motion: boolean;
  ambient_motion: boolean;
  start_page: number;
  show_media_pool: boolean;
  startup_orb: boolean;
  lite_preview: boolean;
  start_muted: boolean;
  video_lane_height: number;
  audio_lane_height: number;
  seek_step: number;
  whisper_model: string;
  language: string;
  caption_mode: string;
  lead_in: number;
  word_alignment: boolean;
  autosave_seconds: number;
  hardware_export: boolean;
  discord_presence: boolean;
  discord_reset_timer: boolean;
}
export interface PrefsView { prefs: Prefs; models: string[]; speech: string | null; downloads?: [string, number][] }
// ---- Updates: newest GitHub release, verified download, passive install ----
export interface Release { version: string; page: string; bytes: number; installable: boolean }
export interface UpdateProgress { done: number; total: number; stage: 'download' | 'verify' }
export async function checkUpdate(force = false): Promise<Release | null> { return inTauri ? invoke('check_update', { force }) : null; }
export async function updateSettings(): Promise<{ check: boolean; current: string }> { return inTauri ? invoke('update_settings') : { check: true, current: 'demo' }; }
export async function setUpdateCheck(check: boolean): Promise<{ check: boolean; current: string }> { return invoke('set_update_check', { check }); }
export async function laterUpdate(version: string) { if (inTauri) await invoke('later_update', { version }); }
export async function downloadUpdate() { await invoke('download_update'); }
export async function cancelUpdateDownload() { if (inTauri) await invoke('cancel_update_download'); }
export async function openReleasePage() { if (inTauri) await invoke('open_release_page'); }
export async function installUpdate() { await invoke('install_update'); }
export function onUpdateProgress(handler: (progress: UpdateProgress) => void) {
  if (!inTauri) return () => {};
  const stop = listen<UpdateProgress>('update-download', ({ payload }) => handler(payload));
  return () => { void stop.then((f) => f()); };
}
export interface WhisperDownload { id: string; done: number; total: number; stage: 'download' | 'verify' | 'done' | 'error' | 'cancelled'; error?: string }
export async function downloadWhisperModel(id: string): Promise<PrefsView> { return invoke('download_whisper_model', { id }); }
export async function cancelWhisperDownload() { if (inTauri) await invoke('cancel_whisper_download'); }
export function onWhisperDownload(handler: (progress: WhisperDownload) => void) {
  if (!inTauri) return () => {};
  const stop = listen<WhisperDownload>('whisper-download', ({ payload }) => handler(payload));
  return () => { void stop.then((f) => f()); };
}
const defaultPrefs: Prefs = {
  ui_scale: 1, accent: 0, reduce_motion: false, ambient_motion: true, start_page: 1, show_media_pool: true,
  startup_orb: true, lite_preview: false, start_muted: false, video_lane_height: 176, audio_lane_height: 48, seek_step: 0.1,
  whisper_model: '', language: 'auto', caption_mode: 'impact', lead_in: 0.1, word_alignment: true,
  autosave_seconds: 60, hardware_export: true, discord_presence: true, discord_reset_timer: false,
};
const demoPrefs: PrefsView = { prefs: { ...defaultPrefs }, models: ['Small'], speech: null };

// Serializes updates across dialog openings and other settings callers.
let preferenceQueue: Promise<void> = Promise.resolve();
function orderedPreference<T>(operation: () => T | Promise<T>): Promise<T> {
  const request = preferenceQueue.then(operation);
  preferenceQueue = request.then(() => undefined, () => undefined);
  return request;
}

export interface TrackSettings {
  session_id: number; original: Record<string, boolean>; flags: Record<string, boolean>;
  original_heights: number[]; heights: number[];
}
export function applyTracks(settings: TrackSettings): Promise<{update: Update; prefs: Prefs}> {
  return orderedPreference(() => {
    if (inTauri) return invoke<{update: Update; prefs: Prefs}>('apply_tracks', { settings });
    if (!demo.project || demo.sessionId !== settings.session_id) throw Error('The project changed.');
    demo.remember();
    demo.project.tracks = { ...settings.flags };
    [demoPrefs.prefs.video_lane_height, demoPrefs.prefs.audio_lane_height] = settings.heights;
    return { update: demo.update(), prefs: structuredClone(demoPrefs.prefs) };
  });
}
export function preferences(): Promise<PrefsView> {
  return orderedPreference(() => inTauri ? invoke<PrefsView>('preferences') : structuredClone(demoPrefs));
}
export function setPreferences(changes: Partial<Prefs>): Promise<PrefsView> {
  const patch = { ...changes };
  return orderedPreference(() => {
    if (inTauri) return invoke<PrefsView>('set_preferences', { changes: patch });
    Object.assign(demoPrefs.prefs, patch);
    return structuredClone(demoPrefs);
  });
}
export function restorePreferences(): Promise<PrefsView> {
  return orderedPreference(() => {
    if (inTauri) return invoke<PrefsView>('restore_preferences');
    demoPrefs.prefs = { ...defaultPrefs };
    return structuredClone(demoPrefs);
  });
}
export async function generateCaptions(): Promise<Update> {
  if (!inTauri) throw new Error('Whisper runs in the desktop app.');
  return invoke('generate_captions');
}
export type WhisperSource = { kind: 'timeline' | 'music' } | { kind: 'track'; index: number };
export interface WhisperDraft {
  id: number;
  count: number;
  /** Published lines that could not be placed inside the audio. */
  skipped?: number;
  lines: { start: number; end: number; text: string; confidence: number | null }[];
}
/** With published lyrics, their words are timed to the audio instead of using Whisper's words. */
export async function transcribeLyrics(source: WhisperSource, published?: { plain?: string | null; synced?: string | null }): Promise<WhisperDraft> {
  if (!inTauri) throw new Error('Whisper runs in the desktop app.');
  return invoke('transcribe_lyrics', { source, published: published ?? null });
}
/** Lyrics written and timed by hand. Replaces the lyrics as one undoable step. */
export async function setLyrics(lines: { start: number; end: number; text: string }[]): Promise<Update> {
  return invoke('set_lyrics', { lines });
}
export async function applyLyricsDraft(id: number): Promise<Update> {
  return invoke('apply_lyrics_draft', { id });
}
export async function discardLyricsDraft(id: number) {
  if (inTauri) await invoke('discard_lyrics_draft', { id });
}
export async function cancelCaptions() { if (inTauri) await invoke('cancel_captions'); }

export type GameplaySubject = 'character' | 'first_person';
export interface GameplayProgress { frames: number; analyzed: number; cancelled: boolean }
export interface GameplayActivity { token: number; progress: GameplayProgress | null; cancelRequested: boolean }

export function generateGameplayMask(clip: number, subject: GameplaySubject, fullRate: boolean) {
  return invoke<Update | null>('generate_gameplay_mask', { clip, subject, fullRate });
}

export function gameplayMaskProgress() { return invoke<GameplayProgress | null>('gameplay_mask_progress'); }
export function cancelGameplayMask() { return invoke<void>('cancel_gameplay_mask'); }
export async function detectBeats(track?: number): Promise<Update> {
  if (!inTauri) throw new Error('Beat detection runs in the desktop app.');
  return invoke('detect_beats', { track: track ?? null });
}
export async function toggleFullscreen(enabled?: boolean): Promise<boolean> {
  if (!inTauri) {
    const next = enabled ?? !document.fullscreenElement;
    if (next && !document.fullscreenElement) await document.documentElement.requestFullscreen();
    if (!next && document.fullscreenElement) await document.exitFullscreen();
    return !!document.fullscreenElement;
  }
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const w = getCurrentWindow();
  const next = enabled ?? !(await w.isFullscreen());
  await w.setFullscreen(next);
  return next;
}
