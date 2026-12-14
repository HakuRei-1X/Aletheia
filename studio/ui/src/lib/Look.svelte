<script lang="ts">
  import FrameStylePanel from './FrameStyle.svelte';
  import { type FrameStyle } from './framing';
  // The Look page: caption style and the picture's color for the whole
  // video. Frame style is a separate, local poster mockup.
  import { look, type Edit, type GameplayActivity, type GameplaySubject, type Inspection, type ItemId, type ProjectView } from './api';
  import MotionLookPanel from './MotionLookPanel.svelte';
  import TextLookPanel from './TextLookPanel.svelte';
  import VideoLookPanel from './VideoLookPanel.svelte';
  import Properties from './Properties.svelte';

  let { frame, onframe, project, selected, playhead, onedit, onselect, onimport, gameplayMask, ongameplay, oncancelgameplay }: {
    frame: FrameStyle;
    onframe: (style: FrameStyle) => void;
    project: ProjectView;
    selected: ItemId | null;
    playhead: number;
    onedit: (edit: Edit) => void;
    onselect: (item: ItemId | null) => void;
    onimport: () => void;
    gameplayMask: GameplayActivity | null;
    ongameplay: (clip: number, subject: GameplaySubject, fullRate: boolean) => void;
    oncancelgameplay: () => void;
  } = $props();
  const pages = ['Overview', 'Text', 'Picture', 'Overlays & key'] as const;
  let tab = $state<typeof pages[number]>('Overview');

  export function openText() { tab = 'Text'; }

  let shown = $state<Inspection | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    void project;
    if (tab !== 'Overview') return;
    let live = true;
    look().then((r) => { if (live) { shown = r; error = null; } }).catch((e) => { if (live) error = String(e); });
    return () => { live = false; };
  });

  const presets: { name: string; changes: [string, number | boolean | string][] }[] = [
    { name: 'Clean', changes: [['style.bold', false], ['style.uppercase', false], ['style.outline', 0], ['style.text_color', '#ffffff']] },
    { name: 'Bold pop', changes: [['style.bold', true], ['style.uppercase', true], ['style.outline', 4], ['style.outline_color', '#000000']] },
    { name: 'Wine', changes: [['style.bold', true], ['style.text_color', '#f2d6e0'], ['style.outline', 3], ['style.outline_color', '#6e263d']] },
    { name: 'Black & white', changes: [['fx.saturation', 0], ['fx.contrast', 115]] },
    { name: 'Warm', changes: [['fx.temperature', 25], ['fx.saturation', 110]] },
    { name: 'Neutral color', changes: [['fx.saturation', 100], ['fx.contrast', 100], ['fx.brightness', 0], ['fx.temperature', 0], ['fx.tint', 0], ['fx.hue', 0]] },
  ];

  // The canvas shape, named by shape and ratio. Same sizes as Deliver.
  const canvases = [
    { size: '1080p', name: 'Landscape 16:9', ratio: 16 / 9 },
    { size: '9:16', name: 'Vertical 9:16', ratio: 9 / 16 },
    { size: '1:1', name: 'Square 1:1', ratio: 1 },
    { size: '4:5', name: 'Portrait 4:5', ratio: 4 / 5 },
  ] as const;
  const canvasRatio = $derived(project.width > 0 && project.height > 0 ? project.width / project.height : 0);
  const onCanvas = (ratio: number) => Math.abs(canvasRatio - ratio) < 0.01;

  function apply(changes: [string, number | boolean | string][]) {
    if (!shown) return;
    const keys = new Set(shown.properties.map((property) => property.key));
    const edits = changes.filter(([key]) => keys.has(key)).map(([key, value]) => ({ key, value }));
    if (edits.length) onedit({ op: 'lookbatch', changes: edits });
  }
</script>

<section class="look glass enter" aria-label="Look">
  <div class="bar"><span>Look</span>{#if tab === 'Overview'}<span>Whole video</span>{/if}</div>
  <div class="body">
    <div class="sections" role="group" aria-label="Look sections">
      {#each pages as page (page)}
        <button class="ib" class:on={tab === page} aria-pressed={tab === page} onclick={() => (tab = page)}>{page}</button>
      {/each}
    </div>
    {#if tab === 'Overview'}
      <h3>Quick looks</h3>
      <div class="presets">
        {#each presets as p (p.name)}<button onclick={() => apply(p.changes)}>{p.name}</button>{/each}
      </div>
      <h3>Canvas</h3>
      <div class="canvases" role="group" aria-label="Canvas shape">
        {#each canvases as c (c.size)}
          {@const on = onCanvas(c.ratio)}
          <button class:on aria-pressed={on} title={on ? `${project.width} × ${project.height}` : undefined}
            onclick={() => { if (!on) onedit({ op: 'output', size: c.size }); }}>
            <i aria-hidden="true" style:aspect-ratio={c.ratio} class:wide={c.ratio > 1}></i>{c.name}
          </button>
        {/each}
      </div>
      <FrameStylePanel {project} {selected} {frame} {onframe} />
      {#if shown}
        <Properties {shown} onset={(property, value) => onedit({ op: 'look', key: property.key, value })} />
      {:else if error}
        <p class="error">{error}</p>
      {/if}
    {:else if tab === 'Text'}
      <TextLookPanel {project} {selected} {playhead} {onedit} />
    {:else if tab === 'Picture'}
      <VideoLookPanel {project} {selected} {playhead} {onedit} {onselect} />
    {:else}
      <MotionLookPanel {project} {selected} {playhead} {onedit} {onselect} {onimport} {gameplayMask} {ongameplay} {oncancelgameplay} />
    {/if}
  </div>
</section>

<style>
  .look { width: 400px; flex: none; display: flex; flex-direction: column; min-height: 0; }
  .bar { height: 34px; flex: none; display: flex; align-items: center; justify-content: space-between; padding: 0 12px; border-bottom: 1px solid var(--hair); color: var(--muted); }
  .body { padding: 8px 14px 16px; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; }
  .sections { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; padding-bottom: 6px; border-bottom: 1px solid var(--hair); }
  h3 { margin: 6px 0 0; font-size: 11px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--muted); }
  .presets { display: flex; flex-wrap: wrap; gap: 6px; padding-bottom: 6px; border-bottom: 1px solid var(--hair); }
  .presets button { height: 28px; padding: 0 12px; border-radius: 6px; border: 1px solid #34343a; background: #19191c; color: var(--soft); }
  .presets button:hover { border-color: var(--wine); color: #fff; }
  .canvases { display: grid; grid-template-columns: 1fr 1fr; gap: 6px; padding-bottom: 6px; border-bottom: 1px solid var(--hair); }
  .canvases button { height: 30px; display: flex; align-items: center; gap: 8px; padding: 0 10px; border-radius: 6px; border: 1px solid #34343a; background: #19191c; color: var(--soft); text-align: left; }
  .canvases button:hover { border-color: var(--wine); color: #fff; }
  .canvases button.on { border-color: var(--wine); background: var(--wine); color: #fff; }
  .canvases i { flex: none; height: 14px; border: 1.5px solid currentColor; border-radius: 2px; }
  .canvases i.wide { height: auto; width: 18px; }
  .error { color: var(--rose); }
</style>
