<script lang="ts">
  import { thumbUrl, type ProjectView, type ItemId } from './api';
  import { aspectLabel, frameRatios, frameBox, posterSource, defaultFrame, type FrameStyle } from './framing';
  import { trackChoice } from './trackChoice';

  let { project, selected, frame, onframe }: {
    project: ProjectView;
    selected: ItemId | null;
    frame: FrameStyle;
    onframe: (next: FrameStyle) => void;
  } = $props();

  // The sample is a poster. The real frame style is a project setting that the
  // Exact preview and every export draw with the same filter graph.
  const path = $derived(posterSource(project, selected));
  const url = $derived(path ? thumbUrl(path) : '');
  let poster = $state<{url: string; aspect: number} | null>(null);
  const ready = $derived(url && poster?.url === url && poster.aspect > 0);
  const aspect = $derived(project.width / project.height || 16/9);
  const ratio = $derived(aspectLabel(project.width, project.height));
  const box = $derived(frameBox(aspect, ready ? poster!.aspect : aspect, frame.crop));
  let live = $state<number | null>(null);
  // Keep the dragged number until the saved value arrives, then follow it.
  $effect(() => { void frame.blur; live = null; });
  const blur = $derived(frame.background === 'blur');
  const changed = $derived(frame.crop !== defaultFrame.crop || frame.background !== defaultFrame.background || frame.blur !== defaultFrame.blur);
</script>

<section class="framing" aria-label="Frame style">
  <header>
    <h3>Frame style</h3>
    <button class="ib" disabled={!changed} onclick={() => onframe({...defaultFrame})}>Reset</button>
  </header>
  <div class="layout">
    <div class="sample">
      <div class="stage">
        <div class="canvas" style:aspect-ratio={aspect}
          style:width={`min(100%, ${aspect * 100}cqh)`} role="img" aria-label={`Frame preview, ${ratio} canvas`}>
          {#if ready && blur && box.gaps}
            <img class="backdrop" src={url} alt="" style:filter={`blur(${1 + (live ?? frame.blur) * .085}px)`} />
          {/if}
          {#if url}
            {#key url}
              <img class="foreground" class:ready={!!ready} src={url} alt=""
                style:width={box.width + '%'} style:height={box.height + '%'}
                onload={event => {
                  const img = event.currentTarget as HTMLImageElement;
                  poster = {url: img.getAttribute('src')!, aspect: img.naturalWidth / img.naturalHeight};
                }}
                onerror={event => poster = {url: event.currentTarget.getAttribute('src')!, aspect: 0}} />
            {/key}
          {/if}
        </div>
        {#if !ready}<span class="empty">{!path ? 'Add a video' : url && poster?.url !== url ? 'Loading…' : 'No thumbnail'}</span>{/if}
      </div>
      <span>Canvas · {ratio}</span>
    </div>
    <div class="controls">
      <label>Foreground
        <select value={frame.crop} onchange={event => onframe({...frame, crop:event.currentTarget.value as FrameStyle['crop']})}>
          <option value="fit">Fit full video</option>
          <option value="fill">Fill canvas</option>
          {#each frameRatios as [label] (label)}
            <option value={label}>Crop to {label}</option>
          {/each}
        </select>
      </label>
      <div class="choice">
        Background
        <div class="seg" use:trackChoice role="group" aria-label="Background">
          <button aria-pressed={!blur} class:on={!blur} onclick={() => onframe({...frame, background:'black'})}>Black</button>
          <button aria-pressed={blur} class:on={blur} aria-label="Blurred background" title="Fill empty space with a blurred copy of the clip"
            onclick={() => onframe({...frame, background:'blur'})}>Blurred</button>
        </div>
      </div>
      {#if blur}
        <label class="amount">Blur strength <output>{live ?? frame.blur}%</output>
          <input type="range" aria-label="Blur strength" min="1" max="100" value={frame.blur}
            oninput={event => (live = event.currentTarget.valueAsNumber)}
            onchange={event => onframe({...frame, blur:event.currentTarget.valueAsNumber})} />
        </label>
      {/if}
    </div>
  </div>
  <p aria-live="polite">{#if ready && !box.gaps && blur}The video covers the canvas. No background is visible.
    {:else if blur}A blurred copy fills the empty space.
    {:else}Crop the picture without changing the canvas.{/if}
    The preview and export use this style.</p>
</section>

<style>
  .framing { container-type: inline-size; flex: none; display: grid; gap: 8px; padding-bottom: 10px; border-bottom: 1px solid var(--hair); }
  header { display: flex; align-items: center; gap: 10px; }
  h3 { margin: 0; color: var(--muted); font-size: 11px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; }
  .sample, p { color: var(--muted); font-size: 11px; }
  header button { margin-left: auto; height: 24px; padding: 0 5px; font-size: 11px; }
  .layout { display: grid; grid-template-columns: minmax(0,1fr) minmax(144px, 1fr); gap: 12px; }
  .sample { display: grid; gap: 4px; grid-template-rows: 1fr auto; text-align: center; min-width: 0; }
  .stage { display: grid; place-items: center; position: relative; container-type: size; min-height: 112px; border-radius: 5px; background: var(--panel-2); }
  .canvas { position: relative; overflow: hidden; background: black; box-shadow: 0 0 0 1px var(--glass-edge); }
  img { position: absolute; object-fit: cover; }
  .backdrop { inset: -20%; width: 140%; height: 140%; }
  .foreground { left: 50%; top: 50%; transform: translate(-50%,-50%); opacity: 0; transition: width .167s var(--ease-out), height .167s var(--ease-out), opacity .12s; }
  .foreground.ready { opacity: 1; }
  .empty { position: absolute; padding: 5px; }
  .controls, label, .choice { display: grid; align-content: start; gap: 5px; min-width: 0; color: var(--soft); }
  .controls { gap: 9px; }
  select { width: 100%; min-width: 0; background: #19191c; color: var(--text); border: 1px solid #34343a; font: inherit; padding: 4px 6px; border-radius: 5px; height: 30px; }
  .seg { display: flex; gap: 2px; background: #141416; padding: 2px; border-radius: 6px; }
  .seg button { flex: 1; height: 26px; border-radius: 5px; border: 0; background: transparent; font-size: 12px; }
  .seg button.on { background: var(--wine); color: white; }
  .amount { grid-template-columns: 1fr auto; gap: 1px; }
  output { font-variant-numeric: tabular-nums; font-size: 11px; color: var(--muted); }
  input { grid-column: 1 / -1; width: 100%; margin: 0; accent-color: var(--rose); }
  p { margin: 0; line-height: 1.45; }
  @container (max-width: 260px) { .layout { grid-template-columns: minmax(0,1fr); } }
</style>
