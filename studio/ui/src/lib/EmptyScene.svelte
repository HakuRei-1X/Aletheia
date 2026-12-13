<script lang="ts">
  // Céline's empty-state picture. Small editing gestures play one after
  // another with short, snappy steps and a click ring on every landing:
  // scrub, cut, snap, trim and keep. Still when motion is off.
  import { reducedMotion } from './goo';

  let { animated = true, only }: { animated?: boolean; only?: (typeof scenes)[number] } = $props();
  const scenes = ['scrub', 'cut', 'snap', 'trim', 'keep'] as const;
  let index = $state(0);
  const scene = $derived(only ?? scenes[index]);
  const live = $derived(animated && !reducedMotion());

  $effect(() => {
    if (!live) { index = 0; return; }
    const timer = setInterval(() => { index = (index + 1) % scenes.length; }, 3400);
    return () => clearInterval(timer);
  });
</script>

<svg class="scene" class:live viewBox="0 0 124 38" width="124" height="38" aria-hidden="true" data-scene={scene}>
  <g fill="none" stroke="currentColor">
    <path d="M2 9.5h120" opacity=".36" />
    <path d="M8.5 6v3m9-5v5m9-3v3m9-3v3m9-5v5m9-3v3m9-3v3m9-5v5m9-3v3m9-3v3m9-5v5m9-3v3m9-3v3" />
  </g>
  {#key index}
    <g class="act {scene}" fill="currentColor">
      <rect x="8" y="13" width="39" height="7" rx="1.5" opacity=".4" />
      {#if scene === 'cut'}
        <rect class="whole" x="49" y="13" width="41" height="7" rx="1.5" />
        <rect class="half left" x="49" y="13" width="20.2" height="7" rx="1.5" />
        <rect class="half right" x="70.8" y="13" width="19.2" height="7" rx="1.5" />
        <rect class="flash" x="69.6" y="11" width="1.2" height="11" fill="var(--rose)" />
      {:else if scene === 'trim'}
        <rect class="shrink" x="49" y="13" width="41" height="7" rx="1.5" />
        <rect class="grip" x="87.6" y="12" width="2.4" height="9" rx="1" fill="var(--rose)" />
        <circle class="ring at-grip" cx="88.8" cy="16.5" r="4.5" fill="none" stroke="var(--rose)" stroke-width="1" />
      {:else}
        <rect x="49" y="13" width="41" height="7" rx="1.5" />
      {/if}
      <rect x="92" y="13" width="24" height="7" rx="1.5" opacity=".4" />
      {#if scene === 'snap'}
        <path d="M24 28h86" stroke="currentColor" stroke-width="1.5" stroke-dasharray="1.5 1.5" opacity=".4" fill="none" />
        <rect class="slide" x="72" y="23.4" width="20" height="4.2" rx="1.2" fill="var(--rose)" />
        <circle class="ring at-snap" cx="72" cy="25.5" r="5" fill="none" stroke="var(--rose)" stroke-width="1" />
      {:else if scene === 'keep'}
        <path d="M24 24.5h86m-86 3h86" stroke="currentColor" stroke-width="1.5" stroke-dasharray="1.5 1.5" opacity=".3" fill="none" />
        <rect class="draft" x="49" y="22.6" width="41" height="6" rx="1.5" fill="none" stroke="var(--rose)" stroke-width="1" stroke-dasharray="2.2 1.6" />
        <rect class="kept" x="49" y="22.6" width="41" height="6" rx="1.5" fill="var(--rose)" />
        <path class="check" d="M64.5 25.7l2 2 4-4.2" fill="none" stroke="#fff" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round" />
      {:else}
        <path d="M24 24.5h86m-86 3h86" stroke="currentColor" stroke-width="1.5" stroke-dasharray="1.5 1.5" opacity=".65" fill="none" />
      {/if}
      <g class="head" fill="var(--rose)">
        <path d="M-4 2h8v5l-4 4-4-4Z" />
        <path class="line" d="M0 10v24" stroke="var(--rose)" fill="none" />
        <circle class="ring" cx="0" cy="4.5" r="5" fill="none" stroke="var(--rose)" stroke-width="1" />
      </g>
    </g>
  {/key}
</svg>

<style>
  .scene { overflow: visible; }
  .head { transform: translateX(72px); }
  .ring, .half, .flash, .draft, .kept, .check { opacity: 0; }
  .ring, .flash, .kept, .shrink { transform-box: fill-box; transform-origin: center; }
  .shrink { transform-origin: left center; }
  .draft { opacity: 1; }
  .scene.live .act { animation: swap .16s var(--ease-out); }
  @keyframes swap { from { opacity: 0; } }
  @keyframes click { from { opacity: .9; scale: .3; } to { opacity: 0; scale: 1.7; } }
  @keyframes appear { to { opacity: 1; } }
  @keyframes gone { to { opacity: 0; } }

  /* Scrub: the playhead hops from mark to mark and clicks on each one. */
  .live .scrub .head { animation: hop-scrub 3.2s cubic-bezier(.3,1.7,.5,1) both; }
  .live .scrub .head .ring { animation: click .64s ease-out .64s 4; }
  @keyframes hop-scrub {
    0%, 16% { transform: translateX(24px); } 20%, 36% { transform: translateX(46px); }
    40%, 56% { transform: translateX(72px); } 60%, 76% { transform: translateX(102px); }
    80%, 100% { transform: translateX(78px); }
  }

  /* Cut: the playhead lands in a clip, a flash, then the clip pops in two. */
  .live .cut .head { animation: hop-cut 3.2s cubic-bezier(.3,1.7,.5,1) both; }
  .live .cut .head .ring { animation: click .5s ease-out .64s 1; }
  .live .cut .whole { animation: gone .01s linear .72s forwards; }
  .live .cut .flash { animation: flash .34s ease-out .72s both; }
  .live .cut .left { animation: appear .01s linear .72s forwards, nudge-left .5s cubic-bezier(.3,1.9,.5,1) .72s both; }
  .live .cut .right { animation: appear .01s linear .72s forwards, nudge-right .5s cubic-bezier(.3,1.9,.5,1) .72s both; }
  @keyframes hop-cut { 0%, 16% { transform: translateX(30px); } 20%, 100% { transform: translateX(70.2px); } }
  @keyframes flash { 0% { opacity: 1; scale: 1 1.25; } 100% { opacity: 0; scale: 1 1; } }
  @keyframes nudge-left { to { transform: translateX(-1.4px); } }
  @keyframes nudge-right { to { transform: translateX(1.4px); } }

  /* Snap: a clip slides along the lower track and clicks onto the playhead. */
  .live .snap .slide { animation: slide 2.4s cubic-bezier(.3,1.9,.5,1) both; }
  .live .snap .at-snap { animation: click .5s ease-out 1.75s 1; }
  .live .snap .line { animation: glow .5s ease-out 1.75s 1; }
  @keyframes slide {
    0%, 14% { transform: translateX(34px); } 28%, 42% { transform: translateX(22px); }
    58% { transform: translateX(10px); } 72%, 100% { transform: translateX(0); }
  }
  @keyframes glow { 40% { stroke-width: 3; } }

  /* Trim: the clip's edge steps in and clicks twice. */
  .live .trim .shrink { animation: shrink 2.4s cubic-bezier(.3,1.7,.5,1) both; }
  .live .trim .grip { animation: grip 2.4s cubic-bezier(.3,1.7,.5,1) both; }
  .live .trim .at-grip { animation: grip 2.4s cubic-bezier(.3,1.7,.5,1) both, click .5s ease-out .58s 1, click .5s ease-out 1.44s 1; }
  .grip { opacity: 1; }
  @keyframes shrink { 0%, 18% { scale: 1 1; } 24%, 54% { scale: .78 1; } 60%, 100% { scale: .6 1; } }
  @keyframes grip {
    0%, 18% { transform: translateX(0); } 24%, 54% { transform: translateX(-9px); }
    60%, 100% { transform: translateX(-16.4px); }
  }

  /* Keep: a dashed draft is pressed into place and turns solid. */
  .live .keep .kept { animation: kept .5s cubic-bezier(.3,1.9,.5,1) 1.5s both; }
  .live .keep .check { animation: kept .3s ease-out 1.7s both; }
  .live .keep .draft { animation: gone .01s linear 1.5s forwards; }
  @keyframes kept { from { opacity: 0; scale: .86; } to { opacity: 1; scale: 1; } }
</style>
