<script lang="ts">
  import type { Edit, ItemId, ProjectView } from './api';

  let { project, playhead, selected, onedit }: {
    project: ProjectView; playhead: number; selected: ItemId | null;
    onedit: (edit: Edit) => Promise<boolean>;
  } = $props();
  let pending = $state(false);
  let open = $state(false);
  const videoEnd = $derived(project.clips.reduce((end, clip) => Math.max(end, clip.end), 0));
  const selectedRange = $derived(selected?.kind === 'slow' ? selected.index : null);
  const ranges = $derived(project.slow_ranges ?? []);
  const fields = [
    { key: 'start', label: 'Start', unit: 's' },
    { key: 'end', label: 'End', unit: 's' },
    { key: 'speed', label: 'Speed', unit: '×' },
  ] as const;

  $effect(() => { if (selectedRange !== null) open = true; });

  async function edit(change: Edit) {
    if (pending) return false;
    pending = true;
    try { return await onedit(change); }
    finally { pending = false; }
  }

  async function changeBound(index: number, key: 'start' | 'end' | 'speed', input: HTMLInputElement) {
    const range = ranges[index];
    if (!range) return;
    const value = input.valueAsNumber;
    if (Number.isFinite(value) && value !== range[key]) await edit({ op:'set', item:{ kind:'slow', index }, key, value });
    if (input.isConnected) input.value = String(ranges[index]?.[key] ?? range[key]);
  }
</script>

<details bind:open>
  <summary>Timed speed</summary>
  <p>Set the speed of part of the video while keeping the timeline length.</p>
  <div class="actions">
    <button class="ib" disabled={pending || videoEnd < 0.3} onclick={() => edit({ op:'tool', name:'slow_add', at:playhead })}>Add range at playhead</button>
    <button class="ib" disabled={pending || videoEnd < 1}
      title="Fast before the playhead, slow on the hit, then fast after"
      onclick={() => edit({ op:'tool', name:'velocity_ramp', at:playhead })}>Velocity ramp at playhead</button>
  </div>
  <label class="choice">
    Frame interpolation
    <select disabled={pending} value={project.slow_mode ?? 'flow'}
      onchange={event => edit({ op:'tool', name:'slow_mode', value:event.currentTarget.value })}>
      <option value="frames">Repeat frames</option>
      <option value="blend">Frame blend</option>
      <option value="flow">Optical flow</option>
    </select>
  </label>
  {#each ranges as range, index}
    <fieldset disabled={pending} class:active={selectedRange === index}>
      <legend>Speed range {index + 1}</legend>
      {#each fields as {key, label, unit} (key)}
        <label class="time">{label} ({unit})
          <input type="number"
            aria-label={'Speed range ' + (index + 1) + ' ' + label.toLowerCase()}
            step="0.01"
            min={key === 'speed' ? 0.1 : key === 'end' ? range.start + 0.01 : 0}
            max={key === 'speed' ? 4 : key === 'start' ? Math.max(0, range.end - 0.01) : 36000}
            value={Number(range[key].toFixed(4))}
            onchange={event => changeBound(index, key, event.currentTarget)} />
        </label>
      {/each}
      <button class="ib" aria-label={'Remove speed range ' + (index + 1)}
        onclick={() => edit({ op:'delete', item:{ kind:'slow', index } })}>Remove range</button>
    </fieldset>
  {/each}
</details>

<style>
  details { border-top: 1px solid var(--hair); padding: 8px 0; }
  summary { min-height: 22px; cursor: pointer; font-weight: 600; }
  p { margin: 4px 0 8px; color: var(--muted); }
  .actions { display: flex; flex-wrap: wrap; gap: 5px; }
  label { color: var(--soft); display: flex; align-items: center; justify-content: space-between; gap: 6px; }
  .choice { margin-top: 8px; }
  select, input { min-width: 0; max-width: 100%; border: 1px solid var(--hair); border-radius: 5px; background: #19191c; color: var(--text); font: inherit; padding: 4px 6px; }
  input { width: 6em; }
  fieldset { min-width: 0; margin: 8px 0; padding: 6px; border: 1px solid var(--hair); border-radius: 5px; }
  fieldset.active { border-color: var(--rose); }
  legend { padding: 0 4px; color: var(--soft); }
  .time { margin-bottom: 4px; }
</style>
