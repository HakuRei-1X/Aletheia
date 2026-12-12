<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { inTauri, inspect, type Edit, type GameplayActivity, type GameplaySubject, type Inspection, type ItemId, type ProjectView, type Property } from './api';
  import Properties from './Properties.svelte';

  type Point = [number, number];
  type Bounds = [number, number, number, number];
  type Tool = 'pick' | 'matte' | 'start' | 'end' | 'trace';
  type Choice = { index: number; name: string };
  type Selection<T> = { index: number; value: T };
  interface ImageKey {
    time: number; x_pct: number; y_pct: number; width_pct: number;
    opacity_pct: number; rotation_offset: number; easing: string;
  }
  interface Key {
    color: [number, number, number]; use_color: boolean; lyric_depth_only: boolean; algorithm: number;
    tolerance: number; softness: number; spill: number; choke: number; feather: number;
    ai: { fps: number; source_start: number; source_end: number } | null;
    mask: { start: Bounds; end: Bounds | null; feather: number; outline: Point[] } | null;
  }
  interface View {
    images: Choice[]; clips: Choice[]; bars: Choice[];
    image: Selection<{ start: number; end: number; keyframes: ImageKey[] }> | null;
    cinema: Selection<{ height_pct: number; mode: string; start: number; end: number; enter_seconds: number; exit_seconds: number }> | null;
    clip: { index: number; start: number; end: number; key: Key | null } | null;
  }

  let { project, selected, playhead, onedit, onselect, onimport, gameplayMask, ongameplay, oncancelgameplay }: {
    project: ProjectView; selected: ItemId | null; playhead: number;
    onedit: (edit: Edit) => void | Promise<void>; onselect: (item: ItemId | null) => void; onimport?: () => void;
    gameplayMask: GameplayActivity | null;
    ongameplay: (clip: number, subject: GameplaySubject, fullRate: boolean) => void;
    oncancelgameplay: () => void;
  } = $props();

  let shown = $state<View | null>(null);
  let imageProperties = $state<Inspection | null>(null);
  let loadError = $state('');
  let loading = $state(true);
  let selectedKey = $state<number | null>(null);
  let fullRate = $state(false);
  const image = $derived(selected?.kind === 'image' && selected.index === shown?.image?.index ? shown.image : null);
  const cinema = $derived(selected?.kind === 'cinema' && selected.index === shown?.cinema?.index ? shown.cinema : null);
  const clip = $derived(selected?.kind === 'clip' && selected.index === shown?.clip?.index ? shown.clip : null);
  const key = $derived(clip?.key ?? null);

  $effect(() => {
    void project;
    const item = selected;
    if (!inTauri) { loading = false; return; }
    let live = true;
    void Promise.all([
      invoke<View>('motion_look', { selected: item }),
      item?.kind === 'image' ? inspect(item) : Promise.resolve(null),
    ]).then(([data, properties]) => {
      if (!live) return;
      shown = data;
      imageProperties = properties;
      loadError = '';
      loading = false;
    }).catch((error) => {
      if (!live) return;
      shown = null;
      imageProperties = null;
      loadError = String(error);
      loading = false;
    });
    return () => { live = false; };
  });

  function motion(type: string, fields: Record<string, unknown>) {
    return onedit({ op: 'motionlook', action: { type, ...fields } });
  }

  function choose(kind: 'image' | 'cinema' | 'clip', value: string) {
    onselect(value === '' ? null : { kind, index: Number(value) });
  }

  const number = (field: string, label: string, section: string, value: number, min: number, max: number, step: number, unit = ''): Property =>
    ({ key: field, label, section, value, control: { type: 'number', min, max, step, unit } });
  const inspection = (properties: Property[]): Inspection => ({ title: '', kind: 'Look', properties });
  const movements = [
    ['static', 'Static'], ['enter', 'Slide in'], ['exit', 'Slide out'], ['enter_exit', 'Slide in and out'],
    ['close', 'Close to center'], ['open', 'Open from center'],
  ];
  const easings = [['linear', 'Linear'], ['in', 'Ease in'], ['out', 'Ease out'], ['inout', 'Ease in and out'], ['hold', 'Hold']];
  const algorithms = [['rgb', 'RGB'], ['chroma', 'Chroma'], ['hue', 'Hue']];
  const boundLabels = ['Left', 'Top', 'Right', 'Bottom'];

  async function addCinema() {
    const ranges = shown?.bars ?? [];
    const index = ranges.some((range) => range.index === 0) ? Math.max(...ranges.map((range) => range.index)) + 1 : 0;
    await motion('cinema_add', { at: playhead });
    onselect({ kind: 'cinema', index });
  }

  function keyProperties(value: ImageKey, length: number) {
    return inspection([
      number('time', 'Time', 'Keyframe', value.time, 0, Math.max(0, length), 0.01, 's'),
      number('x', 'Horizontal', 'Keyframe', value.x_pct, -100, 200, 0.5, '%'),
      number('y', 'Vertical', 'Keyframe', value.y_pct, -100, 200, 0.5, '%'),
      number('width', 'Size', 'Keyframe', value.width_pct, 1, 100, 0.5, '%'),
      number('opacity', 'Opacity', 'Keyframe', value.opacity_pct, 0, 100, 0.5, '%'),
      number('rotation', 'Rotation offset', 'Keyframe', value.rotation_offset, -3600, 3600, 1, '°'),
    ]);
  }

  const barProperties = $derived.by(() => {
    if (!cinema) return null;
    const value = cinema.value;
    return inspection([
      number('height', 'Bar height', 'Size & timing', value.height_pct, 0, 30, 0.5, '%'),
      number('start', 'Start', 'Size & timing', value.start, 0, 36000, 0.05, 's'),
      number('end', 'End (0 = auto)', 'Size & timing', value.end, 0, 36000, 0.05, 's'),
      ...(value.mode === 'enter' || value.mode === 'enter_exit'
        ? [number('enter', 'Slide in', 'Size & timing', value.enter_seconds, 0.1, 6, 0.1, 's')] : []),
      ...(value.mode === 'exit' || value.mode === 'enter_exit'
        ? [number('exit', 'Slide out', 'Size & timing', value.exit_seconds, 0.1, 6, 0.1, 's')] : []),
    ]);
  });

  const keyColor = $derived(key ? '#' + key.color.map((value) => value.toString(16).padStart(2, '0')).join('') : '#00ff00');
  const keyerProperties = $derived(key ? inspection([
    number('tolerance', 'Tolerance', 'Keyer', key.tolerance, 0.001, 1, 0.001),
    number('softness', 'Edge softness', 'Keyer', key.softness, 0, 1, 0.01),
    number('spill', 'Spill', 'Matte refinement', key.spill, 0, 1, 0.01),
    number('choke', 'Choke', 'Matte refinement', key.choke, 0, 12, 1, 'px'),
    number('feather', 'Feather', 'Matte refinement', key.feather, 0, 20, 0.1, 'px'),
  ]) : null);

  function toggleChroma(field: string, enabled: boolean) {
    if (clip) void motion('chroma_toggle', { index: clip.index, field, enabled });
  }

  function setBounds(end: boolean, bounds: Bounds) {
    if (clip) void motion('mask_bounds', { index: clip.index, end, bounds });
  }

  function editBound(end: boolean, bounds: Bounds, edge: number, value: number) {
    if (!Number.isFinite(value)) return;
    const updated: Bounds = [...bounds];
    updated[edge] = value / 100;
    setBounds(end, updated);
  }

  let tool = $state<Tool | null>(null);
  let toolClip = $state<number | null>(null);
  let chosenTime = $state(0);
  let canvas = $state<HTMLCanvasElement>();
  let guides = $state<HTMLCanvasElement>();
  let frameReady = $state(false);
  let frameError = $state('');
  let points = $state<Point[]>([]);
  let dragStart = $state<Point | null>(null);
  let dragPoint = $state<Point | null>(null);

  function chooseTool(choice: Tool | null) {
    tool = choice;
    toolClip = clip?.index ?? null;
    chosenTime = playhead;
    points = [];
    clearDrag();
  }

  function clearDrag() {
    dragStart = null;
    dragPoint = null;
  }

  const visibleTool = $derived(clip && clip.index === toolClip && key ? tool : null);
  const frameTime = $derived(visibleTool === 'end' ? Math.max(clip!.start, clip!.end - 1 / Math.max(project.fps, 1))
    : visibleTool === 'start' || visibleTool === 'trace' ? clip!.start : chosenTime);

  $effect(() => {
    const current = visibleTool, target = canvas, index = clip?.index, at = frameTime;
    const w = project.width, h = project.height;
    // Changing a refinement updates the matte. Other tools use the unkeyed source.
    if (current === 'matte') void key;
    if (!current || !target || index === undefined || w <= 0 || h <= 0) return;
    frameReady = false;
    frameError = '';
    let live = true;
    const scale = Math.min(480 / w, 420 / h);
    const timer = setTimeout(async () => {
      try {
        const buffer = await invoke<ArrayBuffer>('motion_frame', {
          clip: index, mode: current === 'matte' ? 'matte' : 'source', at,
          width: Math.round(w * scale), height: Math.round(h * scale),
        });
        if (!live) return;
        const bitmap = await createImageBitmap(new Blob([buffer], { type: 'image/jpeg' }));
        try {
          if (!live) return;
          target.width = bitmap.width;
          target.height = bitmap.height;
          target.getContext('2d', { willReadFrequently: true })!.drawImage(bitmap, 0, 0);
          frameReady = true;
        } finally {
          bitmap.close();
        }
      } catch (error) {
        if (live) frameError = String(error);
      }
    }, 100);
    return () => { live = false; clearTimeout(timer); };
  });

  function box(a: Point, b: Point): Bounds {
    return [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.max(a[0], b[0]), Math.max(a[1], b[1])];
  }

  $effect(() => {
    if (!guides || !canvas || !frameReady) return;
    const width = canvas.width, height = canvas.height;
    guides.width = width;
    guides.height = height;
    const context = guides.getContext('2d')!;
    context.strokeStyle = getComputedStyle(guides).color;
    context.fillStyle = context.strokeStyle;
    context.lineWidth = 2;
    if (visibleTool === 'trace') {
      context.beginPath();
      points.forEach(([x, y], index) => {
        if (index) context.lineTo(x * width, y * height);
        else context.moveTo(x * width, y * height);
      });
      context.stroke();
      for (const [x, y] of points) context.fillRect(x * width - 2, y * height - 2, 4, 4);
    }
    if (visibleTool !== 'start' && visibleTool !== 'end') return;
    const mask = key?.mask;
    if (!mask) return;
    const bounds = dragStart && dragPoint ? box(dragStart, dragPoint) : visibleTool === 'end' ? mask.end : mask.start;
    if (!bounds) return;
    const [left, top, right, bottom] = bounds, w = (right - left) * width, h = (bottom - top) * height;
    context.strokeRect(left * width, top * height, w, h);
    if (mask.outline.length) {
      context.beginPath();
      mask.outline.forEach(([x, y], index) => {
        const xPx = left * width + x * w, yPx = top * height + y * h;
        if (index) context.lineTo(xPx, yPx);
        else context.moveTo(xPx, yPx);
      });
      context.closePath();
      context.stroke();
    }
  });

  function point(event: PointerEvent & { currentTarget: HTMLCanvasElement }): Point {
    const rect = event.currentTarget.getBoundingClientRect();
    return [
      Math.max(0, Math.min(1, (event.clientX - rect.left) / rect.width)),
      Math.max(0, Math.min(1, (event.clientY - rect.top) / rect.height)),
    ];
  }

  function pointerDown(event: PointerEvent & { currentTarget: HTMLCanvasElement }) {
    if (!frameReady || !clip || event.button !== 0) return;
    const hit = point(event);
    if (visibleTool === 'pick' && canvas) {
      const x = Math.min(canvas.width - 1, Math.floor(hit[0] * canvas.width));
      const y = Math.min(canvas.height - 1, Math.floor(hit[1] * canvas.height));
      const data = canvas.getContext('2d')!.getImageData(x, y, 1, 1).data;
      void motion('chroma_color', { index: clip.index, color: [data[0], data[1], data[2]] });
      chooseTool(null);
    } else if (visibleTool === 'trace' && points.length < 256) {
      points = [...points, hit];
    } else if (visibleTool === 'start' || visibleTool === 'end') {
      event.currentTarget.setPointerCapture(event.pointerId);
      dragStart = hit;
      dragPoint = hit;
    }
  }

  function pointerUp(event: PointerEvent & { currentTarget: HTMLCanvasElement }) {
    if (!dragStart || !canvas) return;
    const bounds = box(dragStart, point(event));
    clearDrag();
    if ((bounds[2] - bounds[0]) * canvas.width < 2 || (bounds[3] - bounds[1]) * canvas.height < 2) return;
    setBounds(visibleTool === 'end', bounds);
    chooseTool(null);
  }

  const instructions: Record<Tool, string> = {
    pick: 'Click the source frame to sample the key color.',
    matte: 'White stays visible. Black reveals the layer underneath.',
    start: 'Drag across the first frame to set the mask bounds.',
    end: 'Drag across the last frame to set the ending bounds.',
    trace: 'Click around the subject on the first frame. Finishing resets the ending bounds.',
  };
