<script lang="ts">
  import FrameStylePanel from './FrameStyle.svelte';
  import { aspectLabel, type FrameStyle } from './framing';
  import { trackChoice } from './trackChoice';
  import { onMount, tick } from 'svelte';
  import { confirmJob, permitsJobAction, type DeliverAction } from './workspaceCommands';
  import {
    exportQueue, exportVideo, onExportQueue, outputSizes, reveal, updateExport,
    type Edit, type ItemId, type ExportJob, type ExportOptions, type ExportQueue, type ProjectView,
  } from './api';
  import { shortTime } from './time';

  let { frame, onframe, selected, project, onedit, onsrt, hardware, onhardware }: {
    frame: FrameStyle;
    onframe: (style: FrameStyle) => void;
    selected: ItemId | null;
    project: ProjectView;
    onedit: (edit: Edit) => Promise<void>;
    onsrt: () => void;
    hardware: boolean;
    onhardware: (enabled: boolean) => Promise<void>;
  } = $props();

  const canvasRatio = $derived(aspectLabel(project.width,project.height));
  const targets = [
    { id: 'custom', name: 'Original', detail: 'Project size and fps' },
    { id: 'tiktok', name: '1080p · 287 MB', detail: 'Up to 1080p, 60 fps, under 287 MB' },
    { id: 'reel', name: '1080p · 1 GB', detail: 'Up to 1080p, 60 fps, under 1 GB' },
    { id: 'story', name: '1080p · 100 MB', detail: 'Up to 1080p, under 100 MB, clips up to 60 s' },
    { id: 'android', name: 'Phone · 72 MB', detail: 'Smaller file for sharing, under 72 MB' },
  ] as const;
  const qualities = [
    { id: 'fast', name: 'Small file' },
    { id: 'high', name: 'High' },
    { id: 'maximum', name: 'Best' },
  ] as const;
  const bitrates = [1, 1.5, 2, 3, 4];
  const status: Record<ExportJob['status'], string> = {
    queued: 'Queued', running: 'Rendering', cancelling: 'Cancelling…',
    done: 'Saved', failed: 'Failed', cancelled: 'Cancelled',
  };
  let target = $state<ExportOptions['platform']>('custom');
  let quality = $state<ExportOptions['quality']>('maximum');
  let multiplier = $state(1);
  let savingHardware = $state(false);
  let queue = $state<ExportQueue>({ revision: -1, jobs: [] });
  let picking = $state(false);
  let error = $state('');
  let outputEdits = Promise.resolve();

  function accept(next: ExportQueue | null) {
    if (next && next.revision > queue.revision) queue = next;
  }

  onMount(() => {
    let live = true;
    let unlisten: (() => void) | undefined;
    void (async () => {
      const stop = await onExportQueue((next) => { if (live) accept(next); });
      if (!live) { stop(); return; }
      unlisten = stop;
      const snapshot = await exportQueue();
      if (live) accept(snapshot);
    })().catch((failure) => { if (live) error = String(failure); });
    return () => { live = false; unlisten?.(); };
  });

  function pickTarget(next: ExportOptions['platform']) {
    if (next === target) return;
    target = next;
    if (next !== 'custom') { quality = 'high'; multiplier = 1; }
  }

  function changeOutput(change: Extract<Edit, { op: 'output' }>) {
    outputEdits = outputEdits.then(() => onedit(change));
  }

  async function start() {
    picking = true;
    error = '';
    const options = { platform: target, quality, multiplier, hardware };
    try {
      await outputEdits;
      accept(await exportVideo(options));
    } catch (failure) { error = String(failure); }
    finally { picking = false; }
  }

  async function updateJob(id: number, action: 'cancel' | 'remove' | 'retry') {
    error = '';
    try { accept(await updateExport(id, action)); }
    catch (failure) { error = String(failure); }
  }

  async function setHardware(enabled: boolean, input?: HTMLInputElement) {
    savingHardware = true;
    try { await onhardware(enabled); }
    catch (failure) { error = String(failure); if (input) input.checked = hardware; }
    finally { savingHardware = false; }
  }
  let queueHeading: HTMLHeadingElement;
  const canStart = $derived(!picking && !savingHardware && project.duration > 0);

  export async function request(action: DeliverAction, index: number) {
    error = '';
    switch (action.kind) {
      case 'target': return pickTarget(action.value);
      case 'quality': quality = action.value; return;
      case 'bitrate':
        if (target !== 'custom') throw Error('Choose Original before setting a bitrate.');
        multiplier = action.value;
        return;
      case 'hardware':
        if (savingHardware) throw Error('Wait for encoding preferences to finish saving.');
        if (hardware !== action.value) await setHardware(action.value);
        break;
      case 'export':
        if (!canStart) throw Error('Add media or lyrics and wait for any current save to finish.');
        await start();
        break;
      case 'queue':
        accept(await exportQueue());
        await tick();
        queueHeading?.scrollIntoView({block:'nearest'});
        return;
      case 'job': {
        if (queue.revision < 0) accept(await exportQueue());
        const job = await confirmJob(queue.jobs,index,action.value,text => window.confirm(text),exportQueue);
        if (!job) return;
        if (action.value === 'reveal') return reveal(job.path);
        await updateJob(job.id,action.value);
        break;
      }
    }
    if (error) throw Error(error);
  }
