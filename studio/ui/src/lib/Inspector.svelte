<script lang="ts">
  // The inspector for the selected timeline item. The Rust side describes
  // the properties (labels, sections, ranges), so this panel only draws
  // them and sends one `set` edit per change.
  import { inspect, type Edit, type ItemId, type ProjectView } from './api';
  import { inspectionFor, watchInspection, type InspectionResult } from './inspection';
  import Properties from './Properties.svelte';
  import TimedSpeed from './TimedSpeed.svelte';

  let { selected, project, playhead, onedit }: { selected: ItemId | null; project: ProjectView | null; playhead: number; onedit: (edit: Edit) => Promise<boolean> } = $props();

  let result = $state.raw<InspectionResult | null>(null);
  const active = $derived(inspectionFor(result, selected));
  const shown = $derived(active?.shown);
  const error = $derived(active?.error);

  $effect(() => {
    const item = selected;
    void project;
    if (!item) { result = null; return; }
    return watchInspection(item, inspect, value => { result = value; });
  });

</script>

<aside class="inspector glass enter" aria-label="Inspector">
  <div class="bar"><strong>Inspector</strong>{#if shown}<span class="kind">{shown.kind}</span>{/if}</div>
  <div class="body">
    {#if shown && active && selected?.kind !== 'slow'}
      <h2 title={shown.title}>{shown.title}</h2>
      {@const target = active.item}
      {#key target}
        <Properties {shown} onset={(property, value) => selected === target && onedit({ op: 'set', item: target, key: property.key, value })} />
      {/key}
    {:else if selected?.kind !== 'slow'}
      <p class="empty">{error ?? (selected ? 'This item has no settings here yet.' : 'Select a clip, lyric, audio track or image on the timeline to see its settings.')}</p>
    {/if}
    {#if project?.clips.length || project?.slow_ranges?.length}
      <TimedSpeed {project} {playhead} {selected} {onedit} />
    {/if}
  </div>
</aside>

<style>
  .inspector { width: 320px; flex: none; display: flex; flex-direction: column; min-height: 0; }
  .bar { height: 34px; flex: none; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; border-bottom: 1px solid var(--hair); color: var(--muted); }
  .bar strong { color: var(--text); font-weight: 600; }
  .kind { font-size: 11px; padding: 1px 8px; border-radius: 4px; background: var(--wine-deep); color: var(--rose); }
  .body { overflow-y: auto; padding: 4px 12px 16px; }
  h2 { margin: 10px 0 4px; font-size: 13px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .empty { margin: 0; padding: 16px 4px 20px; color: var(--muted); line-height: 1.5; }
</style>