</script>

{#if !inTauri}
  <p class="hint">Open Aletheia to edit overlays and foreground masks.</p>
{:else if loading}
  <p class="hint" role="status">Loading overlays and clip settings…</p>
{:else if loadError}
  <p class="error" role="alert">{loadError}</p>
{:else if shown}
  <details open={selected?.kind === 'image'}>
    <summary>Image overlays</summary>
    <label class="field">Image
      <select value={image?.index ?? ''} onchange={(event) => { selectedKey = null; choose('image', event.currentTarget.value); }}>
        <option value="">Select an image</option>
        {#each shown.images as option (option.index)}<option value={option.index}>{option.name}</option>{/each}
      </select>
    </label>
    <div class="actions">
      {#if onimport}<button class="ib" onclick={onimport}>Add image…</button>{/if}
      {#if image}
        <button class="ib" onclick={() => onedit({ op: 'delete', item: { kind: 'image', index: image!.index } })}>Remove image</button>
      {/if}
    </div>
    {#if image}
      {#if imageProperties}
        <Properties shown={imageProperties} onset={(property, value) =>
          onedit({ op: 'set', item: { kind: 'image', index: image!.index }, key: property.key, value })} />
      {/if}
      <div class="actions">
        <button class="ib" disabled={image.value.keyframes.length >= 32} onclick={() => motion('image_key_add', { index: image!.index, at: playhead })}>Add key at playhead</button>
        <button class="ib" title="Replace the current keyframes with a fade" onclick={() => motion('image_preset', { index: image!.index, preset: 'fade_in' })}>Fade in</button>
        <button class="ib" title="Replace the current keyframes with a slow rise" onclick={() => motion('image_preset', { index: image!.index, preset: 'slow_rise' })}>Slow rise</button>
      </div>
      {#each image.value.keyframes.map((value, index) => ({ value, index })).sort((a, b) => a.value.time - b.value.time) as entry (entry.index)}
        <details open={selectedKey === entry.index}>
          <summary onclick={() => (selectedKey = selectedKey === entry.index ? null : entry.index)}>Keyframe · {entry.value.time.toFixed(2)} s</summary>
          <Properties shown={keyProperties(entry.value, image.value.end - image.value.start)} onset={(property, value) =>
            motion('image_key_number', { index: image!.index, key: entry.index, field: property.key, value })} />
          <label class="field">Easing
            <select value={entry.value.easing} onchange={(event) => motion('image_key_ease', { index: image!.index, key: entry.index, ease: event.currentTarget.value })}>
              {#each easings as [value, label] (value)}<option {value}>{label}</option>{/each}
            </select>
          </label>
          <button class="ib" onclick={() => { selectedKey = null; return motion('image_key_remove', { index: image!.index, key: entry.index }); }}>Remove keyframe</button>
        </details>
      {/each}
    {/if}
  </details>

  <details open={selected?.kind === 'cinema'}>
    <summary>Cinematic bars</summary>
    <label class="field">Range
      <select value={cinema?.index ?? ''} onchange={(event) => choose('cinema', event.currentTarget.value)}>
        <option value="">Select a range</option>
        {#each shown.bars as option (option.index)}<option value={option.index}>{option.name}</option>{/each}
      </select>
    </label>
    <div class="actions">
      <button class="ib" onclick={addCinema}>Add range at playhead</button>
      {#if cinema}
        <button class="ib" onclick={async () => { await motion('cinema_remove', { index: cinema!.index }); onselect(null); }}>Remove range</button>
      {/if}
    </div>
    {#if cinema && barProperties}
      <label class="field">Movement
        <select value={cinema.value.mode} onchange={(event) => motion('cinema_mode', { index: cinema!.index, mode: event.currentTarget.value })}>
          {#each movements as [value, label] (value)}<option {value}>{label}</option>{/each}
        </select>
      </label>
      <Properties shown={barProperties} onset={(property, value) => motion('cinema_number', { index: cinema!.index, field: property.key, value })} />
      <div class="actions">
        <button class="ib" onclick={() => motion('cinema_number', { index: cinema!.index, field: 'start', value: playhead })}>Start at playhead</button>
        <button class="ib" onclick={() => motion('cinema_number', { index: cinema!.index, field: 'end', value: playhead })}>End at playhead</button>
      </div>
    {/if}
  </details>

  <details open={selected?.kind === 'clip'}>
    <summary>Chroma key & matte</summary>
    <label class="field">Clip
      <select value={clip?.index ?? ''} onchange={(event) => { chooseTool(null); choose('clip', event.currentTarget.value); }}>
        <option value="">Select a clip</option>
        {#each shown.clips as option (option.index)}<option value={option.index}>{option.name}</option>{/each}
      </select>
    </label>
    {#if gameplayMask}
      <div class="actions" aria-label="Foreground analysis">
        <progress aria-label="Foreground analysis progress" max={gameplayMask.progress?.frames ?? 1}
          value={gameplayMask.progress?.analyzed}></progress>
        <button class="ib" disabled={gameplayMask.cancelRequested} onclick={oncancelgameplay}>{gameplayMask.cancelRequested ? 'Canceling…' : 'Cancel analysis'}</button>
      </div>
    {:else if clip}
      <label class="check"><input type="checkbox" bind:checked={fullRate} />Analyze every frame (up to 60 fps)</label>
      <div class="actions" aria-label="Gameplay mask">
        <button class="ib" onclick={() => ongameplay(clip!.index, 'character', fullRate)}>Detect moving character</button>
        <button class="ib" onclick={() => ongameplay(clip!.index, 'first_person', fullRate)}>Detect weapon and hands</button>
      </div>
      {#if key?.ai}
        <div class="actions">
          <span class="hint">Saved mask · {key.ai.fps.toFixed(1)} fps · {key.ai.source_start.toFixed(2)}–{key.ai.source_end.toFixed(2)} s</span>
          <button class="ib" onclick={() => motion('gameplay_mask_remove', {index: clip!.index})}>Remove AI mask</button>
        </div>
      {/if}
    {/if}
    {#if clip}
      <label class="check">
        <input type="checkbox" checked={!!key} onchange={(event) => { chooseTool(null); return motion('chroma_enable', { index: clip!.index, enabled: event.currentTarget.checked }); }} />
        Isolate this clip
      </label>
      {#if key}
        <label class="check"><input type="checkbox" checked={key.lyric_depth_only} onchange={(event) => toggleChroma('lyric_depth_only', event.currentTarget.checked)} />Keep picture and mask lyrics</label>
        <label class="check"><input type="checkbox" checked={key.use_color} onchange={(event) => { if (!event.currentTarget.checked && tool === 'pick') chooseTool(null); toggleChroma('use_color', event.currentTarget.checked); }} />Remove a background color</label>
        {#if key.use_color}
          <label class="field">Key color
            <input type="color" value={keyColor} onchange={(event) => {
              const hex = event.currentTarget.value;
              const color = [1, 3, 5].map((from) => parseInt(hex.slice(from, from + 2), 16));
              return motion('chroma_color', { index: clip!.index, color });
            }} />
          </label>
          <div class="actions">
            <button class="ib" onclick={() => motion('chroma_color', { index: clip!.index, color: [0, 255, 0] })}>Green</button>
            <button class="ib" onclick={() => motion('chroma_color', { index: clip!.index, color: [0, 0, 255] })}>Blue</button>
            <button class="ib" onclick={() => chooseTool('pick')}>Pick color from frame</button>
          </div>
          <label class="field">Keyer
            <select value={algorithms[key.algorithm]?.[0] ?? 'chroma'} onchange={(event) => motion('chroma_mode', { index: clip!.index, algorithm: event.currentTarget.value })}>
              {#each algorithms as [value, label] (value)}<option {value}>{label}</option>{/each}
            </select>
          </label>
          {#if keyerProperties}
            <Properties shown={keyerProperties} onset={(property, value) => motion('chroma_number', { index: clip!.index, field: property.key, value })} />
          {/if}
          <button class="ib" onclick={() => motion('chroma_autotune', { index: clip!.index })}>Auto-tune for screen</button>
        {/if}

        <label class="check"><input type="checkbox" checked={!!key.mask} onchange={(event) => { chooseTool(null); toggleChroma('mask', event.currentTarget.checked); }} />Limit foreground with a mask</label>
        {#if key.mask}
          {@const mask = key.mask}
          <div class="actions">
            <button class="ib" onclick={() => chooseTool('start')}>Draw start bounds</button>
            <button class="ib" onclick={() => chooseTool('trace')}>Trace outline</button>
            {#if mask.outline.length}
              <button class="ib" onclick={() => motion('mask_rectangle', { index: clip!.index })}>Use rectangle</button>
            {/if}
          </div>
          <details>
            <summary>Start bounds</summary>
            {#each boundLabels as label, edge (label)}
              <label class="field">{label} (%)
                <input type="number" min="0" max="100" step="0.5" value={mask.start[edge] * 100}
                  onchange={(event) => editBound(false, mask.start, edge, event.currentTarget.valueAsNumber)} />
              </label>
            {/each}
          </details>
          <label class="check"><input type="checkbox" checked={!!mask.end} onchange={(event) => { if (tool === 'end') chooseTool(null); toggleChroma('animated_mask', event.currentTarget.checked); }} />Animate to end bounds</label>
          {#if mask.end}
            {@const end = mask.end}
            <button class="ib" onclick={() => chooseTool('end')}>Draw end bounds</button>
            <details>
              <summary>End bounds</summary>
              {#each boundLabels as label, edge (label)}
                <label class="field">{label} (%)
                  <input type="number" min="0" max="100" step="0.5" value={end[edge] * 100}
                    onchange={(event) => editBound(true, end, edge, event.currentTarget.valueAsNumber)} />
                </label>
              {/each}
            </details>
          {/if}
          <Properties shown={inspection([number('mask_feather', 'Feather', 'Mask', mask.feather * 100, 0, 20, 0.1, '%')])}
            onset={(property, value) => motion('chroma_number', { index: clip!.index, field: property.key, value: Number(value) / 100 })} />
        {/if}

        <div class="actions">
          {#if visibleTool}
            <button class="ib" onclick={() => chooseTool(null)}>Close frame</button>
          {/if}
          <button class="ib" class:on={visibleTool === 'matte'} onclick={() => chooseTool('matte')}>View matte at playhead</button>
        </div>
        {#if visibleTool}
          <p class="hint">{instructions[visibleTool]}</p>
          <div class="frame" style:aspect-ratio={`${project.width} / ${project.height}`} class:ready={frameReady}>
            <canvas bind:this={canvas} aria-label={visibleTool === 'matte' ? 'Clip matte' : 'Unkeyed clip frame'}></canvas>
            <canvas bind:this={guides} class="guides" class:interactive={visibleTool !== 'matte'} aria-label={instructions[visibleTool]}
              onpointerdown={pointerDown} onpointermove={(event) => { if (dragStart) dragPoint = point(event); }}
              onpointerup={pointerUp} onpointercancel={clearDrag} onlostpointercapture={clearDrag}></canvas>
          </div>
          {#if frameError}<p class="error" role="alert">{frameError}</p>{:else if !frameReady}<p class="hint" role="status">Rendering frame…</p>{/if}
          {#if visibleTool === 'trace'}
            <div class="actions">
              <button class="ib" disabled={!points.length} onclick={() => (points = points.slice(0, -1))}>Undo point</button>
              <button class="ib" disabled={points.length < 3} onclick={() => { void motion('mask_outline', { index: clip!.index, points }); chooseTool(null); }}>Finish outline</button>
            </div>
          {/if}
        {/if}
      {/if}
    {/if}
  </details>
{/if}

<style>
  details { border-bottom: 1px solid var(--hair); padding: 6px 0; }
  details[open] { padding-bottom: 10px; }
  details details { margin-left: 8px; }
  summary { cursor: pointer; color: var(--text); min-height: 22px; padding-top: 2px; }
  summary:focus-visible, select:focus-visible, input:focus-visible { outline: 1px solid var(--rose); }
  .field, .check, .actions { display: flex; gap: 8px; align-items: center; margin-top: 8px; color: var(--soft); }
  .field select, .field input[type=number] {
    min-width: 0; max-width: 240px; height: 27px; padding: 0 6px; border-radius: 5px;
    border: 1px solid var(--hair); background: #19191c; color: var(--text); font: inherit;
  }
  .field select { flex: 1; }
  .field input[type=number] { width: 72px; }
  .field input[type=color] { width: 40px; height: 24px; border: 1px solid var(--hair); border-radius: 5px; background: #19191c; }
  .check input { accent-color: var(--wine); }
  .actions { flex-wrap: wrap; }
  progress { width: 120px; accent-color: var(--rose); }
  details > button { margin-top: 8px; }
  .frame { position: relative; width: min(100%, 340px); margin: 8px auto; background: #141416; }
  .frame:not(.ready) canvas { visibility: hidden; }
  .frame canvas { display: block; position: absolute; inset: 0; width: 100%; height: 100%; }
  .guides { color: var(--rose); pointer-events: none; }
  .guides.interactive { cursor: crosshair; pointer-events: auto; touch-action: none; }
  .hint, .error { margin: 8px 0 0; }
  .hint { color: var(--muted); }
  .error { color: var(--rose); }
</style>
