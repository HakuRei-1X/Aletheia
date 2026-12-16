<script lang="ts">
  import IdleGoo from './IdleGoo.svelte';
  import CaptionHandles from './CaptionHandles.svelte';
  import ImageHandles from './ImageHandles.svelte';
  import { onMount } from 'svelte';
  import { frameUrl, inTauri, onFrame, preroll, requestFrame, streamUrl, type ItemId, type ProjectView } from './api';
  import type { Point } from './captionPose';
  import { monitorTime, acceptsFrame } from './monitorFrame';

  let {
    project, movie,
    sessionId,
    playhead,
    playing = false,
    scrubbing = false,
    lite = false,
    previewScale = 1,
    ambient = true,
    oncaptionedit,
    oncaptioncontext,
    oncaptionmove,
    selected = null,
    onimageselect = () => {},
    onimageplace = () => {},
    refresh = 0,
    size = $bindable({ w: 0, h: 0 }),
  }: {
    project: ProjectView | null; movie: HTMLVideoElement | null; sessionId: number; playhead: number; playing?: boolean; scrubbing?: boolean;
    lite?: boolean; previewScale?: number; ambient?: boolean; refresh?: number; size?: { w: number; h: number };
    oncaptionedit: (item: ItemId, at: number) => void;
    oncaptioncontext: (item: ItemId, at: number, x: number, y: number) => void;
    oncaptionmove: (item: ItemId, point: Point) => void;
    selected?: ItemId | null;
    onimageselect?: (item: ItemId) => void;
    onimageplace?: (item: ItemId, dx: number, dy: number, scale: number) => unknown;
  } = $props();

  function mountMovie(node: HTMLElement, video: HTMLVideoElement) {
    node.appendChild(video);
    return {destroy() { video.remove(); }};
  }
  let boxWidth = $state(0);
  let boxHeight = $state(0);
  let canvas: HTMLCanvasElement | undefined = $state();
  let renderMs = $state<number | null>(null);
  let fromCache = $state(false);
  let fromNativeDraft = $state(false);
  let error = $state<string | null>(null);
  let waiting = $state(false);
  let shownAt = $state(0);

  // WebView2 may hold a multipart JPEG until the following part arrives.
  // Use a single image for each paused request, including cached scrubs.
  let stream = $state('');
  let decoder = $state<HTMLImageElement>();
  let surface = $state<HTMLCanvasElement>();
  let painted = $state(false);
  let scheduled = 0;

  // Painting the multipart image directly retains hundreds of decoded
  // textures in WebView2. Reuse one CPU-backed surface at source size.
  // Keep the image visible until the first successful paint, including
  // on hosts without a 2D context. Coalesce arrivals within a refresh.
  function schedulePaint() {
    if (scheduled || !stream || picture !== stream) return;
    scheduled = requestAnimationFrame(() => {
      scheduled = 0;
      const img = decoder, target = surface;
      if (!target || !img || img.currentSrc !== stream || !img.naturalWidth || !img.naturalHeight) return;
      const ctx = target.getContext('2d', {alpha:false, willReadFrequently:true});
      if (!ctx) return;
      if (target.width !== img.naturalWidth) target.width = img.naturalWidth;
      if (target.height !== img.naturalHeight) target.height = img.naturalHeight;
      try {
        ctx.drawImage(img, 0, 0);
        painted = true;
      } catch {
        painted = false;
      }
    });
  }
  let picture = $state('');
  let listening = $state(false);
  // While the playhead moves fast (scrubbing), ask for a quicker half-size
  // draft; the full-size picture follows once it settles.
  let lastChange = 0;
  let lastSession: number | undefined;
  let exactRequested = false;
  const targetTime = $derived(monitorTime(playhead, project?.fps, scrubbing));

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

  // The monitor survives New and Open. Never keep the previous project's
  // final image or error while the next project is empty or loading.
  $effect(() => {
    void sessionId;
    if (!project?.duration || lastSession !== sessionId) {
      painted = false;
      picture = '';
      error = null;
      waiting = false;
      fromCache = false;
      fromNativeDraft = false;
      renderMs = null;
      shownAt = 0;
    }
  });

  // Ask for a new picture whenever the time, the project or the viewer size changes.
  $effect(() => {
    size = renderSize;
  });

  $effect(() => {
    void refresh;
    exactRequested = false;
    if (!listening || !project?.duration || fit.w < 8 || playing) return;
    // Reading the derived time skips repeat requests within one scrub frame.
    const at = targetTime, { w, h } = renderSize;
    const now = performance.now();
    // A project switch can follow another render within 140 ms. It is
    // not a seek, so avoid bringing up a separate draft decoder for it.
    const quick = lastSession === sessionId && now - lastChange < 140;
    lastSession = sessionId;
    lastChange = now;
    waiting = true;
    error = null;
    const exact = () => {
      exactRequested = true;
      requestFrame(at, w, h);
    };
    const scrubScale = lite ? 0.5 : Math.min(1, 640 / Math.max(w,h));
    if (scrubbing || quick) {
      requestFrame(at, w * scrubScale, h * scrubScale, true);
      if (scrubbing) return;
      const settle = setTimeout(exact, 48);
      return () => clearTimeout(settle);
    }
    exact();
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
    const url = streamUrl();
    let latest = 0;
    const stop = onFrame((event) => {
      if (event.id < latest || !project?.duration) return;
      latest = event.id;
      if (!acceptsFrame(event, playing, scrubbing, targetTime)) return;
      waiting = false;
      fromCache = event.cached ?? false;
      fromNativeDraft = event.native_draft ?? false;
      if (event.run_id === null && !event.cached) renderMs = event.ms;
      error = event.error;
      if (event.error) return;
      if (event.black) {
        painted = false;
        picture = '';
        shownAt = event.at;
        return;
      }
      // The settled picture is up: ready playback from here for the next Play.
      if (exactRequested && event.run_id === null && !event.native_draft && !playing && !scrubbing) preroll(event.at, renderSize.w, renderSize.h);
      shownAt = event.at;
      if (!inTauri) draw(null, event.at);
      else if (event.run_id === null) {
        painted = false;
        picture = frameUrl(event.id);
      } else if (playing) {
        picture = stream || frameUrl(event.id);
        schedulePaint();
      }
    });
    // A cache hit can arrive immediately. Register the listener first.
    void Promise.all([url, stop]).then(([value]) => {
      stream = value;
      listening = true;
    }).catch((reason) => error = String(reason));
    return () => {
      cancelAnimationFrame(scheduled);
      stop.then((f) => f());
    };
  });
