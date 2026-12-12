<script lang="ts">
  import { spatialRenderer } from './spatial';
  import IdleGoo from './IdleGoo.svelte';
  import CaptionHandles from './CaptionHandles.svelte';
  import FastColorFilter from './FastColorFilter.svelte';
  import { hasFastColor } from './fastColor';
  import { onMount, untrack } from 'svelte';
  import { inTauri, mediaUrl, nativePlan, onFrame, requestFrame, streamUrl, type ItemId, type NativePlan, type ProjectView } from './api';
  import type { Point } from './captionPose';
  import { frameFx } from './fastfx';
  import { FastAudio } from './fastaudio';

  let {
    project,
    sessionId,
    playhead = $bindable(0),
    playing = false,
    scrubbing = false,
    fast = false,
    lite = false,
    muted = false,
    volume = 0.9,
    previewScale = 1,
    ambient = true,
    onspatialerror,
    onend,
    oncaptionedit,
    oncaptioncontext,
    oncaptionmove,
    refresh = 0,
    size = $bindable({ w: 0, h: 0 }),
  }: {
    project: ProjectView | null; sessionId: number; playhead: number; playing?: boolean; scrubbing?: boolean; fast?: boolean;
    lite?: boolean; muted?: boolean; volume?: number; previewScale?: number; ambient?: boolean; onend?: () => void; refresh?: number; size?: { w: number; h: number };
    onspatialerror: () => void;
    oncaptionedit: (item: ItemId, at: number) => void;
    oncaptioncontext: (item: ItemId, at: number, x: number, y: number) => void;
    oncaptionmove: (item: ItemId, point: Point) => void;
  } = $props();

  let boxWidth = $state(0);
  let boxHeight = $state(0);
  let canvas: HTMLCanvasElement | undefined = $state();
  let renderMs = $state<number | null>(null);
  let fromCache = $state(false);
  let fromNativeDraft = $state(false);
  let error = $state<string | null>(null);
  let waiting = $state(false);
  let shownAt = $state(0);

  // ---- Fast playback: the WebView plays the source files itself ----
  // The <video> elements show the edit while it plays and while you scrub;
  // the exact FFmpeg still takes over once the picture settles.
  let plan = $state<NativePlan | null>(null);
  let native = $state(false);
  let scrub = $state(false);
  let videos = $state<HTMLVideoElement[]>([]);
  let shown = $state(0);
  let urls = $state<Record<string, string>>({});
  const audio = new FastAudio((message) => (error = message));
  const loaded = ['', ''];
  let raf = 0;
  // Every playback loop carries the run it belongs to. Starting, stopping or
  // closing the viewer ends the run, so an old loop can never keep a second
  // video or sound playing, or drag the playhead back.
  let run = 0;
  let planRequest = 0;
  let pendingPlan: Promise<NativePlan | null> | null = null;
  let alive = true;
  const live = $derived(native || scrub);
  const canNative = $derived(fast && (inTauri || !!(globalThis as { __demoPlan?: unknown }).__demoPlan));

  let surface = $state<HTMLCanvasElement>();
  let renderer = $state.raw<ReturnType<typeof spatialRenderer>>();
  const pixel = $derived(plan?.grade?.pixel_size ?? 0);
  const shift = $derived(plan?.grade?.channel_shift ?? 0);
  const grain = $derived(plan?.grade?.grain_levels ?? 0);
  const neon = $derived(plan?.grade?.neon ?? null);
  const spatial = $derived(canNative && (pixel >= 2 || shift > 0 || grain > 1 || !!neon));
  $effect(() => {
    if (!surface || !project || !spatial) return;
    const target = surface;
    try {
      const pass = spatialRenderer(target, project.width, project.height, pixel, shift, grain, neon);
      renderer = pass;
      target.addEventListener('webglcontextlost', onspatialerror);
      return () => {
        target.removeEventListener('webglcontextlost', onspatialerror);
        pass.dispose();
        renderer = undefined;
      };
    } catch { onspatialerror(); }
  });
  $effect(() => {
    const video = videos[shown], pass = renderer;
    if (!live || !video || !pass) return;
    let id = 0;
    const draw = (time: number) => {
      if (video.readyState < 2) return;
      const timelineTime = untrack(() => {
        const segment = plan && plan.segments[segAt(plan, playhead)];
        return segment ? segment.start + (time - segment.source) / segment.speed : playhead;
      });
      try { pass.draw(video, time, timelineTime); } catch { onspatialerror(); }
    };
    const next: VideoFrameRequestCallback = (_, frame) => {
      draw(frame.mediaTime);
      id = video.requestVideoFrameCallback(next);
    };
    const seek = () => draw(video.currentTime);
    video.addEventListener('seeked', seek);
    video.addEventListener('error', onspatialerror);
    seek();
    id = video.requestVideoFrameCallback(next);
    return () => {
      video.cancelVideoFrameCallback(id);
      video.removeEventListener('seeked', seek);
      video.removeEventListener('error', onspatialerror);
    };
  });

  async function loadPlan(request: number) {
    const p = await nativePlan();
    if (request !== planRequest || !alive) return null;
    if (!p) { plan = null; return null; }
    const paths = new Set([...p.segments.map((s) => s.path), ...p.sounds.map((s) => s.path), ...(p.images ?? []).map((i) => i.path)]);
    const got = await Promise.all([...paths].map(async (path) => [path, urls[path] ?? await mediaUrl(path)] as const));
    if (request !== planRequest || !alive) return null;
    urls = Object.fromEntries(got);
    if (JSON.stringify(plan) !== JSON.stringify(p)) plan = p;
    return plan;
  }
  // The viewer stays mounted across File → New/Open. Detach both decoders
  // before the new session can reuse the old plan or its pending seek.
  $effect(() => {
    void sessionId;
    return () => {
      ++planRequest;
      clearTimeout(settle);
      plan = null;
      urls = {};
      scrub = false;
      audio.clear();
      for (const [index, video] of videos.entries()) {
        loaded[index] = '';
        if (!video?.hasAttribute('src')) continue;
        video.pause();
        video.removeAttribute('src');
        video.load();
      }
    };
  });
  // Keep the plan current while paused so scrubbing can use the videos.
  $effect(() => {
    void refresh; void project;
    if (canNative && project?.duration) {
      const request = ++planRequest;
      pendingPlan = loadPlan(request).catch((reason) => {
        if (alive && request === planRequest) error = String(reason);
        return null;
      });
    } else {
      planRequest++;
      pendingPlan = null;
      plan = null;
      urls = {};
    }
  });

  const segAt = (p: NativePlan, t: number) => p.segments.findIndex((s) => t >= s.start && t < s.end);
  const srcAt = (s: NativePlan['segments'][number], t: number) => s.source + (t - s.start) * s.speed;
  function load(v: HTMLVideoElement, k: number, path: string, at: number, force = false) {
    const src = urls[path];
    if (!src) return;
    if (loaded[k] !== src) { loaded[k] = src; v.src = src; v.currentTime = at; return; }
    if (Math.abs(v.currentTime - at) > (force ? 0.01 : 0.5)) v.currentTime = at;
  }

  async function startNative() {
    const mine = ++run;
    audio.activate();
    let pending = pendingPlan;
    let p = await pending;
    while (pending !== pendingPlan) { pending = pendingPlan; p = await pending; }
    if (mine !== run || !alive || !playing) return;
    if (!p || p.duration <= 0) { onend?.(); return; }
    cancelAnimationFrame(raf);
    native = true;
    let t = playhead >= p.duration ? 0 : playhead;
    let last = performance.now(), stall = 0, current = -1, lastSeek = 0, written = playhead, seen = plan;
    let wasScrubbing = false;
    const player = (k: number) => videos[k];
    const attempted = new WeakMap<HTMLVideoElement, number>();
    const start = (v: HTMLVideoElement) => {
      // A broken file or a refused play() must not be retried every frame.
      const now = performance.now();
      if (!v.paused || v.error || now - (attempted.get(v) ?? -Infinity) < 500) return;
      attempted.set(v, now);
      void v.play().catch(() => {});
    };
    const tick = () => {
      if (mine !== run || !alive || !playing || !plan) return;
      const at = performance.now();
      const dt = Math.min(0.1, (at - last) / 1000);
      last = at;
      // Dragged the playhead (or the plan changed under us): jump there and keep playing.
      const moved = Math.abs(playhead - written) > 1e-6;
      const seek = moved || wasScrubbing || plan !== seen;
      if (seek) {
        if (moved || wasScrubbing) t = Math.min(playhead, plan.duration);
        current = -1;
        seen = plan;
      }
      if (scrubbing) {
        // While the playhead is held, show that frame live and hold the clock.
        wasScrubbing = true;
        for (const video of videos) video?.pause();
        audio.pause();
        t = Math.min(playhead, plan.duration);
        const si = segAt(plan, t);
        const sg = plan.segments[si];
        if (sg && videos[0] && videos[1]) {
          const k = shown < 0 ? 0 : shown;
          shown = k;
          if (loaded[k] !== urls[sg.path] && loaded[1 - k] === urls[sg.path]) shown = 1 - k;
          load(videos[shown], shown, sg.path, srcAt(sg, t), true);
        } else shown = -1;
        written = t; last = at; raf = requestAnimationFrame(tick);
        return;
      }
      wasScrubbing = false;
      const i = segAt(plan, t);
      const seg = plan.segments[i];
      let advanced = false;
      if (seg && videos[0] && videos[1]) {
        if (i !== current) {
          // A new piece: keep going if it continues the same file, swap to
          // the preloaded player, or seek once.
          const prev = plan.segments[current];
          const k = shown < 0 ? 0 : shown;
          const contiguous = prev && prev.path === seg.path && Math.abs(srcAt(prev, seg.start) - seg.source) < 0.08 && loaded[k] === urls[seg.path];
          if (!contiguous) {
            const o = 1 - k;
            if (loaded[o] === urls[seg.path] && Math.abs(player(o).currentTime - srcAt(seg, t)) < 0.15) { player(k).pause(); shown = o; }
            else { shown = k; load(player(k), k, seg.path, srcAt(seg, t), true); }
          } else shown = k;
          current = i;
        }
        const cur = player(shown);
        cur.playbackRate = Math.min(16, Math.max(0.0625, seg.speed));
        start(cur);
        // The video is the clock while it plays smoothly.
        if (!cur.seeking && !cur.paused && cur.readyState >= 2) {
          const vt = seg.start + (cur.currentTime - seg.source) / seg.speed;
          if (vt >= t - 0.02 && vt <= seg.end + 0.1) { t = vt; advanced = true; }
          else if (vt < t - 0.5 && at - lastSeek > 1000) { lastSeek = at; cur.currentTime = srcAt(seg, t); }
        }
        // Preload the next piece of another file in the idle player.
        const next = plan.segments[i + 1];
        const o = 1 - shown;
        if (next && next.start - t < 2 && !(next.path === seg.path && Math.abs(srcAt(seg, next.start) - next.source) < 0.08)) {
          if (loaded[o] !== urls[next.path] || Math.abs(player(o).currentTime - next.source) > 0.3) { load(player(o), o, next.path, next.source, true); }
          player(o).pause();
        }
      } else {
        videos[0]?.pause(); videos[1]?.pause(); shown = -1; current = -1;
        t += dt; advanced = true;
      }
      // Never freeze: if the video can't keep up for a moment, the clock goes on.
      stall = advanced ? 0 : stall + dt;
      if (!advanced && stall > 0.4) t += dt;
      if (t >= plan.duration) { playhead = plan.duration; stopNative(); onend?.(); return; }
      playhead = t; written = t;
      audio.tick(plan, urls, t, seek, muted, volume);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
  }
  function stopNative() {
    run++;
    cancelAnimationFrame(raf);
    for (const v of videos) v?.pause();
    audio.clear();
    // Keep the video picture up until the exact still for this spot arrives.
    if (native) scrub = true;
    native = false;
  }
  $effect(() => {
    // untrack: startNative reads the playhead, which must not restart playback.
    if (playing && canNative) {
      untrack(() => void startNative());
      return () => untrack(stopNative);
    }
  });
  // Scrubbing: seek the video straight to the spot for an instant, sharp picture.
  $effect(() => {
    const t = playhead;
    if (!canNative) { scrub = false; return; }
    if (playing || !plan || !videos[0]) return;
    const i = segAt(plan, t);
    if (i < 0) { scrub = false; return; }
    const seg = plan.segments[i];
    shown = 0;
    load(videos[0], 0, seg.path, srcAt(seg, t), true);
    scrub = true;
  });
  const caption = $derived.by(() => {
    if (!plan || !live) return '';
    const t = playhead;
    const line = plan.captions.find((c) => t >= c.start && t < c.end);
    return line ? (plan.look.uppercase ? line.text.toUpperCase() : line.text) : '';
  });
  const captionStyle = $derived.by(() => {
    if (!plan) return '';
    const L = plan.look, k = fit.h / Math.max(1, L.height);
    const pos = L.vertical === 'top' ? `top:${L.margin * k}px` : L.vertical === 'middle' ? 'top:50%;transform:translateY(-50%)' : `bottom:${L.margin * k}px`;
    const stroke = L.outline > 0 ? `-webkit-text-stroke:${L.outline * k}px ${L.outline_color};paint-order:stroke fill;` : '';
    return `font-size:${L.size * k}px;font-weight:${L.bold ? 800 : 500};font-style:${L.italic ? 'italic' : 'normal'};color:${L.color};${stroke}${pos}`;
  });
  // In the app, pictures arrive as an MJPEG stream the browser paints itself.
  let stream = $state('');
  // While the playhead moves fast (scrubbing), ask for a quicker half-size
  // draft; the full-size picture follows once it settles.
  let lastChange = 0;
  let lastSession: number | undefined;
  let settle: ReturnType<typeof setTimeout> | undefined;

  const aspect = $derived(project && project.width > 0 && project.height > 0 ? project.width / project.height : 16 / 9);
  const fit = $derived.by(() => {
    const w = Math.max(0, boxWidth - 24) * previewScale;
    const h = Math.max(0, boxHeight - 24) * previewScale;
    return w / h > aspect ? { w: h * aspect, h } : { w, h: w / aspect };
  });
  const renderSize = $derived.by(() => {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const { w, h } = fit;
    const scale = lite ? Math.min(dpr * 0.75, 640 / Math.max(w, h), 360 / Math.min(w, h)) : dpr;
    return { w: w * scale, h: h * scale };
  });

  const fx = $derived(plan && live ? frameFx(plan, playhead, fit.w, fit.h, project?.fps || 30) : null);
  const colorGrade = $derived(plan?.grade && hasFastColor(plan.grade.color) ? plan.grade : null);
  const sourceHeight = $derived(plan?.segments[segAt(plan, playhead)]?.height ?? project?.height ?? 0);

  // Ask for a new picture whenever the time, the project or the viewer size changes.
  $effect(() => {
    size = renderSize;
  });

  $effect(() => {
    void refresh;
    if (!project || fit.w < 8 || playing) return;
    const at = playhead, { w, h } = renderSize;
    const now = performance.now();
    // A project switch can follow another render within 140 ms. It is
    // not a seek, so avoid bringing up a separate draft decoder for it.
    const quick = lastSession === sessionId && now - lastChange < 140;
    lastSession = sessionId;
    lastChange = now;
    waiting = true;
    clearTimeout(settle);
    if (canNative && plan) {
      settle = setTimeout(() => requestFrame(at, w, h), quick ? 140 : 0);
    } else if (scrubbing) {
      const fps = Math.max(1, project.fps || 30);
      const draftAt = Math.floor(at * fps + 1e-8) / fps;
      requestFrame(draftAt, w / 2, h / 2, true);
    } else if (quick) {
      requestFrame(at, w / 2, h / 2, true);
      settle = setTimeout(() => requestFrame(at, w, h), 160);
    } else {
      requestFrame(at, w, h);
    }
  });

  function draw(image: CanvasImageSource | null, at: number) {
    if (!canvas) return;
    canvas.width = Math.round(renderSize.w);
    canvas.height = Math.round(renderSize.h);
    const g = canvas.getContext('2d')!;
    if (image) {
      g.drawImage(image, 0, 0, canvas.width, canvas.height);
      return;
    }
    // Demo picture for checking the layout in a browser.
    const grad = g.createLinearGradient(0, 0, 0, canvas.height);
    grad.addColorStop(0, '#2d1b24');
    grad.addColorStop(1, '#1a1016');
    g.fillStyle = grad;
    g.fillRect(0, 0, canvas.width, canvas.height);
    const line = project?.lyrics.find((l) => at >= l.start && at < l.end);
    if (line) {
      g.fillStyle = '#fff';
      g.font = `800 ${Math.round(canvas.height * 0.075)}px 'Segoe UI', sans-serif`;
      g.textAlign = 'center';
      g.fillText(line.name, canvas.width / 2, canvas.height * 0.82);
    }
  }

  onMount(() => {
    void streamUrl().then((url) => (stream = url));
    let latest = 0;
    const stop = onFrame((event) => {
      if (event.id < latest) return;
      latest = event.id;
      waiting = false;
      fromCache = event.cached ?? false;
      fromNativeDraft = event.native_draft ?? false;
      if (event.run_id === null && !event.cached) renderMs = event.ms;
      error = event.error;
      if (event.error) { scrub = false; return; }
      shownAt = event.at;
      if (scrub && !playing && Math.abs(event.at - playhead) < 1e-4) scrub = false;
      if (!inTauri) draw(null, event.at);
    });
    return () => {
      stop.then((f) => f());
      // Closing the viewer (switching to Media, reloading) silences everything it started.
      alive = false;
      run++;
      cancelAnimationFrame(raf);
      clearTimeout(settle);
      for (const v of videos) if (v) { v.pause(); v.removeAttribute('src'); v.load(); }
      audio.close();
    };
  });
</script>

<div class="viewer" bind:clientWidth={boxWidth} bind:clientHeight={boxHeight}>
  {#if project}
    <div class="frame" style:width="{fit.w}px" style:height="{fit.h}px">
      {#if colorGrade}<FastColorFilter grade={colorGrade} {sourceHeight} />{/if}
      <div class="layer" style:filter={fx?.filter || null} style:transform={fx?.transform ?? null}>
        <!-- svelte-ignore a11y_media_has_caption -->
        <video crossorigin={inTauri ? "anonymous" : undefined} class="native" class:processed={spatial} class:on={live && shown === 0} bind:this={videos[0]} muted playsinline preload="auto"></video>
        <!-- svelte-ignore a11y_media_has_caption -->
        <video crossorigin={inTauri ? "anonymous" : undefined} class="native" class:processed={spatial} class:on={live && shown === 1} bind:this={videos[1]} muted playsinline preload="auto"></video>
        {#if spatial}
          <canvas class="spatial" hidden={!live || shown < 0} bind:this={surface}></canvas>
        {/if}
      </div>
      {#if fx}
        {#if fx.vignette > 0.005}<div class="wash" style:background="radial-gradient(ellipse at center, transparent {Math.round(70 - 40 * fx.vignette)}%, rgba(0,0,0,{(0.9 * fx.vignette).toFixed(2)}) 100%)"></div>{/if}
        {#each fx.images as im, i (i)}{#if urls[im.path]}<img class="overlay" src={urls[im.path]} alt="" style={im.style} />{/if}{/each}
        {#if fx.flash > 0.003}<div class="wash" style:background="#fff" style:opacity={fx.flash}></div>{/if}
        {#each fx.bars as b, i (i)}<div class="bar top" style:height="{b.top}px"></div><div class="bar bottom" style:height="{b.bottom}px"></div>{/each}
      {/if}
      {#if live && caption}<div class="cap" style={captionStyle}>{caption}</div>{/if}
      {#if stream}<img class="live" class:hidden={live} src={stream} alt="Program monitor" draggable="false" />
      {:else}<canvas bind:this={canvas} aria-label="Program monitor"></canvas>{/if}
      {#if project.tracks?.show_lyrics && !project.tracks.lock_lyrics && !scrubbing && !error && (live || !waiting || playing)}
        <CaptionHandles {project} at={live ? playhead : shownAt} width={fit.w} height={fit.h} {playing}
          onedit={oncaptionedit} oncontext={oncaptioncontext} onmove={oncaptionmove} />
      {/if}
      {#if error}<p class="error">{error}</p>{/if}
    </div>
    {#if !playing}<span class="stat mono" class:busy={waiting}>{fromCache ? 'Cached' : fromNativeDraft ? `Native draft · ${renderMs ?? 0} ms` : renderMs === null ? 'Rendering…' : `${renderMs} ms`}</span>{/if}
  {:else}
    <div class="idle">{#if ambient}<IdleGoo />{/if}<p class="empty">Open a project to see it here.</p></div>
  {/if}
</div>

<style>
  .viewer { flex: 1; min-height: 0; position: relative; display: flex; align-items: center; justify-content: center; background: #050506; }
  .frame { position: relative; background: #000; border-radius: 2px; overflow: hidden; box-shadow: 0 0 0 1px #0c0c0d; }
  canvas, .live { display: block; width: 100%; height: 100%; }
  .live { object-fit: contain; }
  .hidden { visibility: hidden; }
  .layer { position: absolute; inset: 0; transform-origin: 50% 50%; }
  .wash, .bar { position: absolute; left: 0; right: 0; pointer-events: none; }
  .wash { inset: 0; }
  .bar { background: #000; }
  .bar.top { top: 0; }
  .bar.bottom { bottom: 0; }
  .overlay { position: absolute; height: auto; pointer-events: none; }
  .native { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: contain; background: #000; visibility: hidden; }
  .native.processed { opacity: 0; }
  .spatial[hidden] { display: none; }
  .spatial { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }
  .native.on { visibility: visible; }
  .cap { position: absolute; left: 4%; right: 4%; text-align: center; line-height: 1.15; text-shadow: 0 2px 6px rgba(0, 0, 0, .45); white-space: pre-wrap; pointer-events: none; font-family: 'Inter Variable', 'Segoe UI', sans-serif; }
  .error { position: absolute; inset: auto 8px 8px; margin: 0; padding: 8px 10px; border-radius: 4px; background: rgba(40, 10, 18, .9); color: #f6c9d6; white-space: pre-wrap; max-height: 50%; overflow: auto; user-select: text; }
  .idle { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; }
  .empty { color: var(--muted); margin: 0; }
  .stat { position: absolute; right: 10px; bottom: 6px; font-size: 10px; color: #6f6c73; }
  .stat.busy { color: var(--rose); }
</style>
