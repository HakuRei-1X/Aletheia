<script lang="ts">
  import { inspect, type Edit, type Inspection, type ItemId, type ProjectView } from './api';
  import Properties from './Properties.svelte';

  let { project, selected = $bindable(null), busy, onedit, onimport, onsong, onbeats, onlyrics }: {
    project: ProjectView;
    selected: ItemId | null;
    busy: string;
    onedit: (edit: Edit) => void;
    onimport: () => void;
    onsong: () => void;
    onbeats: () => void;
    onlyrics: (index: number) => void;
  } = $props();

  const mixer = $derived(project.mixer);
  const track = $derived(selected?.kind === 'audio' ? selected : null);
  const beats = $derived(track ? mixer.tracks[track.index]?.beats ?? [] : project.beats);
  const clip = $derived(selected?.kind === 'clip' ? selected : null);
  let loaded = $state<{ item: ItemId; info: Inspection | null } | null>(null);
  let error = $state('');
  const shown = $derived(loaded && selected && loaded.item.kind === selected.kind && loaded.item.index === selected.index
    ? loaded.info : null);
  const clipMute = $derived(clip && shown?.properties.find((p) => p.key === 'muted'));
  const song = $derived<Inspection>({
    title: 'Main song',
    kind: 'Audio',
    properties: mixer.song ? [{
      key: 'song_volume', label: 'Song volume', section: 'Level',
      control: { type: 'number', min: 0, max: 2, step: 0.01, unit: '×' }, value: mixer.song_volume,
    }] : [],
  });
  const ducking = $derived<Inspection>({
    title: 'Music ducking',
    kind: 'Audio',
    properties: [
      { key: 'ducking_enabled', label: 'Duck music under dialogue', section: 'Music ducking',
        control: { type: 'toggle' }, value: mixer.ducking_enabled },
      ...(mixer.ducking_enabled ? [
        { key: 'ducking_level', label: 'Music level', section: 'Music ducking',
          control: { type: 'number' as const, min: 0, max: 100, step: 1, unit: '%' }, value: Math.round(mixer.ducking_level * 100) },
        { key: 'ducking_ramp', label: 'Ramp', section: 'Music ducking',
          control: { type: 'number' as const, min: 0.05, max: 1, step: 0.05, unit: 's' }, value: mixer.ducking_ramp },
      ] : []),
    ],
  });

  $effect(() => {
    const item = track ?? clip;
    void project;
    error = '';
    if (!item) { loaded = null; return; }
    let live = true;
    inspect(item)
      .then((info) => { if (live) loaded = { item, info }; })
      .catch((failure) => { if (live) { loaded = null; error = String(failure); } });
    return () => { live = false; };
  });

  function tool(name: string, value?: boolean | number) {
    onedit({ op: 'tool', name, value });
  }
</script>

<section class="audio glass enter" aria-label="Audio">
  <div class="bar"><span>Audio</span><span>Mixer</span></div>
  <div class="body">
    <label class="field">
      <span>Track</span>
      <select value={track?.index ?? ''} onchange={(event) => {
        const index = event.currentTarget.value;
        selected = index === '' ? null : { kind: 'audio', index: Number(index) };
      }}>
        <option value="">Main song</option>
        {#each mixer.tracks as entry (entry.index)}
          <option value={entry.index}>{entry.name}</option>
        {/each}
      </select>
    </label>

    {#if clip && clipMute}
      <label class="check">
        <input type="checkbox" checked={Boolean(clipMute.value)}
          onchange={(event) => onedit({ op: 'set', item: clip, key: 'muted', value: event.currentTarget.checked })} />
        <span>Mute selected video audio</span>
      </label>
    {/if}

    {#if track}
      {#if shown}
        <Properties {shown} onset={(property, value) => onedit({ op: 'set', item: track, key: property.key, value })} />
        <div class="actions">
          <button class="ib" disabled={!!busy || project.tracks?.lock_lyrics || project.duration <= 0}
            title="Transcribe this track with Whisper and review the draft in Lyrics"
            onclick={() => onlyrics(track.index)}>Generate lyrics</button>
          <button class="ib" onclick={() => onedit({ op: 'delete', item: track })}>Remove track</button>
        </div>
      {:else if !error}
        <p role="status">Loading track settings…</p>
      {/if}
    {:else}
      <p class="source">{mixer.song ?? 'No main song'}</p>
      {#if mixer.song}
        <Properties shown={song} onset={(property, value) => tool(property.key, Number(value))} />
      {/if}
    {/if}

    {#if error}<p role="alert">{error}</p>{/if}
    <div class="actions">
      <button class="ib" onclick={onimport}>Import audio…</button>
      <button class="ib" onclick={onsong}>{mixer.song ? 'Replace main song…' : 'Add main song…'}</button>
      {#if !track && mixer.song}
        <button class="ib" onclick={() => tool('remove_song')}>Remove main song</button>
      {/if}
    </div>

    <Properties shown={ducking} onset={(property, value) =>
      tool(property.key, property.key === 'ducking_level' ? Number(value) / 100 : property.key === 'ducking_enabled' ? Boolean(value) : Number(value))} />
    {#if mixer.ducking_enabled}
      <div class="actions">
        <button class="ib" onclick={() => tool('ducking_caption_ranges')}>Use caption timing</button>
        <span>{mixer.ducking_ranges} dialogue {mixer.ducking_ranges === 1 ? 'range' : 'ranges'}</span>
      </div>
    {/if}

    <div class="mix">
      <h3>Project audio mix</h3>
      <label class="check">
        <input type="checkbox" checked={project.tracks?.mix_game_audio ?? false}
          onchange={(event) => tool('mix_game_audio', event.currentTarget.checked)} />
        <span>Mix gameplay audio with music</span>
      </label>
      <label class="check">
        <input type="checkbox" checked={project.tracks?.end_at_audio ?? false}
          onchange={(event) => tool('end_at_audio', event.currentTarget.checked)} />
        <span>Stop at last video/audio item</span>
      </label>
    </div>
    <div class="actions">
      <button class="ib" disabled={!!busy} onclick={onbeats}>Detect beats</button>
      {#if beats.length}
        <span>{beats.length} beats</span>
      {/if}
    </div>
  </div>
</section>

<style>
  .audio { width: 400px; flex: none; display: flex; flex-direction: column; min-height: 0; }
  .bar { height: 34px; flex: none; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; border-bottom: 1px solid var(--hair); color: var(--muted); }
  .body { padding: 8px 14px 16px; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; }
  .field, .actions, .check { display: flex; align-items: center; gap: 8px; }
  .field { color: var(--soft); }
  .field select { min-width: 0; flex: 1; height: 28px; padding: 0 6px; border: 1px solid var(--hair); border-radius: 6px; background: #19191c; color: var(--text); font: inherit; }
  .field select:focus-visible { outline: 1px solid var(--rose); }
  .actions { flex-wrap: wrap; color: var(--muted); }
  .mix { display: grid; gap: 8px; padding: 8px 0 10px; border-bottom: 1px solid var(--hair); }
  .check { color: var(--soft); }
  .check input { accent-color: var(--wine); }
  h3 { margin: 0; font-size: 11px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--muted); }
  p { margin: 0; color: var(--muted); }
  .source { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
