<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { inTauri, look, type Edit, type ItemId, type ProjectView, type Property } from './api';
  import Properties from './Properties.svelte';

  type Target = { kind: 'main' } | { kind: 'look' | 'line'; index: number };
  type Action = Extract<Edit, { op: 'textlook' }>['action'];
  type Value = number | boolean | string;
  type SelectField = Omit<Property, 'control'> & { control: { type: 'select'; options: [string, string][] } };
  type Field = Property | SelectField;
  type StyleView = { fields: Field[]; fill_video: string | null };
  type Keyframe = { time: number; x_pct: number; y_pct: number; scale_pct: number; opacity_pct: number; rotation_deg: number; easing: string };
  type TextView = {
    main: StyleView;
    looks: { name: string; style: StyleView }[];
    line: { index: number; look: number | null; style: StyleView; text: string; length: number; has_overrides: boolean; keyframes: Keyframe[] } | null;
    locked: boolean;
    max_looks: number;
    max_keys: number;
    fonts: string[];
    effect_presets: string[];
    style_presets: { name: string; presets: string[] }[];
  };

  let { project, selected, playhead, onedit }: {
    project: ProjectView;
    selected: ItemId | null;
    playhead: number;
    onedit: (edit: Edit) => void;
  } = $props();

  const sections = ['Typography', 'Layout & position', 'Shading & foreground', 'Background', 'Animation', 'Text effects'];
  const scopeLabels = {
    text: 'Text', outline: 'Outline & shadow', glow: 'Glow', boxes: 'Background',
    position: 'Position & fade', animation: 'Animation', video: 'Video effects', motion_blur: 'Motion blur',
  };
  let scope = $state({
    text: true, outline: true, glow: true, boxes: true,
    position: true, animation: true, video: true, motion_blur: false,
  });
  const keyFields = [
    ['time', 'Time in lyric', 0, 0, 0.01, 's'],
    ['x_pct', 'Horizontal', -100, 200, 0.5, '%'],
    ['y_pct', 'Vertical', -100, 200, 0.5, '%'],
    ['scale_pct', 'Scale', 1, 300, 0.5, '%'],
    ['opacity_pct', 'Opacity', 0, 100, 1, '%'],
    ['rotation_deg', 'Rotation', -360, 360, 1, '°'],
  ] as const;
  const easing = [['linear', 'Linear'], ['in', 'Ease in'], ['out', 'Ease out'], ['inout', 'Ease both'], ['hold', 'Hold']];
  const motionPresets = [['slide_in', 'Slide in'], ['impact_zoom', 'Impact zoom'], ['fade_out', 'Fade out']];

  let view = $state<TextView | null>(null);
  let error = $state('');
  let editing = $state<number | null>(null);
  let presetPage = $state(0);
  let fileInput = $state<HTMLInputElement>();
  const editedLook = $derived(editing === null ? null : view?.looks[editing] ?? null);
  const activeStyle = $derived(editedLook?.style ?? view?.main);
  const activeTarget = $derived<Target>(editedLook && editing !== null ? { kind: 'look', index: editing } : { kind: 'main' });
  const activeLine = $derived(selected?.kind === 'lyric' && view?.line?.index === selected.index ? view.line : null);
  const presetGroup = $derived(view?.style_presets[presetPage]);

  async function demoView(): Promise<TextView> {
    const shown = await look();
    return {
      main: {
        fields: shown.properties.filter((property) => property.key.startsWith('style.')).map((property) => ({
          ...property, key: property.key.slice(6), section: property.section === 'Captions' ? 'Typography' : 'Shading & foreground',
        })),
        fill_video: null,
      },
      looks: [], line: null, locked: false, max_looks: 0, max_keys: 0, fonts: [], effect_presets: [], style_presets: [],
    };
  }

  $effect(() => {
    void project;
    const item = selected?.kind === 'lyric' ? selected : null;
    let live = true;
    const read = inTauri ? invoke<TextView>('text_look', { selected: item }) : demoView();
    read.then((result) => {
      if (live) { view = result; error = ''; }
    }).catch((failure) => {
      if (live) error = String(failure);
    });
    return () => { live = false; };
  });

  function send(action: Action) {
    onedit({ op: 'textlook', action });
  }

  async function set(target: Target, key: string, value: Value) {
    if (!inTauri) {
      onedit({ op: 'look', key: 'style.' + key, value });
      return;
    }
    if (key === 'fill_type' && value === 'video') {
      try {
        const path = await invoke<string | null>('pick_text_fill');
        if (path) send({ type: 'video_fill', target, path });
      } catch (failure) {
        error = String(failure);
      }
      return;
    }
    send({ type: 'set', target, key, value });
  }

  async function importLooks(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    try {
      if (file.size > 5_000_000) throw new Error('Choose a text look JSON file smaller than 5 MB.');
      const decoded: unknown = JSON.parse(await file.text());
      const fromProject = decoded && typeof decoded === 'object' && 'text_looks' in decoded ? decoded.text_looks : null;
      const looks = Array.isArray(fromProject) ? fromProject : Array.isArray(decoded) ? decoded : [decoded];
      if (!looks.length || looks.some((entry) => !entry || typeof entry.name !== 'string' || typeof entry.settings !== 'object' || !entry.settings)) {
        throw new Error('Choose a saved text look or a project with saved looks.');
      }
      send({ type: 'import_looks', looks });
    } catch (failure) {
      error = String(failure);
    }
  }

  function groups(style: StyleView) {
    return sections.map((name) => ({ name, fields: style.fields.filter((property) => property.section === name) }))
      .filter((group) => group.fields.length);
  }

  function scalarFields(fields: Field[]) {
    return fields.filter((field): field is Property => field.control.type !== 'select');
  }

  function optionList(field: Field): [string, string][] {
    if (field.control.type !== 'select') return [];
    const values: [string, string][] = field.key === 'font' ? (view?.fonts ?? []).map((name) => [name, name]) : field.control.options;
    const selected = String(field.value);
    return values.some(([value]) => value === selected) ? values : [[selected, selected], ...values];
  }

  function keyProperties(keyframe: Keyframe, length: number): Property[] {
    return keyFields.map(([key, label, min, max, step, unit]) => ({
      key, label, section: 'Keyframe', value: keyframe[key],
      control: { type: 'number', min, max: key === 'time' ? length : max, step, unit },
    }));
  }