</script>

<div class="viewer" bind:clientWidth={boxWidth} bind:clientHeight={boxHeight}>
  {#if project}
    <div class="frame" style:width="{fit.w}px" style:height="{fit.h}px">
      {#if movie}
        {#key movie}<div class="movie" use:mountMovie={movie}></div>{/key}
      {:else if picture}
        <img class="live" class:concealed={painted} bind:this={decoder} crossorigin="anonymous"
          src={picture} onload={schedulePaint} alt="Program monitor" draggable="false" />
        {#if picture === stream}
          <canvas class="playback" class:concealed={!painted} bind:this={surface} aria-label="Program monitor"></canvas>
        {/if}
      {:else}<canvas bind:this={canvas} aria-label="Program monitor"></canvas>{/if}
      {#if !movie && !scrubbing && !error && !playing}
        <ImageHandles {project} at={shownAt} width={fit.w} height={fit.h} {playing} {selected}
          onselect={onimageselect} onplace={onimageplace} />
      {/if}
      {#if !movie && project.tracks?.show_lyrics && !project.tracks.lock_lyrics && !scrubbing && !error}
        <CaptionHandles {project} at={shownAt} width={fit.w} height={fit.h} {playing}
          onedit={oncaptionedit} oncontext={oncaptioncontext} onmove={oncaptionmove} />
      {/if}
      {#if !movie && error}<p class="error">{error}</p>{/if}
    </div>
    {#if project.duration && !playing}<span class="stat mono" class:busy={waiting}>{fromCache ? 'Cached' : fromNativeDraft ? `Native draft · ${renderMs ?? 0} ms` : renderMs === null ? 'Rendering…' : `${renderMs} ms`}</span>{/if}
  {:else}
    <div class="idle">{#if ambient}<IdleGoo />{/if}<p class="empty">Open a project to see it here.</p></div>
  {/if}
</div>

<style>
  .viewer { flex: 1; min-height: 0; position: relative; display: flex; align-items: center; justify-content: center; background: #050506; }
  .frame { position: relative; background: #000; border-radius: 2px; overflow: hidden; box-shadow: 0 0 0 1px #0c0c0d; }
  .movie, .movie :global(video) { width:100%; height:100%; object-fit:contain; display:block; pointer-events:none; }
  canvas, .live { display: block; width: 100%; height: 100%; }
  .live, .playback { object-fit: contain; }
  .concealed { display: none; }
  .error { position: absolute; inset: auto 8px 8px; margin: 0; padding: 8px 10px; border-radius: 4px; background: rgba(40, 10, 18, .9); color: #f6c9d6; white-space: pre-wrap; max-height: 50%; overflow: auto; user-select: text; }
  .idle { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; }
  .empty { color: var(--muted); margin: 0; }
  .stat { position: absolute; right: 10px; bottom: 6px; font-size: 10px; color: #6f6c73; }
  .stat.busy { color: var(--rose); }
</style>