</script>

<section class="deliver glass enter" aria-label="Deliver">
  <div class="bar"><span>Deliver</span><span>{project.width}×{project.height} · {Math.round(project.fps)} fps · {shortTime(project.duration)}</span></div>
  <div class="body">
    <h3>Where is it going?</h3>
    <div class="targets">
      {#each targets as t (t.id)}
        <button class:on={target === t.id} aria-pressed={target === t.id} onclick={() => pickTarget(t.id)}>
          <strong>{t.name}</strong><span>{canvasRatio} · {t.detail}</span>
        </button>
      {/each}
    </div>
    <h3>Quality</h3>
    <div class="seg" use:trackChoice>
      {#each qualities as q (q.id)}
        <button class:on={quality === q.id} aria-pressed={quality === q.id} onclick={() => (quality = q.id)}>{q.name}</button>
      {/each}
    </div>
    {#if target === 'custom'}
      <h3>Bitrate</h3>
      {@const base = quality === 'fast' ? 8 : quality === 'high' ? 18 : 30}
      {@const pixels = Math.max(.35, Math.min(4, project.width*project.height/(1920*1080)))}
      {@const peak = Math.min(240, base * multiplier * pixels ** .8 * Math.max(1,Math.min(2,project.fps/60)))}
      <span class="note">Up to {Math.round(peak)} Mbps · variable bitrate</span>
      <div class="seg" use:trackChoice>
        {#each bitrates as rate (rate)}
          <button class:on={multiplier === rate} aria-pressed={multiplier === rate} onclick={() => (multiplier = rate)}>{rate === 1 ? 'Auto' : `${rate}×`}</button>
        {/each}
      </div>
    {/if}
    {#if target === 'story' && project.duration > 60.5}
      <p class="note">This edit is longer than 60 seconds, the limit this preset is made for.</p>
    {/if}

    <h3>Output</h3>
    <div class="fields">
      <label>Project name
        <input value={project.name} onchange={(event) => changeOutput({ op: 'output', name: event.currentTarget.value })}
          onkeydown={(event) => { if (event.key === 'Enter') event.currentTarget.blur(); }} />
      </label>
      <label>Frames per second
        <input type="number" min="24" max="240" step="any" value={project.fps}
          onchange={(event) => {
            const fps = event.currentTarget.valueAsNumber;
            if (Number.isFinite(fps)) {
              const clamped = Math.min(240, Math.max(24, fps));
              event.currentTarget.value = String(clamped);
              changeOutput({ op: 'output', fps: clamped });
            } else event.currentTarget.value = String(project.fps);
          }}
          onkeydown={(event) => { if (event.key === 'Enter') event.currentTarget.blur(); }} />
      </label>
    </div>
    {#if target === 'custom'}
      <button class="ghost high-rate" class:on={project.fps === 120 && project.width === 2560 && project.height === 1440}
        onclick={() => changeOutput({ op:'output', fps:120, size:'1440p' })}>2560 × 1440 · 16:9 · 120 fps</button>
    {/if}
    <div class="ratio-label">Canvas size <span>{canvasRatio} · {project.width} × {project.height}</span></div>
    <div class="format" role="group" aria-label="Output sizes">
      {#each outputSizes as size (size.id)}
        {@const active = size.width === project.width && size.height === project.height}
        {@const aspect = aspectLabel(size.width,size.height)}
        <button class="ghost" class:on={active} aria-pressed={active} title={size.width+' × '+size.height+' · '+aspect}
          data-ratio={size.name.includes(aspect) ? undefined : aspect}
          aria-label={size.name.includes(aspect) ? size.name : size.name + ' · ' + aspect}
          onclick={() => changeOutput({ op: 'output', size: size.id })}>
          <i aria-hidden="true" style:aspect-ratio={size.width / size.height} class:landscape={size.width > size.height}></i>{size.name}
        </button>
      {/each}
    </div>
    <FrameStylePanel {project} {selected} {frame} {onframe} />
    <label class="check">
      <input type="checkbox" checked={hardware} disabled={savingHardware} onchange={(event) => setHardware(event.currentTarget.checked, event.currentTarget)} />
      <span title="Automatically tries NVIDIA NVENC, AMD AMF and Intel Quick Sync. Turn off to use CPU only.">Automatic GPU encoding with CPU fallback</span>
    </label>
    <div class="actions">
      <button class="primary" disabled={!canStart} onclick={start}>Add to render queue…</button>
      <button class="ghost" disabled={!project.lyrics.length} onclick={onsrt}>Save lyrics (.srt)…</button>
    </div>
    {#if project.duration <= 0}<p class="note">Add media or lyrics to export video.</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <h3 bind:this={queueHeading}>Render queue</h3>
    {#if !queue.jobs.length}<p class="note">Queue is empty.</p>{/if}
    {#each queue.jobs as job (job.id)}
      {@const name = job.path.split(/[\\/]/).pop() ?? job.path}
      {@const percent = Math.round((job.progress ?? 0) * 100)}
      <div class="job">
        <div class="row">
          <strong title={job.path}>{name}</strong>
          <span class:done={job.status === 'done'}>{job.encoder ? `${job.encoder} · ` : ''}{status[job.status]}{job.status === 'running' ? ` ${percent}%` : ''}</span>
        </div>
        {#if job.status === 'running' || job.status === 'cancelling'}
          <div class="progress" role="progressbar" aria-label={`Rendering ${name}`} aria-valuenow={percent} aria-valuemin="0" aria-valuemax="100">
            <div style:transform={'scaleX(' + percent / 100 + ')'}></div>
          </div>
        {/if}
        {#if job.error}<p class="error">{job.error}</p>{/if}
        <div class="actions">
          {#if permitsJobAction(job,'cancel')}
            <button class="ghost" onclick={() => updateJob(job.id, 'cancel')}>Cancel</button>
          {/if}
          {#if permitsJobAction(job,'retry')}
            <button class="ghost" onclick={() => updateJob(job.id, 'retry')}>Retry</button>
          {/if}
          {#if permitsJobAction(job,'remove')}
            <button class="ghost" onclick={() => updateJob(job.id, 'remove')}>Remove</button>
          {/if}
          {#if permitsJobAction(job,'reveal')}
            <button class="ghost" onclick={() => reveal(job.path)}>Show in folder</button>
          {/if}
        </div>
      </div>
    {/each}
  </div>
</section>

<style>
  .deliver { width: 460px; flex: none; display: flex; flex-direction: column; min-height: 0; }
  .bar { height: 34px; flex: none; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; border-bottom: 1px solid var(--hair); color: var(--muted); }
  .body { padding: 12px 14px; display: flex; flex-direction: column; gap: 12px; overflow-y: auto; }
  h3 { margin: 4px 0 0; font-size: 11px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--muted); }
  .targets { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
  .targets button { display: flex; flex-direction: column; gap: 3px; align-items: flex-start; padding: 10px 12px; border-radius: 6px; border: 1px solid #2c2c31; background: #19191c; color: var(--soft); text-align: left; }
  .targets button span { font-size: 11px; color: var(--muted); }
  .targets button:not(.on):hover { border-color: var(--muted); }
  .targets button.on { border-color: var(--wine); background: rgba(110, 38, 61, .35); color: #fff; }
  .seg { display: flex; max-width:100%; flex-wrap:wrap; gap: 4px; padding: 3px; border-radius: 4px; background: #141416; align-self: flex-start; }
  .seg button { height: 28px; padding: 0 14px; border: 0; border-radius: 7px; background: transparent; color: var(--muted); }
  .seg button.on { background: var(--wine); color: #fff; }
  .primary { align-self: flex-start; height: 36px; padding: 0 18px; border: 0; border-radius: 4px; background: var(--wine); color: #fff; font-weight: 600; }
  .ghost { height: 28px; padding: 0 12px; border-radius: 7px; border: 1px solid #34343a; background: transparent; color: var(--soft); }
  .progress { height: 8px; border-radius: 4px; background: #141416; overflow: hidden; }
  .progress div { height: 100%; background: var(--rose); transform-origin: left; transition: transform .167s linear; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 10px; color: var(--soft); }
  .row strong { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .row span { flex: none; }
  .done { color: #8fd6ac; }
  .fields { display: grid; grid-template-columns: 1fr 112px; gap: 8px; }
  .fields label { display: grid; gap: 4px; min-width: 0; color: var(--soft); }
  .fields input { width: 100%; min-width: 0; height: 28px; padding: 0 6px; border: 1px solid var(--hair); border-radius: 6px; background: #19191c; color: var(--text); font: inherit; box-sizing: border-box; }
  .fields input:focus-visible, .ghost:focus-visible { outline: 1px solid var(--rose); }
  .actions, .check { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .check { color: var(--soft); }
  .check input { accent-color: var(--wine); }
  .ratio-label { display: flex; justify-content: space-between; gap: 6px; color: var(--soft); }
  .ratio-label span { color: var(--muted); font-size: 11px; font-variant-numeric: tabular-nums; }
  .format { display: grid; grid-template-columns: repeat(auto-fit,minmax(min(114px,100%),1fr)); gap: 5px; }
  .format .ghost { display: flex; align-items: center; gap: 6px; padding: 0 7px; height: 33px; border-radius: 5px; font-size: 12px; }
  .format .ghost[data-ratio]::after { content: attr(data-ratio); color: var(--muted); font-size: 11px; }
  .format .ghost i { flex: none; height: 14px; border: 1px solid currentColor; border-radius: 2px; color: var(--muted); }
  .format .ghost i.landscape { width: 16px; height: auto; }
  .format .on { border-color: var(--wine); background: color-mix(in srgb, var(--wine) 24%, transparent); color: var(--text); }
  .format .on i { color: var(--rose); }
  .job { display: grid; gap: 8px; border-top: 1px solid var(--hair); padding-top: 8px; }
  .error { margin: 0; color: var(--rose); }
  .note { margin: 0; font-size: 11px; color: var(--muted); }
</style>