</script>

{#snippet styleControls(style: StyleView, target: Target)}
  {#each groups(style) as group (group.name)}
    <details open={group.name === 'Typography'}>
      <summary>{group.name}</summary>
      <div class="controls">
        {#if group.name === 'Text effects' && view?.effect_presets.length}
          <div class="buttons">
            {#each view.effect_presets as name (name)}
              <button class="ib" onclick={() => send({ type: 'effect_preset', name })}>{name}</button>
            {/each}
          </div>
        {/if}
        {#each group.fields as field (field.key)}
          {#if field.control.type === 'select'}
            <label class="row">
              <span>{field.label}</span>
              <select value={field.value} onchange={(event) => set(target, field.key, event.currentTarget.value)} onkeydown={(event) => event.stopPropagation()}>
                {#each optionList(field) as [value, label] (value)}
                  <option {value}>{label}</option>
                {/each}
              </select>
            </label>
            {#if field.key === 'fill_type' && style.fill_video}
              <div class="row">
                <span class="file-name" title={style.fill_video}>{style.fill_video}</span>
                <button class="ib" onclick={() => set(target, 'fill_type', 'video')}>Replace video…</button>
              </div>
            {/if}
          {/if}
        {/each}
        <Properties shown={{ title: group.name, kind: 'Caption style', properties: scalarFields(group.fields) }}
          onset={(property, value) => set(target, property.key, value)} />
      </div>
    </details>
  {/each}
{/snippet}

{#if view && activeStyle}
  <div class="text-look">
    {#if inTauri}
      <label class="row">
        <span>Text look</span>
        <select value={editing ?? ''} onchange={(event) => {
          editing = event.currentTarget.value === '' ? null : Number(event.currentTarget.value);
        }} onkeydown={(event) => event.stopPropagation()}>
          <option value="">Main style</option>
          {#each view.looks as look, index}
            <option value={index}>{look.name}</option>
          {/each}
        </select>
      </label>
      <div class="buttons">
        <button class="ib" disabled={view.looks.length >= view.max_looks} onclick={() => {
          editing = view!.looks.length;
          send({ type: 'add_look' });
        }}>New look</button>
        <input class="hidden" type="file" accept=".json,application/json" bind:this={fileInput} onchange={importLooks} />
        <button class="ib" disabled={view.looks.length >= view.max_looks} onclick={() => fileInput?.click()}>Import looks…</button>
      </div>
      {#if editedLook && editing !== null}
        {@const index = editing}
        <label class="row">
          <span>Look name</span>
          <input type="text" value={editedLook.name} maxlength="80" onchange={(event) => {
            const name = event.currentTarget.value.trim();
            if (name && name !== editedLook.name) send({ type: 'rename_look', index, name });
            else event.currentTarget.value = editedLook.name;
          }} onkeydown={(event) => { if (event.key === 'Enter') event.currentTarget.blur(); event.stopPropagation(); }} />
        </label>
        <div class="buttons">
          <button class="ib" disabled={view.locked} onclick={() => {
            editing = null;
            send({ type: 'remove_look', index });
          }}>Delete look</button>
        </div>
      {/if}
    {/if}

    {@render styleControls(activeStyle, activeTarget)}

    {#if presetGroup && view.style_presets.length > 0}
      <details>
        <summary>Caption presets</summary>
        <div class="controls">
          <label class="row">
            <span>Preset group</span>
            <select bind:value={presetPage} onkeydown={(event) => event.stopPropagation()}>
              {#each view.style_presets as group, index (group.name)}
                <option value={index}>{group.name}</option>
              {/each}
            </select>
          </label>
          <div class="scope" aria-label="Apply preset settings">
            {#each Object.entries(scopeLabels) as [key, label] (key)}
              {@const scopeKey = key as keyof typeof scope}
              <label><input type="checkbox" bind:checked={scope[scopeKey]} />{label}</label>
            {/each}
          </div>
          <div class="buttons">
            {#each presetGroup.presets as name, index (index)}
              <button class="ib" onclick={() => {
                editing = null;
                send({ type: 'style_preset', name, scope: { ...scope } });
              }}>{name}</button>
            {/each}
          </div>
        </div>
      </details>
    {/if}

    {#if inTauri}
      <details open={!!activeLine}>
        <summary>Timed lyrics</summary>
        {#if activeLine}
          {@const line = activeLine.index}
          {@const target = { kind: 'line', index: line } as const}
          <div class="controls">
            <p class="cue" title={activeLine.text}>{activeLine.text || 'Untitled lyric'}</p>
            {#if view.locked}<p>Unlock lyrics in Tracks to edit this line.</p>{/if}
            <fieldset disabled={view.locked}>
              <label class="row">
                <span>Assigned look</span>
                <select value={activeLine.look ?? ''} onchange={(event) => send({ type: 'assign_look', line, look: event.currentTarget.value === '' ? null : Number(event.currentTarget.value) })}
                  onkeydown={(event) => event.stopPropagation()}>
                  <option value="">Main style</option>
                  {#each view.looks as look, index}<option value={index}>{look.name}</option>{/each}
                </select>
              </label>
              {#if activeLine.has_overrides}
                <div class="buttons"><button class="ib" onclick={() => send({ type: 'reset_line', line })}>Reset line style</button></div>
              {/if}
              <details>
                <summary>Customize this line</summary>
                {@render styleControls(activeLine.style, target)}
              </details>
              <details>
                <summary>Lyric keyframes ({activeLine.keyframes.length})</summary>
                <div class="controls">
                  <div class="buttons">
                    <button class="ib" disabled={activeLine.keyframes.length >= view.max_keys}
                      onclick={() => send({ type: 'add_key', line, playhead })}>Add key at playhead</button>
                    {#each motionPresets as [name, label] (name)}
                      <button class="ib" onclick={() => send({ type: 'motion_preset', line, name })}>{label}</button>
                    {/each}
                    {#if activeLine.keyframes.length}
                      <button class="ib" onclick={() => send({ type: 'clear_keys', line })}>Clear motion</button>
                    {/if}
                  </div>
                  {#each activeLine.keyframes as keyframe, index (index)}
                    <details>
                      <summary>Key {index + 1} · {keyframe.time.toFixed(2)} s</summary>
                      <div class="controls">
                        <Properties shown={{ title: 'Lyric keyframe', kind: 'Keyframe', properties: keyProperties(keyframe, activeLine.length) }}
                          onset={(property, value) => send({ type: 'set_key', line, index, key: property.key, value })} />
                        <label class="row">
                          <span>Easing</span>
                          <select value={keyframe.easing} onchange={(event) => send({ type: 'set_key', line, index, key: 'easing', value: event.currentTarget.value })}
                            onkeydown={(event) => event.stopPropagation()}>
                            {#each easing as [value, label] (value)}<option {value}>{label}</option>{/each}
                          </select>
                        </label>
                        <div class="buttons">
                          <button class="ib" onclick={() => send({ type: 'remove_key', line, index })}>Remove key</button>
                        </div>
                      </div>
                    </details>
                  {/each}
                </div>
              </details>
            </fieldset>
          </div>
        {:else}
          <p>Select a lyric on the timeline to style it or edit its keyframes.</p>
        {/if}
      </details>
    {/if}
  </div>
{/if}

{#if error}<p class="error" role="alert">{error}</p>{/if}

<style>
  .text-look, .controls, fieldset { min-width: 0; display: flex; flex-direction: column; gap: 8px; }
  .buttons { display: flex; flex-wrap: wrap; gap: 6px; }
  .buttons button { min-height: 26px; }
  .hidden { display: none; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 8px; color: var(--soft); }
  .row > span { flex: 1; min-width: 0; }
  select, .row > input {
    min-width: 0; width: 62%; min-height: 26px; border-radius: 6px;
    padding: 2px 6px; border: 1px solid var(--hair); background: #19191c; color: var(--text); font: inherit;
  }
  select:focus-visible, .row > input:focus-visible, summary:focus-visible { outline: 1px solid var(--rose); }
  details { border-bottom: 1px solid var(--hair); }
  details .controls { padding: 3px 0 8px; }
  .controls > :global(section > h3) { display: none; }
  .controls > :global(section) { border: 0; padding: 0; }
  summary { cursor: pointer; color: var(--soft); min-height: 26px; padding: 5px 1px; }
  summary:hover { color: var(--text); }
  .scope { display: grid; grid-template-columns: 1fr 1fr; gap: 5px 8px; color: var(--soft); }
  .scope label { display: flex; align-items: center; gap: 4px; }
  input[type=checkbox] { accent-color: var(--wine); }
  fieldset { border: 0; padding: 0; margin: 0; }
  p { color: var(--muted); margin: 2px 0 7px; }
  .cue, .file-name { color: var(--soft); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .error { color: var(--rose); }
</style>
