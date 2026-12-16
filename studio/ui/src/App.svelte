<script lang="ts">
  import { liquid } from './lib/liquid';
  import { defaultFrame, type FrameStyle } from './lib/framing';
  import { workspaceCommand, type DeliverAction } from './lib/workspaceCommands';
  import EditorIcon from './lib/EditorIcon.svelte';
  import { productName, version } from '../../tauri.conf.json';
  import { remapLines } from './lib/lyricSelection';
  import Tracks from './lib/Tracks.svelte';
  import { applyTracks, type TrackSettings } from './lib/api';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { mediaUrl } from './lib/api';
  type ExactSource = { path:string; offset:number; silent:boolean; mix:string|null; prepared:boolean };
  import PreviewSettings from './lib/PreviewSettings.svelte';
  import Startup from './lib/Startup.svelte';
import Welcome from './lib/Welcome.svelte';
  import Library from './lib/Library.svelte';
  import PageTabs from './lib/PageTabs.svelte';
  import { arrangement, pages, place, restoreSide, storageKey, type Dock, type Page, type Panels } from './lib/workspace';
  import FileMenu from './lib/FileMenu.svelte';
  import ProjectDetails from './lib/ProjectDetails.svelte';
  import OpenVideo from './lib/OpenVideo.svelte';
  import { pickVideos, type MediaItem } from './lib/api';
  import Recovery from './lib/Recovery.svelte';
  import type { LegacyImportReport } from './lib/api';
  import { thumbUrl, popOutCeline, emitAll, listenAll, onDropFiles, importSrt, exportSrt, importPaths, openAutosave, recentProjects, autosaves as listAutosaves, ago, type RecentProject, type Draft } from './lib/api';
  let splash = $state(false);
  let welcome = $state(false);
  let terms = $state<string | null>(null);
  // Dark cover until preferences say whether the startup animation plays, so no interface shows early.
  let booting = $state(true);
  // Title bar colour: light (default) stands out from the dark panels; dark is the old look.
  let topbar = $state(localStorage.getItem('topbar2') ?? 'dark');
  $effect(() => localStorage.setItem('topbar2', topbar));
  import { onMount, tick, untrack } from 'svelte';
  import { pauseAfterStart, playbackProgress, soundtrackSync } from './lib/playbackProgress';
  import { copyClip, type TimelineAction, windowAction, edit as applyEdit, importMedia, importSong, inTauri, newProject, onFrame, onNotice, onStopped, openProject, pause as pausePlayback, play as startPlayback, save as saveProject, startupProject, type Edit, type ItemId, type ProjectView, type Stopped, type Update } from './lib/api';
  import Viewer from './lib/Viewer.svelte';
  import Timeline from './lib/Timeline.svelte';
  import Celine from './lib/Celine.svelte';
  import Inspector from './lib/Inspector.svelte';
  import Audio from './lib/Audio.svelte';
  import Lyrics from './lib/Lyrics.svelte';
  import Deliver from './lib/Deliver.svelte';
  import Look from './lib/Look.svelte';
  import Palette, { type Action } from './lib/Palette.svelte';
  import ToolsMenu from './lib/ToolsMenu.svelte';
  import ContextMenu, { type MenuItem } from './lib/ContextMenu.svelte';
  import Preferences from './lib/Preferences.svelte';
  import UpdateNotice from './lib/UpdateNotice.svelte';
  import TermsDialog from './lib/TermsDialog.svelte';
  import CrashDialog from './lib/CrashDialog.svelte';
  import type { Release } from './lib/api';
  import ShortcutHelp from './lib/ShortcutHelp.svelte';
  import { editorConversation } from './lib/celineConversation';
  import { findStudioControl, highlightStudioControl, waitForStudioControl } from './lib/spotlight';
  import { applyLyricsDraft, setLyrics, detectBeats, generateCaptions, cancelCaptions, preferences, setPreferences, setPreviewMuted, setPreviewVolume, toggleFullscreen, type Prefs } from './lib/api';
  import { cancelGameplayMask, gameplayMaskProgress, generateGameplayMask, type GameplayActivity, type GameplaySubject } from './lib/api';
  import { parseTimecode, timecode } from './lib/time';
  import type { Point } from './lib/captionPose';
  import type { CelineReviewTarget, CelineSpotlight } from './lib/api';
  import { acceptsUpdate } from './lib/sessionGuard';
  import { overlayOwnsKeys } from './lib/shortcutScope';
  import { createDisposer } from './lib/disposer';

  let current = $state<Update | null>(null);
  const project = $derived<ProjectView | null>(current?.project ?? null);
  $effect(() => editorConversation.setProject(current?.session_id ?? null, current?.revision ?? 0));
  let playhead = $state(0);
  let selected = $state<ItemId | null>(null);
  const frame = $derived<FrameStyle>(project?.frame
    ? { crop: project.frame.crop as FrameStyle['crop'], background: project.frame.blurred ? 'blur' : 'black', blur: project.frame.blur }
    : defaultFrame);
  function changeFrame(value: FrameStyle) {
    void change({ op: 'frame', crop: value.crop, blurred: value.background === 'blur', blur: value.blur });
  }
  let chosenLines = $state<number[]>([]);
  let lyricAnchor = $state<number | null>(null);
  $effect(() => {
    const index = selected?.kind === 'lyric' ? selected.index : null;
    if (index === null || !project?.lyrics[index]) {
      if (chosenLines.length) chosenLines = [];
      lyricAnchor = null;
      if (index !== null) selected = null;
    } else if (!chosenLines.includes(index)) {
      chosenLines = [index];
      lyricAnchor = index;
    }
  });
  function selectAllLyrics() {
    if (!project?.lyrics.length) return;
    chosenLines = project.lyrics.map((_, i) => i);
    lyricAnchor = 0;
    selected = project.lyrics[0].id;
    pick('Lyrics');
    lyricsPanel?.revealSelection();
  }
  function deleteItem(item: ItemId) {
    if (item.kind === 'lyric' && chosenLines.includes(item.index)) {
      return change({ op: 'lyrics', action: {kind: 'delete', indices: chosenLines} });
    }
    return change({ op: 'delete', item });
  }
  let tool = $state<'select' | 'blade'>('select');
  let snap = $state(true);
  let snapBeats = $state(false);
  let playing = $state(false);
  // Discord shows only a generic activity, never names, paths or media.
  $effect(() => {
    if (!inTauri || (prefs as (Prefs & { discord_presence?: boolean }) | null)?.discord_presence === false) return;
    const kind = busy.toLowerCase().includes("export") ? "exporting" : side === "celine" ? "celine" : side === "inspector" ? "inspector" : page === "Lyrics" ? "lyrics" : playing ? "playing" : project ? "editing" : "idle";
    invoke("set_activity", { kind }).catch(() => {});
  });
  let prefs = $state<Prefs | null>(null);
  let previewMuted = $state(false);
  let previewVolume = $state(0.9);
  let previewScale = $state(1);
  const animateAmbient = $derived((prefs?.ambient_motion ?? true) && !prefs?.reduce_motion);
  $effect(() => {
    const root = document.documentElement;
    root.style.zoom = String(prefs?.ui_scale ?? 1);
    root.dataset.accent = String(prefs?.accent ?? 0);
    root.classList.toggle('reduce-motion', prefs?.reduce_motion ?? false);
  });
  let backendRun: number | null = null;
  let backendStart: Promise<void> | null = null;
  let backendPause = $state.raw<Promise<void> | null>(null);
  let pendingStop: Stopped | null = null;
  let viewerSize = $state({ w: 0, h: 0 });

  let seekVersion = 0;
  // A background import or assistant edit can replace the project after
  // the user pressed Play. Retire that run even if its worker has stopped.
  let playingRevision = $state<{ session: number; revision: number } | null>(null);
  $effect(() => {
    if (playing && playingRevision && (playingRevision.session !== current?.session_id ||
        playingRevision.revision !== current?.revision || !project?.duration)) {
      void stop(true);
    }
  });
  let soundtrack: HTMLAudioElement | null = null;
  let movie = $state.raw<HTMLVideoElement | null>(null);
  let activeSource = $state.raw<ExactSource | null>(null);
  let generation = 0;
  let clockFrame = 0;
  let waitingForPlayback = $state(false);
  let retryMovie: (() => void) | null = null;
  $effect(() => {
    if (!playing) { waitingForPlayback = false; return; }
    const sample = playbackProgress(performance.now(), untrack(() => playhead));
    const timer = setInterval(() => {
      const action = sample(performance.now(), playhead, !!retryMovie, document.hidden);
      waitingForPlayback = action === 'waiting' || action === 'fallback';
      if (action === 'fallback') retryMovie?.();
      if (action === 'stop') {
        clearInterval(timer);
        void stop();
        say('Preview stopped because the playhead was stuck. Try Play again or reduce the preview size.');
      }
    }, 250);
    return () => clearInterval(timer);
  });

  let preparing = $state(false);
  let prepared = $state(false);
  let progress = $state(0);
  const projectKey = $derived(current ? current.session_id+'-'+current.revision : '');
  let preparation = 0;
  let cacheKey = $state('');
  $effect(() => {
    if (cacheKey && cacheKey !== projectKey) {
      cacheKey = '';
      prepared = preparing = false;
    }
  });

  onMount(() => {
    if (!inTauri) return;
    const detach = listen<[number,number,number]>('exact-progress', ({payload:[session,revision,fraction]}) => {
      if (cacheKey === session+'-'+revision && preparing) progress = Math.floor(100*fraction);
    });
    return () => { void detach.then(f => f()); };
  });

  async function prepareExact() {
    if (!current || !project?.duration || playing || !inTauri) return;
    if (preparing || prepared) {
      ++preparation;
      await invoke('discard_exact');
      prepared = preparing = false;
      cacheKey = '';
      return;
    }
    const request = ++preparation;
    const key = projectKey;
    cacheKey = key;
    progress = 0;
    preparing = true;
    try {
      await invoke('prepare_exact', {sessionId:current.session_id, revision:current.revision, hardware:prefs?.hardware_export ?? true});
      if (request === preparation && key === projectKey && cacheKey === key) {
        prepared = true;
        say('Exact preview ready. Press Play to watch.');
      }
    } catch (e) {
      if (request === preparation && key === projectKey && cacheKey === key) say(String(e));
    } finally {
      if (request === preparation && key === cacheKey) preparing = false;
    }
  }

  function releaseMovie() {
    retryMovie = null;
    cancelAnimationFrame(clockFrame);
    if (soundtrack) {
      soundtrack.onerror = null;
      soundtrack.pause();
      soundtrack.removeAttribute('src');
      soundtrack.load();
      soundtrack = null;
    }
    if (movie) {
      movie.onerror = movie.onended = null;
      movie.pause();
      movie.removeAttribute('src');
      movie.load();
    }
    movie = activeSource = null;
  }

  function useLiveRenderer() {
    backendStart = startPlayback(playhead, viewerSize.w || 960, viewerSize.h || 540, previewMuted, previewVolume)
      .then((started) => {
        backendRun = started.run_id;
        if (playing && pendingStop?.run_id === backendRun) backendStopped(pendingStop);
      })
      .catch((error) => { playing = false; say(String(error)); })
      .finally(() => { backendStart = null; pendingStop = null; });
    return backendStart;
  }

  async function play() {
    if (backendPause) await backendPause;
    if (!current || !project || project.duration <= 0 || playing || backendStart || fullLibrary) return;
    if (playhead >= project.duration - 0.05) playhead = 0;
    playingRevision = { session:current.session_id, revision:current.revision };
    playing = true;
    const token = ++generation, key = projectKey, duration = project.duration;
    const valid = () => token === generation && playing && projectKey === key;
    const fallback = () => {
      if (!valid()) return;
      generation++;
      releaseMovie();
      void useLiveRenderer();
    };
    try {
      const source = inTauri && (prepared || !prefs?.lite_preview)
        ? await invoke<ExactSource | null>('exact_source',{sessionId:current.session_id, revision:current.revision})
        : null;
      if (!valid()) return;
      if (!source) { await useLiveRenderer(); return; }
      const url = await mediaUrl(source.path);
      const mixUrl = source.mix ? await mediaUrl(source.mix) : null;
      if (!valid()) return;
      const video = document.createElement('video');
      video.playsInline = true;
      video.muted = source.silent || previewMuted;
      video.volume = previewVolume;
      video.setAttribute('aria-label','Program monitor');
      video.disablePictureInPicture = true;
      retryMovie = fallback;
      video.onerror = fallback;
      video.onended = () => {
        if (!valid()) return;
        // A file can end before the timeline does (a shorter video stream, or
        // music after it). Carry on with the engine instead of stopping.
        const reached = Math.max(0, video.currentTime - source.offset);
        if (reached < duration - 0.1) { playhead = reached; fallback(); return; }
        playhead = duration; void stop(true);
      };
      activeSource = source;
      movie = video;
      await tick();
      if (!valid()) return;
      const mix = mixUrl ? new window.Audio() : null;
      if (mix && mixUrl) {
        soundtrack = mix;
        mix.volume = previewVolume;
        mix.muted = previewMuted;
        mix.onerror = fallback;
        mix.src = mixUrl;
        mix.currentTime = playhead;
      }
      video.src = url;
      video.currentTime = source.offset + playhead;
      await video.play();
      if (mix && valid()) { mix.currentTime = Math.max(0,video.currentTime-source.offset); await mix.play(); }
      if (!valid()) return;
      // The compositor owns video cadence. Updating every editor panel at
      // monitor refresh speed would contend with its decoder and timeline.
      let last = 0;
      const sync = soundtrackSync();
      const updateClock = (now: number) => {
        if (!valid()) return;
        const at = Math.max(0,video.currentTime-source.offset);
        if (at >= duration) { playhead = duration; void stop(true); return; }
        if (mix && !mix.ended) {
          const action = sync(now, at, mix.currentTime, mix.seeking);
          if (action === 'fallback') { playhead = at; fallback(); return; }
          if (action === 'seek') mix.currentTime = at;
        }
        if (now-last >= 1000/60) { playhead = at; last=now; }
        clockFrame = requestAnimationFrame(updateClock);
      };
      clockFrame = requestAnimationFrame(updateClock);
    } catch { fallback(); }
  }

  async function stop(keepTarget = false) {
    if (backendPause) return backendPause;
    auditionEnd = null;
    if (!playing) return;
    const version = seekVersion;
    const key = projectKey;
    generation++;
    if (movie && activeSource && !keepTarget && movie.readyState>=1 && project) {
      playhead = Math.min(project.duration,Math.max(0,movie.currentTime-activeSource.offset));
    }
    releaseMovie();
    playing = false;
    if (backendStart || backendRun !== null) {
      backendPause = pauseAfterStart(backendStart, async () => {
        if (backendRun === null) return null;
        backendRun = null;
        return pausePlayback();
      }, () => !keepTarget && seekVersion === version && key === projectKey)
        .then((at) => { if (at !== null && project) playhead = Math.min(at, project.duration); })
        .catch((error) => { say(String(error)); })
        .finally(() => { backendPause = null; });
      await backendPause;
    }
  }

  function backendStopped(event: Stopped) {
    if (!playing) return;
    if (event.run_id !== backendRun) {
      if (backendStart && (!pendingStop || event.run_id > pendingStop.run_id)) pendingStop = event;
      return;
    }
    backendRun = null;
    playing = false;
    if (project) playhead = Math.min(event.at, project.duration);
    if (event.error) say(event.error);
  }

  function mutePreview(muted: boolean) {
    previewMuted = muted;
    if (soundtrack) soundtrack.muted = muted;
    if (movie) movie.muted = muted || !!activeSource?.silent;
    if (backendRun !== null || backendStart) void setPreviewMuted(muted).catch((failure) => say(String(failure)));
  }

  function changePreviewVolume(volume: number) {
    previewVolume = volume;
    if (soundtrack) soundtrack.volume = volume;
    if (movie) movie.volume = volume;
    if (backendRun !== null || backendStart) void setPreviewVolume(volume).catch((failure) => say(String(failure)));
  }

  function changedPreferences(next: Prefs) {
    if (next.start_muted !== prefs?.start_muted) mutePreview(next.start_muted);
    prefs = next;
    if (celineOut) void emitAll('studio-preferences', next);
  }

  async function setHardwareExport(hardware_export: boolean) {
    const next = await setPreferences({ hardware_export });
    changedPreferences(next.prefs);
  }

  const toggle = () => (playing ? stop() : play());
  let auditionEnd = $state<number | null>(null);
  async function audition(start: number, end: number) {
    await stop();
    if (!project || start >= project.duration) return;
    playhead = start;
    auditionEnd = Math.min(end, project.duration);
    await play();
  }
  async function writeLyrics(lines: { start: number; end: number; text: string }[]) {
    const session = current?.session_id;
    await stop();
    const next = await setLyrics(lines);
    if (!acceptsUpdate(session, current, next)) return;
    current = next;
    selected = null;
    refresh++;
    // Count what was saved: lines that don't fit inside the video are left out.
    const added = next.project.lyrics.length;
    const left = lines.length - added;
    say(`Added ${added} lyric line${added === 1 ? '' : 's'}.${left > 0 ? ` ${left} didn't fit inside the video.` : ''} Undo brings the old ones back.`);
  }

  async function applyTranscript(id: number) {
    const session = current?.session_id;
    await stop();
    const next = await applyLyricsDraft(id);
    if (!acceptsUpdate(session, current, next)) return;
    current = next;
    selected = null;
    refresh++;
  }
  $effect(() => {
    if (!playing || auditionEnd === null || playhead < auditionEnd) return;
    const end = auditionEnd;
    auditionEnd = null;
    seekTo(end);
  });
  let notice = $state<string | null>(null);
  let upper = $state<HTMLElement>();
  let layout = $state(arrangement(localStorage.getItem(storageKey)));
  let panels = $state<Panels>({left:'Edit',right:null,active:'Edit'});
  const page = $derived(panels.active);
  const visiblePages = $derived([panels.left,panels.right].filter((p): p is Page => p !== null));
  const fullLibrary = $derived(panels.left === 'Media' && !panels.right && !layout.placement.Media);
  type Auxiliary = 'inspector' | 'celine' | null;
  let auxiliary = $state<Auxiliary>('celine');
  const side = $derived(panels.right ? null : auxiliary);
  function openSide(panel: Auxiliary) {
    panels = restoreSide(panels);
    auxiliary = panel;
  }
  function saveArrangement() {
    try { localStorage.setItem(storageKey, JSON.stringify(layout)); }
    catch { say('Page placement will apply until Aletheia closes.'); }
  }
  function dock(name: Page, destination: Dock) {
    layout.placement[name] = destination;
    saveArrangement();
    pick(name, destination);
  }
  function resetLayout() {
    layout = arrangement(null);
    panels = {left:page, right:null, active:page};
    auxiliary = celineOut ? null : 'celine';
    saveArrangement();
  }
  let celineOut = $state(false);
  const showSide = (panel: 'inspector' | 'celine') => {
    if (panel === 'celine' && celineOut) { void popOutCeline(() => (celineOut = false)); return; }
    openSide(side === panel ? null : panel);
  };
  async function popOut() {
    if (await popOutCeline(() => { celineOut = false; openSide('celine'); })) { celineOut = true; if (side === 'celine') openSide(null); }
  }
  let searching = $state(false);
  let shortcutHelp = $state(false);
  // Classic's long jobs and view modes.
  let busy = $state('');
  let scrubbing = $state(false);
  let ctx = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  let copiedSession = $state<number | null>(null);
  const canPaste = $derived(!!current && current.session_id === copiedSession);
  async function copyVideo(index: number) {
    if (!current) return;
    const session = current.session_id;
    try {
      await copyClip(index, session);
      if (current?.session_id === session) { copiedSession = session; say('Clip copied'); }
    } catch (error) { say(String(error)); }
  }
  function timelineMenu(info: { x: number; y: number; at: number; item: ItemId | null }) {
    const item = info.item;
    const clip = item?.kind === 'clip' ? project?.clips[item.index] : undefined;
    const editable = inTauri && item && ['clip', 'audio', 'cinema'].includes(item.kind);
    const muted = item && (clip ? project?.clip_mutes : project?.audio_mutes)?.[item.index];
    const act = (action: TimelineAction) => () => item && change({ op: 'timeline', item, action });
    const tool = (name: string, value?: unknown, at = info.at) => () => change({ op: 'tool', name, at, value });
    ctx = { x: info.x, y: info.y, items: [
      { label: 'Cut here', enabled: !!editable || (!item || !inTauri) && !!project?.clips.length,
        run: editable ? act({ kind: 'cut', at: info.at }) : () => change({ op: 'split', at: info.at, snap_beats: snapBeats }) },
      { label: 'Cut at playhead', keys: 'S', enabled: !!project?.clips.length, run: () => change({ op: 'split', at: playhead, snap_beats: snapBeats }) },
      ...(clip ? [{ label: 'Join with next clip', run: inTauri ? act({ kind: 'join' }) : tool('join', undefined, info.at) }] : []),
      ...(editable && clip && item ? [{ label: 'Copy clip', keys: 'Ctrl+C', run: () => copyVideo(item.index) }] : []),
      ...(inTauri ? [{ label: 'Paste at playhead', keys: 'Ctrl+V', enabled: canPaste, run: () => change({ op: 'paste', at: playhead }) }] : []),
      ...(editable ? [{ label: 'Duplicate', keys: 'Ctrl+D', run: act({ kind: 'duplicate' }) }] : []),
      ...(editable && item?.kind !== 'cinema' ? [{ label: muted ? 'Unmute audio' : 'Mute audio', run: act({ kind: 'mute' }) }] : []),
      ...(editable && clip ? [
        { label: 'Detach audio', enabled: !!clip.wave, run: act({ kind: 'detach' }) },
        { label: 'Move to higher video track', enabled: clip.track > 0, run: act({ kind: 'raise' }) },
        { label: 'Move to lower video track', enabled: clip.track < 7, run: act({ kind: 'lower' }) },
      ] : []),
      { label: 'Delete', keys: 'Del', enabled: !!info.item, run: () => info.item && deleteItem(info.item) },
      { separator: true, label: '' },
      { label: 'Move playhead here', run: () => (seekTo(info.at)) },
      { label: 'Add cinematic bars here', run: tool('bars') },
      { label: 'Close gaps', enabled: !!project?.clips.length, run: tool('close_gaps') },
      { separator: true, label: '' },
      { label: 'Detect beats', enabled: !busy, run: findBeats },
      { label: 'Cut on every beat from here', enabled: !!project?.beats.length, run: tool('cut_beats', 1) },
      { label: 'Snap cuts to beats', enabled: !!project?.beats.length, run: tool('snap_cuts') },
      { separator: true, label: '' },
      { label: 'Generate captions', enabled: !busy, run: makeCaptions },
      { label: 'Import media here…', run: () => { seekTo(info.at); void addMedia(); } },
      { label: 'Undo', keys: 'Ctrl+Z', enabled: !!current?.can_undo, run: () => change({ op: 'undo' }) },
      { label: 'Redo', keys: 'Ctrl+Y', enabled: !!current?.can_redo, run: () => change({ op: 'redo' }) },
    ] };
  }
  let prefsOpen = $state(false);
  let updateNotice: UpdateNotice;
  // Set when GitHub has a newer version: lights the title-bar arrow.
  let updateFound = $state.raw<Release | null>(null);
  let trackSettings = $state<TrackSettings | null>(null);
  function openTracks() {
    if (!current || trackSettings) return;
    const original = current.project.tracks ?? { show_video:true, show_audio:true, show_lyrics:true, show_images:true,
      show_adjustments:true, mute_video:false, mute_audio:false, lock_lyrics:false };
    const heights = [prefs?.video_lane_height ?? 176, prefs?.audio_lane_height ?? 48];
    trackSettings = { session_id:current.session_id, original:{...original}, flags:{...original},
      original_heights:[...heights], heights };
  }
  async function commitTracks(settings: TrackSettings) {
    await stop();
    const result = await applyTracks(settings);
    if (current?.session_id !== settings.session_id) return;
    current = result.update;
    changedPreferences(result.prefs);
  }
  let focusView = $state(false);
  async function job(label: string, work: () => Promise<Update>, done: (u: Update) => string) {
    if (busy || !current) return;
    // A slow job answers for the project it started on; another project
    // opened meanwhile is never replaced by it.
    const session = current.session_id;
    if (playing) await stop();
    busy = label; say(`${label}…`);
    try {
      const u = await work();
      if (!acceptsUpdate(session, current, u)) return;
      current = u; refresh++; say(done(u));
    }
    catch (error) { if (current?.session_id === session) say(String(error)); }
    finally { busy = ''; }
  }
  const beatTrack = $derived(selected?.kind === 'audio' ? selected.index : undefined);
  const grid = $derived(beatTrack === undefined ? project?.beats : project?.mixer.tracks[beatTrack]?.beats);
  function findBeats() {
    const index = beatTrack;
    return job('Finding beats', () => detectBeats(index), ({ project: p }) => {
      const times = index === undefined ? p.beats : p.mixer.tracks[index]?.beats;
      return `Found ${times?.length ?? 0} beats`;
    });
  }
  async function generateTrackLyrics(index: number) {
    pick('Lyrics');
    await tick();
    await lyricsPanel?.generateTrack(index);
  }
  const makeCaptions = () => job('Generating captions', generateCaptions, (u) => `Made ${u.project.lyrics.length} captions. Ctrl+Z to undo.`);
  let gameplayMask = $state<GameplayActivity | null>(null);
  let gameplayToken = 0;

  async function analyzeGameplay(clip: number, subject: GameplaySubject, fullRate: boolean) {
    if (gameplayMask || !current) return;
    const session = current.session_id;
    const token = ++gameplayToken;
    gameplayMask = { token, progress: null, cancelRequested: false };
    let timer: ReturnType<typeof setInterval> | undefined;
    try {
      await stop();
      if (current?.session_id !== session || gameplayMask.cancelRequested) return;
      const analysis = generateGameplayMask(clip, subject, fullRate);
      let polling = false;
      timer = setInterval(async () => {
        if (polling) return;
        polling = true;
        try {
          const progress = await gameplayMaskProgress();
          if (gameplayMask?.token !== token || !progress) return;
          gameplayMask.progress = progress;
          if (gameplayMask.cancelRequested && !progress.cancelled) await cancelGameplayMask();
        } catch { /* The final analysis response reports errors. */ }
        finally { polling = false; }
      }, 200);
      const next = await analysis;
      if (current?.session_id !== session) return;
      if (!next) { say('Foreground analysis canceled.'); return; }
      await stop();
      if (current?.session_id !== session) return;
      if (current.revision <= next.revision) { current = next; refresh++; }
      say('Gameplay mask applied. Use View matte to inspect the edges.');
    } catch (error) {
      if (current?.session_id === session) say(String(error));
    } finally {
      clearInterval(timer);
      gameplayMask = null;
    }
  }

  function stopGameplay() {
    if (!gameplayMask) return;
    gameplayMask.cancelRequested = true;
    void cancelGameplayMask().catch((error) => say(String(error)));
  }
  let windowFull = $state(false);
  let previewFull = $state(false);
  let changingFullscreen = false;
  async function fullscreen(preview = false) {
    if (changingFullscreen) return;
    changingFullscreen = true;
    try {
      const enabled = await toggleFullscreen(preview ? !previewFull : undefined);
      windowFull = enabled;
      previewFull = enabled && preview;
      if (previewFull && fullLibrary) pick('Edit');
    } catch (e) { say(String(e)); }
    finally { changingFullscreen = false; }
  }
  function browserFullscreenChanged() {
    if (inTauri) return;
    windowFull = !!document.fullscreenElement;
    if (!windowFull) previewFull = false;
  }
  let refresh = $state(0);
  let lyricsPanel = $state<{ revealSelection: () => void; generateTrack: (index: number) => Promise<void>; handleKey: (event: KeyboardEvent) => boolean }>();
  let lookPanel = $state<{ openText: () => void }>();
  let timeline = $state<{ zoomBy: (direction: -1 | 0 | 1) => void }>();
  let timeDraft = $state<string | null>(null);
  let noticeTimer: ReturnType<typeof setTimeout> | undefined;

  function say(text: string) {
    notice = text;
    clearTimeout(noticeTimer);
    noticeTimer = setTimeout(() => (notice = null), 4000);
  }

  async function submitTimecode(event: KeyboardEvent) {
    if (event.key !== 'Enter' && event.key !== 'Escape') return;
    event.preventDefault();
    const input = event.currentTarget as HTMLInputElement;
    if (event.key === 'Escape') { timeDraft = null; input.blur(); return; }
    const target = parseTimecode(input.value, project?.fps ?? 30);
    if (target === null) { say('Enter a timecode such as 00:00:05:00.'); return; }
    const session = current?.session_id;
    timeDraft = null;
    input.blur();
    await stop();
    if (project && current?.session_id === session) playhead = Math.min(target, project.full_duration);
  }

  async function editCaption(item: ItemId, at: number, place: 'Inspector' | 'Lyrics' | 'Look' = 'Inspector') {
    const session = current?.session_id;
    await stop();
    if (!project || current?.session_id !== session || project.tracks?.lock_lyrics) return;
    playhead = Math.min(at, project.full_duration);
    selected = item;
    focusView = false;
    if (place === 'Inspector') { openSide('inspector'); return; }
    pick(place);
    if (place === 'Look') { await tick(); lookPanel?.openText(); }
  }

  const resetCaptionPositions = () => change({ op: 'textlook', action: { type: 'reset_caption_positions' } });
  const placeCaption = (item: ItemId, anchor: Point) => change({ op: 'textlook', action: { type: 'move_caption', line: item.index, anchor } });
  const placeImage = (item: ItemId, dx: number, dy: number, scale: number) =>
    change({ op: 'motionlook', action: { type: 'image_place', index: item.index, dx, dy, scale } });
  function selectImage(item: ItemId) {
    selected = item;
    openSide('inspector');
  }

  async function captionMenu(item: ItemId, at: number, x: number, y: number) {
    const session = current?.session_id;
    await stop();
    if (!project || current?.session_id !== session || project.tracks?.lock_lyrics) return;
    playhead = Math.min(at, project.full_duration);
    ctx = { x, y, items: [
      { label: 'Edit caption', run: () => editCaption(item, at) },
      { label: 'Show in Lyrics', run: () => editCaption(item, at, 'Lyrics') },
      { label: 'Style & motion', run: () => editCaption(item, at, 'Look') },
      { separator: true, label: '' },
      { label: 'Reset caption position', run: resetCaptionPositions },
    ] };
  }

  let mediaFilter = $state('all');
  let mediaQuery = $state('');
  const visibleMedia = $derived((project?.media ?? []).filter(item =>
    (mediaFilter === 'all' || mediaFilter === item.kind) && item.name.toLowerCase().includes(mediaQuery.trim().toLowerCase())));
  const mediaId = (item: MediaItem) => item.id !== undefined ? item.id :
    [...(project?.clips ?? []), ...(project?.audio ?? []), ...(project?.images ?? [])].find(entry => entry.name === item.name)?.id ?? null;
  function activeMedia(item: MediaItem) {
    const id = mediaId(item);
    return !!id && id.kind === selected?.kind && id.index === selected.index;
  }
  $effect(() => {
    const index = visibleMedia.findIndex(activeMedia);
    if (index < 0 || page !== 'Edit') return;
    void tick().then(() => document.querySelector('.pool .thumb[aria-pressed="true"]')?.scrollIntoView({block:'nearest'}));
  });
  function selectMedia(item: MediaItem) {
    selected = mediaId(item);
    if (item.kind === 'audio') pick('Audio');
    else if (item.kind === 'image') pick('Look');
    else openSide('inspector');
  }

  let videoChoice = $state<{paths: string[]; session?: number; revision?: number} | null>(null);
  async function openVideos(paths?: string[]) {
    if (videoChoice || projectDialog) return;
    const session = current?.session_id;
    try {
      paths ??= await pickVideos() ?? [];
      if (paths.length && current?.session_id === session) {
        await stop();
        videoChoice = { paths, session, revision:current?.revision };
      }
    } catch (error) { say(String(error)); }
  }
  async function chooseVideos(replace: boolean) {
    const choice = videoChoice;
    if (!choice || choice.session !== current?.session_id) throw Error('The open project changed.');
    const result = await importPaths(choice.paths, playhead, replace, choice.session, choice.revision);
    if (replace) {
      setOpenedProject(result.update);
      playhead = 0;
      selected = null;
      pick('Edit');
    } else current = result.update;
    if (result.errors.length) say(result.errors.join('; '));
  }

  async function fresh() {
    await stop();
    setOpenedProject(await newProject());
    playhead = 0;
    selected = null;
  }

  async function addMedia(audioOnly = false) {
    if (!current) await fresh();
    const session = current?.session_id;
    if (playing || backendStart || backendRun !== null) await stop();
    try {
      const result = await importMedia(playhead, audioOnly);
      if (!result || !acceptsUpdate(session, current, result.update)) return;
      current = result.update;
      if (result.errors.length) say(`Couldn't add ${result.errors.join('; ')}`);
      else say(`Added ${result.added} file${result.added === 1 ? '' : 's'}`);
    } catch (error) {
      say(String(error));
    }
  }

  async function addSong() {
    const session = current?.session_id;
    await stop();
    try {
      const next = await importSong();
      if (!next || !acceptsUpdate(session, current, next)) return;
      current = next;
      selected = null;
      playhead = Math.min(playhead, next.project.full_duration);
    } catch (error) { say(String(error)); }
  }

  async function addPaths(paths: string[], at = playhead) {
    const session = current?.session_id;
    await stop();
    try {
      const result = await importPaths(paths, at);
      if (!acceptsUpdate(session, current, result.update)) return;
      current = result.update;
      if (result.errors.length) say(`Couldn't add ${result.errors.join('; ')}`);
      else say(`Added ${result.added} clip${result.added === 1 ? '' : 's'} to the timeline`);
    } catch (error) {
      say(String(error));
    }
  }

  async function srt(out: boolean) {
    try {
      if (out) { const path = await exportSrt(); if (path) say(`Saved lyrics to ${path}`); }
      else {
        const session = current?.session_id;
        await stop();
        const next = await importSrt();
        if (next && acceptsUpdate(session, current, next)) { current = next; selected = null; refresh++; say('Lyrics imported. Undo brings the old ones back.'); }
      }
    } catch (error) {
      say(String(error));
    }
  }

  async function restoreDraft(path: string) {
    await stop();
    setOpenedProject(await openAutosave(path));
    playhead = 0;
    selected = null;
    say('Autosave reopened. Save it to keep it as a project.');
  }

  async function restore(path: string) {
    try { await restoreDraft(path); }
    catch (error) { say(String(error)); }
  }

  let recent = $state<RecentProject[]>([]);
  let drafts = $state<Draft[]>([]);
  $effect(() => {
    if (!project) {
      void recentProjects().then((r) => (recent = r)).catch(() => {});
      void listAutosaves().then((d) => (drafts = d)).catch(() => {});
    }
  });

  let projectDialog = $state<'autosaves' | 'report' | 'rename' | null>(null);
  let legacyReport = $state<LegacyImportReport | null>(null);
  const closeProjectDialog = () => projectDialog = null;

  function setOpenedProject(opened: Update) {
    current = opened;
    mediaQuery = '';
    mediaFilter = 'all';
    legacyReport = opened.legacy_report ?? null;
    if (legacyReport) {
      projectDialog = 'report';
    }
  }

  async function open(path?: string) {
    try {
      await stop();
      const opened = await openProject(path);
      if (opened) {
        setOpenedProject(opened);
        playhead = 0;
        selected = null;
      }
    } catch (error) {
      say(String(error));
    }
  }

  async function change(edit: Edit) {
    if (!current) return false;
    const session = current.session_id;
    if (playing || backendStart || backendRun !== null || backendPause) await stop();
    if (current?.session_id !== session) return false;
    try {
      const previous = current.project;
      const next = await applyEdit(edit.op === 'split' ? { ...edit, beat_track: beatTrack } : edit);
      if (!next || next.session_id !== current?.session_id || next.revision < current.revision) return false;
      current = next;
      playhead = Math.min(playhead, next.project.full_duration);
      if (edit.op === 'lyrics' && (edit.action.kind === 'shift' || edit.action.kind === 'stretch') &&
          selected?.kind === 'lyric' && next.project.lyrics.length === previous.lyrics.length) {
        const order = remapLines(previous.lyrics, edit.action);
        chosenLines = chosenLines.map(i => order[i]).sort((a,b) => a-b);
        if (lyricAnchor !== null) lyricAnchor = order[lyricAnchor] ?? null;
        selected = next.project.lyrics[order[selected.index]]?.id ?? null;
      }
      if (edit.op === 'paste' || (edit.op === 'timeline' && edit.action.kind === 'duplicate' && edit.item.kind === 'clip')) {
        selected = { kind: 'clip', index: next.project.clips.length - 1 };
      } else if (edit.op === 'timeline' && (edit.action.kind === 'detach' || (edit.action.kind === 'duplicate' && edit.item.kind === 'audio'))) {
        selected = { kind: 'audio', index: next.project.mixer.tracks.length - 1 };
      } else if (edit.op === 'timeline' && edit.action.kind === 'join') {
        selected = null;
      }
      if (edit.op === 'delete' || edit.op === 'undo' || edit.op === 'redo' ||
          (edit.op === 'lyrics' && ['add', 'merge', 'delete'].includes(edit.action.kind))) selected = null;
      return true;
    } catch (error) {
      say(String(error));
      return false;
    }
  }

  async function save(saveAs = false) {
    if (!current) return;
    try {
      const next = await saveProject(saveAs);
      if (!next || next.session_id !== current?.session_id || next.revision < current.revision) return;
      // Saving to the same file only updates history. Keep the current
      // timeline and viewer alive without requesting a redundant frame.
      if (next.revision === current.revision && next.project.path === current.project.path) {
        current.status = next.status;
        current.can_undo = next.can_undo;
        current.can_redo = next.can_redo;
      } else current = next;
      say('Project saved');
    } catch (error) {
      say(`Save failed: ${error}`);
    }
  }

  function pick(name: Page, destination?: Dock) {
    const slot = destination ?? layout.placement[name] ?? 'left';
    panels = place(panels, name, slot);
    if (fullLibrary) { if (previewFull) void fullscreen(); focusView = false; timeDraft = null; void stop(); }
  }

  // Manual timeline changes take precedence over frames and pause replies
  // still in flight from the previous playback run.
  function seekTo(target: number) {
    if (!project) return;
    seekVersion++;
    if (playing) void stop(true);
    playhead = Math.min(project.full_duration, Math.max(0, target));
  }

  function step(seconds: number) {
    if (!project) return;
    seekTo(playhead + seconds);
  }

  function key(event: KeyboardEvent) {
    if (overlayOwnsKeys({ menu: ctx, dialogs: [trackSettings, projectDialog, videoChoice] }) || (event.target instanceof Element && event.target.closest('.pages .options'))) return;
    const tag = (event.target as HTMLElement).tagName;
    if ((event.target as HTMLElement).isContentEditable || tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || searching) return;
    if (shortcutHelp) {
      if (event.key === 'Escape' || event.key === '?') shortcutHelp = false;
      return;
    }
    if (event.key === '?') { event.preventDefault(); shortcutHelp = true; return; }
    if (event.key === 'Escape' && playing && !prefsOpen && !ctx) {
      event.preventDefault();
      void stop();
      return;
    }
    if (event.key === 'Escape' && windowFull && !prefsOpen && !ctx) {
      event.preventDefault();
      if (!event.repeat) void fullscreen();
      return;
    }
    if (event.key === 'Escape' && focusView) { focusView = false; return; }
    if (page === 'Lyrics' && lyricsPanel?.handleKey(event)) return;
    if (selected?.kind === 'lyric' && event.key === 'Escape') { selected = null; return; }
    if (page === 'Edit' && event.ctrlKey && event.key.toLowerCase() === 'a' && project?.lyrics.length) {
      event.preventDefault(); selectAllLyrics(); return;
    }
    const frame = 1 / (project?.fps || 30);
    const k = event.key.toLowerCase();
    if (event.repeat && (k === ' ' || (event.ctrlKey && ['s','n','o','i'].includes(k)))) {
      event.preventDefault();
      return;
    }
    if (event.ctrlKey && k === 'k') { event.preventDefault(); searching = true; return; }
    if (event.key === 'F11') { event.preventDefault(); if (!event.repeat) void fullscreen(); return; }
    if (event.altKey && k === 'p') { event.preventDefault(); toggleFocusViewer(); return; }
    if (event.ctrlKey && k === ',') { event.preventDefault(); prefsOpen = true; return; }
    if (project && !event.ctrlKey && !event.metaKey && !event.altKey && ['+', '=', '-', '0'].includes(k)) {
      event.preventDefault();
      timeline?.zoomBy(k === '0' ? 0 : k === '-' ? -1 : 1);
      return;
    }
    const seek = event.shiftKey ? 1 : (prefs?.seek_step ?? 0.1);
    if (!event.ctrlKey && k === 'j') { event.preventDefault(); stop().then(() => step(-10 * seek)); return; }
    if (k === ',' || k === '.') { event.preventDefault(); stop().then(() => step(k === ',' ? -frame : frame)); return; }
    if (k === ' ' || k === 'k' || (k === 'l' && !event.ctrlKey)) {
      event.preventDefault();
      if (k === ' ') toggle(); else if (k === 'k') stop(); else play();
      return;
    }
    if (inTauri && event.ctrlKey && !event.altKey && !event.shiftKey && !prefsOpen && !window.getSelection()?.toString()) {
      if (k === 'c' && selected?.kind === 'clip') { event.preventDefault(); void copyVideo(selected.index); return; }
      if (k === 'v' && canPaste) { event.preventDefault(); void change({ op: 'paste', at: playhead }); return; }
      if (k === 'd' && selected && ['clip', 'audio', 'cinema'].includes(selected.kind)) {
        event.preventDefault();
        void change({ op: 'timeline', item: selected, action: { kind: 'duplicate' } });
        return;
      }
    }
    if (event.ctrlKey && k === 'o') { event.preventDefault(); open(); }
    else if (event.ctrlKey && k === 'n') { event.preventDefault(); fresh(); }
    else if (event.ctrlKey && k === 'i') { event.preventDefault(); addMedia(); }
    else if (event.ctrlKey && k === 's') { event.preventDefault(); save(event.shiftKey); }
    else if (event.ctrlKey && (k === 'y' || (k === 'z' && event.shiftKey))) { event.preventDefault(); change({ op: 'redo' }); }
    else if (event.ctrlKey && k === 'z') { event.preventDefault(); change({ op: 'undo' }); }
    else if ((event.ctrlKey && k === 'b') || (!event.ctrlKey && k === 's')) { event.preventDefault(); change({ op: 'split', at: playhead, snap_beats: snapBeats }); }
    else if ((k === 'delete' || k === 'backspace') && selected) { event.preventDefault(); deleteItem(selected); }
    else if (!event.ctrlKey && k === 'b') { tool = 'blade'; }
    else if (!event.ctrlKey && k === 'a') { tool = 'select'; }
    else if (!event.ctrlKey && k === 'n') { snap = !snap; }
    else if (!event.ctrlKey && k === 'i') { showSide('inspector'); }
    else if (event.key === 'ArrowLeft') { event.preventDefault(); step(-seek); }
    else if (event.key === 'ArrowRight') { event.preventDefault(); step(seek); }
    else if (event.key === 'Home') { seekTo(0); }
    else if (event.key === 'End' && project) { seekTo(project.duration); }
  }

  onMount(() => editorConversation.connect({
    playhead: () => playhead,
    selected: () => selected,
    options: () => ({lines:[...chosenLines], snapBeats, busy:!!busy}),
    onkept: async (next) => { await stop(); current = next; selected = null; refresh++; },
    onundo: () => change({ op: 'undo' }),
    onredo: () => change({ op: 'redo' }),
    onaction: runAction,
    onpreview: async () => { ++preparation; cacheKey = ''; prepared = preparing = false; await stop(); refresh++; },
    onspotlight: showControl,
    onreviewtarget: jumpToReview,
  }));

  // Registered synchronously so unmounting removes every listener, even one
  // that finishes registering afterwards.
  onMount(() => {
    const listeners = createDisposer();
    listeners.add(listenAll('celine-hello', () => {
      if (prefs) void emitAll('studio-preferences', prefs);
    }));
    listeners.add(onDropFiles((paths) => {
      const projects = paths.filter((p) => /\.(json|lyricsproj)$/i.test(p));
      if (videoChoice || projectDialog) return;
      if (projects.length) open(projects[0]);
      else if (paths.every(p => /\.(mp4|mov|mkv|avi|webm)$/i.test(p))) void openVideos(paths);
      else addPaths(paths);
    }));
    listeners.add(onFrame((e) => { if (playing && backendRun !== null && e.run_id === backendRun && !e.error) playhead = e.at; }));
    listeners.add(onStopped(backendStopped));
    listeners.add(onNotice(say));
    void startup();
    return listeners.dispose;
  });

  async function startup() {
    try {
      const [saved, opened] = await Promise.allSettled([preferences(), startupProject()]);
      if (saved.status === 'fulfilled') {
        changedPreferences(saved.value.prefs);
        pick(pages[saved.value.prefs.start_page] ?? 'Edit');
        splash = saved.value.prefs.startup_orb && !saved.value.prefs.reduce_motion;
      } else { splash = true; say(String(saved.reason)); }
      booting = false;
      try { if (inTauri) { const status = await invoke<{ text: string; accepted: boolean }>('terms_status'); if (!status.accepted) terms = status.text; } } catch { /* the check is best effort; the next launch asks again */ }
      if (!splash) welcome = true;
      if (opened.status === 'fulfilled') {
        if (opened.value) setOpenedProject(opened.value);
      } else say(String(opened.reason));
    } catch (error) {
      booting = false;
      try { if (inTauri) { const status = await invoke<{ text: string; accepted: boolean }>('terms_status'); if (!status.accepted) terms = status.text; } } catch { /* the check is best effort; the next launch asks again */ }
      say(String(error));
    }
  }

  async function showControl(target: CelineSpotlight) {
    if (target.page) pick(target.page);
    let controlName = target.control;
    if (target.page === 'Audio') {
      if (controlName === 'Add main song…' && project?.mixer.song) controlName = 'Replace main song…';
      if (controlName === 'Volume' && selected?.kind !== 'audio') {
        if (project?.mixer.song) controlName = 'Song volume';
        else if (project?.mixer.tracks.length) selected = { kind: 'audio', index: project.mixer.tracks[0].index };
        else controlName = 'Import audio…';
      }
    }
    if (controlName === 'Play' && playing) controlName = 'Pause';
    if (target.page === 'Look' && controlName === 'Gameplay mask') {
      if (gameplayMask) controlName = 'Foreground analysis';
      else if (selected?.kind !== 'clip') {
        const clips = project?.clips ?? [];
        const clip = clips.find(item => item.start <= playhead && playhead < item.end) ?? clips[0];
        if (clip?.id) selected = clip.id;
        else controlName = 'Clip';
      }
    }
    if (target.page === 'Look' && controlName === 'Customize this line' && selected?.kind !== 'lyric') {
      const lines = project?.lyrics ?? [];
      const cue = lines.find(line => line.start <= playhead && playhead < line.end) ?? lines[0];
      if (cue?.id) selected = cue.id;
      else controlName = 'Timed lyrics';
    }
    if (target.area === 'composer') {
      if (celineOut) { await emitAll('celine-show-composer'); return; }
      openSide('celine');
    }
    if (target.area === 'header' && controlName === 'Inspector') openSide('inspector');
    if (target.area === 'preferences') prefsOpen = true;
    else if (target.area === 'help') shortcutHelp = true;
    else if (target.area === 'action_search') searching = true;
    else if (target.area === 'ai_settings') {
      if (celineOut) { await emitAll('celine-show-ai-settings'); return; }
      openSide('celine');
      await tick();
      const button = document.querySelector<HTMLButtonElement>('aside[aria-label="Céline"] button[aria-label="Céline settings"]');
      if (button?.getAttribute('aria-pressed') !== 'true') button?.click();
    } else if (target.area === 'inspector') {
      openSide('inspector');
      if (project?.clips[0]?.id && (!selected || (selected.kind !== 'clip' &&
          ['Timeline start', 'Source in', 'Speed', 'Fade in'].includes(target.control)))) selected = project.clips[0].id;
    }
    focusView = false;
    await tick();

    const area: Record<CelineSpotlight['area'], string> = {
      header: 'header.top', pages: 'nav.pages', composer: 'aside[aria-label="Céline"]',
      workspace: target.page ? `section[aria-label="${target.page}"]` : 'nav.pages',
      timeline: '.lower', viewer: '.monitor', inspector: 'aside[aria-label="Inspector"]',
      preferences: '[role="dialog"][aria-label="Preferences"]', ai_settings: 'aside[aria-label="Céline"]',
      file: '.filemenu', tools: '.toolsmenu', media: '.upper', action_search: '[role="dialog"]',
      help: '[role="dialog"][aria-label="Keyboard shortcuts"]',
    };
    const pane = document.querySelector<HTMLElement>(area[target.area]);
    const root = pane ?? document;
    if (target.area === 'file' || target.area === 'tools') {
      root.querySelector<HTMLButtonElement>('button[aria-expanded="false"]')?.click();
      await tick();
    }
    // Preference sections are static headings. Only navigate via details
    // and page switches, never activate an editing action to reveal a tool.
    for (const label of target.area === 'preferences' ? [] : [target.section, target.group]) {
      if (!label) continue;
      const group = await waitForStudioControl(root, label, 'summary, .sections button, [aria-label="Picture settings"] button');
      if (group instanceof HTMLElement && group.tagName === 'SUMMARY') {
        const details = group.parentElement;
        if (details instanceof HTMLDetailsElement) details.open = true;
      } else if (group?.getAttribute('aria-pressed') === 'false') group.click();
      await tick();
    }
    const selector = target.area === 'timeline' && controlName === 'Timeline' ? 'canvas' : undefined;
    const control = await waitForStudioControl(root, controlName, selector);
    if (control?.tagName === 'SUMMARY' && control.parentElement instanceof HTMLDetailsElement) {
      control.parentElement.open = true;
      await tick();
    }
    const fallback = pane ?? (target.page ? findStudioControl(document, target.page, 'nav.pages button') : undefined);
    if (control ?? fallback) highlightStudioControl((control ?? fallback)!);
    else say(`Open ${target.control} when its project content is available.`);
  }

  async function jumpToReview(target: CelineReviewTarget) {
    if (target.kind === 'control') {
      await showControl({ area: 'workspace', page: target.page, control: target.control });
      return;
    }
    await stop();
    if (fullLibrary) pick('Edit');
    if (target.kind === 'item') selected = target.item;
    if (project) playhead = Math.min(target.time, project.full_duration);
  }

  // Céline presses the app's own buttons by their action-search names.
  let fileMenu = $state<{showRecent: () => Promise<void>}>();
  let deliverPanel = $state<{request: (action:DeliverAction, index:number) => Promise<void>}>();
  async function requestWorkspace({action,index}: NonNullable<ReturnType<typeof workspaceCommand>>) {
    if (!current || projectDialog || videoChoice || trackSettings || prefsOpen) {
      throw Error('Close the current dialog and try again in an open project.');
    }
    const {session_id,revision} = current;
    const checkSession = () => {
      if (current?.session_id !== session_id || current.revision !== revision) {
        throw Error('The project changed. Ask again.');
      }
    };
    switch (action.kind) {
      case 'video': return openVideos();
      case 'rename': projectDialog = 'rename'; return;
      case 'autosaves': projectDialog = 'autosaves'; return;
      case 'recent':
        if (!fileMenu) throw Error('The File menu is unavailable.');
        return fileMenu.showRecent();
      case 'report':
        if (!legacyReport) throw Error('There is no import report for this project.');
        projectDialog = 'report'; return;
      case 'library': pick('Media'); return;
      case 'srt':
        if (!current.project.lyrics.length) throw Error('Add lyrics before saving subtitles.');
        return srt(true);
      case 'quit':
        if (window.confirm('Quit Aletheia? Save your edits first if you need a copy.')) return windowAction('close');
        return;
      case 'openRecent':
      case 'restore': {
        const autosave = action.kind === 'restore';
        const entries = autosave ? await listAutosaves() : await recentProjects();
        checkSession();
        const entry = entries[index];
        if (!entry) throw Error('That entry is unavailable. Check the File menu.');
        if (!window.confirm(`Leave this project and open “${entry.name || entry.path}” from ${entry.path}?`)) return;
        checkSession();
        return autosave ? restoreDraft(entry.path) : open(entry.path);
      }
      default:
        if (!deliverPanel) pick('Deliver');
        await tick();
        checkSession();
        if (!deliverPanel) throw Error('Deliver is unavailable.');
        return deliverPanel.request(action, index);
    }
  }

  function runAction(name: string) {
    const request = workspaceCommand(name);
    if (request) return requestWorkspace(request);
    const a = actions.find((x) => x.name === name && x.enabled !== false);
    if (!a) throw new Error(`${name} isn't available right now.`);
    if (['New project','Open project'].includes(name) && current?.can_undo &&
        !window.confirm('Leave this edit? Save your work first if you need a copy.')) return;
    return a.run();
  }

  function toggleFocusViewer() {
    if (!focusView && fullLibrary) pick('Edit');
    focusView = !focusView;
  }

  const actions = $derived<Action[]>([
    { name: 'New project', detail: 'Start an empty project', run: fresh },

    { name: topbar === 'light' ? 'Dark title bar' : 'Light title bar', detail: 'Switch the colour of the bar at the top', run: () => (topbar = topbar === 'light' ? 'dark' : 'light') },
    { name: 'Open project', detail: 'Load a saved project', keys: 'Ctrl+O', run: () => open() },
    { name: 'Import media', detail: 'Add videos, sounds or pictures', keys: 'Ctrl+I', run: () => addMedia() },
    { name: 'Save project', detail: 'Save the current edit', keys: 'Ctrl+S', enabled: !!project, run: () => save() },
    { name: 'Save as', detail: 'Save to a new file', keys: 'Ctrl+Shift+S', enabled: !!project, run: () => save(true) },
    { name: 'Undo edit', detail: 'Restore the previous state', keys: 'Ctrl+Z', enabled: !!current?.can_undo, run: () => change({ op: 'undo' }) },
    { name: 'Redo edit', detail: 'Reapply the last change', keys: 'Ctrl+Y', enabled: !!current?.can_redo, run: () => change({ op: 'redo' }) },
    { name: 'Split at playhead', detail: 'Cut the clip under the playhead', keys: 'S', enabled: !!project?.clips.length, run: () => change({ op: 'split', at: playhead, snap_beats: snapBeats }) },
    { name: 'Select all lyrics', detail: 'Select every cue on the timeline', keys: 'Ctrl+A', enabled: !!project?.lyrics.length, run: selectAllLyrics },
    { name: 'Delete selected', detail: 'Remove the selected item', keys: 'Del', enabled: !!selected, run: () => selected && deleteItem(selected) },
    { name: playing ? 'Pause' : 'Play', detail: 'Playback with sound', keys: 'Space', enabled: !!project, run: toggle },
    { name: 'Go to start', detail: 'Move the playhead to 0', keys: 'Home', enabled: !!project, run: () => seekTo(0) },
    { name: 'Go to end', detail: 'Move the playhead to the end', keys: 'End', enabled: !!project, run: () => project && (seekTo(project.duration)) },
    { name: 'Fit timeline', detail: 'Show the full timeline', keys: '0', enabled: !!project, run: () => timeline?.zoomBy(0) },
    { name: 'Reset caption position', detail: 'Restore caption alignment across the project', enabled: !!project?.lyrics.length && !project?.tracks?.lock_lyrics, run: resetCaptionPositions },
    { name: 'Select tool', detail: 'Move and trim items', keys: 'A', run: () => (tool = 'select') },
    { name: 'Blade tool', detail: 'Click a clip to cut it', keys: 'B', run: () => (tool = 'blade') },
    { name: snap ? 'Turn snapping off' : 'Turn snapping on', detail: 'Snap to edges and the playhead', keys: 'N', run: () => (snap = !snap) },
    { name: snapBeats ? 'Stop snapping to beats' : 'Snap to beats', detail: 'Use the detected beats', enabled: !!grid?.length, run: () => (snapBeats = !snapBeats) },
    { name: 'Inspector', detail: 'Settings for the selected item', keys: 'I', run: () => (openSide('inspector')) },
    { name: 'Generate captions', detail: 'Transcribe the song with Whisper', enabled: !!project && !busy, run: makeCaptions },
    ...(busy === 'Generating captions' ? [{ name: 'Stop generating captions', detail: 'Cancel Whisper', run: () => cancelCaptions() }] : []),
    ...(gameplayMask ? [{ name: 'Cancel foreground analysis', detail: 'Stop generating the gameplay mask', run: stopGameplay }] : []),
    { name: 'Detect beats', detail: 'Find beats in the selected audio or main song', enabled: !!project && !busy, run: findBeats },
    { name: 'Cut on beats', detail: 'Split the video on every beat from the playhead', enabled: !!project?.beats.length, run: () => change({ op: 'tool', name: 'cut_beats', at: playhead, value: 1 }) },
    { name: 'Snap cuts to beats', detail: 'Move each cut onto the nearest beat', enabled: !!project?.beats.length, run: () => change({ op: 'tool', name: 'snap_cuts' }) },
    { name: 'Join clips', detail: 'Join the clip at the playhead with the next one', enabled: !!project?.clips.length, run: () => change({ op: 'tool', name: 'join', at: playhead }) },
    { name: 'Close gaps', detail: 'Remove empty space between video clips', enabled: !!project?.clips.length, run: () => change({ op: 'tool', name: 'close_gaps' }) },
    { name: 'Cinematic bars', detail: 'Add letterbox bars at the playhead', enabled: !!project, run: () => change({ op: 'tool', name: 'bars', at: playhead }) },
    ...([['show_video', 'video track'], ['mute_video', 'video sound'], ['show_audio', 'audio tracks'], ['mute_audio', 'audio sound'], ['show_lyrics', 'captions'], ['lock_lyrics', 'caption lock'], ['show_images', 'images'], ['mix_game_audio', 'game audio mix']] as const)
      .map(([key, what]) => ({ name: `Toggle ${what}`, detail: project?.tracks?.[key] ? 'Currently on' : 'Currently off', enabled: !!project, run: () => change({ op: 'tool', name: key }) })),
    { name: 'Track settings', detail: 'Show, mute, lock and size timeline tracks', enabled: !!project, run: openTracks },
    { name: 'Preferences', detail: 'Interface, playback, timeline, captions and export', keys: 'Ctrl+,', run: () => (prefsOpen = true) },
    { name: 'Keyboard shortcuts', detail: 'See Aletheia key commands', keys: '?', run: () => (shortcutHelp = true) },
    { name: focusView ? 'Leave focus viewer' : 'Focus viewer', detail: 'Give the viewer the whole window', keys: 'Alt+P', run: toggleFocusViewer },
    { name: previewFull ? 'Exit fullscreen viewer' : 'Fullscreen viewer', detail: 'Show just the preview and transport', run: () => fullscreen(true) },
    { name: 'Fullscreen', detail: 'Toggle fullscreen', keys: 'F11', run: fullscreen },
    // Popped out: bring that window forward rather than docking a second Céline.
    { name: 'Céline', detail: 'Ask the editing assistant', run: () => (celineOut ? showSide('celine') : openSide('celine')) },
    ...pages.filter((name) => name !== page).map((name) => ({ name: `${name} page`, detail: 'Switch page', run: () => pick(name) })),
  ]);

  const kinds = { video: '#2a3340', audio: '#263a36', image: '#3a2640' } as const;
</script>

<svelte:window onkeydown={key} />
<svelte:document onfullscreenchange={browserFullscreenChanged} />

{#if booting}<div class="boot-cover" aria-hidden="true"></div>{/if}
{#if splash}<Startup ondone={() => { splash = false; welcome = true; }} />{/if}
{#if welcome}<Welcome ondone={() => (welcome = false)} />{/if}
{#if terms !== null}<TermsDialog text={terms} onaccept={() => (terms = null)} />{/if}
<div class="app" class:focus={focusView || previewFull} class:previewFull>
  <header class="top glass" class:light={topbar === 'light'} data-tauri-drag-region>
    <FileMenu bind:this={fileMenu} onvideo={() => openVideos()} canSave={!!project} hasReport={!!legacyReport} onsrt={srt} onnew={fresh} onopen={() => open()} onopenpath={(p) => open(p)}
      onautosave={restore} onsave={save} onimport={() => addMedia()} onlibrary={() => pick('Media')}
      onrecovery={() => projectDialog = 'autosaves'} onreport={() => projectDialog = 'report'} onrename={() => projectDialog = 'rename'}
      ondeliver={() => pick('Deliver')} onquit={() => windowAction('close')} />
    <button class="ib tint-import" onclick={() => addMedia()}>Import…</button>
    <button class="ib tint-save" onclick={() => save()} disabled={!project}>Save</button>
    <button class="ib history tint-undo" aria-label="Undo" title="Undo (Ctrl+Z)" onclick={() => change({ op: 'undo' })} disabled={!current?.can_undo}><EditorIcon name="undo" size={16} /></button>
    <button class="ib history tint-redo" aria-label="Redo" title="Redo (Ctrl+Y)" onclick={() => change({ op: 'redo' })} disabled={!current?.can_redo}><EditorIcon name="redo" size={16} /></button>
    <span class="status" data-tauri-drag-region>{current?.status ?? ''}</span>
    <div class="title" data-tauri-drag-region><span class="pill" data-tauri-drag-region><img src="/aletheia.svg" alt="" draggable="false" />{project?.name ?? productName}</span></div>
    <span class="badge" title={productName}>{productName} {version}</span>
    <button class="ib" title="Search actions (Ctrl+K)" onclick={() => (searching = true)}><EditorIcon name="search" />Search</button>
    <button class="ib" class:on={side === 'inspector'} aria-pressed={side === 'inspector'} title="Inspector (I)" onclick={() => showSide('inspector')}><EditorIcon name="inspector" />Inspector</button>
    <button class="celine-toggle" class:on={side === 'celine'} onclick={() => showSide('celine')} aria-pressed={side === 'celine'}>
      <span aria-hidden="true"></span>Céline
    </button>
    {#if updateFound}
      <button class="update-arrow" title={`Aletheia ${updateFound.version} is available. Click to update.`} aria-label={`Update to Aletheia ${updateFound.version}`}
        onclick={() => updateFound && updateNotice?.show(updateFound)}>
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M8 2v8M4.5 6.5 8 10l3.5-3.5M3 13h10" /></svg>
      </button>
    {/if}
    <div class="win" role="group" aria-label="Window">
      <button class="min" aria-label="Minimize" onclick={() => windowAction('minimize')}><svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1 5h8" /></svg></button>
      <button class="max" aria-label="Maximize" onclick={() => windowAction('maximize')}><svg viewBox="0 0 10 10" aria-hidden="true"><rect x="1.5" y="1.5" width="7" height="7" /></svg></button>
      <button class="close" aria-label="Close" onclick={() => windowAction('close')}><svg viewBox="0 0 10 10" aria-hidden="true"><path d="M1.5 1.5l7 7M8.5 1.5l-7 7" /></svg></button>
    </div>
  </header>

  <div class="upper" bind:this={upper} class:paired={!!panels.right && !!panels.left}>
    {#each visiblePages as pane (pane)}
    <div class="dock" class:right={panels.right === pane} data-page={pane}>
    {#if pane === 'Audio' || (!project && pane !== 'Edit' && pane !== 'Media')}
    {#if project}
    <Audio {project} bind:selected {busy} onedit={change} onimport={() => addMedia(true)} onsong={addSong} onbeats={findBeats} onlyrics={generateTrackLyrics} />
    {:else}
    <section class="pool glass enter" aria-label={pane}>
      <div class="bar"><span>{pane}</span></div>
      <div class="welcome">
        <div class="starts">
          <button class="primary" onclick={fresh}>New project</button>
          <button class="secondary" onclick={() => open()}>Open project…</button>
        </div>
      </div>
    </section>
    {/if}
    {:else if pane === 'Lyrics' && project}
    <!-- Search, matches, corrections, tap-along and a Whisper draft belong to one project. -->
    {#key current?.session_id}
    <Lyrics bind:this={lyricsPanel} {project} bind:playhead={() => playhead, seekTo} bind:selected bind:chosenLines bind:anchor={lyricAnchor} onedit={change} onaudition={audition}
      onprefs={() => (prefsOpen = true)} onapply={applyTranscript} onwrite={writeLyrics} />
    {/key}
    {:else if pane === 'Look' && project}
    <Look {frame} onframe={changeFrame} bind:this={lookPanel} {project} {selected} {playhead} onedit={change} onselect={(item) => (selected = item)} onimport={() => addMedia()}
      {gameplayMask} ongameplay={analyzeGameplay} oncancelgameplay={stopGameplay} />
    {:else if pane === 'Deliver' && project}
    <Deliver {frame} onframe={changeFrame} {selected} bind:this={deliverPanel} {project} onedit={async (edit) => { await change(edit); }} onsrt={() => srt(true)}
      hardware={prefs?.hardware_export ?? true} onhardware={setHardwareExport} />
    {:else}
    {#if pane === 'Media'}
    <Library compact={!fullLibrary} onimport={addPaths} />
    {:else if layout.placement.Edit || !project || prefs?.show_media_pool !== false}
    <section class="pool glass enter" aria-label="Media pool">
      <div class="bar"><span>Media</span><span class="poolbar">{project ? `${visibleMedia.length} ${visibleMedia.length === 1 ? "item" : "items"}` : ''}{#if project}
        <button class="ib" aria-label="Filter media" class:on={mediaFilter !== 'all' || !!mediaQuery} popovertarget="media-filter">Filter</button>
        <div id="media-filter" use:liquid={{ radius: 5 }} class="float-surface" popover="auto">
          <input type="search" aria-label="Search media" placeholder="Search media" bind:value={mediaQuery} />
          <select aria-label="Media type" bind:value={mediaFilter}>
            <option value="all">All</option><option value="video">Video</option><option value="audio">Audio</option><option value="image">Images</option>
          </select>
        </div><button class="ib" onclick={() => addMedia()} title="Import videos, sounds or pictures (Ctrl+I)">+ Import</button>{/if}</span></div>
      {#if project && !project.media.length}
        <div class="welcome">
          <p>Add videos, a song or pictures to start. Sounds and pictures land at the playhead.</p>
          <button class="primary" onclick={() => addMedia()}>Import media…</button>
        </div>
      {:else if project}
        <div class="grid">
          {#each visibleMedia as item, i (i)}
            <button class="thumb" aria-pressed={activeMedia(item)} onclick={() => selectMedia(item)} draggable={!!item.path} title={item.path ? 'Drag onto the timeline' : item.name}
              ondragstart={(e) => { if (item.path) { e.dataTransfer!.setData('application/x-slenvy-paths', JSON.stringify([item.path])); e.dataTransfer!.effectAllowed = 'copy'; } }}>
              <span class="swatch" style:background={kinds[item.kind]} style:box-shadow={item.color ? `inset 0 -3px 0 ${item.color}` : 'none'}>
                {#if item.path && item.kind !== 'audio' && thumbUrl(item.path)}<img src={thumbUrl(item.path)} alt="" loading="lazy" onload={(e) => (e.currentTarget as HTMLImageElement).style.display = ''} onerror={(e) => ((e.currentTarget as HTMLImageElement).style.display = 'none')} />{/if}
                <span>{item.kind}</span>
              </span>
              <span class="name" title={item.name}>{item.name}</span>
            </button>
          {:else}
            <span class="empty-pool">No matching media</span>
          {/each}
        </div>
      {:else}
        <div class="welcome">
          <p>Start a new project, or open one you saved. Aletheia and Classic use the same project files.</p>
          <div class="starts">
            <button class="primary" onclick={fresh}>New project</button>
            <button class="secondary" onclick={() => open()}>Open project…</button>
          </div>
          {#if recent.length}
            <p class="list-head">Recent projects</p>
            {#each recent.slice(0, 5) as r (r.path)}<button class="row" title={r.path} onclick={() => open(r.path)}>{r.name || r.path}</button>{/each}
          {/if}
          {#if drafts.length}
            <p class="list-head">Autosaves</p>
            {#each drafts.slice(0, 4) as d (d.path)}<button class="row" title={d.path} onclick={() => restore(d.path)}>{d.name}<span>{ago(d.modified)}</span></button>{/each}
          {/if}
        </div>
      {/if}
    </section>
    {/if}
    {/if}

    </div>
    {/each}

    {#if !fullLibrary}
    <section class="monitor glass" aria-label="Viewer">
      <div class="bar"><strong title={project?.name}>{project ? `Timeline · ${project.name}` : 'Viewer'}</strong>
        <input class="mono tc" aria-label="Playhead timecode" title="Type a timecode and press Enter" spellcheck="false"
          disabled={!project} value={timeDraft ?? timecode(playhead, project?.fps ?? 30)}
          onfocus={(event) => { timeDraft = event.currentTarget.value; event.currentTarget.select(); }}
          oninput={(event) => (timeDraft = event.currentTarget.value)} onblur={() => (timeDraft = null)} onkeydown={submitTimecode} />
      </div>
      <Viewer {movie} {project} sessionId={current?.session_id ?? 0} {playhead} playing={playing || !!backendPause} {scrubbing} lite={prefs?.lite_preview}
        previewScale={previewFull ? 1 : previewScale} ambient={animateAmbient}
        oncaptionedit={editCaption} oncaptioncontext={captionMenu} oncaptionmove={placeCaption}
        {selected} onimageselect={selectImage} onimageplace={placeImage}
        {refresh} bind:size={viewerSize} />
      <div class="transport">
        <button class="ib" aria-label="Back one second" onclick={() => step(-1)} disabled={!project}>⏮</button>
        <button class="play" class:live={playing} aria-label={playing ? 'Pause' : 'Play'} title="Play or pause (Space). Esc cancels playback. J back, K stop, L play" onclick={toggle} disabled={!project?.duration}><span aria-hidden="true" class="transport-icon"></span></button>
        <button class="ib" aria-label="Forward one second" onclick={() => step(1)} disabled={!project}>⏭</button>
        <div class="preview-audio">
          <button class="ib preview-mute" aria-label={previewMuted ? 'Unmute preview' : 'Mute preview'} aria-pressed={previewMuted}
            title={previewMuted ? 'Unmute preview' : 'Mute preview'} onclick={() => mutePreview(!previewMuted)}>
            <EditorIcon name={previewMuted ? 'muted' : 'sound'} size={16} />
            <span>{previewMuted ? 'Muted' : 'Sound'}</span>
          </button>
          <PreviewSettings {preparing} {prepared} {progress} disabled={!project?.duration || playing || !inTauri} onprepare={prepareExact} volume={previewVolume} scale={previewScale} onvolume={changePreviewVolume} onscale={value => previewScale = value} />
        </div>
        <span class="ib mode on" role="status" title="Preview uses the project renderer">{waitingForPlayback ? 'Loading… Esc to stop' : 'Exact'}</span>
      </div>
    </section>
    {/if}

    {#if side === 'celine'}<Celine conversation={editorConversation} ambient={animateAmbient} onpopout={popOut} />{:else if side === 'inspector'}<Inspector {selected} {project} {playhead} onedit={change} />{/if}
  </div>

  <section class="lower glass">
    <div class="tools">
      <button class="ib" class:on={tool === 'select'} aria-pressed={tool === 'select'} title="Select, move and trim (A)" onclick={() => (tool = 'select')}><EditorIcon name="select" />Select</button>
      <button class="ib" class:on={tool === 'blade'} aria-pressed={tool === 'blade'} title="Click a video clip to cut it (B). S cuts at the playhead." onclick={() => (tool = 'blade')}><EditorIcon name="blade" />Blade</button>
      <span class="sep"></span>
      <button class="ib" class:on={snap} aria-pressed={snap} title="Snap to edges, the playhead and 30-second marks (N). Hold Alt to drag freely." onclick={() => (snap = !snap)}><EditorIcon name="snap" />Snap</button>
      <button class="ib" class:on={snapBeats} aria-pressed={snapBeats} disabled={!grid?.length} title={grid?.length ? 'Snap to beats' : 'Detect beats first (Tools, Detect beats)'} onclick={() => (snapBeats = !snapBeats)}><EditorIcon name="beats" />Beats</button>
      <span class="sep"></span>
      <button class="ib" disabled={!selected} title="Delete the selected item (Delete)" onclick={() => selected && deleteItem(selected)}><EditorIcon name="trash" />Delete</button>
      <span class="sep"></span>
      <ToolsMenu ontracks={openTracks} {project} {playhead} {busy} onedit={change} onbeats={findBeats} oncaptions={makeCaptions} onprefs={() => (prefsOpen = true)} />
      <span class="beats">{grid?.length ? `${grid.length} beats` : ''}</span>
    </div>
    <Timeline bind:this={timeline} {project} sessionId={current?.session_id ?? 0} {playing} bind:playhead={() => playhead, seekTo} bind:selected bind:scrubbing
      bind:chosenLines bind:lyricAnchor onselectlyrics={(open) => { if (open) pick('Lyrics'); lyricsPanel?.revealSelection(); }} oncontext={timelineMenu} {tool} {snap} {snapBeats}
      videoHeight={prefs?.video_lane_height} audioHeight={prefs?.audio_lane_height}
      onedit={change} ondropfiles={(paths, at) => addPaths(paths, at)} />
    <PageTabs {page} {upper} {pick} order={layout.order} ondock={dock} onreset={resetLayout}
      onorder={order => { layout.order = order; saveArrangement(); }} />
  </section>

  {#if videoChoice}<OpenVideo count={videoChoice.paths.length} hasProject={!!project} onchoose={chooseVideos} onclose={() => videoChoice = null} />{/if}
  {#if searching}<Palette {actions} onclose={() => (searching = false)} />{/if}
  {#if ctx}<ContextMenu x={ctx.x} y={ctx.y} items={ctx.items} onclose={() => (ctx = null)} />{/if}
  {#if trackSettings}<Tracks initial={trackSettings} onapply={commitTracks} onclose={() => trackSettings = null} />{/if}
  {#if projectDialog === 'autosaves'}
    <Recovery onopen={restoreDraft} onclose={closeProjectDialog} onupdate={(entries) => drafts = entries} />
  {:else if projectDialog === 'report' && legacyReport}
    <ProjectDetails report={legacyReport} onclose={closeProjectDialog} />
  {:else if projectDialog === 'rename' && project}
    <ProjectDetails name={project.name} onrename={(name) => change({ op: 'output', name })} onclose={closeProjectDialog} />
  {/if}
  {#if prefsOpen}<Preferences bind:topbar onchange={changedPreferences} onclose={() => (prefsOpen = false)} onupdate={(found) => updateNotice?.show(found)} />{/if}
  <UpdateNotice bind:this={updateNotice} onfound={(found) => (updateFound = found)} />
  <CrashDialog onrecovery={() => (projectDialog = 'autosaves')} />
  {#if shortcutHelp}<ShortcutHelp onclose={() => (shortcutHelp = false)} />{/if}
  {#if previewFull}<button class="unfocus ib" onclick={() => fullscreen()} title="Exit fullscreen viewer (Esc)">Exit fullscreen</button>
  {:else if focusView}<button class="unfocus ib" onclick={() => (focusView = false)} title="Leave focus viewer (Esc)">Exit focus</button>{/if}
  {#if notice}<div class="notice" role="status">{notice}</div>{/if}
</div>

<style>
  .boot-cover { position: fixed; inset: 0; z-index: 999; background: #0a0608; }
  .list-head { margin: 10px 0 0; font-size: 11px; font-weight: 600; color: var(--muted); }
  .row { display: flex; align-items: center; height: 30px; padding: 0 10px; border: 0; border-radius: 6px; background: rgba(255, 255, 255, .04); color: var(--soft); text-align: left; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .row:hover { background: rgba(255, 255, 255, .09); color: #fff; }
  .row span { margin-left: auto; padding-left: 10px; color: var(--muted); font-size: 11px; }
  .mode { display: inline-flex; align-items: center; pointer-events: none; position: absolute; right: 10px; font-size: 11px; height: 24px; }
  .win { display: flex; align-self: stretch; margin: -1px -10px -1px 8px; }
  .win button { width: 46px; border: 0; background: transparent; color: #b5b2b8; display: grid; place-items: center; }
  .win button:hover { background: rgba(255, 255, 255, .08); color: #fff; }
  .win .close { border-radius: 0 var(--radius) var(--radius) 0; }
  .win .close:hover { background: #c42b3c; }
  .win svg { width: 10px; height: 10px; fill: none; stroke: currentColor; stroke-width: 1; }
  .app { container: editor / size; height: 100%; display: flex; flex-direction: column; gap: 4px; padding: 3px; }
  .app.previewFull { padding: 0; }
  .top.light { background: #ededf0; color: #1d1d1f; border-color: rgba(0, 0, 0, .12); box-shadow: 0 1px 0 rgba(255, 255, 255, .9) inset, 0 8px 22px rgba(0, 0, 0, .55); }
  .top.light :global(.ib) { color: #3a3a3c; }
  .top.light :global(.ib:hover:not(:disabled)), .top.light :global(.ib.on) { background: rgba(0, 0, 0, .07); color: #000; box-shadow: none; }
  .top.light .status { color: #6e6e73; }
  .top.light .badge { background: rgba(0, 0, 0, .06); color: #55555a; }
  .update-arrow { width: 28px; height: 28px; display: grid; place-items: center; border: 0; border-radius: 7px; background: transparent; color: #3ba55d; }
  .update-arrow:hover { background: rgba(59, 165, 93, .16); }
  .update-arrow svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
  .top.light .celine-toggle { color: var(--wine); }
  .top.light .celine-toggle.on { background: var(--wine); color: #fff; }
  .top.light .celine-toggle span { background: #c4466e; }
  .top.light .celine-toggle.on span { background: #fff; }
  .top.light .win button { color: #3a3a3c; }
  .top.light .win button:hover { background: rgba(0, 0, 0, .07); color: #000; }
  .top.light .win .close:hover { background: #c42b3c; color: #fff; }
  .top { background: #2a2a2f; height: 41px; flex: none; display: flex; align-items: center; gap: 4px; padding: 0 10px; overflow: visible; }
  .title { flex: 1; min-width: 0; }
  .top { position: relative; }
  /* A quiet pill, centred on the window rather than on the free space between buttons. */
  .pill { position: absolute; left: 50%; top: 50%; transform: translate(-50%, -50%); max-width: min(30vw, 340px); display: inline-flex; align-items: center; gap: 7px;
    padding: 3px 13px 3px 7px; border-radius: 999px; background: rgba(255,255,255,.055); box-shadow: inset 0 0 0 1px rgba(255,255,255,.07);
    font-weight: 600; font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; pointer-events: auto; }
  .pill img { width: 17px; height: 17px; flex: none; pointer-events: none; }
  .tint-import { color: #9ccbe6; } .tint-save { color: #f0aabf; } .tint-undo { color: #cfc79a; } .tint-redo { color: #a9d3b4; }
  .tint-import:hover:not(:disabled), .tint-save:hover:not(:disabled), .tint-undo:hover:not(:disabled), .tint-redo:hover:not(:disabled) { color: #fff; }
  .tint-import:disabled, .tint-save:disabled, .tint-undo:disabled, .tint-redo:disabled { color: #6f6c74; }
  .top.light .tint-import { color: #2a6a8e; } .top.light .tint-save { color: #b23a62; } .top.light .tint-undo { color: #7d6f2c; } .top.light .tint-redo { color: #3f7a55; }
  .top.light .pill { background: rgba(0,0,0,.05); box-shadow: inset 0 0 0 1px rgba(0,0,0,.08); }
  .win .min { color: #e2bd7a; } .win .max { color: #8fd0a6; } .win .close { color: #e8808c; }
  .win .min:hover { background: rgba(226,189,122,.18); color: #f3d092; }
  .win .max:hover { background: rgba(143,208,166,.18); color: #a9e3bd; }
  .status { margin-left: 6px; color: var(--muted); font-size: 11px; }
  .sep { width: 1px; height: 18px; margin: 0 4px; background: #2c2c31; }
  .badge { margin-right: 6px; padding: 2px 6px; color: var(--muted); font-size: 11px; }
  .celine-toggle { height: 28px; padding: 0 10px; border-radius: 4px; border: 1px solid transparent; background: transparent; color: #f2d6e0; font-weight: 600; display: flex; align-items: center; gap: 6px; }
  .celine-toggle.on { background: var(--wine-deep); border-color: var(--wine); }
  .celine-toggle:hover { border-color: var(--rose); }
  .celine-toggle span { width: 6px; height: 6px; border-radius: 50%; background: var(--rose); }

  .upper { height: min(60%, 100% - 220px); min-height: min(300px, 50%); display: flex; gap: 4px; }
  .dock { display: contents; }
  .dock.right > :global(*) { order: 2; }
  .upper.paired .dock > :global(.glass) { max-width: min(460px, 37%); }
  .dock > :global(.library) { min-width: 0; }
  .dock > :global(.library.compact) { flex: none; width: 420px; }
  .upper.paired .monitor { min-width: 0; }
  .dock > :global(.library.compact) { max-width: 37%; }
  .upper:not(.paired) > :global(aside.glass) { max-width: 37%; }
  .upper > .dock > :global(.glass:not(.library)) { max-width: 37%; }
  .monitor { container-type: inline-size; }
  .app.focus .top, .app.focus .lower, .app.focus .upper > :global(:not(.monitor)) { display: none; }
  .app.focus .upper { height: 100%; }
  .app.previewFull .monitor > .bar { display: none; }
  .unfocus { position: fixed; top: 14px; right: 16px; z-index: 25; background: rgba(30, 30, 34, .8); }
  .bar { height: 34px; flex: none; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; border-bottom: 1px solid var(--hair); color: var(--muted); }
  .bar strong { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; margin-right: 5px; color: var(--text); font-weight: 600; }
  .tc { flex: none; color: var(--soft); width: 12ch; font-size: inherit; padding: 0; text-align: right; border: 0; border-radius: 3px; background: transparent; }
  .tc:focus-visible { outline: 1px solid var(--rose); }

  .pool { width: 360px; flex: none; display: flex; flex-direction: column; min-height: 0; }
  .grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; padding: 12px; overflow-y: auto; align-content: start; }
  .thumb { display: flex; flex-direction: column; gap: 5px; min-width: 0; }
  .thumb { background: transparent; border: 0; padding: 0; text-align: left; align-items: stretch; }
  .thumb[aria-pressed=true] .swatch { outline: 2px solid var(--rose); }
  .empty-pool { grid-column: 1 / -1; color: var(--muted); }
  [popovertarget="media-filter"] { anchor-name: --media-filter; }
  #media-filter { position: fixed; position-anchor: --media-filter; inset: auto; top: anchor(bottom); left: anchor(left); margin: 5px 0; padding: 8px;
    color: var(--text); background: rgba(35,35,40,.8); border: 1px solid var(--hair); border-radius: 8px; }
  #media-filter input, #media-filter select { padding: 5px; border: 1px solid var(--hair); color: var(--text); background: #17171b; border-radius: 5px; font: inherit; }
  .thumb:hover .swatch { border-color: rgba(255,255,255,.3); }
  .thumb:hover .name, .thumb[aria-pressed=true] .name { color: var(--text); }
  .thumb:hover .swatch img { transform: scale(1.035); }
  .swatch img { transition: transform .2s var(--ease-out); position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; border-radius: inherit; }
  .swatch span { position: relative; text-shadow: 0 1px 2px #000; }
  .swatch:has(img)::after { content: ""; position:absolute; inset: 50% 0 0; background: linear-gradient(transparent, #0008); pointer-events:none; }
  .swatch span { z-index:1; }
  .swatch { position: relative; overflow: hidden; aspect-ratio: 16 / 9; transition: border-color .12s; border-radius: 4px; border: 1px solid rgba(255, 255, 255, .06); display: flex; align-items: flex-end; padding: 4px 6px; }
  .swatch span { font-size: 10px; color: rgba(255, 255, 255, .83); text-transform: uppercase; letter-spacing: .06em; }
  .name { font-size: 11px; color: #bdbac0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .welcome { padding: 20px 16px; display: flex; flex-direction: column; gap: 12px; color: var(--muted); line-height: 1.5; }
  .welcome p { margin: 0; }
  .starts { display: flex; gap: 8px; }
  .secondary { height: 32px; padding: 0 14px; border-radius: 6px; border: 1px solid #3a3a40; background: transparent; color: var(--soft); }
  .poolbar { display: flex; align-items: center; gap: 8px; }
  .primary { align-self: flex-start; height: 34px; padding: 0 16px; border: 0; border-radius: 6px; background: var(--wine); color: #fff; font-weight: 600; }
  .primary:hover { background: #82304a; }

  .monitor { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .transport { position: relative; height: 52px; flex: none; display: flex; align-items: center; justify-content: center; gap: 6px; border-top: 1px solid var(--hair); }
  .transport button.ib { width: 36px; height: 32px; padding: 0; font-size: 14px; color: var(--soft); }
  .transport .preview-audio { position: absolute; left: 12px; display: flex; align-items: center; gap: 2px; }
  .transport button.preview-mute { width: auto; padding: 0 6px; font-size: 12px; }
  .play { width: 48px; height: 34px; border: 0; border-radius: 6px; background: var(--wine); color: #fff; font-size: 14px; }
  .play:hover:not(:disabled) { background: #82304a; }
  .transport-icon { display: block; position: relative; width: 16px; height: 16px; margin: auto; }
  .transport-icon::before, .transport-icon::after { content: ''; position: absolute; inset: 0; background: currentColor;
    transition: clip-path .14s cubic-bezier(.2,.8,.3,1); }
  .transport-icon::before { clip-path: polygon(21% 6%, 54% 22%, 54% 78%, 21% 94%); }
  .transport-icon::after { clip-path: polygon(51% 21%, 99% 50%, 99% 50%, 51% 79%); }
  .play.live .transport-icon::before { clip-path: polygon(17% 9%, 40% 9%, 40% 91%, 17% 91%); }
  .play.live .transport-icon::after { clip-path: polygon(60% 9%, 83% 9%, 83% 91%, 60% 91%); }
  .play.live { background: #8a3450; }

  .preview-mute :global(svg) { display: none; }
  /* Keep the audio controls in the row's flow once centering Play
     would put the settings button on top of the back button. */
  @container (max-width: 345px) {
    .transport .mode { display: none; }
    .transport { padding-inline: 6px; gap: 0; }
    .transport .preview-audio { position: static; order: -1; margin-right: auto; }
  }
  @container (max-width: 226px) {
    .transport { padding-inline: 3px; }
    .transport button.ib { width: 28px; }
    .transport .play { width: 38px; }
    .preview-mute span { display: none; }
    .preview-mute :global(svg) { display: block; }
    .bar { padding-inline: 6px; }
  }

  .lower { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  /* The menus open upward across the viewer. Keep the timeline itself
     clipped and scrollable, without cutting off its floating controls. */
  .lower:has(:global(.toolsmenu .menu), :global(.pages .options)) { overflow: visible; }
  .tools { height: 38px; flex: none; display: flex; align-items: center; gap: 4px; padding: 0 10px; border-bottom: 1px solid var(--hair); }
  .tools .ib { color: var(--soft); }
  .beats { margin-left: auto; color: var(--muted); }
  .notice { animation: enter .14s var(--ease-out); position: fixed; left: 50%; bottom: 60px; transform: translateX(-50%); max-width: 520px; padding: 10px 14px; border-radius: 6px; background: #232227; border: 1px solid rgba(255, 255, 255, .12); box-shadow: 0 8px 30px rgba(0, 0, 0, .4); }
  .top .ib, .tools .ib { display: inline-flex; align-items: center; justify-content: center; gap: 6px; }
  .tools .ib { padding-inline: 9px; }
  .tools .ib :global(svg) { color: var(--muted); }
  .tools .ib.on :global(svg) { color: var(--rose); }
  .tools .ib:hover:enabled :global(svg) { color: var(--text); }
  .top .history { width: 28px; padding: 0; }
  .top .history:active:enabled :global(svg) { transform: translateY(1px); }
  .top .ib:has(:global(.editor-icon)) { flex: none; }
  .top .status, .top .badge { white-space: nowrap; }
  .top .status { text-overflow: ellipsis; overflow: hidden; max-width: 14vw; }
  .top .title { min-width: 60px; }
  @container editor (max-width: 1150px) { .top .badge { display: none; } }
  @container editor (max-width: 980px) {
    .top .status { display: none; }
    .top .ib { padding-inline: 6px; }
    .top .ib:not(.history) :global(.editor-icon) { display: none; }
    .win button { width: 35px; }
  }
  @container editor (max-width: 770px) {
    .top { gap: 1px; padding-left: 4px; }
    .top .title { min-width: 0; }
    .tools { gap: 2px; }
    .tools .ib { padding-inline: 7px; }
  }
</style>
