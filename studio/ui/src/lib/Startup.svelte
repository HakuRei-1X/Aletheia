<script lang="ts">
  // Startup: the app is lightly blurred while the looping timeline animation
  // plays, with the Aletheia icon at its bottom left and the name fading in
  // beside it. Click or press a key to skip.
  import { onMount } from 'svelte';
  import EmptyScene from './EmptyScene.svelte';
  import { reducedMotion } from './goo';

  let { ondone }: { ondone: () => void } = $props();
  let leaving = $state(false);

  onMount(() => {
    if (reducedMotion()) { ondone(); return; }
    let finish: ReturnType<typeof setTimeout>;
    const leave = (after: number) => { leaving = true; clearTimeout(finish); finish = setTimeout(ondone, after); };
    const hold = setTimeout(() => leave(450), 3000);
    const skip = () => { clearTimeout(hold); if (!leaving) leave(260); };
    addEventListener('pointerdown', skip); addEventListener('keydown', skip);
    return () => { clearTimeout(hold); clearTimeout(finish); removeEventListener('pointerdown', skip); removeEventListener('keydown', skip); };
  });
</script>

<div class="veil" class:leaving aria-hidden="true">
  <div class="stack">
    <div class="loop"><EmptyScene animated /></div>
    <div class="brand">
      <img src="/aletheia-mark.svg" alt="" draggable="false" />
      <span>Aletheia</span>
    </div>
  </div>
</div>

<style>
  .veil {
    position: fixed; inset: 0; z-index: 1000; display: grid; place-items: center; pointer-events: none; overflow: hidden;
    background: rgba(10,10,12,.72); backdrop-filter: blur(6px); -webkit-backdrop-filter: blur(6px);
    animation: veil-in .3s ease-out both;
  }
  .veil.leaving { animation: veil-out .45s ease-in forwards; }
  .stack { display: grid; justify-items: center; gap: 12px; width: min(340px, 70vw); }
  .loop { width: 100%; color: #fff; opacity: .55; }
  .loop :global(svg.scene) { width: 100%; height: auto; display: block; }
  .brand { display: flex; align-items: center; gap: 12px; }
  .brand img { width: 40px; height: auto; flex: none; }
  .brand span { font: 700 34px/1 'Inter Variable', 'Segoe UI', sans-serif; letter-spacing: -.025em; color: #fff; animation: name-in .7s ease-out .35s both; }
  @keyframes veil-in { from { opacity: 0; } }
  @keyframes veil-out { to { opacity: 0; } }
  @keyframes name-in { from { opacity: 0; transform: translateX(-8px); } }
</style>
