<script module lang="ts">
  import type { Inspection, Property } from './api';

  export type VideoLookAction =
    | { kind: 'set_grade' | 'set_motion'; key: string; value: Property['value'] }
    | { kind: 'apply_look'; name: string }
    | { kind: 'show_adjustments'; show: boolean }
    | { kind: 'add_adjustment'; at: number }
    | { kind: 'add_impact'; name: string; at: number; on_beats: boolean }
    | { kind: 'set_adjustment'; index: number; key: string; value: Property['value'] };

  type VideoLookView = {
    picture: Inspection;
    motion: Inspection;
    adjustment: Inspection | null;
    looks: string[];
    active_look: string | null;
    impacts: string[];
    show_adjustments: boolean;
  };
</script>

<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { inTauri, type Edit, type ItemId, type ProjectView } from './api';
  import Properties from './Properties.svelte';
  import { timecode } from './time';

  let { project, selected, playhead, onedit, onselect }: {
    project: ProjectView;
    selected: ItemId | null;
    playhead: number;
    onedit: (edit: Edit) => void;
    onselect: (item: ItemId | null) => void;
  } = $props();

  const sections = ['Grade', 'Film', 'Frame', 'Stylize', 'Effects', 'Neon edges', 'Motion blur', 'Timed effects'] as const;
  let section = $state<(typeof sections)[number]>('Grade');
  let loaded = $state<{ view: VideoLookView; selected: number | null } | null>(null);
  let error = $state('');
  let onBeats = $state(false);

  const selectedAdjustment = $derived(selected?.kind === 'adjustment' ? selected : null);
  const adjustments = $derived(project.effects.filter((item) => item.id?.kind === 'adjustment'));
  const view = $derived(loaded?.view);
  const adjustment = $derived(loaded?.selected === selectedAdjustment?.index ? view?.adjustment : null);
  const picture = $derived(view && {
    ...view.picture,
    properties: view.picture.properties.filter((property) => property.section === section),
  });
  const hasBeats = $derived(project.beats.length > 0);
  const canAddImpact = $derived(onBeats && hasBeats
    ? project.beats.some((beat) => beat >= playhead - 0.01 && beat < Math.min(playhead + 8, project.duration))
    : playhead < project.duration);

  $effect(() => {
    void project;
    const item = selectedAdjustment;
    if (!inTauri) return;
    let live = true;
    invoke<VideoLookView>('video_look', { selected: item })
      .then((view) => { if (live) { loaded = { view, selected: item?.index ?? null }; error = ''; } })
      .catch((failure) => { if (live) { loaded = null; error = String(failure); } });
    return () => { live = false; };
  });

  function edit(action: VideoLookAction) {
    onedit({ op: 'videolook', action });
  }

  function buttonKey(event: KeyboardEvent) {
    if (event.key === ' ') event.stopPropagation();
  }
</script>

{#if !inTauri}
  <p class="status">Open the desktop app to edit picture effects.</p>
{:else if error}
  <p class="error" role="alert">{error}</p>
{:else if !view}
  <p class="status" role="status">Loading picture settings…</p>
{:else}
  <div class="choices" role="group" aria-label="Picture settings">
    {#each sections as name (name)}
      <button type="button" aria-pressed={section === name} onkeydown={buttonKey} onclick={() => section = name}>{name}</button>
    {/each}
  </div>

  {#if section === 'Grade'}
    <h3>Picture looks</h3>
    <div class="choices">
      {#each view.looks as name (name)}
        <button type="button" aria-pressed={view.active_look === name}
          onkeydown={buttonKey} onclick={() => edit({ kind: 'apply_look', name })}>{name}</button>
      {/each}
    </div>
  {/if}

  {#if section === 'Motion blur'}
    <Properties shown={view.motion} onset={(property, value) => edit({ kind: 'set_motion', key: property.key, value })} />
  {:else if section === 'Timed effects'}
    <h3>Impacts</h3>
    <div class="choices">
      {#each view.impacts as name (name)}
        <button type="button" disabled={!canAddImpact} onkeydown={buttonKey}
          onclick={() => edit({ kind: 'add_impact', name, at: playhead, on_beats: onBeats && hasBeats })}>{name}</button>
      {/each}
    </div>
    <label class="check" title={hasBeats ? '' : 'Detect beats in Audio first'}>
      <input type="checkbox" bind:checked={onBeats} disabled={!hasBeats} />
      On every beat for 8 s
    </label>
    <div class="timed">
      <h3>Adjustment layers</h3>
      <label class="check">
        <input type="checkbox" checked={view.show_adjustments}
          onchange={(event) => edit({ kind: 'show_adjustments', show: event.currentTarget.checked })} />
        Show adjustment layers
      </label>
      <div class="choices">
        <button type="button" onkeydown={buttonKey}
          onclick={() => edit({ kind: 'add_adjustment', at: playhead })}>Add adjustment at playhead</button>
      </div>
      {#if adjustments.length}
        <label class="field">
          <span>Adjustment</span>
          <select value={selectedAdjustment?.index ?? ''} onchange={(event) => {
            const value = event.currentTarget.value;
            onselect(value === '' ? null : { kind: 'adjustment', index: Number(value) });
          }}>
            <option value="">Select an adjustment</option>
            {#each adjustments as item (item.id?.index)}
              <option value={item.id?.index}>{item.name} · {timecode(item.start, project.fps)}</option>
            {/each}
          </select>
        </label>
      {/if}
      {#if selectedAdjustment && adjustment}
        {@const item = selectedAdjustment}
        <Properties shown={adjustment}
          onset={(property, value) => edit({ kind: 'set_adjustment', index: item.index, key: property.key, value })} />
        <div class="choices">
          <button type="button" onkeydown={buttonKey}
            onclick={() => onedit({ op: 'delete', item })}>Remove adjustment</button>
        </div>
      {/if}
    </div>
  {:else if picture}
    <Properties shown={picture} onset={(property, value) => edit({ kind: 'set_grade', key: property.key, value })} />
  {/if}
{/if}

<style>
  h3 { margin: 6px 0 0; font-size: 11px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--muted); }
  .choices { display: flex; flex-wrap: wrap; gap: 6px; }
  .choices button, select { min-height: 28px; padding: 0 10px; border-radius: 6px; border: 1px solid var(--hair); background: var(--panel); color: var(--soft); font: inherit; }
  .choices button:enabled:hover { border-color: var(--wine); color: var(--text); }
  .choices button[aria-pressed=true] { border-color: var(--wine); color: var(--text); }
  .choices button:focus-visible, select:focus-visible { outline: 2px solid var(--rose); outline-offset: 1px; }
  .choices button:disabled { opacity: .45; }
  .check { display: flex; align-items: center; gap: 8px; color: var(--soft); }
  .check input { accent-color: var(--wine); }
  .timed { display: grid; gap: 8px; padding-top: 4px; border-top: 1px solid var(--hair); }
  .field { display: grid; gap: 5px; color: var(--soft); }
  select { width: 100%; }
  .status, .error { margin: 4px 0; color: var(--muted); }
  .error { color: var(--rose); }
</style>
