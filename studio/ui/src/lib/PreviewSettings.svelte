<script lang="ts">
  import { liquid } from './liquid';
  let { volume, scale, onvolume, onscale, preparing, prepared, progress, disabled, onprepare }: {
    preparing:boolean; prepared:boolean; progress:number; disabled:boolean; onprepare:()=>void;
    volume: number; scale: number;
    onvolume: (next: number) => void; onscale: (next: number) => void;
  } = $props();
  const percent = (value: number) => Math.round(value * 100);
</script>

<button class="ib preview-settings" aria-label="Preview settings" title="Preview settings" popovertarget="preview-settings">
  <svg viewBox="0 0 14 14" width="14" height="14" aria-hidden="true">
    <path d="m3 5 4 4 4-4" stroke="currentColor" fill="none" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/>
  </svg>
</button>
<div popover="auto" id="preview-settings" class="float-surface above" use:liquid={{ radius: 10 }} aria-label="Preview settings">
  <label>
    <span>Preview volume <output>{percent(volume)}%</output></span>
    <input type="range" aria-label="Preview volume" min="0" max="100" step="1"
      value={percent(volume)} oninput={event => onvolume(event.currentTarget.valueAsNumber / 100)} />
  </label>
  <label>
    <span>Preview scale <output>{percent(scale)}%</output></span>
    <input type="range" aria-label="Preview scale" min="40" max="100" step="1"
      value={percent(scale)} oninput={event => onscale(event.currentTarget.valueAsNumber / 100)} />
  </label>
  <button class="ib" onclick={() => onscale(1)}>Reset preview scale</button>
  <button class="ib prepare-exact" class:cache-ready={prepared} {disabled} onclick={onprepare}
    title="Render this timeline to a temporary MP4 at project quality. Any edit clears it.">
    {preparing ? 'Cancel render · '+progress+'%' : prepared ? 'Clear Exact preview' : 'Prepare Exact preview'}
  </button>
</div>

<style>
  .preview-settings { width: 24px; height: 28px; padding: 0; font-size: 13px; }
  .prepare-exact { display:block; color:var(--rose); }
  #preview-settings { position: fixed; position-anchor: --preview-settings-button;
    inset: auto; bottom: anchor(top); left: anchor(left); margin: 0 0 4px 0;
    background: rgba(35,35,40,.78); color: var(--text); border: 1px solid rgba(255,255,255,.12); border-radius: 10px;
    box-shadow: 0 14px 38px #0008; padding: 10px 12px; min-width: 180px;
    position-try-fallbacks: flip-block, flip-inline; }
  .preview-settings { anchor-name: --preview-settings-button; }
  .preview-settings svg { display: block; margin: auto; transition: transform .167s var(--ease-out); }
  .preview-settings:has(+ #preview-settings:popover-open) svg { transform: rotate(-180deg); }
  label { display: grid; gap: 4px; margin-bottom: 8px; }
  label span { display: flex; justify-content: space-between; gap: 12px; color: var(--soft); }
  output { color: var(--muted); font-variant-numeric: tabular-nums; transition: color .12s; }
  label:has(input:active, input:focus-visible) output { color: var(--rose); }
  input { margin: 0; width: 100%; accent-color: var(--rose); }
</style>
